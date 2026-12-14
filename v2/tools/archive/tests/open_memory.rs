//! #7722: a fork's archive, opened again at a restart, derives its public history again from its base and every
//! record since (`Archiver::open_based_with_redactions`). What that holds while it works must not grow with the
//! history: a live fork's 1,142 bundles (171 MB stored) take about 12.8 GB held decoded, so its open passed the world's
//! 2 GB limit long before it finished, and the world was killed and restarted for days.
//!
//! Its own test binary: the counting allocator below sees this test alone.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

use archive::{Archiver, WINDOW};
use directoryd::directory::store::Memory;
use replica::effects::Header;
use replica::encode::{Name, Value, decode, encode};

struct Counting;
static IN_USE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

fn grew(n: usize) {
    let now = IN_USE.fetch_add(n, Relaxed) + n;
    PEAK.fetch_max(now, Relaxed);
}

// SAFETY: each call is the system allocator's own; the counters only add up what it hands out and takes back.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc(l) };
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(l) };
        if !p.is_null() {
            grew(l.size());
        }
        p
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) };
        IN_USE.fetch_sub(l.size(), Relaxed);
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, size: usize) -> *mut u8 {
        let q = unsafe { System.realloc(p, l, size) };
        if !q.is_null() {
            IN_USE.fetch_sub(l.size(), Relaxed);
            grew(size);
        }
        q
    }
}

#[global_allocator]
static COUNTING: Counting = Counting;

const PREFIX: &str = "worlds/open-memory/";

/// A fork of a world of `things` public things in each of ten rooms, and its base, as `worldd fork` makes them.
fn fork(root: &std::path::Path, things: usize) -> (sim::checkpoint::fork::Forked, archive::Base) {
    use replica::ids::{Scope, Version};
    let mut parent = archive::script::World::new();
    let extra = replica::world_model::parse_kinds(
        r#"{1: "archive:world", 2: "place", 11: ["souls:room"]}"#,
    )
    .unwrap();
    let root_kind = Name::new(extra.keys().next().unwrap()).unwrap();
    parent.rules.kinds.extend(extra);
    let Value::Map(mut header) = decode(parent.header.stored()).unwrap().value else {
        panic!("header");
    };
    let Value::Array(kinds) = header.get_mut(&6).unwrap() else {
        panic!("kinds");
    };
    kinds.push(Value::Text(root_kind.clone()));
    parent.header = Header::read(&encode(&Value::Map(header)).unwrap()).unwrap();
    parent.tree = replica::tree::Tree::start(parent.header.zone, root_kind);
    for _ in 0..10 {
        parent.room(10, things);
    }
    let principal = parent.souls[0];
    let mut mapping = parent.entry(parent.header.zone, vec![]);
    mapping.body = replica::effects::Body::Time(vec![replica::time::TimeEffect::Mapping(
        replica::time::Mapping::new(0, 0, 1, 1).unwrap(),
    )]);
    parent.commit(vec![mapping]);
    let version = Version {
        lineage: parent.header.lineage,
        zone: parent.header.zone,
        epoch: parent.header.epoch,
        sequence: parent.tree.next(),
    };
    let mut checkpoints =
        sim::checkpoint::Checkpoints::open(&root.join("parent"), 1, Default::default()).unwrap();
    checkpoints
        .take(&mut parent.tree, version, 0, b"parent-seed")
        .unwrap();
    checkpoints.wait().unwrap();
    let fork = sim::checkpoint::fork::fork_with_kinds(
        &root.join("parent"),
        &root.join("child"),
        sim::checkpoint::fork::Request {
            through: principal,
            scope: Scope([0x59; 16]),
            seed: b"child-seed".to_vec(),
            real_us: 59_500_000,
            build: replica::ids::Hash::of(replica::ids::Purpose::Fixture, b"open-memory")
                .to_bytes(),
            every: 1,
        },
        &parent.header.kinds,
    )
    .unwrap();
    let bytes = std::fs::read(root.join("child/ckpt/ckpt-00000000000000000000")).unwrap();
    let base = archive::Base::read(fork.header.stored(), &bytes).unwrap();
    (fork, base)
}

/// One public change to the world's root at `at`: a record of the fork's log, applied to its tree.
fn change(fork: &mut sim::checkpoint::fork::Forked, at: i64, value: u64) -> Vec<u8> {
    use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part};
    let header = fork.header.clone();
    let effect = Effect {
        envelope: Envelope {
            sequence: fork.tree.next(),
            at,
            node: header.zone,
            audience: replica::world_model::Audience::Everyone,
            cause: Cause::World,
            actor: Actor::World,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node: header.zone,
                field: 77,
                to: Value::Uint(value),
                by: None,
            },
            rest: Default::default(),
        }]),
        events: None,
        rest: Default::default(),
    };
    let bytes = encode(&Value::Map(
        [
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ]
        .into(),
    ))
    .unwrap();
    fork.tree
        .apply(&header, &Part::read(&bytes).unwrap())
        .unwrap();
    let n = fork.log.append(bytes.clone()).unwrap();
    fork.log.wait_durable(n + 1).unwrap();
    bytes
}

/// The most bytes a restart's open of a fork's archive holds above what was in use before it, for a history of
/// `minutes` one-minute windows, each one bundle of the whole public world.
fn open_peak(tag: &str, minutes: u64) -> usize {
    let root = std::env::temp_dir().join(format!("open-memory-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&root).unwrap();
    let (mut fork, base) = fork(&root, 20);
    let store = Memory::default();
    let mut a = Archiver::open_based(&store, PREFIX, &base).unwrap();
    a.push(0, fork.head.clone()).unwrap();
    for i in 0..minutes {
        let raw = change(&mut fork, 60_000_000 + i as i64 * WINDOW, i);
        a.push(i + 1, raw).unwrap();
    }
    a.flush().unwrap();
    drop(a);
    let before = IN_USE.load(Relaxed);
    PEAK.store(before, Relaxed);
    let opened = Archiver::open_based(&store, PREFIX, &base).unwrap();
    let peak = PEAK.load(Relaxed) - before;
    drop(opened);
    std::fs::remove_dir_all(&root).unwrap();
    peak
}

/// #7722: four times the history, the same memory to open it again. Before, the open held every bundle it derived,
/// decoded, until the last: 72 MB at most for 30 minutes of this world and 251 MB for 120.
#[test]
fn a_forks_archive_opens_again_in_memory_that_does_not_grow_with_its_history() {
    let short = open_peak("short", 30);
    let long = open_peak("long", 120);
    println!("open of 30 minutes: {short} B at most; of 120 minutes: {long} B at most");
    assert!(
        (long as f64) < short as f64 * 1.2,
        "the open of 120 minutes held {long} B at most, more than 1.2 times the {short} B of 30 minutes"
    );
}
