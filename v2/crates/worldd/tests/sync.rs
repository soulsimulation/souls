//! An agent's sync never runs on the clock thread (Engine v2 C16, #3450). A world of 30,000 items (C11's Eden-sized
//! scope) answers a whole sync, then a change and a second sync, while it ticks at its own rate:
//!
//! - in the library (`answers::start`, the path `worldd gateway-link` and `worldd serve` share), the clock never waits
//!   on a sync (A2): with the sync thread held at the start of each sync, the world ends its ticks, counted off K7's
//!   heartbeat, and the sync is then answered whole;
//! - through `worldd gateway-link`'s socket with the default watchdog's soft limit made its hard one (a stall ends
//!   the process), the process is still running after it. A debug
//!   build widens the watchdog (`--watchdog-ms`): its start, which hashes the whole tree for C1's start state on the
//!   clock thread, takes past 500 ms at this size before the first tick, with or without a sync.
//!
//! `C16_REPORT=1` prints the numbers, for the PR.

use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::mpsc::channel;
use std::time::Duration;

use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode, to_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::sync::{self, Copy, Synced, wire};
use sim::log::Mem;
use worldd::answers::{self, Config, World};
use worldd::checkers::toggles;

mod world_child;
use world_child::SpawnWorld;

const LINEAGE: Scope = Scope([0x16; 16]);
const ITEMS: usize = 30_000;
/// K7's default watchdog, ms (`worldd`'s `watchdog::LIMIT_MS`).
const WATCHDOG_MS: i64 = 500;

/// A whole sync by frames alone (R5b): the place's hash, then every record it reaches, 64 to a request.
fn sync_by(
    ask: &mut dyn FnMut(BTreeMap<u64, Value>) -> BTreeMap<u64, Value>,
    copy: &mut Copy,
) -> Synced {
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]));
    let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut d = copy.compare(&ids, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            return copy.finish(d).expect("the sync finishes");
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]));
        copy.take(&mut d, &asked, sync::read_records(&a).expect("records"))
            .expect("the records match their hashes");
    }
}

fn map(frame: &[u8]) -> BTreeMap<u64, Value> {
    match decode(frame).expect("a frame").value {
        Value::Map(m) => m,
        _ => panic!("a map"),
    }
}

/// Body `body` switches `thing`: a change to the world, so the next sync's hashes are sealed again.
fn toggle(body: Id, thing: Id) -> Vec<u8> {
    let n = |s: &str| Name::new(s).unwrap();
    let i = Intent {
        actor: Actor::Soul(body),
        verb: n("r2:switch_on"),
        target: Some(Target::Node(thing)),
        parameters: BTreeMap::new(),
        sequence: 1,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 60_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// Reads K7's heartbeat every millisecond while `f` runs: `f`'s result, the longest time with no tick ending (what
/// K7's watchdog reads), µs, and how many ticks ended.
fn sampled<T>(w: &World, f: impl FnOnce() -> T) -> (T, i64, i64) {
    let beat = Arc::clone(&w.beat);
    let stop = Arc::new(AtomicBool::new(false));
    let stopped = Arc::clone(&stop);
    let sampler = std::thread::spawn(move || {
        let (mut gap, mut ticks) = (0, 0);
        let mut last = beat.read();
        while !stopped.load(Ordering::Relaxed) {
            std::thread::sleep(Duration::from_millis(1));
            let (tick, at) = beat.read();
            if tick != last.0 {
                gap = gap.max(at - last.1);
                ticks += tick - last.0;
                last = (tick, at);
            }
        }
        (gap, ticks)
    });
    let out = f();
    stop.store(true, Ordering::Relaxed);
    let (gap, ticks) = sampler.join().unwrap();
    (out, gap, ticks)
}

/// The ticks the world ends while the sync thread is held at the start of each sync (A2).
const HELD_TICKS: i64 = 10;

/// A2, in ticks: the clock never waits on the sync thread. The sync thread is held at the start of each sync (on its
/// own clock, `Config::seal_clock`) until the world has ended [`HELD_TICKS`] more ticks; each sync is then answered
/// whole. Were a tick to wait on a sync, no tick would end and the sync would never be answered. The longest time with
/// no tick ending is printed (`C16_REPORT`), not held to a bar in seconds: on a loaded machine that measures the
/// machine (#7470).
#[test]
#[allow(clippy::disallowed_methods)] // the test's seal clock starts at the machine's now, off the world's clock
fn c16_a2_a_30000_record_sync_never_delays_a_tick() {
    let built = toggles::World::build(1, 50, ITEMS);
    let (body, thing) = built.pairs[0];
    let mut cfg = Config::new(LINEAGE, 1);
    // The sync thread's clock: the test's, moved on only where the test says (so its seals are paced by the test, not
    // the machine), and held until the world's heartbeat reaches `until`.
    let beat = Arc::new(std::sync::OnceLock::<Arc<sim::clock::Heartbeat>>::new());
    let until = Arc::new(AtomicI64::new(i64::MIN));
    let (start, passed) = (std::time::Instant::now(), Arc::new(AtomicU64::new(0)));
    cfg.seal_clock = Some(Arc::new({
        let (beat, until, passed) = (Arc::clone(&beat), Arc::clone(&until), Arc::clone(&passed));
        move || {
            while beat
                .get()
                .is_some_and(|b| b.read().0 < until.load(Ordering::SeqCst))
            {
                std::thread::sleep(Duration::from_millis(1));
            }
            start + Duration::from_millis(passed.load(Ordering::SeqCst))
        }
    }));
    let w = answers::start(built.replica, toggles::rules(), Mem::default(), cfg)
        .expect("the world starts");
    beat.set(Arc::clone(&w.beat)).unwrap();
    // Past the start (its state hash reads the whole tree).
    while w.beat.read().0 < 0 {
        std::thread::sleep(Duration::from_millis(10));
    }
    let door = w.door();
    let mut ask = |m: BTreeMap<u64, Value>| {
        let (reply, rx) = channel();
        assert!(door.arrive(encode(&Value::Map(m)).unwrap(), reply));
        map(&rx.recv_timeout(Duration::from_secs(60)).expect("an answer"))
    };
    // A whole sync with the sync thread held at its start: the ticks the world ended during it.
    let mut held_sync = |copy: &mut Copy| {
        let from = w.beat.read().0;
        until.store(from + HELD_TICKS, Ordering::SeqCst);
        let (synced, gap, _) = sampled(&w, || sync_by(&mut ask, copy));
        (synced, gap, w.beat.read().0 - from)
    };
    let mut copy = Copy::default();
    let (first, gap1, ticks1) = held_sync(&mut copy);
    assert!(first.held > ITEMS, "held {} records", first.held);
    // A change, so the second sync's hashes are sealed again, on the sync thread: the seal clock moved past
    // `SEAL_EVERY`, so the copy takes it.
    let (reply, rx) = channel();
    assert!(w.door().arrive(toggle(body, thing), reply));
    rx.recv_timeout(Duration::from_secs(60)).expect("a receipt");
    passed.fetch_add(
        u64::try_from(worldd::SEAL_EVERY.as_millis()).unwrap(),
        Ordering::SeqCst,
    );
    let (again, gap2, ticks2) = held_sync(&mut copy);
    assert_eq!(again.changed, 1, "the change is seen");
    w.stop();
    if std::env::var_os("C16_REPORT").is_some() {
        println!(
            "C16 A2 library: release {}, {ITEMS} items, records held {}, fetched {} then {} (sealed again off the \
             clock), {ticks1} then {ticks2} ticks ended during the syncs ({HELD_TICKS} each with the sync thread \
             held), longest time with no tick ending {gap1} us then {gap2} us",
            !cfg!(debug_assertions),
            first.held,
            first.fetched,
            again.fetched,
        );
    }
    assert!(
        ticks1 >= HELD_TICKS && ticks2 >= HELD_TICKS,
        "the world ended {ticks1} then {ticks2} ticks with the sync thread held"
    );
    assert_eq!(sim::commit::checks_on_clock(), 0, "no answer on the clock");
}

/// A1: the clock thread answers no sync. Held on purpose (O4's stuck-thread event), it ends no tick while a whole
/// sync, a change's included, is answered; on the clock thread the answers would wait for it.
#[test]
fn c16_a1_a_sync_is_answered_while_the_clock_thread_is_held() {
    let built = toggles::World::build(1, 4, 0);
    let (body, thing) = built.pairs[0];
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.tick = Duration::from_millis(10);
    let w = answers::start(built.replica, toggles::rules(), Mem::default(), cfg)
        .expect("the world starts");
    let door = w.door();
    let mut ask = |m: BTreeMap<u64, Value>| {
        let (reply, rx) = channel();
        assert!(door.arrive(encode(&Value::Map(m)).unwrap(), reply));
        map(&rx.recv_timeout(Duration::from_secs(60)).expect("an answer"))
    };
    let mut copy = Copy::default();
    sync_by(&mut ask, &mut copy);
    let (reply, rx) = channel();
    assert!(w.door().arrive(toggle(body, thing), reply));
    rx.recv_timeout(Duration::from_secs(60)).expect("a receipt");
    w.events
        .send(answers::Event::Stall(Duration::from_secs(3)))
        .unwrap();
    std::thread::sleep(Duration::from_millis(200));
    let held = w.beat.read().0;
    let s = sync_by(&mut ask, &mut copy);
    assert_eq!((s.changed, s.fetched), (1, 3), "the change, synced");
    assert_eq!(w.beat.read().0, held, "the clock was held throughout");
    w.stop();
}

/// A frame's version's sequence: an answer's or a hashes answer's field 1.
fn sequence_of(m: &BTreeMap<u64, Value>) -> u64 {
    match m.get(&1) {
        Some(Value::Array(v)) => match v.get(3) {
            Some(Value::Uint(s)) => *s,
            _ => panic!("a version's sequence"),
        },
        _ => panic!("a version"),
    }
}

/// #1960: the sync copy seals at most once every `SEAL_EVERY`. A hashes request sooner after a seal answers from that
/// seal, at its version, behind a receipt it follows; asked again `SEAL_EVERY` after the seal (the daemon's follow
/// again), it sees the receipt's change, and a descent from either answer completes. The sync thread's clock is the
/// test's, moved on only where the test says, so "within" holds however slow the machine is (before, a loaded runner
/// took 298 ms over the receipt and the requests, and the test found itself past `SEAL_EVERY`).
#[test]
#[allow(clippy::disallowed_methods)] // the test's seal clock starts at the machine's now, off the world's clock
fn a_hashes_request_within_seal_every_answers_the_last_seal_and_the_next_sees_the_receipt() {
    let built = toggles::World::build(1, 4, 0);
    let pairs = built.pairs.clone();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.tick = Duration::from_millis(10);
    let (start, passed) = (std::time::Instant::now(), Arc::new(AtomicU64::new(0)));
    cfg.seal_clock = Some(Arc::new({
        let passed = Arc::clone(&passed);
        move || start + Duration::from_millis(passed.load(Ordering::SeqCst))
    }));
    let pass = |d: Duration| {
        passed.fetch_add(u64::try_from(d.as_millis()).unwrap(), Ordering::SeqCst);
    };
    let w = answers::start(built.replica, toggles::rules(), Mem::default(), cfg)
        .expect("the world starts");
    let door = w.door();
    let mut ask = |m: BTreeMap<u64, Value>| {
        let (reply, rx) = channel();
        assert!(door.arrive(encode(&Value::Map(m)).unwrap(), reply));
        map(&rx.recv_timeout(Duration::from_secs(60)).expect("an answer"))
    };
    let hashes = BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]);
    // Each change by another body (an intent's sequence is its actor's: a repeat would be answered as the first).
    let receipt = |k: usize| {
        let (body, thing) = pairs[k];
        let (reply, rx) = channel();
        assert!(w.door().arrive(toggle(body, thing), reply));
        sequence_of(&map(&rx
            .recv_timeout(Duration::from_secs(60))
            .expect("a receipt")))
    };
    let mut copy = Copy::default();
    sync_by(&mut ask, &mut copy);
    // A change, then a hashes request past SEAL_EVERY: it seals, and sees the change.
    let first = receipt(0);
    pass(worldd::SEAL_EVERY + Duration::from_millis(50));
    let a = ask(hashes.clone());
    assert!(
        sequence_of(&a) >= first,
        "a seal past SEAL_EVERY sees the receipt"
    );
    assert_eq!(
        sync_by(&mut ask, &mut copy).changed,
        1,
        "the first change, synced"
    );
    // A second change and a hashes request within SEAL_EVERY of that seal (the seal clock not moved on): answered from
    // it, behind the receipt.
    let second = receipt(1);
    let b = ask(hashes.clone());
    let behind = sync_by(&mut ask, &mut copy);
    assert_eq!(sequence_of(&b), sequence_of(&a), "the last seal's version");
    assert!(
        sequence_of(&b) < second,
        "behind the receipt, which the client sees"
    );
    assert_eq!(
        b.get(&wire::IDS),
        a.get(&wire::IDS),
        "the last seal's hashes"
    );
    assert_eq!(behind.changed, 0, "a descent from the last seal completes");
    // Asked again SEAL_EVERY after the seal, as the daemon follows again: it sees the receipt's change.
    pass(worldd::SEAL_EVERY);
    let c = ask(hashes);
    assert!(
        sequence_of(&c) >= second,
        "the follow again sees the receipt"
    );
    assert_ne!(
        c.get(&wire::IDS),
        a.get(&wire::IDS),
        "with the change's hashes"
    );
    assert_eq!(
        sync_by(&mut ask, &mut copy).changed,
        1,
        "the second change, synced"
    );
    w.stop();
}

/// C16's order (#5707): a tick's parts reach the sync thread before its answers leave, now as stored bytes that thread
/// reads back. So a hashes request sent the moment a receipt arrives, `SEAL_EVERY` after the last seal, sees the
/// receipt's change, each time.
#[test]
#[allow(clippy::disallowed_methods)] // the sync thread's pace is real time, off the world's clock
fn c16_a_hashes_request_right_after_a_receipt_sees_its_change() {
    let built = toggles::World::build(1, 4, 0);
    let pairs = built.pairs.clone();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.tick = Duration::from_millis(10);
    let w = answers::start(built.replica, toggles::rules(), Mem::default(), cfg)
        .expect("the world starts");
    let door = w.door();
    let hashes = encode(&Value::Map(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ])))
    .unwrap();
    for &(body, thing) in &pairs {
        // Past SEAL_EVERY since the last seal: whatever is held is applied at the next message.
        std::thread::sleep(worldd::SEAL_EVERY + Duration::from_millis(50));
        let (reply, rx) = channel();
        assert!(door.arrive(toggle(body, thing), reply));
        let receipt = sequence_of(&map(&rx
            .recv_timeout(Duration::from_secs(60))
            .expect("a receipt")));
        let (reply, rx) = channel();
        assert!(door.arrive(hashes.clone(), reply));
        let answer = map(&rx.recv_timeout(Duration::from_secs(60)).expect("an answer"));
        assert!(
            sequence_of(&answer) >= receipt,
            "the hashes answer ({}) stands at or after the receipt ({receipt})",
            sequence_of(&answer)
        );
    }
    w.stop();
}

/// I1's framing: a 4-byte big-endian length, then the bytes.
fn frame(s: &mut UnixStream, m: BTreeMap<u64, Value>) -> BTreeMap<u64, Value> {
    let bytes = encode(&Value::Map(m)).unwrap();
    s.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();
    s.write_all(&bytes).unwrap();
    let mut len = [0u8; 4];
    s.read_exact(&mut len).unwrap();
    let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut out).unwrap();
    map(&out)
}

/// The watchdog the gateway-link test runs under: K7's default in a release build; in a debug build, room for the
/// start's whole-tree state hash (C1), which runs before the first tick.
fn watchdog_ms() -> i64 {
    if cfg!(debug_assertions) {
        10 * WATCHDOG_MS
    } else {
        WATCHDOG_MS
    }
}

struct Killed(Child);

impl Drop for Killed {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn c16_a2_gateway_link_answers_a_30000_record_sync_under_the_default_watchdog() {
    let dir = std::env::temp_dir().join(format!("worldd-c16-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let socket = dir.join("w.sock");
    let child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["gateway-link", "--socket"])
        .arg(&socket)
        .args(["--lineage", &to_hex(&LINEAGE.0), "--epoch", "1"])
        .args([
            "--rooms",
            "1",
            "--bodies",
            "50",
            "--items",
            &ITEMS.to_string(),
        ])
        .arg("--no-measures")
        .args(["--watchdog-ms", &watchdog_ms().to_string()])
        // A stall ends the process here, as K7 first did: a tick the sync held must show as the process ended.
        .args(["--watchdog-hard-ms", &watchdog_ms().to_string()])
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn_world()
        .expect("worldd runs");
    let mut child = Killed(child);
    let mut s = (0..3000)
        .find_map(|_| {
            std::thread::sleep(Duration::from_millis(20));
            UnixStream::connect(&socket).ok()
        })
        .expect("the world's socket");
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut copy = Copy::default();
    let synced = sync_by(&mut |m| frame(&mut s, m), &mut copy);
    assert!(synced.held > ITEMS, "held {} records", synced.held);
    // Two of K7's limits more: a tick the sync held would have ended the process by now.
    std::thread::sleep(Duration::from_millis(2 * watchdog_ms() as u64));
    let status = child.0.try_wait().unwrap();
    assert!(status.is_none(), "worldd ended: {status:?}");
    if std::env::var_os("C16_REPORT").is_some() {
        println!(
            "C16 A2 gateway-link: release {}, records held {}, rounds {}, default watchdog, still running",
            !cfg!(debug_assertions),
            synced.held,
            synced.rounds
        );
    }
    drop(child);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Startup checkpoints and restored hashes must retain every node record for a fresh client, including unchanged
/// siblings of a subtree replayed from the log after the checkpoint.
fn startup_checkpoint_sync(restore: bool, replay: bool) {
    let dir = std::env::temp_dir().join(format!(
        "worldd-startup-sync-{}-{restore}-{replay}",
        std::process::id()
    ));
    std::fs::create_dir_all(&dir).unwrap();
    let storage = Mem::default();
    let config = || {
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.checkpoints = Some((dir.clone(), u64::MAX));
        cfg
    };
    let build = || toggles::World::build(1, 4, 8);
    let built = build();
    let (body, thing) = built.pairs[0];
    let mut w = answers::start(built.replica, toggles::rules(), storage.clone(), config()).unwrap();
    if restore {
        w.stop(); // The checkpoint writer is joined, so the cold-start checkpoint is complete.
        if replay {
            let live = answers::start(
                build().replica,
                toggles::rules(),
                storage.clone(),
                Config::new(LINEAGE, 1),
            )
            .unwrap();
            let (tx, rx) = channel();
            assert!(live.door().arrive(toggle(body, thing), tx));
            rx.recv_timeout(Duration::from_secs(30))
                .expect("the changed subtree commits");
            live.stop(); // No checkpoint writer here: the change must be replayed on the next start.
        }
        w = answers::start(build().replica, toggles::rules(), storage, config()).unwrap();
        assert!(w.restart.checkpoint.is_some(), "restored a real checkpoint");
        assert_eq!(
            w.restart.applied > 0,
            replay,
            "only the changed case replays a part"
        );
    }
    let door = w.door();
    let mut ask = |m: BTreeMap<u64, Value>| {
        let (tx, rx) = channel();
        assert!(door.arrive(encode(&Value::Map(m)).unwrap(), tx));
        map(&rx
            .recv_timeout(Duration::from_secs(30))
            .expect("a startup sync answer"))
    };
    let mut copy = Copy::default();
    let first = sync_by(&mut ask, &mut copy);
    assert!(first.held > 8, "fresh sync includes the unchanged children");
    let again = sync_by(&mut ask, &mut copy);
    assert_eq!(
        (again.changed, again.fetched),
        (0, 0),
        "the complete copy stays unchanged"
    );
    // Compare the fresh copy with a cold, unswitched world's complete copy: a replay changes exactly one lamp,
    // while every other subtree remains available. No ownership or audience filter changes for this sync.
    let cold = answers::start(
        build().replica,
        toggles::rules(),
        Mem::default(),
        Config::new(LINEAGE, 1),
    )
    .unwrap();
    let door = cold.door();
    let mut ask = |m: BTreeMap<u64, Value>| {
        let (tx, rx) = channel();
        assert!(door.arrive(encode(&Value::Map(m)).unwrap(), tx));
        map(&rx
            .recv_timeout(Duration::from_secs(30))
            .expect("a comparison sync answer"))
    };
    assert_eq!(
        sync_by(&mut ask, &mut copy).changed,
        usize::from(replay),
        "only the replayed lamp differs"
    );
    cold.stop();
    w.stop();
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn startup_cold_checkpoint_keeps_initial_sync_records() {
    startup_checkpoint_sync(false, false);
}

#[test]
fn startup_restored_checkpoint_keeps_initial_sync_records() {
    startup_checkpoint_sync(true, false);
}

#[test]
fn startup_restored_replayed_checkpoint_keeps_initial_sync_records() {
    startup_checkpoint_sync(true, true);
}
