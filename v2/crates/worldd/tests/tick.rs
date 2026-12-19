//! Engine v2 K18 (#3160): the world's tick, one loop that wires the parts. A test world (N2's ground) with three
//! walkers, a chair and a lamp beside each walker runs ten minutes of world time in lockstep; a walk, a sit and a
//! switch_on sent as intents land; the recorder's inputs fed back to a fresh world write the same log (A2). The log as
//! the disk held it mid-run, restarted, has the state hash of its last tick, the bodies included, and a repeat of an
//! acknowledged intent gets its kept answer (A3). A skill that panics is ended by K11's wrapper; the clock and the
//! other bodies go on (A4). The real clock paces the same loop (A1).

use std::collections::BTreeMap;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use import_eden::Import;
use replica::bodies::{Class, Family, Resource, SkillShape};
use replica::effects::{Actor, Header, Part, Refusal, fixture_bytes, read_id, schema_hash};
use replica::encode::{Name, Value, decode, encode};
use replica::host::{Host, Progress, Skill};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::{Intent, Target};
use replica::moves::Place;
use replica::pose::{Frame, Quat, Vec3};
use sim::links::Doors;
use sim::log::{Mem, Storage, recover};
use sim::recorder;
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use worldd::answers::{self, Config, Event, Ran, STATE, World};
use worldd::bodies::{Bodies, Placed};
use worldd::checkers::toggles;

/// Whether `frame` is its act's progress answer (C20, W11 #4087), which the answer helpers read past. Each act here
/// answers on its own channel, and a test may run one world after another with the same acts, so the helper reading
/// one act's answers keeps `had`: an act has at most one progress answer, and a second fails the test.
fn progress_once(had: &mut bool, frame: &[u8]) -> bool {
    if !answers::is_progress(frame) {
        return false;
    }
    assert!(
        !std::mem::replace(had, true),
        "a second progress answer for one act"
    );
    true
}

const LINEAGE: Scope = Scope([0x18; 16]);
const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");
/// Ten minutes of 50 ms ticks.
const TEN_MINUTES: i64 = 12_000;

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn humanoid() -> Family {
    let r = |n: &str| Resource {
        name: name(n),
        class: Class::Locomotion,
        slot: None,
    };
    let hand = |n: &str, slot: u64| Resource {
        name: name(n),
        class: Class::Manipulator,
        slot: Some(slot),
    };
    Family {
        name: name("souls:humanoid"),
        resources: vec![
            r("souls:leg-left"),
            r("souls:leg-right"),
            hand("souls:hand-left", 1),
            hand("souls:hand-right", 2),
        ],
    }
}

fn town() -> (Town, Id) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let root = nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/k18-test/1").to_bytes()),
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

fn chair() -> Id {
    Id::new(Scope([7; 16]), 9_002).unwrap()
}

/// The lamps world: one room, three bodies, each with its lamp.
fn lamp_world() -> toggles::World {
    toggles::World::build(1, 3, 0)
}

fn pairs() -> Vec<(Id, Id)> {
    lamp_world().pairs
}

/// A skill that panics on its first step (A4's seeded fault).
struct Panics;

impl Skill for Panics {
    fn shape(&self) -> SkillShape {
        SkillShape {
            name: name("k18:panics"),
            claims: Vec::new(),
            blocks: Vec::new(),
            cancelled_by: Vec::new(),
        }
    }

    fn step(&mut self, _: &mut dyn Host) -> Progress {
        panic!("a seeded fault in a unit");
    }
}

/// The walkers stand west of the square, the chair 4 m east of the first; with `panic`, a fourth body runs a skill
/// that panics.
fn bodies(placed: &Placed, panic: bool) -> Result<Bodies, replica::effects::Refusal> {
    bodies_ticked(placed, panic, 50_000)
}

/// [`bodies`], stepped in ticks of `tick` µs.
fn bodies_ticked(
    placed: &Placed,
    panic: bool,
    tick: i64,
) -> Result<Bodies, replica::effects::Refusal> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // The switcher stands beside its lamp (the toggles world's second, 200 mm along x): its switch_on is the form
    // runner's (C2, #3366), whose press reaches from where the controller has the body.
    let starts = [
        Vec3::new(-40_000_000, 0, 30_000_000),
        Vec3::new(200_000, 0, 300_000),
        Vec3::new(-40_000_000, 0, 34_000_000),
    ];
    let mut placements = Vec::new();
    for ((body, _), at) in pairs().into_iter().zip(starts) {
        placements.push(town.surfaces[&ground].place(body, frame, at, Quat::IDENTITY)?);
    }
    let fourth = Id::new(Scope([7; 16]), 9_100).unwrap();
    let panicker = town.surfaces[&ground].place(
        fourth,
        frame,
        Vec3::new(-42_000_000, 0, 22_000_000),
        Quat::IDENTITY,
    )?;
    let mut b = Bodies::new(town, tick)?;
    for p in placements {
        b.add_body_at(humanoid(), p, placed)?;
    }
    if panic {
        b.runner.add(humanoid(), panicker, Box::new(Panics))?;
    }
    let place = Place::from_value(&decode(&fixture_bytes(CHAIR)?).unwrap().value)?;
    b.add_place(PlaceAt {
        thing: chair(),
        place,
        point: Vec3::new(-36_000_000, 450_000, 30_000_000),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })?;
    Ok(b)
}

fn start(store: Mem, panic: bool) -> World {
    start_with(store, panic, None)
}

fn start_with(store: Mem, panic: bool, checkpoints: Option<std::path::PathBuf>) -> World {
    let w = lamp_world();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.checkpoints = checkpoints.map(|d| (d, 4_096));
    cfg.views = true;
    cfg.bodies = Some(Box::new(move |p: &Placed| bodies(p, panic)));
    answers::start(w.replica, toggles::rules(), store, cfg).expect("the world starts")
}

fn intent(body: Id, sequence: u64, verb: &str, target: Option<Id>, point: Option<Vec3>) -> Vec<u8> {
    let mut parameters = BTreeMap::new();
    if let Some(p) = point {
        let i = |n: i64| {
            u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
        };
        parameters.insert(1, Value::Array(vec![i(p.x), i(p.y), i(p.z)]));
    }
    let i = Intent {
        actor: Actor::Soul(body),
        verb: name(verb),
        target: target.map(Target::Node),
        parameters,
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        // World time starts at 0 in lockstep: an expiry far ahead.
        expiry: 1_000_000_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

fn at(w: &World, tick: i64, bytes: Vec<u8>) -> Receiver<Vec<u8>> {
    let (reply, rx) = channel();
    w.events
        .send(Event::ArrivalAt { tick, bytes, reply })
        .unwrap();
    rx
}

fn run_to(w: &World, tick: i64) -> Ran {
    let (done, rx) = channel();
    w.events.send(Event::RunTo { tick, done }).unwrap();
    rx.recv().unwrap()
}

/// An answer: `Ok(entries)` for a receipt, `Err(reason)` for a refusal.
fn answer(rx: &Receiver<Vec<u8>>) -> Result<Vec<u64>, String> {
    // A progress answer (C20, sent as a run starts) is read past.
    let mut had = false;
    loop {
        let frame = rx.recv_timeout(Duration::from_secs(20)).expect("an answer");
        if !progress_once(&mut had, &frame) {
            return answer_frame(&frame);
        }
    }
}

fn answer_frame(frame: &[u8]) -> Result<Vec<u64>, String> {
    let Value::Map(m) = decode(frame).unwrap().value else {
        panic!("a frame")
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        panic!("an answer")
    };
    match (a.get(&3), a.get(&4), a.get(&5)) {
        (Some(Value::Uint(1)), Some(_), Some(Value::Array(e))) => Ok(e
            .iter()
            .map(|v| match v {
                Value::Uint(n) => *n,
                _ => panic!("an entry"),
            })
            .collect()),
        (Some(Value::Uint(2)), Some(Value::Text(t)), _) => Err(t.as_str().to_owned()),
        other => panic!("an answer: {other:?}"),
    }
}

fn bytes(store: &Mem) -> Vec<u8> {
    store.0.lock().unwrap().bytes.clone()
}

/// The recorder's inputs as a script: each intent (its bytes as received, from the answers the log holds) at the
/// tick that took it.
fn script(log: &[u8]) -> Vec<(i64, Vec<u8>)> {
    let records = recover(log).unwrap().records;
    let mut sent: BTreeMap<Id, Vec<u8>> = BTreeMap::new();
    for r in records.iter().filter(|r| !recorder::is_input(r)) {
        let part = Part::read(r).unwrap();
        let Some(Value::Array(rows)) = part.rest.get(&answers::ANSWERED) else {
            continue;
        };
        for row in rows {
            let Value::Map(m) = row else { continue };
            if let (Some(id), Some(i)) = (m.get(&3), m.get(&5)) {
                sent.insert(read_id(id).unwrap(), encode(i).unwrap());
            }
        }
    }
    let mut out = Vec::new();
    for (tick, inputs) in recorder::inputs(&records).unwrap() {
        for i in inputs {
            if let recorder::Input::Intent { id, .. } = i {
                out.push((tick as i64, sent[&id].clone()));
            }
        }
    }
    out
}

/// The state hash the log's last part holds.
fn last_state(log: &[u8]) -> Vec<u8> {
    recover(log)
        .unwrap()
        .records
        .iter()
        .filter(|r| !recorder::is_input(r))
        .filter_map(|r| match Part::read(r).unwrap().rest.get(&STATE) {
            Some(Value::Bytes(b)) => Some(b.clone()),
            _ => None,
        })
        .next_back()
        .expect("a part with a state")
}

/// A2 and A3 on one run: ten minutes, a walk, a switch_on and a sit; the log fed back; a kill mid-run.
#[test]
fn a2_a3_ten_minutes_replayed_and_a_kill_restarted() {
    let p = pairs();
    let (walker, switcher, stroller) = (p[0].0, p[1].0, p[2].0);
    let lamp = p[1].1;
    let store = Mem::with(Vec::new());
    let dir = std::env::temp_dir().join(format!("k18-ckpt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let w = start_with(store.clone(), false, Some(dir.clone()));
    let walk = at(&w, 2, intent(walker, 1, "eden:walk", Some(chair()), None));
    let switch = at(&w, 3, intent(switcher, 1, "r2:switch_on", Some(lamp), None));
    let ground_walk = {
        let (_, ground) = town();
        at(
            &w,
            4,
            intent(
                stroller,
                1,
                "eden:walk",
                Some(ground),
                Some(Vec3::new(-44_000_000, 0, 34_000_000)),
            ),
        )
    };
    let first = run_to(&w, 40);
    println!("tick 40: {first:?}");
    // The kill: the log as the disk held it, mid-walk, once the syncer has made the 40 ticks durable (polled for 30 s).
    let mut polls = 0;
    let killed = loop {
        let d = store.0.lock().unwrap();
        if d.durable > 0 && d.durable == d.bytes.len() {
            break d.bytes.clone();
        }
        drop(d);
        polls += 1;
        assert!(polls < 6_000, "the log durable within 30 s");
        std::thread::sleep(Duration::from_millis(5));
    };
    let sit = at(&w, 400, intent(walker, 2, "eden:sit", Some(chair()), None));
    let end = run_to(&w, TEN_MINUTES);
    let walked = answer(&walk).expect("the walk lands");
    let switched = answer(&switch).expect("the switch_on lands");
    let strolled = answer(&ground_walk).expect("the second walk lands");
    let sat = answer(&sit).expect("the sit lands");
    println!(
        "walk {walked:?}, switch_on {switched:?}, walk {strolled:?}, sit {sat:?}; end {end:?}"
    );
    assert_eq!(end.tick, TEN_MINUTES, "ten minutes of ticks ran");
    assert_eq!(end.faults, 0, "the auditor found nothing");
    let stats = w.tier.as_ref().map(|t| t.stats());
    w.stop();
    let log = bytes(&store);
    let tier = stats.expect("the view tier ran");
    println!("view tier: {} ticks, fault {:?}", tier.ticks, tier.fault);
    assert!(
        tier.ticks > 0 && tier.fault.is_none(),
        "the view tier read the synced ticks"
    );
    let ckpts = std::fs::read_dir(&dir)
        .unwrap()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("ckpt-"))
        .count();
    println!("K5: {ckpts} checkpoints kept, {} log bytes", log.len());
    assert!(ckpts > 0, "a checkpoint was taken by amount of log");
    let _ = std::fs::remove_dir_all(&dir);

    // A2: the recorder's inputs fed back to a fresh world, at the same ticks, write the same effects.
    let inputs = script(&log);
    assert_eq!(inputs.len(), 4, "four intents recorded");
    let again = Mem::with(Vec::new());
    let r = start(again.clone(), false);
    let answers: Vec<_> = inputs.iter().map(|(t, b)| at(&r, *t, b.clone())).collect();
    let replayed = run_to(&r, TEN_MINUTES);
    for a in &answers {
        answer(a).expect("the same answers");
    }
    r.stop();
    let (h1, h2) = (
        recorder::effect_hash(&recover(&log).unwrap().records),
        recorder::effect_hash(&recover(&bytes(&again)).unwrap().records),
    );
    println!("A2: effect hash {} and replayed {}", hex(&h1), hex(&h2));
    assert_eq!(h1, h2, "the replay writes the same effects");
    assert_eq!(replayed.state, end.state, "and ends in the same state");

    // A3: the killed log restarts with its last tick's state, bodies included; an acknowledged act is kept.
    let before = last_state(&killed);
    let disk = Mem::with(killed);
    let k = start(disk, false);
    let restarted = run_to(&k, 0);
    println!(
        "A3: last logged state {} restarted {} at tick {}",
        hex(&before),
        hex(&restarted.state),
        restarted.tick
    );
    assert_eq!(restarted.state.to_vec(), before, "the state hash matches");
    let again = at(
        &k,
        restarted.tick + 1,
        intent(switcher, 1, "r2:switch_on", Some(lamp), None),
    );
    let more = run_to(&k, restarted.tick + 5);
    assert_eq!(
        answer(&again),
        Ok(switched.clone()),
        "an acknowledged act survives the kill: a repeat gets its answer"
    );
    // The open walk at the kill was never answered; sent again, it is taken and lands.
    let rewalk = at(
        &k,
        more.tick + 1,
        intent(walker, 1, "eden:walk", Some(chair()), None),
    );
    run_to(&k, more.tick + 400);
    answer(&rewalk).expect("the walk open at the kill lands when sent again");
    k.stop();
}

/// K18c (#3176) A1 and A2: a world with checkpoints walks a body to the chair and sits it, then writes more; stopped
/// and started again on the same log and checkpoints, it starts from the newest checkpoint and reads only the log after
/// it, with the last logged state; the seated body is in its seat again, held: another's sit is refused `seat-taken`
/// and its own rise lands.
#[test]
fn k18c_a1_a2_restart_from_the_newest_checkpoint_seated_stays_seated() {
    let p = pairs();
    let (walker, switcher, stroller) = (p[0].0, p[1].0, p[2].0);
    let lamp = p[1].1;
    let store = Mem::with(Vec::new());
    let dir = std::env::temp_dir().join(format!("k18c-ckpt-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let w = start_with(store.clone(), false, Some(dir.clone()));
    let walk = at(&w, 2, intent(walker, 1, "eden:walk", Some(chair()), None));
    let sit = at(&w, 400, intent(walker, 2, "eden:sit", Some(chair()), None));
    let switch = at(
        &w,
        700,
        intent(switcher, 1, "r2:switch_on", Some(lamp), None),
    );
    let end = run_to(&w, 800);
    let walked = answer(&walk).expect("the walk lands");
    answer(&sit).expect("the sit lands");
    answer(&switch).expect("the switch_on lands");
    assert_eq!(
        end.seated,
        vec![(walker, chair())],
        "seated before the stop"
    );
    w.stop();
    // More log after the newest checkpoint, wherever the log's sync let it fall: the same log run on with no
    // checkpoints taken (a full replay, the seat restored), a switch_off logged.
    let m = start(store.clone(), false);
    let r = run_to(&m, 0);
    assert_eq!(
        r.seated,
        vec![(walker, chair())],
        "seated after a full replay too"
    );
    let off = at(
        &m,
        r.tick + 1,
        intent(switcher, 2, "r2:switch_off", Some(lamp), None),
    );
    // The press takes 550 ms (C2: a form is carried out by the runner, its move included).
    run_to(&m, r.tick + 20);
    answer(&off).expect("the switch_off lands");
    m.stop();
    let log = bytes(&store);
    let total = recover(&log).unwrap().records.len() as u64;

    // A1: from the newest checkpoint, and the log after it only.
    let k = start_with(Mem::with(log.clone()), false, Some(dir.clone()));
    let restarted = run_to(&k, 0);
    println!(
        "A1: {total} log records; restart {:?}; last logged state {} restarted {} at tick {}",
        k.restart,
        hex(&last_state(&log)),
        hex(&restarted.state),
        restarted.tick
    );
    let from = k.restart.checkpoint.expect("started from a checkpoint");
    assert!(from > 0 && from <= total, "a checkpoint inside the log");
    assert_eq!(
        k.restart.read,
        total - from,
        "only the records after it are read"
    );
    assert!(
        k.restart.read > 0 && k.restart.read < total,
        "the log after it, not the whole log"
    );
    assert_eq!(
        restarted.state.to_vec(),
        last_state(&log),
        "the state hash matches, the bodies' poses included"
    );

    let again = at(
        &k,
        restarted.tick + 1,
        intent(walker, 1, "eden:walk", Some(chair()), None),
    );
    run_to(&k, restarted.tick + 1);
    assert_eq!(
        answer(&again),
        Ok(walked),
        "an answer from before the checkpoint is kept: a repeat gets it"
    );

    // A2: seated in the same seat, the seat held in the slots table.
    println!("A2: seated after the restart {:?}", restarted.seated);
    assert_eq!(
        restarted.seated,
        vec![(walker, chair())],
        "seated in the same seat"
    );
    let taken = at(
        &k,
        restarted.tick + 2,
        intent(stroller, 1, "eden:sit", Some(chair()), None),
    );
    let rise = at(
        &k,
        restarted.tick + 3,
        intent(walker, 3, "eden:rise", None, None),
    );
    let after = run_to(&k, restarted.tick + 200);
    let refused = answer(&taken);
    println!(
        "A2: another's sit {refused:?}; the rise {:?}",
        answer(&rise)
    );
    assert!(
        matches!(&refused, Err(r) if r == "place-taken"),
        "the seat is held: {refused:?}"
    );
    assert!(after.seated.is_empty(), "risen: {:?}", after.seated);
    k.stop();
    let _ = std::fs::remove_dir_all(&dir);
}

/// A4: a skill that panics is ended by K11's wrapper; the clock and the other bodies go on.
#[test]
fn a4_a_panic_in_a_unit_is_contained() {
    let p = pairs();
    let store = Mem::with(Vec::new());
    let w = start(store, true);
    let walk = at(&w, 2, intent(p[0].0, 1, "eden:walk", Some(chair()), None));
    let ran = run_to(&w, 400);
    println!("A4: {ran:?}");
    assert_eq!(ran.panicked, 1, "the panicking unit ended by name");
    assert_eq!(ran.tick, 400, "the clock went on");
    answer(&walk).expect("another body's walk lands");
    w.stop();
}

/// A1: the same loop paced by the machine's clock runs at its rate. Asserted as work and order, which hold on a
/// loaded runner: the loop starts, 40 more ticks run, and none ends before its start's real time (tick n starts n
/// ticks from the epoch on the real line). The rate itself, the ticks' time within 10%, is a speed bar
/// (`V2_SPEED_BARS`).
#[test]
fn a1_the_real_clock_paces_the_loop() {
    let w = lamp_world();
    let mut cfg = Config::new(LINEAGE, 1);
    let tick_us = i64::try_from(cfg.tick.as_micros()).unwrap();
    cfg.bodies = Some(Box::new(|p: &Placed| bodies(p, false)));
    let world = answers::start(w.replica, toggles::rules(), Mem::with(Vec::new()), cfg).unwrap();
    // The heartbeat once it reaches tick `least` (it reads −1 until the first tick ends), polled for 30 s.
    let beat = |least: i64| {
        for _ in 0..6_000 {
            let (t, at) = world.beat.read();
            if t >= least {
                return (t, at);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("tick {least} within 30 s, at {}", world.beat.read().0)
    };
    let (t0, at0) = beat(0);
    let (t1, at1) = beat(t0 + 40);
    world.stop();
    println!(
        "A1: ticks {t0} to {t1} ({}) in {} ms",
        t1 - t0,
        (at1 - at0) / 1_000
    );
    assert!(t1 >= t0 + 40, "the loop went on: {t0} to {t1}");
    for (t, at) in [(t0, at0), (t1, at1)] {
        assert!(
            at >= t * tick_us,
            "tick {t} ended at {at}, before its start {}",
            t * tick_us
        );
    }
    if std::env::var_os("V2_SPEED_BARS").is_some() {
        let (took, due) = (at1 - at0, (t1 - t0) * tick_us);
        assert!(
            (due * 9 / 10..=due * 11 / 10).contains(&took),
            "{} ticks in about {} ms, took {} ms",
            t1 - t0,
            due / 1_000,
            took / 1_000
        );
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().take(8).map(|x| format!("{x:02x}")).collect()
}

/// K18b (#3175) A2: a walk round the ring's solid middle (its straight way is not clear, so it asks the planner for
/// each new line, #3167) and a sit land on the clock thread, which ran no route search and no reach check: one there
/// panics in a debug build, and is counted in a release one.
#[test]
fn k18b_a2_a_walk_round_an_obstacle_searches_off_the_clock() {
    let p = pairs();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    // The walk round the ring takes about two minutes.
    cfg.deadline = 300_000_000;
    cfg.bodies = Some(Box::new(|p: &Placed| bodies(p, false)));
    let w = answers::start(
        lamp_world().replica,
        toggles::rules(),
        Mem::with(Vec::new()),
        cfg,
    )
    .expect("the world starts");
    let (_, ground) = town();
    // From the west of the square to the ring's walkway beyond its middle: the straight line crosses the middle.
    let far = at(
        &w,
        2,
        intent(
            p[1].0,
            1,
            "eden:walk",
            Some(ground),
            Some(Vec3::new(88_000_000, 0, -5_000_000)),
        ),
    );
    let to_chair = at(&w, 2, intent(p[0].0, 1, "eden:walk", Some(chair()), None));
    let sit = at(&w, 400, intent(p[0].0, 2, "eden:sit", Some(chair()), None));
    let ran = run_to(&w, 4_000);
    println!("K18b A2: {ran:?}");
    let (walked, to_chair, sat) = (answer(&far), answer(&to_chair), answer(&sit));
    println!(
        "K18b A2: walk round the ring {walked:?}, walk to the chair {to_chair:?}, sit {sat:?}"
    );
    walked.expect("the walk round the ring lands");
    to_chair.expect("the walk to the chair lands");
    sat.expect("the sit lands");
    // The legs, and a line each time the walker needs a new one (#3167 keeps a line between searches).
    assert!(ran.searched > 2, "the planner searched the walk's lines");
    // No search ran on the clock: in a debug build one would have panicked the clock thread, and no answer would have
    // come back. (`sim::commit::checks_on_clock` counts across the test binary's threads, the guard's own test
    // included, so it is not read here.)
    w.stop();
}

/// K18b A2: the guard. A route search on a thread marked as the clock fails (a debug build panics).
#[test]
#[cfg(debug_assertions)]
#[should_panic(expected = "ran on the clock thread")]
fn k18b_a2_a_route_search_on_the_clock_thread_fails() {
    let (mut t, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let body = t.surfaces[&ground]
        .place(
            pairs()[0].0,
            frame,
            Vec3::new(-40_000_000, 0, 30_000_000),
            Quat::IDENTITY,
        )
        .unwrap();
    sim::commit::mark_clock_thread();
    let _ = t.line(&body, Vec3::new(88_000_000, 0, -5_000_000));
}

/// Held at one tick until the scheduled arrivals are acknowledged; then real time since release, so a world's first
/// tick is tick 1, next to lockstep's first. Construction time cannot run past the arrivals' fixed ticks.
struct FromZero(Arc<OnceLock<std::time::Instant>>, i64);

impl sim::clock::Clock for FromZero {
    #[allow(clippy::disallowed_methods)] // a test's real clock
    fn now(&mut self) -> i64 {
        self.1
            + self
                .0
                .get()
                .map_or(0, |zero| zero.elapsed().as_micros() as i64)
    }

    fn sleep_until(&mut self, t: i64) {
        let wait = t - self.now();
        if wait > 0 {
            std::thread::sleep(Duration::from_micros(wait as u64));
        }
    }
}

/// The recorder's `Planned` inputs: where the live run took fewer planner batches than were out.
fn planned(log: &[u8]) -> BTreeMap<u64, u64> {
    let records = recover(log).unwrap().records;
    let mut out = BTreeMap::new();
    for (_, inputs) in recorder::inputs(&records).unwrap() {
        for i in inputs {
            if let recorder::Input::Planned { at, taken } = i {
                out.insert(at, taken);
            }
        }
    }
    out
}

/// The tick the log's last part holds.
fn last_tick(log: &[u8]) -> i64 {
    recover(log)
        .unwrap()
        .records
        .iter()
        .filter(|r| !recorder::is_input(r))
        .filter_map(|r| match Part::read(r).unwrap().rest.get(&answers::TICK) {
            Some(Value::Uint(n)) => Some(*n as i64),
            _ => None,
        })
        .next_back()
        .expect("a part with a tick")
}

/// K18b (#3175): a free-running world reads the planner's batches when they are back, at most its bound after each
/// tick (here none at all, so batches come back late); the flight recorder keeps where it took fewer than were out,
/// and the recording replayed in lockstep lands each batch at the same tick: the same effects and the same state.
#[test]
fn k18b_a_free_running_world_with_its_planner_replays_in_lockstep() {
    let p = pairs();
    let (_, ground) = town();
    let tick_us = 10_000;
    let config = |planned: BTreeMap<u64, u64>| {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_micros(tick_us as u64);
        cfg.planner_wait = Some(Duration::ZERO);
        cfg.planned = planned;
        cfg.bodies = Some(Box::new(move |p: &Placed| bodies_ticked(p, false, tick_us)));
        cfg
    };
    // The live run. Whether a batch comes back late depends on the machine, so the clock is held once before the walks
    // start (O4's stuck-thread event): it then catches up in ticks run back to back, the walks' first route searches
    // among them, and takes what is back with no wait. It still runs again (up to five times) until a batch is late.
    let live = || {
        let store = Mem::with(Vec::new());
        let mut cfg = config(BTreeMap::new());
        let zero = Arc::new(OnceLock::new());
        cfg.clock = Some(Box::new(FromZero(zero.clone(), tick_us)));
        let w = answers::start(lamp_world().replica, toggles::rules(), store.clone(), cfg).unwrap();
        let to_chair = at(&w, 20, intent(p[0].0, 1, "eden:walk", Some(chair()), None));
        let stroll = at(
            &w,
            21,
            intent(
                p[2].0,
                1,
                "eden:walk",
                Some(ground),
                Some(Vec3::new(-44_000_000, 0, 38_000_000)),
            ),
        );
        // The same sender's FIFO RunTo is acknowledged only after both ArrivalAt events were consumed. In a free
        // world it observes the current tick; the held test clock prevents catch-up from passing ticks 20 and 21.
        let (done, consumed) = channel();
        w.events.send(Event::RunTo { tick: 1, done }).unwrap();
        let queued = consumed
            .recv_timeout(Duration::from_secs(20))
            .unwrap_or_else(|e| {
                panic!(
                    "K18b scheduled-arrival barrier: {e}; beat {:?}",
                    w.beat.read()
                )
            });
        assert!(
            queued.tick < 20,
            "arrivals queued before tick 20: {queued:?}"
        );
        #[allow(clippy::disallowed_methods)]
        // a test's real clock, released after the processed-event barrier
        zero.set(std::time::Instant::now()).unwrap();
        // A progress answer (C20, sent as a walk's route is planned) is read past.
        let observed_answer = |rx: &Receiver<Vec<u8>>, label: &str| {
            let mut had = false;
            loop {
                let frame = rx.recv_timeout(Duration::from_secs(20)).unwrap_or_else(|e| {
                let records = recover(&bytes(&store)).unwrap().records;
                let inputs = recorder::inputs(&records).unwrap();
                let intents: Vec<_> = inputs
                    .iter()
                    .flat_map(|(tick, rows)| rows.iter().map(move |row| (*tick, row)))
                    .filter_map(|(tick, row)| match row {
                        recorder::Input::Intent { verb, .. } => Some((tick, verb.as_str())),
                        _ => None,
                    })
                    .take(8)
                    .collect();
                let answered: usize = records
                    .iter()
                    .filter(|r| !recorder::is_input(r))
                    .filter_map(|r| Part::read(r).ok())
                    .map(|p| match p.rest.get(&answers::ANSWERED) {
                        Some(Value::Array(rows)) => rows.len(),
                        _ => 0,
                    })
                    .sum();
                panic!(
                    "K18b {label}: {e}; beat {:?}; records {}; intents {intents:?}; answered {answered}",
                    w.beat.read(),
                    records.len()
                );
            });
                if !progress_once(&mut had, &frame) {
                    break answer_frame(&frame);
                }
            }
        };
        while w.beat.read().0 < 5 {
            std::thread::sleep(Duration::from_millis(5));
        }
        w.events
            .send(Event::Stall(Duration::from_millis(400)))
            .unwrap();
        let walked = observed_answer(&to_chair, "walk to chair");
        let strolled = observed_answer(&stroll, "stroll");
        let (reply, sit) = channel();
        w.door()
            .arrive(intent(p[0].0, 2, "eden:sit", Some(chair()), None), reply);
        let sat = observed_answer(&sit, "sit");
        std::thread::sleep(Duration::from_millis(300));
        w.stop();
        println!("K18b free-running: walk {walked:?}, stroll {strolled:?}, sit {sat:?}");
        walked.expect("the walk lands");
        strolled.expect("the stroll lands");
        sat.expect("the sit lands");
        bytes(&store)
    };
    let (log, schedule) = (0..5)
        .map(|_| {
            let log = live();
            let schedule = planned(&log);
            (log, schedule)
        })
        .find(|(_, s)| !s.is_empty())
        .expect("some batches came back late in one of five runs");
    let (end, state) = (last_tick(&log), last_state(&log));
    println!(
        "K18b free-running: {} body ticks took batches late, last tick {end}",
        schedule.len()
    );

    // The recording in lockstep: the intents at their ticks, the planner's batches where the live run took them.
    let again = Mem::with(Vec::new());
    let mut cfg = config(schedule);
    cfg.lockstep = true;
    let r = answers::start(lamp_world().replica, toggles::rules(), again.clone(), cfg).unwrap();
    let answers: Vec<_> = script(&log)
        .into_iter()
        .map(|(t, b)| at(&r, t, b))
        .collect();
    let replayed = run_to(&r, end);
    for a in &answers {
        answer(a).expect("the same answers");
    }
    r.stop();
    let (h1, h2) = (
        recorder::effect_hash(&recover(&log).unwrap().records),
        recorder::effect_hash(&recover(&bytes(&again)).unwrap().records),
    );
    println!(
        "K18b free-running: effect hash {} replayed {}; state {} replayed {}",
        hex(&h1),
        hex(&h2),
        hex(&state),
        hex(&replayed.state)
    );
    assert_eq!(
        replayed.state.to_vec(),
        state,
        "the replay ends in the same state"
    );
    assert_eq!(h1, h2, "and writes the same effects");
}

/// A clock the test moves: world time stands where the test last set it.
struct Hand(Arc<std::sync::Mutex<i64>>);

impl sim::clock::Clock for Hand {
    fn now(&mut self) -> i64 {
        *self.0.lock().unwrap()
    }

    fn sleep_until(&mut self, _: i64) {}
}

/// A clock on which each of the next readings takes 60 ms, longer than a tick; with none left it stands.
struct Costly(Arc<std::sync::Mutex<(i64, u32)>>);

impl sim::clock::Clock for Costly {
    fn now(&mut self) -> i64 {
        let mut c = self.0.lock().unwrap();
        if c.1 > 0 {
            *c = (c.0 + 60_000, c.1 - 1);
        }
        c.0
    }

    fn sleep_until(&mut self, _: i64) {}
}

/// #8091 A2: the served loop's ticks say in `health.json` how late each began and how many took longer than a tick
/// (`tick_lag`). Forty readings of 60 ms: each tick that has one after it overruns, and the ticks owed begin later and
/// later. The clock then stands, the world catches up, and nothing more is counted.
#[test]
fn i8091_an_overrun_and_the_late_ticks_after_it_are_in_the_health_file() {
    let clock = Arc::new(std::sync::Mutex::new((50_000, 0)));
    let mut cfg = Config::new(LINEAGE, 1);
    assert_eq!(cfg.tick, Duration::from_millis(50));
    cfg.clock = Some(Box::new(Costly(clock.clone())));
    cfg.bodies = Some(Box::new(|p: &Placed| bodies(p, false)));
    let w = answers::start(
        lamp_world().replica,
        toggles::rules(),
        Mem::with(Vec::new()),
        cfg,
    )
    .unwrap();
    let m = w.measures.clone().expect("the world's measures");
    let says = || {
        let h = replica::rules::json::parse(&m.health(0)).expect("the health file");
        let lag = h.get("tick_lag").cloned().expect("tick_lag");
        ["count", "max_us", "overruns"].map(|k| match lag.get(k) {
            Some(replica::rules::json::Value::Int(n)) => *n,
            other => panic!("tick_lag.{k}: {other:?}"),
        })
    };
    // Every tick due by the clock where it stands has run, and the turn that ran the last of them is over.
    let settled = |tick: i64| {
        for _ in 0..30_000 {
            if run_to(&w, 0).tick >= tick {
                run_to(&w, 0);
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("tick {tick} within 30 s");
    };
    settled(1);
    assert_eq!(says()[1..], [0, 0], "on time: no lag, no overrun");
    clock.lock().unwrap().1 = 40;
    while clock.lock().unwrap().1 > 0 {
        run_to(&w, 0);
    }
    settled((50_000 + 40 * 60_000) / 50_000);
    let [count, max, overruns] = says();
    println!("#8091: {count} ticks, the latest {max} us late, {overruns} overruns");
    assert!(overruns >= 1, "an overrun is counted");
    assert!(max >= 60_000, "and the ticks owed after it: {max} us");
    assert!(count > overruns, "the catch-up's ticks are counted too");
    run_to(&w, 0);
    assert_eq!(
        says(),
        [count, max, overruns],
        "a turn with no tick counts nothing"
    );
    w.stop();
}

/// The recorder's `Late` inputs: each tick the live run ran late and counted its acts' open time from past its start.
fn late(log: &[u8]) -> BTreeMap<u64, u64> {
    let records = recover(log).unwrap().records;
    let mut out = BTreeMap::new();
    for (tick, inputs) in recorder::inputs(&records).unwrap() {
        for i in inputs {
            if let recorder::Input::Late { due } = i {
                out.insert(tick, due);
            }
        }
    }
    out
}

/// #8614's worlds: the walkers' bodies in ticks of [`LATE_TICK`], each act open `open` µs, given `planned` and `late`
/// as a replay is. A live run waits for each route, as lockstep does: a walk's first deadline never depends on the
/// machine.
fn late_config(open: i64, planned: BTreeMap<u64, u64>, late: BTreeMap<u64, u64>) -> Config {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.tick = Duration::from_micros(LATE_TICK as u64);
    cfg.deadline = open;
    cfg.planner_wait = Some(Duration::from_secs(20));
    cfg.planned = planned;
    cfg.late = late;
    cfg.bodies = Some(Box::new(move |p: &Placed| {
        bodies_ticked(p, false, LATE_TICK)
    }));
    cfg
}

/// #8614's tick, µs.
const LATE_TICK: i64 = 10_000;

/// An act's last answer, read past its progress answers (a sit with its approach walk has one for each run).
fn last_answer(rx: &Receiver<Vec<u8>>, what: &str) -> Result<Vec<u64>, String> {
    loop {
        let frame = rx.recv_timeout(Duration::from_secs(20)).expect("an answer");
        if !answers::is_progress(&frame) {
            break answer_frame(&frame);
        }
        println!("#8614 {what}: progress");
    }
}

/// A free-running #8614 world on a clock the test moves ([`Hand`]), and its log.
struct Behind {
    world: World,
    hand: Arc<std::sync::Mutex<i64>>,
    store: Mem,
}

impl Behind {
    fn start(open: i64) -> Self {
        let store = Mem::with(Vec::new());
        let hand = Arc::new(std::sync::Mutex::new(LATE_TICK));
        let mut cfg = late_config(open, BTreeMap::new(), BTreeMap::new());
        cfg.clock = Some(Box::new(Hand(hand.clone())));
        let world =
            answers::start(lamp_world().replica, toggles::rules(), store.clone(), cfg).unwrap();
        Behind { world, hand, store }
    }

    /// The clock set to `tick`'s start, and every tick due by it run.
    fn reach(&self, tick: i64) {
        *self.hand.lock().unwrap() = tick * LATE_TICK;
        // A failure bound only: each wait is 1 ms of the machine's time, and nothing rests on how many there are.
        let mut waits = 0;
        while run_to(&self.world, 0).tick < tick {
            waits += 1;
            assert!(waits < 60_000, "tick {tick} is reached");
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    /// `bytes` taken at tick `taken`, which the clock then passes by `behind` ticks in one step: taken late, and the
    /// owed ticks run after it.
    fn taken_late(&self, taken: i64, behind: i64, bytes: Vec<u8>) -> Receiver<Vec<u8>> {
        for tick in 1..taken {
            self.reach(tick);
        }
        let rx = at(&self.world, taken, bytes);
        assert!(
            run_to(&self.world, 0).tick < taken,
            "the act is in hand before its tick"
        );
        self.reach(taken + behind);
        rx
    }

    /// The world stopped, and its log.
    fn stop(self) -> Vec<u8> {
        self.world.stop();
        bytes(&self.store)
    }
}

/// What a lockstep replay of a free run's log wrote and answered.
#[derive(Debug, PartialEq)]
struct Replayed {
    effects: [u8; 32],
    state: Vec<u8>,
    answers: Vec<Result<Vec<u64>, String>>,
    late: BTreeMap<u64, u64>,
}

/// The free run's `log` replayed in lockstep to its last tick, given `fed` as its late ticks ([`Config::late`]): the
/// effects it wrote, the state it ends in, its answers to the recorded intents and the late ticks it recorded.
fn replay_late(log: &[u8], open: i64, fed: BTreeMap<u64, u64>) -> Replayed {
    let again = Mem::with(Vec::new());
    let mut cfg = late_config(open, planned(log), fed);
    cfg.lockstep = true;
    let r = answers::start(lamp_world().replica, toggles::rules(), again.clone(), cfg).unwrap();
    let answers: Vec<_> = script(log).into_iter().map(|(t, b)| at(&r, t, b)).collect();
    let ran = run_to(&r, last_tick(log));
    let answers = answers.iter().map(|a| last_answer(a, "replayed")).collect();
    r.stop();
    let records = recover(&bytes(&again)).unwrap().records;
    Replayed {
        effects: recorder::effect_hash(&records),
        state: ran.state.to_vec(),
        answers,
        late: late(&bytes(&again)),
    }
}

/// The free run's own record, as [`Replayed`] reads a replay's.
fn as_recorded(log: &[u8], answers: Vec<Result<Vec<u64>, String>>) -> Replayed {
    Replayed {
        effects: recorder::effect_hash(&recover(log).unwrap().records),
        state: last_state(log),
        answers,
        late: late(log),
    }
}

/// #8614: a free-running clock that is behind counts the open time of an act it takes from the newest tick due, not
/// from the late tick's own start, and says so to the recorder ([`recorder::Input::Late`]); the recording replayed in
/// lockstep is given it back ([`Config::late`]) and counts from the same world time. A Soul is told to sit while it
/// strolls, at a tick the clock passes by 2 s in one step: the recorder keeps where that tick counted from, and the
/// replay gives the same answers, the same state and the same effects.
///
/// Here the sit and the stroll both get their deadline from their own progress once they start, so no act ends by the
/// deadline it was opened with: [`i8614_a_replay_without_the_late_input_ends_an_act_otherwise`] is the one that does.
#[test]
fn i8614_an_act_taken_by_a_clock_behind_replays_in_lockstep_with_the_same_end() {
    let p = pairs();
    const OPEN: i64 = 300_000;
    const BEHIND: i64 = 200;
    let live = Behind::start(OPEN);
    // A stroll of some seconds, taken on time.
    let (_, ground) = town();
    let stroll = at(
        &live.world,
        20,
        intent(
            p[2].0,
            1,
            "eden:walk",
            Some(ground),
            Some(Vec3::new(-44_000_000, 0, 38_000_000)),
        ),
    );
    // The same Soul told to sit while it strolls, taken late. It waits on the stroll, which outlasts its open time.
    let taken = 100;
    let sit = live.taken_late(
        taken,
        BEHIND,
        intent(p[2].0, 2, "eden:sit", Some(chair()), None),
    );
    for tick in taken + BEHIND + 1..=taken + BEHIND + 1_000 {
        live.reach(tick);
    }
    let (strolled, sat) = (last_answer(&stroll, "stroll"), last_answer(&sit, "sit"));
    let log = live.stop();
    let recorded = as_recorded(&log, vec![strolled, sat]);
    println!("#8614 free-running: sit taken at tick {taken}; {recorded:?}");
    assert_eq!(
        recorded.late.get(&(taken as u64)),
        Some(&(((taken + BEHIND) * LATE_TICK) as u64)),
        "the recorder keeps where the late tick counted from"
    );
    let replayed = replay_late(&log, OPEN, recorded.late.clone());
    println!("#8614 replayed: {:?}", replayed.answers);
    assert_eq!(
        replayed, recorded,
        "the replay gives the same answers, counts from the same world time at the same tick and records it so, \
         ends in the same state and writes the same effects"
    );
}

/// #8614's negative control: an act that ends by the deadline it was opened with, taken late. Acts here are open two
/// ticks, and a sit's approach outlasts that before its run starts and is given its own deadline, so a sit taken on
/// time ends `act.timed-out` two ticks on. Taken at a tick the clock passes by 2 s in one step, it is open until two
/// ticks after the newest tick due, has started by then and lands. The recording replayed in lockstep without its
/// `Late` input counts the sit's open time from its own tick and times it out, with other effects and another end
/// state; given the input back, the replay lands it as the live run did.
#[test]
fn i8614_a_replay_without_the_late_input_ends_an_act_otherwise() {
    const OPEN: i64 = 2 * LATE_TICK;
    const BEHIND: i64 = 200;
    let walker = pairs()[0].0;
    let live = Behind::start(OPEN);
    let taken = 100;
    let sit = live.taken_late(
        taken,
        BEHIND,
        intent(walker, 1, "eden:sit", Some(chair()), None),
    );
    for tick in taken + BEHIND + 1..=taken + BEHIND + 600 {
        live.reach(tick);
    }
    let sat = last_answer(&sit, "sit");
    let log = live.stop();
    let recorded = as_recorded(&log, vec![sat.clone()]);
    println!("#8614 free-running: {recorded:?}");
    assert!(sat.is_ok(), "the sit taken late lands: {sat:?}");
    assert_eq!(
        recorded.late,
        BTreeMap::from([(taken as u64, ((taken + BEHIND) * LATE_TICK) as u64)]),
        "the recorder keeps where the late tick counted from"
    );
    let without = replay_late(&log, OPEN, BTreeMap::new());
    println!("#8614 replayed without its Late input: {without:?}");
    assert_eq!(
        without.answers,
        [Err(answers::TIMED_OUT.to_owned())],
        "without its Late input the replay times the sit out"
    );
    assert!(without.late.is_empty(), "and records no Late input");
    assert_ne!(without.state, recorded.state, "it ends in another state");
    assert_ne!(
        without.effects, recorded.effects,
        "and writes other effects"
    );
    let with = replay_late(&log, OPEN, recorded.late.clone());
    println!("#8614 replayed with it: {with:?}");
    assert_eq!(
        with, recorded,
        "given it back, the replay ends as the live run did"
    );
}

/// #8670: a lockstep run of #8614's world given `fed` as its late ticks ([`Config::late`]), acts open two ticks: the
/// switcher's switch_on is taken at tick 100 and the walker's sit at tick 101, the tick after. The sit's answer and
/// the late ticks the run recorded.
fn sit_at_the_tick_after_100(
    fed: BTreeMap<u64, u64>,
) -> (Result<Vec<u64>, String>, BTreeMap<u64, u64>) {
    const OPEN: i64 = 2 * LATE_TICK;
    let p = pairs();
    let store = Mem::with(Vec::new());
    let mut cfg = late_config(OPEN, BTreeMap::new(), fed.clone());
    cfg.lockstep = true;
    let w = answers::start(lamp_world().replica, toggles::rules(), store.clone(), cfg).unwrap();
    let switch = at(
        &w,
        100,
        intent(p[1].0, 1, "r2:switch_on", Some(p[1].1), None),
    );
    let sit = at(&w, 101, intent(p[0].0, 1, "eden:sit", Some(chair()), None));
    run_to(&w, 900);
    let (switched, sat) = (last_answer(&switch, "switch_on"), last_answer(&sit, "sit"));
    w.stop();
    let recorded = late(&bytes(&store));
    println!("#8670 fed {fed:?}: switch_on {switched:?}, sit {sat:?}, recorded {recorded:?}");
    (sat, recorded)
}

/// #8670's negative control for #8614's recorded input: a `Late` input speaks of its own tick only. Acts here are
/// open two ticks, so a sit taken on time ends `act.timed-out` (its approach outlasts that), and one counted from 2 s
/// past its tick lands ([`i8614_a_replay_without_the_late_input_ends_an_act_otherwise`]). A lockstep run is fed a
/// late tick, 100, which takes an act, and the tick after it takes the sit. Fed nothing for the sit's tick, the sit
/// is counted from that tick's own start: it times out as it does with no late tick at all, and the run records the
/// one `Late` input it was fed. What tick 100 counted from is not kept for tick 101.
///
/// A free run cannot record this pair as it stands (its clock never goes back, so a tick that starts before an
/// earlier tick's newest tick due is late itself and says so); a recording put together by hand, or one that crosses
/// a restart whose clock was stepped back, can.
#[test]
fn i8670_a_late_tick_fed_to_lockstep_leaves_the_next_tick_counting_from_its_own_start() {
    let due = ((100 + 200) * LATE_TICK) as u64;
    let timed_out = Err(answers::TIMED_OUT.to_owned());
    // No late tick: the sit, taken on time, ends two ticks on.
    let (sat, recorded) = sit_at_the_tick_after_100(BTreeMap::new());
    assert_eq!(sat, timed_out, "taken on time, the sit times out");
    assert!(recorded.is_empty(), "and no Late input is recorded");
    // Both ticks late: where the sit is counted from decides its end.
    let both = BTreeMap::from([(100, due), (101, due)]);
    let (sat, recorded) = sit_at_the_tick_after_100(both.clone());
    assert!(sat.is_ok(), "counted from 2 s on, the sit lands: {sat:?}");
    assert_eq!(recorded, both, "and both Late inputs are recorded");
    // Tick 100 late, tick 101 ordinary.
    let one = BTreeMap::from([(100, due)]);
    let (sat, recorded) = sit_at_the_tick_after_100(one.clone());
    assert_eq!(
        sat, timed_out,
        "the tick after a late one counts from its own start"
    );
    assert_eq!(
        recorded, one,
        "and the run records the Late input it was fed, no other"
    );
}

/// #3764: the world records a reflex's marker with its intent, in the answer row the log keeps and a replay feeds back
/// (`script`), and an agent's act unmarked: what the idle and wind-down rule (B16) reads with `Intent::agent_act`.
#[test]
fn reflex_a1_the_log_keeps_a_reflex_marked_and_an_agents_act_unmarked() {
    let p = pairs();
    let (switcher, lamp) = (p[1].0, p[1].1);
    let store = Mem::with(Vec::new());
    let w = start(store.clone(), false);
    let on = at(&w, 2, intent(switcher, 1, "r2:switch_on", Some(lamp), None));
    let mut reflex = Intent::read(&intent(switcher, 2, "r2:switch_off", Some(lamp), None)).unwrap();
    reflex.reflex = true;
    let off = at(&w, 40, encode(&reflex.to_value()).unwrap());
    run_to(&w, 80);
    answer(&on).expect("the agent's switch_on lands");
    answer(&off).expect("the reflex's switch_off lands");
    w.stop();
    let kept: Vec<Intent> = script(&bytes(&store))
        .into_iter()
        .map(|(_, b)| Intent::read(&b).unwrap())
        .collect();
    let marks: Vec<_> = kept
        .iter()
        .map(|i| (i.sequence, i.reflex, i.agent_act()))
        .collect();
    println!("reflex: (sequence, reflex, agent act) as the log keeps them: {marks:?}");
    assert_eq!(marks, [(1, false, true), (2, true, false)]);
}

/// #3765: an intent with `params` (its field 4) set.
fn intent_params(
    body: Id,
    sequence: u64,
    verb: &str,
    target: Option<Id>,
    params: Vec<(u64, Value)>,
) -> Vec<u8> {
    let Value::Map(mut m) = decode(&intent(body, sequence, verb, target, None))
        .unwrap()
        .value
    else {
        panic!("an intent")
    };
    m.insert(4, Value::Map(params.into_iter().collect()));
    encode(&Value::Map(m)).unwrap()
}

/// #3765 A4: malformed words of each kind (an act's verb, a say's, form arguments, an edit's, a set-down's) are
/// refused by name at intake; the world keeps running, every record it wrote reads back and it restarts cleanly.
#[test]
fn malformed_words_are_refused_and_the_world_restarts() {
    let p = pairs();
    let (body, lamp) = (p[1].0, p[1].1);
    let text = |s: &str| Value::Text(name(s));
    let arg = |k: &str, v: Value| Value::Array(vec![Value::Bytes(k.as_bytes().to_vec()), v]);
    let words = Value::Map(BTreeMap::from([(23, Value::Bytes(b"hello".to_vec()))]));
    // Each with the name it is refused by. An intent's own checks keep their names (#3765 ruling): the Saturn act
    // `sit_down:undefined` is no form here, and its row logs the intent as bytes; a text that passes every check
    // is refused `intent.text-not-a-name` before anything is written.
    let malformed = [
        // As on Saturn, with no node: a bare act word since #7290, which passes every intake check: the backstop.
        (
            intent(body, 1, "sit_down:undefined", None, None),
            "intent.text-not-a-name",
        ),
        // On a node it passes every intake check: the backstop.
        (
            intent(body, 2, "sit_down:undefined", Some(chair()), None),
            "intent.text-not-a-name",
        ),
        (
            intent_params(
                body,
                3,
                "speech:say",
                None,
                vec![(1, words), (2, text("Loud:Voice"))],
            ),
            "intent.text-not-a-name",
        ),
        (
            intent_params(
                body,
                4,
                "r2:switch_on",
                Some(lamp),
                vec![(1, Value::Array(vec![arg("thing", text("lamp:Main_1"))]))],
            ),
            "intent.text-not-a-name",
        ),
        (
            intent_params(body, 5, "souls:edit", None, vec![(1, text("eden:Chair"))]),
            "edit-not-a-batch",
        ),
        (
            intent_params(
                body,
                6,
                "hands:set-down",
                None,
                vec![(1, text("place:on_floor:x"))],
            ),
            "setdown-off",
        ),
        // A part that is not UTF-8 stays `arg-malformed`, though its value `top` is no name either.
        (
            intent_params(
                body,
                7,
                "r2:switch_on",
                Some(lamp),
                vec![(
                    1,
                    Value::Array(vec![Value::Array(vec![
                        Value::Bytes(vec![0xff]),
                        text("top"),
                    ])]),
                )],
            ),
            "arg-malformed",
        ),
    ];
    let store = Mem::with(Vec::new());
    let w = start(store.clone(), false);
    let (asked, expected): (Vec<_>, Vec<_>) = malformed
        .into_iter()
        .enumerate()
        .map(|(k, (b, why))| (at(&w, 2 + k as i64, b), why.to_owned()))
        .unzip();
    let switch = at(&w, 10, intent(body, 8, "r2:switch_on", Some(lamp), None));
    let ran = run_to(&w, 60);
    let reasons: Vec<String> = asked
        .iter()
        .enumerate()
        .map(|(k, rx)| {
            // Refused (2), or unread (5) as the edit is when its batch is no batch: by name either way.
            let frame = rx.recv_timeout(Duration::from_secs(20)).expect("an answer");
            let Value::Map(m) = decode(&frame).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Map(a)) = m.get(&2) else {
                panic!("an answer")
            };
            match (a.get(&3), a.get(&4)) {
                (Some(Value::Uint(2 | 5)), Some(Value::Text(t))) => t.as_str().to_owned(),
                other => panic!("malformed word {k} answered {other:?}"),
            }
        })
        .collect();
    assert_eq!(reasons, expected, "each malformed word is refused by name");
    assert!(
        answer(&switch).is_ok(),
        "the world goes on: a later act lands"
    );
    assert!(ran.tick >= 60, "the clock ran on");
    let log = bytes(&store);
    for r in recover(&log)
        .unwrap()
        .records
        .iter()
        .filter(|r| !recorder::is_input(r))
    {
        Part::read(r).expect("every record the world wrote reads back");
    }
    let before = last_state(&log);
    let k = start(Mem::with(log), false);
    let restarted = run_to(&k, 0);
    assert_eq!(
        restarted.state.to_vec(),
        before,
        "it restarts with its last state"
    );
}

/// #3705 (today's `stop`): a `souls:cancel` naming the Soul's own open walk stops it mid-route in the tick it is taken:
/// the walk is refused `act.stopped`, its `souls:move-ended` says `act.stopped`, the body stays where it stopped, and
/// the cancel has a receipt. The recorder's inputs fed back write the same effects and end in the same state, and the
/// log restarted has its last state.
#[test]
fn a_cancel_naming_an_open_walk_stops_it_where_it_stands_and_replays() {
    let walker = pairs()[0].0;
    let cancel = |sequence: u64, replaces: u64| {
        let i = Intent {
            actor: Actor::Soul(walker),
            verb: name("souls:cancel"),
            target: None,
            parameters: BTreeMap::new(),
            sequence,
            basis: Version {
                lineage: LINEAGE,
                zone: Id::new(LINEAGE, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: 1_000_000_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: Some(replaces),
            body: None,
            reflex: false,
        };
        encode(&i.to_value()).unwrap()
    };
    let store = Mem::with(Vec::new());
    let w = start(store.clone(), false);
    let walk = at(&w, 2, intent(walker, 1, "eden:walk", Some(chair()), None));
    let stop = at(&w, 20, cancel(2, 1));
    let end = run_to(&w, 120);
    assert_eq!(
        answer(&walk),
        Err("act.stopped".into()),
        "the walk ends by the stop's name"
    );
    assert!(answer(&stop).is_ok(), "the cancel has a receipt");
    w.stop();
    let log = bytes(&store);

    // The walk's end, by name, and where the body is from then on.
    let mut ended_at = None;
    let mut positions: Vec<(usize, Vec3)> = Vec::new();
    for (k, r) in recover(&log)
        .unwrap()
        .records
        .iter()
        .filter(|r| !recorder::is_input(r))
        .enumerate()
    {
        let part = Part::read(r).unwrap();
        for e in &part.effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == answers::MOVE_ENDED {
                    let how = match ev.fields.get(&2) {
                        Some(Value::Bytes(b)) => String::from_utf8(b.clone()).unwrap(),
                        other => panic!("a name: {other:?}"),
                    };
                    assert_eq!(how, answers::STOPPED);
                    ended_at = Some(k);
                }
            }
        }
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (b, p, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == walker {
                    positions.push((k, p.position));
                }
            }
        }
    }
    let k = ended_at.expect("souls:move-ended act.stopped is written");
    let stopped = positions
        .iter()
        .rev()
        .find(|(n, _)| *n <= k)
        .expect("a position by the stop")
        .1;
    let start_at = Vec3::new(-40_000_000, 0, 30_000_000);
    assert!(
        (stopped.x - start_at.x).abs() > 300_000 && (stopped.x - (-36_000_000)).abs() > 300_000,
        "stopped mid-route: {stopped:?}"
    );
    for (n, p) in positions.iter().filter(|(n, _)| *n > k) {
        assert_eq!(*p, stopped, "the body moved after its stop, at record {n}");
    }
    println!("#3705: stopped at {stopped:?} um in record {k}; end {end:?}");

    // Replay: the recorder's inputs, the cancels with them, give the same effects and state.
    let inputs = script(&log);
    assert_eq!(
        inputs.len(),
        2,
        "the walk and the cancel that stopped it are recorded"
    );
    let again = Mem::with(Vec::new());
    let r = start(again.clone(), false);
    let answers: Vec<_> = inputs.iter().map(|(t, b)| at(&r, *t, b.clone())).collect();
    let replayed = run_to(&r, 120);
    assert_eq!(answer(&answers[0]), Err("act.stopped".into()));
    assert!(answer(&answers[1]).is_ok());
    r.stop();
    assert_eq!(
        recorder::effect_hash(&recover(&log).unwrap().records),
        recorder::effect_hash(&recover(&bytes(&again)).unwrap().records),
        "the replay writes the same effects"
    );
    assert_eq!(replayed.state, end.state, "and ends in the same state");
    // Restart: the log as written, started again, has its last state.
    let before = last_state(&log);
    let k = start(Mem::with(log), false);
    let restarted = run_to(&k, 0);
    assert_eq!(
        restarted.state.to_vec(),
        before,
        "the restart has the last state"
    );
    // Stopped already: a second cancel of it names nothing open, and is refused as before.
    let none = at(&k, restarted.tick + 1, cancel(3, 1));
    run_to(&k, restarted.tick + 3);
    assert_eq!(answer(&none), Err("order-not-open".into()));
    k.stop();
}

/// A disk that stops answering, as a stuck disk's `fdatasync` does (the 2 Dec soak): the log's syncs wait while the
/// test holds them; the syncs that returned are counted.
#[derive(Clone)]
struct Gated {
    disk: Mem,
    shut: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    syncs: Arc<std::sync::atomic::AtomicU64>,
}

impl Gated {
    fn hold(&self, shut: bool) {
        *self.shut.0.lock().unwrap() = shut;
        self.shut.1.notify_all();
    }

    fn syncs(&self) -> u64 {
        self.syncs.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Storage for Gated {
    fn append(&mut self, bytes: &[u8]) -> Result<(), Refusal> {
        self.disk.append(bytes)
    }

    fn sync(&mut self) -> Result<(), Refusal> {
        let mut shut = self.shut.0.lock().unwrap();
        while *shut {
            shut = self.shut.1.wait(shut).unwrap();
        }
        drop(shut);
        self.syncs
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        self.disk.sync()
    }

    fn read(&mut self) -> Result<Vec<u8>, Refusal> {
        self.disk.read()
    }

    fn truncate(&mut self, len: u64) -> Result<(), Refusal> {
        self.disk.truncate(len)
    }
}

/// A stuck disk (2 Dec soak follow-up): while the log's syncs are held, the clock runs on and nothing reaches the disk;
/// the ticks that wait are counted (`log_waiting`). Once the disk answers, the backlog goes to it a batch at a time
/// (here a tick a batch), every act is answered, the log holds every tick (a lockstep replay of its inputs writes the
/// same effects and ends in the same state), and a restart from it has its last state.
#[test]
fn a_stuck_disk_keeps_the_clock_and_every_tick() {
    let p = pairs();
    let (_, ground) = town();
    let tick_us = 10_000;
    let config = |planned: BTreeMap<u64, u64>| {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.tick = Duration::from_micros(tick_us as u64);
        cfg.planner_wait = Some(Duration::ZERO);
        cfg.planned = planned;
        cfg.batch_bytes = 1;
        cfg.bodies = Some(Box::new(move |p: &Placed| bodies_ticked(p, false, tick_us)));
        cfg
    };
    let disk = Mem::with(Vec::new());
    let gated = Gated {
        disk: disk.clone(),
        shut: Arc::default(),
        syncs: Arc::default(),
    };
    let mut cfg = config(BTreeMap::new());
    let zero = Arc::new(OnceLock::new());
    cfg.clock = Some(Box::new(FromZero(zero.clone(), tick_us)));
    #[allow(clippy::disallowed_methods)] // a test's real clock
    zero.set(std::time::Instant::now()).unwrap();
    let w = answers::start(lamp_world().replica, toggles::rules(), gated.clone(), cfg).unwrap();
    let m = w.measures.clone().expect("the world's measures");
    let beat = |least: i64| {
        for _ in 0..6_000 {
            if w.beat.read().0 >= least {
                return;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        panic!("tick {least} within 30 s, at {}", w.beat.read().0)
    };
    // An answer, read past a progress answer.
    let answered = |rx: &Receiver<Vec<u8>>| {
        let mut had = false;
        loop {
            let frame = rx.recv_timeout(Duration::from_secs(20)).expect("an answer");
            if !progress_once(&mut had, &frame) {
                return answer_frame(&frame);
            }
        }
    };
    beat(5);
    let (reply, to_chair) = channel();
    w.door()
        .arrive(intent(p[0].0, 1, "eden:walk", Some(chair()), None), reply);
    let (reply, stroll) = channel();
    w.door().arrive(
        intent(
            p[2].0,
            1,
            "eden:walk",
            Some(ground),
            Some(Vec3::new(-44_000_000, 0, 38_000_000)),
        ),
        reply,
    );
    beat(w.beat.read().0 + 5);
    gated.hold(true);
    std::thread::sleep(Duration::from_millis(100));
    let (t0, d0) = (w.beat.read().0, w.durable.at().record);
    std::thread::sleep(Duration::from_millis(1_500));
    let (t1, d1) = (w.beat.read().0, w.durable.at().record);
    let (waiting, held) = (m.log_waiting.ticks(), m.log_waiting.bytes());
    println!(
        "stuck: ticks {t0} to {t1}, durable {d0} to {d1}, {waiting} ticks waiting, {held} bytes"
    );
    assert!(t1 >= t0 + 50, "the clock ran on: ticks {t0} to {t1}");
    assert_eq!(d1, d0, "nothing reached the stuck disk");
    assert!(
        waiting >= (t1 - t0) as u64 / 2 && held > 0,
        "the ticks wait, counted: {waiting} ticks, {held} bytes"
    );
    let before = gated.syncs();
    gated.hold(false);
    let walked = answered(&to_chair);
    let strolled = answered(&stroll);
    beat(w.beat.read().0 + 30);
    let syncs = gated.syncs() - before;
    let left = m.log_waiting.ticks();
    w.stop();
    println!(
        "after: walk {walked:?}, stroll {strolled:?}; {syncs} syncs, {left} ticks left waiting, most {} bytes",
        m.log_waiting.most()
    );
    walked.expect("the walk lands");
    strolled.expect("the stroll lands");
    assert!(
        syncs >= waiting,
        "the backlog went to the disk a batch at a time: {syncs} syncs for {waiting} ticks"
    );
    assert!(m.log_waiting.most() >= held, "the gauge kept its most");
    assert!(
        left < waiting,
        "the backlog was answered: {left} left of {waiting}"
    );

    // No tick lost: the recording in lockstep writes the same effects and ends in the same state.
    let log = bytes(&disk);
    let (end, state) = (last_tick(&log), last_state(&log));
    assert!(end > t1, "the log runs past the stall: to tick {end}");
    let again = Mem::with(Vec::new());
    let mut cfg = config(planned(&log));
    cfg.lockstep = true;
    let r = answers::start(lamp_world().replica, toggles::rules(), again.clone(), cfg).unwrap();
    let replies: Vec<_> = script(&log)
        .into_iter()
        .map(|(t, b)| at(&r, t, b))
        .collect();
    let replayed = run_to(&r, end);
    for a in &replies {
        answer(a).expect("the same answers");
    }
    r.stop();
    let (h1, h2) = (
        recorder::effect_hash(&recover(&log).unwrap().records),
        recorder::effect_hash(&recover(&bytes(&again)).unwrap().records),
    );
    println!(
        "replay: effect hash {} and {}; state {} and {}",
        hex(&h1),
        hex(&h2),
        hex(&state),
        hex(&replayed.state)
    );
    assert_eq!(h1, h2, "the replay writes the same effects");
    assert_eq!(replayed.state.to_vec(), state, "and ends in the same state");

    // A restart from the log after the stall has its last state.
    let mut cfg = config(BTreeMap::new());
    cfg.lockstep = true;
    let k = answers::start(lamp_world().replica, toggles::rules(), Mem::with(log), cfg).unwrap();
    let restarted = run_to(&k, 0);
    k.stop();
    assert_eq!(
        restarted.state.to_vec(),
        state,
        "the restart has the last state"
    );
}
