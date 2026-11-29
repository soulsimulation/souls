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
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // Facing west (-x, a half turn from +x), a quarter turn from the way the chair faces (+z), so a turn to the seat's
    // way is seen.
    let west = Quat::from_yaw_mdeg(180_000).expect("a turn");
    let first = town.surfaces[&ground].place(body(), frame, start(), west)?;
    let mut b = Bodies::new(town, TICK)?;
    b.add_body_at(humanoid(), first, placed)?;
    let place = Place::from_value(&decode(&fixture_bytes(CHAIR)?).unwrap().value)?;
    b.add_place(PlaceAt {
        thing: chair(),
        place,
        point: seat(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
    })?;
    let refused = b.seat_placed(placed, at);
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
    let asked = Asked {
        body: body(),
        actor: Actor::Soul(body()),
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
    assert_eq!(rs.len(), 2, "one for the sit, one for the rise: {rs:?}");
    assert_eq!(rs[0].0, "souls:sit");
    assert_eq!(rs[1].0, "souls:rise");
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
