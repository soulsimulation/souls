//! P4d: sitting down and standing up are world tracks, and the world says so. At `Bodies` level, on N2's test world
//! with the chair `checkpoint_rising` uses (its stand point 300 mm in front of it): a sit glides the body onto its seat
//! over its start-up and a rise glides it off over `sim::slots::STEP_OFF`, eased, no tick moving it farther than the
//! eased curve's peak; a sit faces the way the seat faces from its start and a body stands up facing that way; a walk
//! that takes the legs mid-sit glides the body back and walks; a restart mid-glide stands the body on legal floor; and
//! each bare sit and rise is a `souls:form-move` record in the world's own log.

use std::collections::BTreeMap;

use import_eden::Import;
use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, Refusal, fixture_bytes, schema_hash};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use sim::links::Doors;
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::bodies::{Ask, Asked, Bodies, Placed};

const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");
const TICK: i64 = 50_000;
/// The rise's step off its seat (`sim::slots::STEP_OFF`).
const STEP_OFF: i64 = sim::slots::STEP_OFF;
/// The sit's start-up (`replica/fixtures/moves/sit.diag`): how long its glide onto the seat takes.
const SIT_START_UP: i64 = 600_000;
/// The chair's stand distance: its stand point is 300 mm in front of its slot (`chair.diag`).
const STAND: i64 = 300_000;

/// Where the mover first places the body: 2 m west of the chair.
fn start() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}

/// The chair's slot.
fn seat() -> Vec3 {
    Vec3::new(-38_000_000, 450_000, 30_000_000)
}

/// The chair's stand point on the floor (its facing is the identity: 300 mm along +z).
fn stand() -> Vec3 {
    Vec3::new(seat().x, 0, seat().z + STAND)
}

/// The most a glide of `len` µm over `over` µs moves a body in one 50 ms tick, and 1 mm: the eased curve's peak speed
/// is 1.5 times its mean.
fn step_bound(len: i64, over: i64) -> i64 {
    3 * len * TICK / (2 * over) + 1_000
}

fn id(n: u64) -> Id {
    Id::new(Scope([0x3d; 16]), n).unwrap()
}

fn body() -> Id {
    id(1)
}

fn chair() -> Id {
    id(2)
}

fn humanoid() -> Family {
    let r = |n: &str| Resource {
        name: Name::new(n).unwrap(),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![r("souls:leg-left"), r("souls:leg-right")],
    }
}

/// N2's test world as a town, and its ground.
fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let root = nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/seat-tracks/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = tree.to_state().next;
    let ground = nodes["ground"];
    let town = Town::new(tree, ground, Doors::new(header, rules, next)).expect("the town");
    (town, ground)
}

/// A world as a start builds it (K18c): the body added where `placed` last had it (else at [`start`]), the chair
/// added, and the body seated again when `placed` had it in the chair's slot.
fn world(placed: &Placed, at: i64) -> Result<Bodies, Refusal> {
    world_of(placed, at, start(), &[], false)
}

/// [`world`] with the body first placed at `first`, the bodies `others` standing where each is given (P4e), and with
/// `bench`, the two-seat bench ([`bench`]).
fn world_of(
    placed: &Placed,
    at: i64,
    first: Vec3,
    others: &[(Id, Vec3)],
    bench: bool,
) -> Result<Bodies, Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // Facing west (-x, a half turn from +x), a quarter turn from the way the chair faces (+z), so a turn to the seat's
    // way is seen.
    let west = Quat::from_yaw_mdeg(180_000).expect("a turn");
    let first = town.surfaces[&ground].place(body(), frame, first, west)?;
    // The others face +z, the chair's way, as they stood when these tests were written.
    let others_facing = Quat::from_yaw_mdeg(-90_000).expect("a turn");
    let mut more = Vec::new();
    for &(id, p) in others {
        more.push(town.surfaces[&ground].place(id, frame, p, others_facing)?);
    }
    let mut b = Bodies::new(town, TICK)?;
    b.add_body_at(humanoid(), first, placed)?;
    for m in more {
        b.add_body_at(humanoid(), m, &Placed::new())?;
    }
    let place = Place::from_value(&decode(&fixture_bytes(CHAIR)?).unwrap().value)?;
    b.add_place(PlaceAt {
        thing: chair(),
        place: place.clone(),
        point: seat(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    if bench {
        for (slot, point) in [(1, bench_seat(1)), (2, bench_seat(2))] {
            b.add_place(PlaceAt {
                thing: self::bench(),
                place: Place {
                    slot,
                    ..place.clone()
                },
                point,
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })?;
        }
    }
    let refused = b.seat_placed(placed, &Default::default(), at);
    assert!(refused.is_empty(), "seated again: {refused:?}");
    b.begin(at);
    Ok(b)
}

fn pose(b: &Bodies) -> Pose {
    b.runner.controller.body(body()).expect("the body").pose
}

/// Whether facing `q` faces the way the chair faces, its +z (toward its stand point): a body faces along its +x
/// turned by `q`, to within 1 mm at 1 m (the page draws a body's heading from it, `-rotation.y`).
fn faces_out(q: Quat) -> bool {
    let f = q.rotate(Vec3::new(1_000_000, 0, 0)).expect("a turn");
    f.x.abs() <= 1_000 && (f.z - 1_000_000).abs() <= 1_000
}

/// The way the body faces: its pose's turn on the floor, its facing input in the chair (a seated pose is the slot's
/// frame, turned by nothing).
fn facing_now(b: &Bodies) -> Quat {
    if in_chair(b) {
        b.runner.controller.input(body()).expect("the body").facing
    } else {
        pose(b).orientation
    }
}

fn in_chair(b: &Bodies) -> bool {
    let p = pose(b);
    p.support == Support::Slot && p.frame.node == chair()
}

/// The body's place on the floor's axes, x and z: in the chair's slot, the slot's point.
fn place(b: &Bodies) -> (i64, i64) {
    let p = pose(b);
    if p.support == Support::Slot {
        (seat().x, seat().z)
    } else {
        (p.position.x, p.position.z)
    }
}

fn dist(a: (i64, i64), b: (i64, i64)) -> i64 {
    let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
    (d(a.0, b.0) + d(a.1, b.1)).isqrt() as i64
}

/// Asks `ask` as intent `n` at `now`. A sit or rise waits for its reach from the planner (K18b) and comes back from a
/// later call, so the world is stepped a tick at a time until it does; `now` is left at the tick it started.
fn ask(b: &mut Bodies, n: u64, ask: Ask, now: &mut i64) -> Result<(), Refusal> {
    ask_by(b, body(), n, ask, now)
}

/// [`ask`] by body `who`.
fn ask_by(b: &mut Bodies, who: Id, n: u64, ask: Ask, now: &mut i64) -> Result<(), Refusal> {
    let asked = Asked {
        body: who,
        actor: Actor::Soul(who),
        ask,
        fallbacks: Vec::new(),
    };
    let mut got = b.start(vec![(id(100 + n), asked)]);
    for _ in 0..100 {
        if !got.is_empty() {
            break;
        }
        *now += TICK;
        b.step(*now);
        got = b.start(Vec::new());
    }
    got.remove(0).1
}

/// Steps the world a tick at a time until intent `n` ends (at most 30 s): how it ended.
fn until_ended(b: &mut Bodies, n: u64, now: &mut i64) -> Result<(), String> {
    for _ in 0..600 {
        *now += TICK;
        if let Some((_, r)) = b.step(*now).into_iter().find(|(i, _)| *i == id(100 + n)) {
            return r;
        }
    }
    panic!("intent {n} never ended")
}

/// A walk to `point` on the ground the body stands on.
fn walk(b: &Bodies, point: Vec3) -> Ask {
    Ask::Walk {
        node: pose(b).frame.node,
        point: Some(point),
        gait: None,
    }
}

/// A world with the body walked to the chair's stand point from the west, not facing the seat's way:
/// the world and the tick it stands there.
fn at_the_chair() -> (Bodies, i64) {
    let mut b = world(&Placed::new(), 0).expect("the world");
    let mut now = 4 * TICK;
    b.step(now);
    let w = walk(&b, stand());
    ask(&mut b, 1, w, &mut now).expect("the walk starts");
    assert_eq!(
        until_ended(&mut b, 1, &mut now),
        Ok(()),
        "walked to the chair"
    );
    // Standing still a tick, so the walk's last turn is in.
    now += TICK;
    b.step(now);
    println!("at the chair: {:?}", pose(&b));
    assert!(
        !faces_out(pose(&b).orientation),
        "not facing the seat's way"
    );
    (b, now)
}

/// Each `souls:form-move` the world's own log holds (its wind log): the move, its target, start, phase ends and how
/// it ended, if it has.
/// A move record as the test reads it: the move, its target, start, phase ends and how it ended.
type Record = (String, Value, i64, Vec<i64>, Option<String>);

fn records(b: &Bodies) -> Vec<Record> {
    let int = |v: &Value| match v {
        Value::Uint(n) => *n as i64,
        Value::Nint(n) => -1 - *n as i64,
        v => panic!("not an int: {v:?}"),
    };
    let text = |v: &Value| match v {
        Value::Bytes(t) => String::from_utf8_lossy(t).into_owned(),
        v => panic!("not bytes: {v:?}"),
    };
    b.wind_log
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == "souls:form-move")
        .map(|ev| {
            assert_eq!(ev.fields.get(&2), Some(&body().to_value()), "the body");
            let Some(Value::Map(r)) = ev.fields.get(&3) else {
                panic!("a record: {ev:?}")
            };
            let Value::Array(ends) = &r[&8] else {
                panic!("phase ends")
            };
            let how = r.get(&9).map(|e| match e {
                Value::Map(m) => text(&m[&2]),
                e => panic!("an end: {e:?}"),
            });
            (
                text(&r[&2]),
                r[&5].clone(),
                int(&r[&7]),
                ends.iter().map(int).collect(),
                how,
            )
        })
        .collect()
}

/// A sit is a track: from its start to two ticks after contact the body's place never moves farther in a tick than
/// the eased glide's peak, and its facing is the seat's from the sit's first tick on (before: still at the stand point
/// for the whole start-up, then the whole stand distance and a turn in one tick at contact).
#[test]
fn a_sit_glides_onto_the_seat_over_its_start_up() {
    let (mut b, mut now) = at_the_chair();
    let from = place(&b);
    let len = dist(from, (seat().x, seat().z));
    let bound = step_bound(len, SIT_START_UP);
    println!(
        "sit: from {from:?}, {len} µm from the seat (the stand distance {STAND}), bound {bound} µm a tick \
         (the stand distance's: {})",
        step_bound(STAND, SIT_START_UP)
    );
    ask(&mut b, 2, Ask::Sit { thing: chair() }, &mut now).expect("the sit starts");
    let started = now;
    let mut was = (place(&b), facing_now(&b));
    let mut contact = None;
    let mut facing = None;
    while contact.is_none_or(|c| now < c + 2 * TICK) {
        now += TICK;
        b.step(now);
        let here = (place(&b), facing_now(&b));
        let d = dist(was.0, here.0);
        println!(
            "sit t+{} ms: {:?} moved {d} µm",
            (now - started) / 1000,
            here.0
        );
        assert!(d <= bound, "{d} µm in the tick to {now}, over {bound}");
        match facing {
            // The sit's first tick turns the body the seat's way; no tick after it turns it.
            None => facing = Some(here.1),
            Some(f) => assert_eq!(here.1, f, "turned at {now}, after the sit's start"),
        }
        if contact.is_none() && in_chair(&b) {
            contact = Some(now - TICK);
        }
        was = here;
        assert!(now < started + 2_000_000, "never in the chair");
    }
    assert!(
        facing.is_some_and(faces_out),
        "facing the way the seat faces, its +z: {facing:?}"
    );
    // Seated, it faces that way still: the facing the page draws the body with at contact.
    let seated = b.runner.controller.input(body()).expect("the body").facing;
    assert!(
        faces_out(seated),
        "seated facing the seat's way: {seated:?}"
    );
    let contact = contact.unwrap();
    assert!(
        (contact - started - SIT_START_UP).abs() <= TICK,
        "contact at the start-up's end: {}",
        contact - started
    );
}

/// The body seated in the chair after a walk to it and a sit: the world and the tick it sits.
fn seated() -> (Bodies, i64) {
    let (mut b, mut now) = at_the_chair();
    ask(&mut b, 2, Ask::Sit { thing: chair() }, &mut now).expect("the sit starts");
    assert_eq!(until_ended(&mut b, 2, &mut now), Ok(()), "seated");
    assert!(in_chair(&b));
    (b, now)
}

/// A rise is a track: from contact to its landing no tick moves the body farther than the eased glide's peak, it lands
/// at the stand point 600 ms after contact (± a tick), and from then on it faces the way the seat faces (before: 300 ms
/// at a constant speed over the bound, then turned back to the way it faced before it sat).
#[test]
fn a_rise_glides_off_the_seat_and_stands_facing_the_seats_way() {
    let (mut b, mut now) = seated();
    let bound = step_bound(STAND, STEP_OFF);
    ask(&mut b, 3, Ask::Rise, &mut now).expect("the rise starts");
    while in_chair(&b) {
        now += TICK;
        b.step(now);
        assert!(now < 30_000_000, "never out of the chair");
    }
    let contact = now - TICK;
    let mut was = (seat().x, seat().z);
    let mut landed = None;
    loop {
        let here = place(&b);
        let d = dist(was, here);
        println!(
            "rise t+{} ms after contact: {here:?} moved {d} µm, carried {}",
            (now - contact) / 1000,
            b.runner.controller.carried(body())
        );
        assert!(d <= bound, "{d} µm in the tick to {now}, over {bound}");
        was = here;
        if landed.is_none() && !b.runner.controller.carried(body()) {
            landed = Some(now);
        }
        if let Some(l) = landed {
            assert!(
                faces_out(pose(&b).orientation),
                "facing the seat's way, its +z, at {now}: {:?}",
                pose(&b).orientation
            );
            if now >= l + 10 * TICK {
                break;
            }
        }
        now += TICK;
        b.step(now);
        assert!(now < contact + 3_000_000, "never landed");
    }
    let landed = landed.unwrap();
    assert!(
        (landed - contact - STEP_OFF).abs() <= TICK,
        "landed {} ms after contact",
        (landed - contact) / 1000
    );
    let p = pose(&b);
    assert!(matches!(p.support, Support::Surface { .. }), "on its feet");
    assert_eq!(
        (p.position.x, p.position.z),
        (stand().x, stand().z),
        "at the stand point"
    );
}

/// A walk that takes the legs two ticks into a sit: the body never jumps (no farther a tick than the sit's glide while
/// the world carries it, a walk's own step after), is never in the chair, the seat is free from contact on, and a walk
/// asked once it stands ends done. The gateway refuses a walk asked while a sit holds its seat (`resource-held`), so
/// the legs are taken here as a walk's claim takes them in the controller (as `sim::slots`' tests do), and the walk is
/// asked once that claim has stood the body down.
#[test]
fn a_walk_that_takes_the_legs_mid_sit_glides_the_body_back_and_walks() {
    use replica::bodies::{SkillShape, Want};
    let (mut b, mut now) = at_the_chair();
    let from = place(&b);
    let bound = step_bound(dist(from, (seat().x, seat().z)), SIT_START_UP);
    // A walk at the body's own speed covers no more than a run's tick (`sim::gaits`, the fastest gait) and 1 mm.
    let walking = sim::gaits::RUN.speed * TICK / 1_000_000 + 1_000;
    ask(&mut b, 2, Ask::Sit { thing: chair() }, &mut now).expect("the sit starts");
    let started = now;
    for _ in 0..2 {
        now += TICK;
        b.step(now);
    }
    let legs = SkillShape {
        name: Name::new("test:walk").unwrap(),
        claims: vec![Want::All(Class::Locomotion)],
        blocks: vec![],
        cancelled_by: vec![],
    };
    let d = b
        .runner
        .controller
        .claim(body(), &legs)
        .expect("a walk takes the legs");
    let mut was = place(&b);
    let mut walked = None;
    let mut asked = false;
    for _ in 0..600 {
        now += TICK;
        let ended = b.step(now);
        assert!(!in_chair(&b), "never in the chair (at {now})");
        let here = place(&b);
        let dd = dist(was, here);
        let most = if asked { bound.max(walking) } else { bound };
        assert!(dd <= most, "{dd} µm in the tick to {now}, over {most}");
        was = here;
        if now >= started + SIT_START_UP + TICK {
            assert_eq!(
                b.slots.holder(chair()),
                None,
                "the seat free from contact on"
            );
            if !asked && !b.runner.controller.carried(body()) {
                b.runner.controller.release(body(), d).expect("let go");
                let w = walk(&b, start());
                ask(&mut b, 3, w, &mut now).expect("the walk starts");
                asked = true;
            }
        }
        if let Some((_, r)) = ended.into_iter().find(|(i, _)| *i == id(103)) {
            walked = Some(r);
            break;
        }
    }
    assert_eq!(walked, Some(Ok(())), "the walk ends done");
    let to = pose(&b).position;
    assert!(
        dist((to.x, to.z), (start().x, start().z)) < 1_000_000,
        "walked to its point: {to:?}"
    );
    // The sit's record, and the record again with how the walk cut it.
    let sits: Vec<_> = records(&b)
        .into_iter()
        .filter(|r| r.0 == "souls:sit")
        .collect();
    println!("records: {sits:?}");
    assert_eq!(sits.len(), 2, "the sit, and the sit cut: {sits:?}");
    assert_eq!(sits[0].4, None);
    assert_eq!(sits[1].4.as_deref(), Some("claim-taken"));
}

/// Each bare sit and rise is a `souls:form-move` record in the world's own log: the move, the chair its target, its
/// start the tick it began and its contact the tick the body went into (or out of) the chair.
#[test]
fn a_bare_sit_and_rise_are_records_in_the_worlds_log() {
    let (mut b, mut now) = at_the_chair();
    ask(&mut b, 2, Ask::Sit { thing: chair() }, &mut now).expect("the sit starts");
    let sat_at = now;
    let mut into = None;
    while into.is_none() {
        now += TICK;
        b.step(now);
        if in_chair(&b) {
            into = Some(now - TICK);
        }
    }
    until_ended(&mut b, 2, &mut now).expect("seated");
    ask(&mut b, 3, Ask::Rise, &mut now).expect("the rise starts");
    let rose_at = now;
    until_ended(&mut b, 3, &mut now).expect("stood up");
    let rs = records(&b);
    println!("records: {rs:?}");
    // The rise is written again at its contact, with its step off's landing (#6951): the same move, start and ends.
    assert_eq!(
        rs.len(),
        3,
        "one for the sit, the rise twice (its start, its landing): {rs:?}"
    );
    assert_eq!(rs[0].0, "souls:sit");
    assert_eq!(rs[1].0, "souls:rise");
    assert_eq!(rs[2], rs[1], "the rise again, as it began");
    for r in &rs {
        assert_eq!(r.1, chair().to_value(), "its target the chair");
        assert_eq!(r.4, None, "written when it began");
    }
    assert_eq!(rs[0].2, sat_at, "the sit's start");
    assert_eq!(
        Some(rs[0].3[0]),
        into,
        "the sit's contact: the tick it went into the chair"
    );
    assert_eq!(rs[1].2, rose_at, "the rise's start");
}

/// The landing a move record carries (field 10, #6951): when, on which node, where (µm).
fn landing(b: &Bodies) -> Option<(i64, Value, (i64, i64, i64))> {
    let int = |v: &Value| match v {
        Value::Uint(n) => *n as i64,
        Value::Nint(n) => -1 - *n as i64,
        v => panic!("not an int: {v:?}"),
    };
    b.wind_log
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == "souls:form-move")
        .find_map(|ev| {
            let Some(Value::Map(r)) = ev.fields.get(&3) else {
                panic!("a record: {ev:?}")
            };
            let Value::Map(l) = r.get(&10)? else {
                panic!("a landing is a map")
            };
            let Value::Array(p) = &l[&3] else {
                panic!("a position")
            };
            Some((
                int(&l[&1]),
                l[&2].clone(),
                (int(&p[0]), int(&p[1]), int(&p[2])),
            ))
        })
}

/// #6951: a rise is written again at its contact with where and when its step off lands: the contact plus
/// `sim::slots::step_off_time` of the step, at the stand point, in the frame the body stands in. The body is carried
/// until then, and stands exactly there from then on. The record's own end (contact plus the rise's recovery) comes
/// first, so only the landing says how long the page's clip lasts.
#[test]
fn a_rise_is_written_again_with_where_and_when_its_step_off_lands() {
    let (mut b, mut now) = seated();
    ask(&mut b, 3, Ask::Rise, &mut now).expect("the rise starts");
    while landing(&b).is_none() {
        now += TICK;
        b.step(now);
        assert!(now < 30_000_000, "no landing written");
    }
    let rs = records(&b);
    let rise = rs.last().expect("the rise's record");
    let (contact, end) = (rise.3[0], *rise.3.last().unwrap());
    let (at, on, (x, y, z)) = landing(&b).unwrap();
    println!("contact {contact}, end {end}, landing at {at} on {on:?} at {x},{y},{z} µm");
    assert_eq!(rise.0, "souls:rise");
    assert_eq!(
        at,
        contact + sim::slots::step_off_time(STAND),
        "the step off's own time"
    );
    assert!(at > end, "lands after the record's own end");
    assert_eq!(
        on,
        pose(&b).frame.node.to_value(),
        "in the frame it stands in"
    );
    assert_eq!((x, z), (stand().x, stand().z), "at the stand point");
    while now < at {
        assert!(
            b.runner.controller.carried(body()),
            "carried until {at}, at {now}"
        );
        now += TICK;
        b.step(now);
    }
    now += TICK;
    b.step(now);
    let p = pose(&b);
    assert!(!b.runner.controller.carried(body()), "landed");
    assert_eq!(
        (p.position.x, p.position.y, p.position.z),
        (x, y, z),
        "where the record said"
    );
}

/// A restart from a checkpoint taken four ticks into a glide (onto the seat, or off it) stands the body on legal floor
/// (where the checkpoint had it, or by a named rule) and a walk asked then ends done.
#[test]
fn a_restart_mid_glide_stands_the_body_on_legal_floor_and_it_walks() {
    // Four ticks into the sit's glide onto the seat.
    let (mut b, mut now) = at_the_chair();
    ask(&mut b, 2, Ask::Sit { thing: chair() }, &mut now).expect("the sit starts");
    for _ in 0..4 {
        now += TICK;
        b.step(now);
    }
    assert!(b.runner.controller.carried(body()), "gliding onto the seat");
    restarts_and_walks("sit", &b.placed(), now);

    // Four ticks into the rise's step off.
    let (mut b, mut now) = seated();
    ask(&mut b, 3, Ask::Rise, &mut now).expect("the rise starts");
    while in_chair(&b) {
        now += TICK;
        b.step(now);
    }
    for _ in 0..3 {
        now += TICK;
        b.step(now);
    }
    assert!(b.runner.controller.carried(body()), "stepping off the seat");
    restarts_and_walks("rise", &b.placed(), now);
}

fn restarts_and_walks(what: &str, placed: &Placed, at: i64) {
    let logged = placed.get(&body()).expect("the checkpoint has the body").0;
    let mut r = world(placed, at).expect("the restarted world");
    let mut now = at + TICK;
    r.step(now);
    let p = pose(&r);
    println!(
        "{what}: logged at {:?}, restarted at {:?} on {:?}, resumed {:?}",
        logged.position, p.position, p.support, r.resumed
    );
    assert!(!in_chair(&r), "not seated by the restart");
    let named = r
        .resumed
        .iter()
        .find(|(b, _)| *b == body())
        .map(|(_, h)| *h);
    match named {
        Some(h) => assert!(h.starts_with("resume-") || h == "climb-out", "{h}"),
        None => {
            // Placed where the checkpoint had it: on legal floor there.
            let (town, _) = town();
            let s = &town.surfaces[&logged.frame.node];
            let legal = s.place(body(), logged.frame, logged.position, logged.orientation);
            assert!(legal.is_ok(), "on legal floor where it was: {legal:?}");
            assert_eq!(
                (p.position.x, p.position.z),
                (logged.position.x, logged.position.z),
                "where the checkpoint had it"
            );
        }
    }
    let w = walk(&r, start());
    ask(&mut r, 9, w, &mut now).expect("a walk starts");
    assert_eq!(
        until_ended(&mut r, 9, &mut now),
        Ok(()),
        "{what}: the walk ends done"
    );
}

/// P4e: a second body.
fn other() -> Id {
    id(3)
}

/// P4e: a bench of two seats, 600 mm apart, each as the chair's (450 mm up, its stand point 300 mm in front).
fn bench() -> Id {
    id(4)
}

/// The bench's seat `slot`: 3 m north of the chair, 300 mm either side of the chair's line.
fn bench_seat(slot: u64) -> Vec3 {
    let x = if slot == 1 { -300_000 } else { 300_000 };
    Vec3::new(seat().x + x, seat().y, seat().z + 3_000_000)
}

/// A body's place on the floor's axes, x and z.
fn place_of(b: &Bodies, who: Id) -> (i64, i64) {
    let p = b.runner.controller.body(who).expect("the body").pose;
    (p.position.x, p.position.z)
}

/// The distance, x and z, from `q` to the segment from `a` to `b`.
fn to_segment(q: (i64, i64), a: (i64, i64), b: (i64, i64)) -> i64 {
    let (ux, uz) = (i128::from(b.0 - a.0), i128::from(b.1 - a.1));
    let (wx, wz) = (i128::from(q.0 - a.0), i128::from(q.1 - a.1));
    let len2 = ux * ux + uz * uz;
    let t = (wx * ux + wz * uz).clamp(0, len2);
    let (ex, ez) = (wx - ux * t / len2, wz - uz * t / len2);
    (ex * ex + ez * ez).isqrt() as i64
}

/// P4e R1: a body standing still 200 mm in front of the chair's seat, between it and the first body at the stand
/// point, refuses the first's sit `place-way-taken`, naming it; the seat stays free and the first does not move. Once
/// the second has walked 1 m away the same sit is accepted and seats it. Before: seated through the second.
#[test]
fn a_sit_through_a_body_standing_in_the_way_is_refused_by_name() {
    let between = Vec3::new(seat().x, 0, seat().z + 200_000);
    let mut b =
        world_of(&Placed::new(), 0, stand(), &[(other(), between)], false).expect("the world");
    let mut now = 4 * TICK;
    b.step(now);
    let was = place(&b);
    let r = ask(&mut b, 1, Ask::Sit { thing: chair() }, &mut now).expect_err("refused");
    println!("refused: {r}");
    assert_eq!(r.name, "place-way-taken");
    assert!(
        r.detail.contains(&replica::world_model::show(other())),
        "names the body in the way: {}",
        r.detail
    );
    for _ in 0..10 {
        now += TICK;
        b.step(now);
    }
    assert_eq!(b.slots.holder(chair()), None, "the seat free");
    assert_eq!(place(&b), was, "the first has not moved");
    let away = Ask::Walk {
        node: pose(&b).frame.node,
        point: Some(Vec3::new(seat().x + 1_000_000, 0, seat().z + 200_000)),
        gait: None,
    };
    ask_by(&mut b, other(), 2, away, &mut now).expect("the walk away starts");
    assert_eq!(until_ended(&mut b, 2, &mut now), Ok(()), "walked away");
    ask(&mut b, 3, Ask::Sit { thing: chair() }, &mut now).expect("the same sit is accepted");
    assert_eq!(until_ended(&mut b, 3, &mut now), Ok(()), "seated");
    assert!(in_chair(&b));
}

/// Main's decision (28 Nov): a body walking across the sit's way holds the sit in place, unanswered, and the sit
/// starts once the walker is clear of the line by `LANDING_ROOM`, then seats the body. The walker passes 100 mm behind
/// the seat's point, along x.
#[test]
fn a_sit_waits_while_a_body_walks_across_its_way_then_seats() {
    let room = sim::controller::LANDING_ROOM;
    let from = Vec3::new(seat().x - 1_500_000, 0, seat().z - 100_000);
    let mut b = world_of(&Placed::new(), 0, stand(), &[(other(), from)], false).expect("the world");
    let mut now = 4 * TICK;
    b.step(now);
    let line = ((stand().x, stand().z), (seat().x, seat().z));
    let across = Ask::Walk {
        node: pose(&b).frame.node,
        point: Some(Vec3::new(seat().x + 1_500_000, 0, seat().z - 100_000)),
        gait: None,
    };
    ask_by(&mut b, other(), 1, across, &mut now).expect("the walk starts");
    // Step until the walker is in the way.
    while to_segment(place_of(&b, other()), line.0, line.1) >= room {
        now += TICK;
        b.step(now);
        assert!(now < 20_000_000, "never in the way");
    }
    let asked = now;
    println!(
        "asked at {} ms with the walker {} µm from the line",
        asked / 1000,
        to_segment(place_of(&b, other()), line.0, line.1)
    );
    ask(&mut b, 2, Ask::Sit { thing: chair() }, &mut now).expect("the sit starts");
    let gap = to_segment(place_of(&b, other()), line.0, line.1);
    println!(
        "started {} ms after it was asked, the walker {gap} µm from the line",
        (now - asked) / 1000
    );
    assert!(gap >= room, "started only once the way was clear: {gap} µm");
    assert!(now - asked > 2 * TICK, "it waited");
    assert_eq!(until_ended(&mut b, 2, &mut now), Ok(()), "seated");
    assert!(in_chair(&b));
}

/// P4e R2: a body seated, a second standing on its stand point (a walk there is refused `spot-none-near` while the
/// seat is held, so the world is restarted from the seated one's checkpoint with the second placed there); the first
/// rises. It climbs out (handed onto the floor at the seat's point and carried in a straight line), lands at least
/// `LANDING_ROOM` from the second, and from the hand-out on no tick brings the two centres nearer than they were at the
/// hand-out. Before: it landed on the stand point, on the second.
#[test]
fn a_rise_never_lands_on_a_body_standing_at_the_stand_point() {
    let room = sim::controller::LANDING_ROOM;
    let (sat, at) = seated();
    let placed = sat.placed();
    let mut b = world_of(&placed, at, start(), &[(other(), stand())], false).expect("the world");
    let mut now = at + TICK;
    b.step(now);
    assert!(in_chair(&b), "seated again");
    let there = place_of(&b, other());
    println!(
        "the second stands at {there:?}, the stand point {:?}",
        (stand().x, stand().z)
    );
    assert!(
        dist(there, (stand().x, stand().z)) < 10_000,
        "at the stand point"
    );
    ask(&mut b, 4, Ask::Rise, &mut now).expect("the rise starts");
    while in_chair(&b) {
        now += TICK;
        b.step(now);
        assert!(now < 60_000_000, "never out of the chair");
    }
    let handed = place(&b);
    let at_hand_out = dist(handed, place_of(&b, other()));
    println!("handed out at {handed:?}, {at_hand_out} µm from the second");
    // Handed onto the floor at the seat's point, and carried from there: by the tick it is seen out of the chair, at
    // most one tick's walk along its line (the path below starts at the seat's point).
    let tick_walk = sim::gaits::WALK.speed * TICK / 1_000_000 + 1_000;
    assert!(
        dist(handed, (seat().x, seat().z)) <= tick_walk,
        "handed onto the floor at the seat's point, carried at most a tick: {handed:?}"
    );
    let mut path = vec![(seat().x, seat().z), handed];
    let mut landed = None;
    for _ in 0..200 {
        now += TICK;
        b.step(now);
        let here = place(&b);
        let d = dist(here, place_of(&b, other()));
        assert!(
            d >= at_hand_out,
            "{d} µm at {now}, nearer than {at_hand_out} at the hand-out"
        );
        path.push(here);
        if landed.is_none() && !b.runner.controller.carried(body()) {
            landed = Some(here);
        }
        if landed.is_some() && path.len() > 20 {
            break;
        }
    }
    let to = landed.expect("landed");
    let d = dist(to, place_of(&b, other()));
    println!("landed at {to:?}, {d} µm from the second; path {path:?}");
    assert!(d >= room, "landed {d} µm from the second");
    assert_ne!(to, (stand().x, stand().z), "not on the stand point");
    // A straight line from the seat's point: every point of the path on the line to the landing, within 1 mm.
    for p in &path {
        assert!(
            to_segment(*p, (seat().x, seat().z), to) <= 1_000,
            "{p:?} off the line to {to:?}"
        );
    }
}

/// P4e R1, no false refusal: two bodies at the bench's two stand points, 600 mm apart, sit at once: both accepted and
/// both seated, each in its own seat.
#[test]
fn two_bodies_sit_at_once_on_a_two_seat_bench_from_its_stand_points() {
    let stand_of = |slot| {
        let s = bench_seat(slot);
        Vec3::new(s.x, 0, s.z + STAND)
    };
    let mut b = world_of(
        &Placed::new(),
        0,
        stand_of(1),
        &[(other(), stand_of(2))],
        true,
    )
    .expect("the world");
    let mut now = 4 * TICK;
    b.step(now);
    let sit = |who: Id, n: u64| {
        (
            id(100 + n),
            Asked {
                body: who,
                actor: Actor::Soul(who),
                ask: Ask::Sit { thing: bench() },
                fallbacks: Vec::new(),
            },
        )
    };
    let mut got = b.start(vec![sit(body(), 1), sit(other(), 2)]);
    for _ in 0..100 {
        if got.len() == 2 {
            break;
        }
        now += TICK;
        b.step(now);
        got.extend(b.start(Vec::new()));
    }
    println!("answers: {got:?}");
    assert_eq!(got.len(), 2, "both answered");
    assert!(got.iter().all(|(_, r)| r.is_ok()), "both accepted: {got:?}");
    let mut ended = BTreeMap::new();
    while ended.len() < 2 {
        now += TICK;
        ended.extend(b.step(now));
        assert!(now < 30_000_000, "never seated: {ended:?}");
    }
    assert!(ended.values().all(Result::is_ok), "both seated: {ended:?}");
    for who in [body(), other()] {
        let p = b.runner.controller.body(who).expect("a body").pose;
        assert!(
            p.support == Support::Slot && p.frame.node == bench(),
            "{who:?} on the bench: {p:?}"
        );
    }
}

/// Main's decision (28 Nov), R2: a body walking across the stand point holds the rise in place, seated and
/// unanswered; it starts once the walker is clear of the stand point by `LANDING_ROOM`, and the body steps off onto
/// the stand point (no climb out). The walker is sent along x, 200 mm in front of the stand point. Its walk bends about
/// 0.7 m toward the chair's back on every line tried, and comes back to its line through the stand point's room: at
/// 200 mm it is in that room for six ticks (215 mm from the stand point at its nearest). #6995: it was sent 100 mm in
/// front while the restored sitter's mark among the near stayed where the restart first added it, 0.64 m from the
/// walker's start, and the walker bent away from that at once; with the sitter marked where it sits, the 100 mm line
/// grazes the room for one tick (309 mm at its nearest), so it no longer crossed the stand point.
#[test]
fn a_rise_waits_while_a_body_walks_across_the_stand_point() {
    let room = sim::controller::LANDING_ROOM;
    let (sat, at) = seated();
    let placed = sat.placed();
    let from = Vec3::new(seat().x - 1_500_000, 0, stand().z + 200_000);
    let mut b = world_of(&placed, at, start(), &[(other(), from)], false).expect("the world");
    let mut now = at + TICK;
    b.step(now);
    assert!(in_chair(&b), "seated again");
    let across = Ask::Walk {
        node: b.runner.controller.body(other()).unwrap().pose.frame.node,
        point: Some(Vec3::new(seat().x + 1_500_000, 0, stand().z + 200_000)),
        gait: None,
    };
    ask_by(&mut b, other(), 1, across, &mut now).expect("the walk starts");
    let near = |b: &Bodies| dist(place_of(b, other()), (stand().x, stand().z));
    while near(&b) >= room {
        now += TICK;
        b.step(now);
        assert!(now < at + 20_000_000, "never at the stand point");
    }
    let asked = now;
    ask(&mut b, 2, Ask::Rise, &mut now).expect("the rise starts");
    let gap = near(&b);
    // The walker came inside the stand point's room at `asked` and the rise started at the first tick it was out.
    println!(
        "rise started {} ms after it was asked, the walker {gap} µm from the stand point; the walker was inside its \
         room for {} ticks",
        (now - asked) / 1000,
        (now - asked) / TICK
    );
    assert!(gap >= room, "started only once the stand point was clear");
    assert!(now - asked > 2 * TICK, "it waited");
    assert_eq!(until_ended(&mut b, 2, &mut now), Ok(()), "stood up");
    for _ in 0..20 {
        now += TICK;
        b.step(now);
    }
    assert_eq!(
        place(&b),
        (stand().x, stand().z),
        "stepped off onto the stand point"
    );
}

/// #7637 (crowd gate bar 4, indoors-12): two bodies whose walks to neighbouring seats of one bench block each other
/// stand 317 mm apart, the walk's passing room, when the world ends their walks `walk.blocked` (C21). The first ended
/// steps back out of the other's room at walking speed in a straight line (`Bodies::step_out_blocked`, as a walk
/// refused `goal-unreachable` does, #5711): it rests at least both radii from it, moved no faster than it walks, never
/// through it, and written once, as the ladder's step aside. One that already has that room is not moved.
#[test]
fn a_walk_ended_blocked_inside_anothers_room_steps_back_out_of_it() {
    let apart = replica::kinds::sizes::Size::Standard
        .apart_mm(replica::kinds::sizes::Size::Standard)
        * 1000;
    let second = Vec3::new(start().x + 317_000, 0, start().z);
    let mut b =
        world_of(&Placed::new(), 0, start(), &[(other(), second)], false).expect("the world");
    let mut now = TICK;
    b.step(now);
    let was = place(&b);
    // Its leg's end lay past the other body, the way it was walking.
    let goal = Vec3::new(start().x + 1_500_000, 0, start().z);
    let (from, to) = b.step_out_blocked(body(), goal).expect("stepped out");
    assert_eq!((from.x, from.z), was, "from where it stood");
    let tick_walk = sim::gaits::WALK.speed * TICK / 1_000_000 + 1_000;
    let mut last = was;
    let mut asides = 0;
    for _ in 0..80 {
        now += TICK;
        b.step(now);
        asides += std::mem::take(&mut b.wind_log)
            .iter()
            .flat_map(|e| e.events.iter().flatten())
            .filter(|v| v.name.as_str() == "souls:step-aside")
            .count();
        let here = place(&b);
        assert!(
            dist(here, last) <= tick_walk,
            "moved {} µm in a tick: no faster than it walks",
            dist(here, last)
        );
        assert!(
            dist(here, place_of(&b, other())) >= 317_000 - 1_000,
            "never nearer the other on its way"
        );
        last = here;
        if !b.runner.controller.carried(body()) {
            break;
        }
    }
    let d = dist(last, place_of(&b, other()));
    println!(
        "#7637: stepped from {was:?} to {last:?} (asked {to:?}), {d} µm from the other (both radii {apart} µm)"
    );
    assert!(!b.runner.controller.carried(body()), "the step ends");
    assert_eq!(
        asides, 1,
        "the step is written once, as the ladder's step aside"
    );
    assert!(
        d >= apart,
        "{d} µm from the other, inside both radii ({apart} µm)"
    );
    // Out of the room already: it stays where it is.
    assert!(
        b.step_out_blocked(body(), goal).is_none(),
        "one with room is not moved"
    );
}
