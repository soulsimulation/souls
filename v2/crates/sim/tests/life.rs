//! Births and retirements (Engine v2 K10, #2673): a retirement mid-sit leaves no slot held, no link and no timer; a
//! second birth for an embodied Soul is refused by name; a lost connection retires nobody; a birth's effects hold no
//! account id. The wave of joins on N15's walker scene is the `joins` bench (`v2/tools/bench/joins/main.rs`).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use replica::bodies::{Class, Family};
use replica::effects::{Change, fixture_bytes};
use replica::encode::{Name, Value, decode};
use replica::ids::{Id, Minter, Scope};
use replica::moves::{Effector, Move, Place};
use replica::pose::{Quat, Support, Vec3, fixture};
use sim::controller::Stance;
use sim::ground::Piece;
use sim::host::{Runner, named};
use sim::life::{Birth, Life, Ring, Standing};
use sim::mover::Surface;
use sim::moves::{Moves, Reach, load};
use sim::slots::{PlaceAt, Request, Slots};
use sim::timers::{DueList, Timer};

const FAMILIES: &str = include_str!("../../replica/fixtures/bodies/families.diag");
const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");
const TICK: i64 = 50_000;
const WORLD: Scope = Scope([0x1a; 16]);

fn value(text: &str) -> Value {
    decode(&fixture_bytes(text).expect("bytes"))
        .expect("decodes")
        .value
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

fn mv(name: &str) -> Move {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../replica/fixtures/moves");
    load(&dir)
        .expect("the fixture moves")
        .into_iter()
        .find(|m| m.name.as_str() == name)
        .expect("in the fixtures")
}

/// Everything within reach.
struct Near;
impl Reach for Near {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        Some(0)
    }
}

fn soul(n: u64) -> Id {
    Id::new(Scope([0x50; 16]), n).expect("an id")
}

struct World {
    runner: Runner,
    life: Life,
    ring: Ring,
    floors: BTreeMap<Id, Surface>,
    slots: Slots,
    moves: Moves,
    due: DueList,
    mint: Minter,
    thing: Id,
    entry: Id,
}

/// A 10 m floor with one chair at its middle and an entry 300 mm in front of it.
fn world() -> World {
    let floor = fixture(1);
    let corners = vec![
        [-5_000, 0, -5_000],
        [5_000, 0, -5_000],
        [5_000, 0, 5_000],
        [-5_000, 0, 5_000],
    ];
    let surface = Surface::new(
        floor,
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: sim::gaits::Ground::Dry,
        }],
    );
    let mut mint = Minter::new(Scope([0xb3; 16]));
    let thing = mint.mint().expect("id");
    let entry = mint.mint().expect("id");
    let place = Place::from_value(&value(CHAIR)).expect("the chair's place");
    let mut slots = Slots::new();
    slots
        .add(PlaceAt {
            thing,
            point: Vec3::new(0, place.height, 0),
            place,
            facing: Quat::IDENTITY,
            floor,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .expect("a slot");
    World {
        runner: Runner::new(TICK),
        life: Life::new(WORLD, 8),
        ring: Ring {
            entries: BTreeMap::from([(entry, (floor, Vec3::new(0, 0, 300_000)))]),
            radius: 100_000,
            gap: 200_000,
            rings: 4,
        },
        floors: BTreeMap::from([(floor, surface)]),
        slots,
        moves: Moves::new(),
        due: DueList::new(),
        mint,
        thing,
        entry,
    }
}

impl World {
    fn born(&mut self, s: Id, now: i64) -> Id {
        self.life
            .ask(Birth {
                soul: s,
                entry: self.entry,
                asked: now,
            })
            .expect("asked");
        let b = self
            .life
            .tick(now, &mut self.runner, &self.floors, &self.ring, &family());
        assert_eq!(b.len(), 1, "born at the next tick");
        b[0].body
    }

    /// Fires `n` of the due timers (all with `usize::MAX`).
    fn fire(&mut self, n: usize) {
        for _ in 0..n {
            let Some(t) = self.due.fire(i64::MAX) else {
                return;
            };
            self.slots.fire(
                &mut self.runner.controller,
                &mut self.due,
                &mut self.mint,
                &mut self.moves,
                &Near,
                &self.floors,
                &t,
            );
        }
    }
}

#[test]
fn a_retirement_mid_sit_leaves_no_slot_link_or_timer() {
    let sit = mv("souls:sit");
    // Before the first phase ends, part way down, and seated with the sit done.
    for fired in [0, 1, usize::MAX] {
        let mut w = world();
        let s = soul(1);
        let body = w.born(s, 0);
        let link = w.life.link_of(s).expect("linked");
        let started = w.slots.commit(
            &mut w.runner.controller,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[Request {
                body,
                thing: w.thing,
                slot: None,
                mv: &sit,
                stance: Stance::Sit,
            }],
            0,
        );
        assert!(started[0].1.is_ok(), "{:?}", started[0].1);
        w.fire(fired);
        // A timer of the body's own skill, pending too.
        let own = w.mint.mint().expect("id");
        w.due
            .set(Timer {
                node: body,
                id: own,
                due: 60_000_000,
                name: named("souls:wake"),
            })
            .expect("set");
        assert_eq!(w.slots.holder(w.thing), Some(body), "fired {fired}");

        let r = w
            .life
            .retire(
                s,
                1_000_000,
                &mut w.runner,
                &mut w.slots,
                &mut w.moves,
                &mut w.due,
            )
            .expect("retired");
        assert_eq!(r.slot, Some(w.thing));
        assert!(r.timers.iter().any(|t| t.id == own));
        assert_eq!(
            r.changes,
            [Change::Unlink { link }, Change::Remove { node: body }]
        );
        assert_eq!(
            w.slots.holder(w.thing),
            None,
            "no slot held (fired {fired})"
        );
        assert_eq!(w.slots.held_by(body), None);
        assert!(w.slots.is_empty());
        assert!(w.due.is_empty(), "no timer (fired {fired})");
        assert!(w.moves.is_empty(), "no move under way");
        assert_eq!(w.life.body_of(s), None);
        assert_eq!(w.life.link_of(s), None, "no link");
        assert!(w.runner.controller.body(body).is_none(), "the body is gone");
        assert!(w.runner.controller.bodies().all(|b| b.id != body));

        // The slot takes another body, and the Soul can be born again.
        let other = w.born(soul(2), 2_000_000);
        let again = w.slots.commit(
            &mut w.runner.controller,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[Request {
                body: other,
                thing: w.thing,
                slot: None,
                mv: &sit,
                stance: Stance::Sit,
            }],
            2_000_000,
        );
        assert!(again[0].1.is_ok(), "the slot is free: {:?}", again[0].1);
        assert_ne!(w.born(s, 3_000_000), body, "a new body, a new id");
    }
}

#[test]
fn a_second_birth_is_refused_by_name_and_a_lost_connection_retires_nobody() {
    let mut w = world();
    let s = soul(1);
    let asked = Birth {
        soul: s,
        entry: w.entry,
        asked: 0,
    };
    w.life.ask(asked).expect("asked");
    let r = w.life.ask(asked).expect_err("one on the way");
    assert_eq!(r.name, "soul-embodied");
    let born = w.life.tick(0, &mut w.runner, &w.floors, &w.ring, &family());
    let body = born[0].body;
    let r = w.life.ask(asked).expect_err("embodied");
    assert_eq!(r.name, "soul-embodied");
    assert_eq!(w.life.waiting(), 0);
    assert_eq!(w.runner.controller.bodies().count(), 1, "one body");

    // The connection is lost: whatever the Soul's body ran ends, and the world goes on. The body stays.
    w.runner.end(body, named("connection-lost"));
    for _ in 0..100 {
        w.life.tick(0, &mut w.runner, &w.floors, &w.ring, &family());
        w.runner.controller.step(&w.floors, TICK, 0);
    }
    assert_eq!(w.life.body_of(s), Some(body), "still embodied");
    let p = w.runner.controller.body(body).expect("still standing").pose;
    assert!(matches!(p.support, Support::Surface { .. }));
    assert_eq!(w.life.link_of(s), Some(born[0].link), "still linked");
}

#[test]
fn no_birth_effect_holds_an_account_id() {
    let mut w = world();
    // An account and its Soul: only the Soul is ever given to a birth.
    let account = Id::new(Scope([0xac; 16]), 1).expect("an id");
    let s = soul(1);
    w.life
        .ask(Birth {
            soul: s,
            entry: w.entry,
            asked: 0,
        })
        .expect("asked");
    let born = w.life.tick(0, &mut w.runner, &w.floors, &w.ring, &family());
    let b = &born[0];
    let mut ids = BTreeSet::new();
    for c in &b.changes {
        match c {
            Change::Create { node, pose, .. } => {
                ids.insert(*node);
                ids.insert(pose.frame.node);
            }
            Change::Link { link, ends, .. } => {
                ids.insert(*link);
                ids.extend(ends);
            }
            other => panic!("a birth is a create and a link: {other:?}"),
        }
    }
    let floor = fixture(1);
    assert_eq!(ids, BTreeSet::from([b.body, b.link, s, floor]));
    assert!(!ids.contains(&account));
    assert_eq!(b.body.scope(), WORLD, "the world mints the body");
    assert_eq!(b.link.scope(), WORLD);
}

/// A flat floor `half` mm each way from its middle.
fn floor_of(half: i32) -> (Id, Surface) {
    let floor = fixture(1);
    let corners = vec![
        [-half, 0, -half],
        [half, 0, -half],
        [half, 0, half],
        [-half, 0, half],
    ];
    let surface = Surface::new(
        floor,
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: sim::gaits::Ground::Dry,
        }],
    );
    (floor, surface)
}

/// #4216: 200 births by an entry with Eden's 96 spots (12 directions × 8 rings, 1 m apart) leave no two bodies closer
/// than 0.3 m: a held spot is passed over, and when all are held a birth takes a further ring. The same births give
/// the same places every run.
#[test]
fn two_hundred_births_by_96_entry_spots_never_stack() {
    let run = || {
        let (floor, surface) = floor_of(40_000);
        let entry = fixture(2);
        let ring = Ring {
            entries: BTreeMap::from([(entry, (floor, Vec3::new(0, 0, 0)))]),
            radius: 1_000_000,
            gap: 1_000_000,
            rings: 8,
        };
        let floors = BTreeMap::from([(floor, surface)]);
        let mut runner = Runner::new(TICK);
        let mut life = Life::new(WORLD, 8);
        for n in 1..=200 {
            life.ask(Birth {
                soul: soul(n),
                entry,
                asked: 0,
            })
            .expect("asked");
        }
        let mut at = Vec::new();
        for t in 1..=100 {
            for b in life.tick(t * TICK, &mut runner, &floors, &ring, &family()) {
                let p = runner
                    .controller
                    .body(b.body)
                    .expect("in the controller")
                    .pose
                    .position;
                at.push((p.x, p.z));
            }
            if life.waiting() == 0 {
                break;
            }
        }
        (at, life.waiting())
    };
    let (at, waiting) = run();
    assert_eq!((at.len(), waiting), (200, 0), "every birth taken");
    let mut closest = i64::MAX;
    for (i, a) in at.iter().enumerate() {
        for b in &at[i + 1..] {
            let d = (((a.0 - b.0) as i128).pow(2) + ((a.1 - b.1) as i128).pow(2)).isqrt() as i64;
            closest = closest.min(d);
        }
    }
    // #7899: no nearer than a body's clearance (`Size::apart_mm`, the rule walking's make-way keeps), not only apart.
    let clear = replica::kinds::sizes::Size::Standard
        .apart_mm(replica::kinds::sizes::Size::Standard)
        * 1000;
    assert!(closest >= clear, "two bodies {closest} µm apart");
    assert_eq!(run().0, at, "the same places every run");
}

/// #7899: Souls paired back to back arrive apart. By the world's birth ring (`worldd`'s `birth_ring`: 1 m out, rings
/// 1 m apart), two Souls born one tick after the other, then six, and six in one tick, each end at least a body's
/// clearance (`Size::apart_mm`, 560 mm for two standard bodies) from every other: each takes the next clear spot.
#[test]
fn souls_paired_back_to_back_arrive_a_bodys_clearance_apart() {
    use replica::kinds::sizes::Size;
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, Vec3::ZERO))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    let floors = BTreeMap::from([(floor, surface)]);
    let clear = Size::Standard.apart_mm(Size::Standard) * 1000;
    let one = |n: u64| vec![(n, Size::Standard)];
    let two: Vec<Vec<_>> = (1..=2).map(one).collect();
    let six: Vec<Vec<_>> = (1..=6).map(one).collect();
    let together = vec![(1..=6).map(|n| (n, Size::Standard)).collect::<Vec<_>>()];
    for (arm, ticks) in [
        ("two back to back", two),
        ("six back to back", six),
        ("six in one tick", together),
    ] {
        let ticks: Vec<&[_]> = ticks.iter().map(Vec::as_slice).collect();
        let at = born_by_class(&ring, &floors, entry, &ticks);
        let want: usize = ticks.iter().map(|t| t.len()).sum();
        assert_eq!(at.len(), want, "{arm}: every birth taken");
        let bodies: Vec<Vec3> = at.values().map(|b| b.0).collect();
        for (i, &a) in bodies.iter().enumerate() {
            for &b in &bodies[i + 1..] {
                let d = apart(a, b);
                assert!(
                    d >= clear,
                    "{arm}: two bodies {d} µm apart, under the {clear} µm clearance"
                );
            }
        }
    }
}

/// A body born by an entry faces the entry's point (its +x turned toward it, within a degree): a Soul arrives looking
/// into the place it comes to, not at whatever is behind it.
#[test]
fn a_birth_faces_its_entry_point() {
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    let c = Vec3::new(3_000_000, 0, -2_000_000);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, c))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    let floors = BTreeMap::from([(floor, surface)]);
    let mut runner = Runner::new(TICK);
    let mut life = Life::new(WORLD, 8);
    for n in 1..=30 {
        life.ask(Birth {
            soul: soul(n),
            entry,
            asked: 0,
        })
        .expect("asked");
    }
    let mut seen = 0;
    for t in 1..=10 {
        for b in life.tick(t * TICK, &mut runner, &floors, &ring, &family()) {
            let pose = runner.controller.body(b.body).expect("born").pose;
            let ahead = pose
                .orientation
                .rotate(Vec3::new(1 << 20, 0, 0))
                .expect("turns");
            let (dx, dz) = (c.x - pose.position.x, c.z - pose.position.z);
            let dot = i128::from(ahead.x) * i128::from(dx) + i128::from(ahead.z) * i128::from(dz);
            let len = (i128::from(ahead.x).pow(2) + i128::from(ahead.z).pow(2)).isqrt()
                * (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt();
            // cos 1 degree is about 0.99985.
            assert!(
                dot * 100_000 >= len * 99_985,
                "body at {:?} faces away from the entry",
                pose.position
            );
            seen += 1;
        }
    }
    assert_eq!(seen, 30, "every birth taken");
}

/// #4216: with every place by the entry and beyond it held, a birth waits by name and never stacks.
#[test]
fn a_birth_with_every_place_held_waits_by_name() {
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    // One ring of twelve, 0.1 m out, and its further rings: the first body holds the near ring's spots.
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, Vec3::new(0, 0, 0)))]),
        radius: 100_000,
        gap: 100_000,
        rings: 1,
    };
    let floors = BTreeMap::from([(floor, surface)]);
    let mut runner = Runner::new(TICK);
    let mut life = Life::new(WORLD, 64);
    for n in 1..=64 {
        life.ask(Birth {
            soul: soul(n),
            entry,
            asked: 0,
        })
        .expect("asked");
    }
    let born = life.tick(TICK, &mut runner, &floors, &ring, &family());
    assert!(
        !born.is_empty() && born.len() < 64,
        "some born, the rest wait: {}",
        born.len()
    );
    let first_waiting = soul(born.len() as u64 + 1);
    assert_eq!(
        life.held_back(first_waiting),
        Some(sim::life::NO_FREE_PLACE)
    );
    let mut at: Vec<Vec3> = born
        .iter()
        .map(|b| runner.controller.body(b.body).expect("body").pose.position)
        .collect();
    at.sort_by_key(|p| (p.x, p.z));
    at.dedup();
    assert_eq!(at.len(), born.len(), "no two on one point");
}

/// verdelis-eden (24 Nov): an entry whose every spot the ground does not hold, and none held by a body, names the
/// birth `birth-off-surface` after the whole search; withdrawn, it waits no more.
#[test]
fn a_birth_no_ground_holds_is_named_off_surface_and_withdrawn() {
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    // 500 m from a floor 80 m across: past every ring, near and further.
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, Vec3::new(500_000_000, 0, 0)))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    let floors = BTreeMap::from([(floor, surface)]);
    let mut runner = Runner::new(TICK);
    let mut life = Life::new(WORLD, 8);
    let soul = soul(1);
    life.ask(Birth {
        soul,
        entry,
        asked: 0,
    })
    .expect("asked");
    assert!(
        life.tick(TICK, &mut runner, &floors, &ring, &family())
            .is_empty()
    );
    assert_eq!(life.held_back(soul), Some(sim::life::OFF_SURFACE));
    assert!(life.withdraw(soul), "it was waiting");
    assert_eq!((life.waiting(), life.held_back(soul)), (0, None));
    assert!(!life.withdraw(soul), "withdrawn once");
}

/// #5006: a spot on ground sealed off from the main ground (`Floors::sealed`: a walled pen) is passed over, as a spot
/// the ground does not hold is: a body born there could not walk away.
#[test]
fn a_birth_passes_over_a_spot_sealed_off_from_the_main_ground() {
    use replica::kinds::sizes::Build;
    use sim::mover::Floors;
    /// The floor, with everything east of the entry walled in.
    struct Pen<'a>(&'a BTreeMap<Id, Surface>);
    impl Floors for Pen<'_> {
        fn for_build(&self, build: Build) -> Option<&BTreeMap<Id, Surface>> {
            self.0.for_build(build)
        }
        fn sealed(&self, _: Id, at: Vec3, _: Build) -> bool {
            at.x > 0
        }
    }
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, Vec3::ZERO))]),
        radius: 1_000_000,
        gap: 1_000_000,
        rings: 8,
    };
    let floors = BTreeMap::from([(floor, surface)]);
    let mut runner = Runner::new(TICK);
    let mut life = Life::new(WORLD, 8);
    life.ask(Birth {
        soul: soul(1),
        entry,
        asked: 0,
    })
    .expect("asked");
    let born = life.tick_built(TICK, &mut runner, &Pen(&floors), &ring, &family(), &|_| {
        Build::STANDARD
    });
    assert_eq!(born.len(), 1, "born");
    let at = runner
        .controller
        .body(born[0].body)
        .expect("body")
        .pose
        .position;
    println!("the first spot east is walled in; born at {at:?}");
    assert!(at.x <= 0, "born outside the pen: {at:?}");
}

/// Floors that hold a body of every class on the same ground.
struct AnyClass<'a>(&'a BTreeMap<Id, Surface>);
impl sim::mover::Floors for AnyClass<'_> {
    fn for_build(&self, _: replica::kinds::sizes::Build) -> Option<&BTreeMap<Id, Surface>> {
        Some(self.0)
    }
}

/// Births one tick at a time, each Soul of its own class: where each is born, by Soul.
fn born_by_class(
    ring: &Ring,
    floors: &BTreeMap<Id, Surface>,
    entry: Id,
    ticks: &[&[(u64, replica::kinds::sizes::Size)]],
) -> BTreeMap<u64, (Vec3, replica::kinds::sizes::Size)> {
    use replica::kinds::sizes::Build;
    let mut runner = Runner::new(TICK);
    let mut life = Life::new(WORLD, 8);
    let mut at = BTreeMap::new();
    for (t, souls) in ticks.iter().enumerate() {
        for &(n, _) in *souls {
            life.ask(Birth {
                soul: soul(n),
                entry,
                asked: 0,
            })
            .expect("asked");
        }
        let class = |s: Id| {
            let size = souls
                .iter()
                .find(|&&(n, _)| soul(n) == s)
                .map_or(replica::kinds::sizes::Size::Standard, |&(_, z)| z);
            Build {
                size,
                ..Build::STANDARD
            }
        };
        let now = (t as i64 + 1) * TICK;
        for b in life.tick_built(now, &mut runner, &AnyClass(floors), ring, &family(), &class) {
            let n = souls
                .iter()
                .find(|&&(n, _)| soul(n) == b.soul)
                .expect("asked this tick");
            let p = runner.controller.body(b.body).expect("born").pose.position;
            at.insert(n.0, (p, n.1));
        }
    }
    at
}

fn apart(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// #6376 A1: a spot is held by a body nearer it than both bodies' radii, each by its own class. A large body (radius
/// 500 mm) stands on an entry's first spot; the next spot round the ring is 569 mm from it, which two standard bodies'
/// 560 mm allowed. A standard and a medium Soul born after it each take another spot, no nearer the large body than
/// the two radii together (780 and 890 mm), and no nearer each other than theirs (670 mm).
#[test]
fn a_birth_beside_a_large_body_keeps_both_radii_from_it() {
    use replica::kinds::sizes::Size;
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, Vec3::ZERO))]),
        radius: 1_100_000,
        gap: 1_000_000,
        rings: 1,
    };
    let (s0, s1) = (
        ring.spot(entry, 0).unwrap().1,
        ring.spot(entry, 1).unwrap().1,
    );
    assert_eq!(
        apart(s0, s1) / 1000,
        569,
        "the next spot round is 569 mm on"
    );
    let floors = BTreeMap::from([(floor, surface)]);
    let at = born_by_class(
        &ring,
        &floors,
        entry,
        &[
            &[(1, Size::Large)],
            &[(2, Size::Standard), (3, Size::Medium)],
        ],
    );
    println!("#6376 A1: born at {at:?}");
    assert_eq!(at.len(), 3, "every birth taken");
    assert_eq!(at[&1].0, s0, "the large body on the first spot");
    let bodies: Vec<_> = at.values().copied().collect();
    for (i, &(a, sa)) in bodies.iter().enumerate() {
        for &(b, sb) in &bodies[i + 1..] {
            // Both radii, a small body counted as standard: 780 mm large with standard, 890 large with medium,
            // 670 standard with medium.
            let both = sa.radius_mm().max(280) + sb.radius_mm().max(280);
            let d = apart(a, b);
            assert!(
                d >= both * 1000,
                "a {sa:?} and a {sb:?} body {d} µm apart (both radii: {both} mm)"
            );
        }
    }
}

/// #6376 A2: the wider rule never stops a birth. A giant (radius 1,300 mm) stands on an entry's first spot; a standard
/// Soul is still born within the entry's own tries, 1,580 mm or more from it.
#[test]
fn a_birth_beside_a_giant_is_still_taken_by_the_entry() {
    use replica::kinds::sizes::Size;
    let (floor, surface) = floor_of(40_000);
    let entry = fixture(2);
    let ring = Ring {
        entries: BTreeMap::from([(entry, (floor, Vec3::ZERO))]),
        radius: 1_100_000,
        gap: 1_000_000,
        rings: 1,
    };
    let floors = BTreeMap::from([(floor, surface)]);
    let at = born_by_class(
        &ring,
        &floors,
        entry,
        &[&[(1, Size::Giant)], &[(2, Size::Standard)]],
    );
    println!("#6376 A2: born at {at:?}");
    assert_eq!(at.len(), 2, "both born");
    let own: Vec<Vec3> = (0..ring.tries())
        .filter_map(|i| ring.spot(entry, i).map(|s| s.1))
        .collect();
    assert!(own.contains(&at[&2].0), "on one of the entry's own spots");
    assert!(
        apart(at[&1].0, at[&2].0) >= 1_580_000,
        "both radii from the giant"
    );
}
