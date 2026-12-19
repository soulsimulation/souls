//! The stream writer (Engine v2 V1, #2710): a player plays every part in order and holds the writer's state at every
//! tenth; a jump in world time leaves no hole in the numbers; parts carry references, never words (A5); and a writer
//! killed mid-write leaves no broken part under a final name (A4). A1 to A3 are `v2/tools/stream-check`, live in a
//! headless browser. Run with `cargo test -p worldd view_out -- --nocapture` to see the numbers.

use super::*;
use replica::audience::references;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, FIXTURE_HEADER, Rest, fixture_bytes,
    texts,
};
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::stream::Player;
use replica::stream::public::read_context;
use replica::views::Level;
use replica::world_model::Audience;
use std::process::Command;

thread_local! {
    /// Replays with the whole-state reference path instead of the tree-reading one (#3667's regression).
    pub(super) static WHOLE_STATE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// Takes every structural part on a copy of the whole tree, as before 0.136: the in-place path's reference.
    pub(super) static COPY_PART: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many whole-tree projections the public writer's idle has made (#3603).
    pub(super) static IDLE_PROJECTIONS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// How many copies of the whole published state the public writer has made where it reads it (#6012).
    pub(super) static STATE_COPIES: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// How many times the public writer has read a new generation's baseline into a player (#6012).
    pub(super) static BASELINE_STARTS: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    /// The OS makes no thread for the writer's side-by-side writes ([`super::beside`]).
    pub(super) static NO_THREADS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn header() -> Header {
    Header::read(&fixture_bytes(FIXTURE_HEADER).expect("bytes")).expect("a header")
}

fn key(h: &Header) -> Key {
    Key {
        node: h.zone,
        level: Level::Full,
        audience: Audience::Everyone,
    }
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("v2-view-out-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).expect("a scratch folder");
    d
}

fn entry(seq: u64, at: i64, node: Id, change: Change) -> Value {
    Effect {
        envelope: Envelope {
            sequence: seq,
            at,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node,
        },
        body: Body::Changes(vec![ChangeRec {
            change,
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    }
    .to_value()
}

fn create(h: &Header, node: Id) -> Change {
    Change::Create {
        node,
        kind: h.kinds[0].clone(),
        pose: Pose {
            frame: Frame {
                node: h.zone,
                slot: None,
            },
            position: Vec3::new(0, 0, 0),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: h.zone,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: [(1, Value::Uint(0))].into(),
    }
}

fn set(node: Id, field: u64, to: Value) -> Change {
    Change::Set {
        node,
        field,
        to,
        by: None,
    }
}

fn frame(records: Vec<Value>) -> Vec<u8> {
    encode(&Value::Map([(8, Value::Array(records))].into())).expect("bytes")
}

fn ids() -> Vec<Id> {
    (0..3)
        .map(|i| Id::new(Scope([0x71; 16]), i).expect("an id"))
        .collect()
}

/// Every file in a stream's directory, sorted: its name and bytes.
fn files(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>)> = fs::read_dir(dir)
        .expect("the stream")
        .map(|e| {
            let e = e.expect("an entry");
            let name = e.file_name().into_string().expect("a name");
            (name, fs::read(e.path()).expect("its bytes"))
        })
        .collect();
    out.sort();
    out
}

#[test]
fn a_player_plays_every_part_and_holds_the_same_state() {
    let h = header();
    let root = scratch("play");
    let mut w = Writer::create(&root, &h, &key(&h), (0, 1_000_000)).expect("a writer");
    let n = ids();
    let mut seq = 0;
    let mut next = |at, node, c| {
        seq += 1;
        entry(seq - 1, at, node, c)
    };
    w.frame(&frame(
        n.iter().map(|i| next(0, h.zone, create(&h, *i))).collect(),
    ))
    .expect("written");
    let reference = Id::new(Scope([0x72; 16]), 9).expect("a reference");
    // 20 ticks a second for 12.5 s, and after tick 120 the world was still for a minute (K9's jump).
    for t in 1..=250i64 {
        let at = t * 50_000 + if t > 120 { 60_000_000 } else { 0 };
        let node = n[(t % 3) as usize];
        let c = if t == 100 {
            set(node, 2, Value::Map([(21, reference.to_value())].into()))
        } else {
            set(node, 1, Value::Uint(t as u64))
        };
        w.frame(&frame(vec![next(at, node, c)])).expect("written");
    }
    w.flush().expect("flushed");
    let written = w.written().clone();
    assert_eq!(written.entries, 253);
    assert_eq!(
        written.parts, 27,
        "one part per half second with entries; none for the still minute"
    );

    let dir = w.dir().to_path_buf();
    let hb = fs::read(root.join(stream::header_path(&h))).expect("the header, written once");
    let mut p = Player::start(&hb).expect("a player");
    let ptr = Pointer::read(&fs::read(dir.join(POINTER)).expect("a pointer")).expect("reads");
    assert_eq!(ptr.newest, Some(written.parts - 1));
    assert_eq!(ptr.header, h.hash().to_bytes());
    let mut hashed = 0;
    let mut refs = 0;
    for i in 0..written.parts {
        let bytes = fs::read(dir.join(i.to_string())).expect("a part");
        if i == 3 {
            let later = fs::read(dir.join("5")).expect("a later part");
            let e = p.play(&later).expect_err("out of order");
            assert_eq!(e.name, "stream-gap");
        }
        let played = p.play(&bytes).expect("plays");
        assert_eq!(played.number, i);
        if played.hash.is_some() {
            assert_eq!(played.hash, Some(true), "part {i}'s hash");
            hashed += 1;
        }
        // A5: the part's text items are names (T6 rule 10), and free text is a reference.
        let sp = StreamPart::read(&bytes).expect("reads");
        let v = decode(&sp.part).expect("decodes").value;
        assert!(
            texts(&v)
                .iter()
                .all(|t| replica::encode::Name::new(t).is_some())
        );
        refs += references(&v).len();
    }
    assert_eq!(hashed, 2, "parts 9 and 19 carry the hash");
    assert_eq!(refs, 1);
    assert_eq!(p.replica().version(), 253);
    assert_eq!(
        replica::hash::state_hash(p.replica().tree()).expect("a hash"),
        replica::hash::state_hash(w.copy.tree()).expect("a hash")
    );
    println!(
        "view_out: {} parts, {} entries, bytes per part {:?}",
        written.parts, written.entries, written.bytes
    );
    let _ = fs::remove_dir_all(&root);
}

/// The child of the kill test: writes big parts until it is killed. Does nothing unless `V1_KILL_DIR` is set.
#[test]
fn kill_child() {
    let Ok(root) = std::env::var("V1_KILL_DIR") else {
        return;
    };
    let h = header();
    let mut w = Writer::create(Path::new(&root), &h, &key(&h), (0, 0)).expect("a writer");
    let n = ids();
    w.frame(&frame(
        n.iter()
            .enumerate()
            .map(|(s, i)| entry(s as u64, 0, h.zone, create(&h, *i)))
            .collect(),
    ))
    .expect("written");
    let mut x: u64 = 0x2710;
    for t in 1..=3u64 {
        // 1 MB that packing barely shrinks.
        let big: Vec<u8> = (0..1 << 20)
            .map(|_| {
                x = x.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (x >> 56) as u8
            })
            .collect();
        let c = set(n[0], 3, Value::Bytes(big));
        w.frame(&frame(vec![entry(2 + t, t as i64 * 500_000, n[0], c)]))
            .expect("written");
    }
    w.flush().expect("flushed");
    // Then the last part, rewritten under new numbers the writer's way as fast as it goes, so that a kill lands inside
    // a write (packing a part in a debug build takes far longer than writing it).
    let last = fs::read(w.dir().join("3")).expect("part 3");
    for i in 4u64.. {
        write_whole(&w.dir().join(i.to_string()), &last).expect("written");
    }
}

#[test]
#[allow(clippy::disallowed_methods)] // A child process on the real clock: the wait for its rewrites is real time.
fn a_writer_killed_mid_write_leaves_no_broken_part() {
    let h = header();
    let base = scratch("kill");
    let exe = std::env::current_exe().expect("this test binary");
    let (mut parts, mut temps) = (0, 0);
    for round in 0..20u64 {
        let root = base.join(round.to_string());
        let mut child = Command::new(&exe)
            .args(["view_out::tests::kill_child", "--exact", "--test-threads=1"])
            .env("V1_KILL_DIR", &root)
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("the child");
        // On the child, not the wall clock (on a loaded machine a debug child takes longer than a fixed sleep to pack its
        // parts): killed once it is rewriting the last part (its part 4 is there), at a moment that varies by round.
        let dir = root.join(stream::dir(&h, &key(&h)));
        let until = std::time::Instant::now() + Duration::from_secs(60);
        while !dir.join("4").exists() {
            assert!(
                child.try_wait().expect("the child's state").is_none(),
                "the child ended before its rewrites"
            );
            assert!(
                std::time::Instant::now() < until,
                "the child rewrites its last part"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        std::thread::sleep(Duration::from_millis((round * 37) % 50));
        child.kill().expect("killed");
        let _ = child.wait();
        let hb = fs::read(root.join(stream::header_path(&h))).expect("the header");
        Header::read(&hb).expect("the header is whole");
        for (name, bytes) in files(&dir) {
            if name.ends_with(".tmp") {
                temps += 1;
            } else if name == POINTER {
                Pointer::read(&bytes).expect("the pointer is whole");
            } else {
                let sp = StreamPart::read(&bytes).expect("a whole part");
                Part::read(&sp.part).expect("its effects read");
                parts += 1;
            }
        }
    }
    println!(
        "view_out kill test: 20 kills, {parts} whole parts read, {temps} half-written temporary files left"
    );
    assert!(parts > 0);
    assert!(temps > 0, "no kill landed inside a write");
    let _ = fs::remove_dir_all(&base);
}

const DAY: &str = include_str!("../../../replica/fixtures/views/1-day.diag");

/// T7's fixture log (T6's base, then a day with private notes and transfers) and the view of `key` built over it.
fn fixture_view(key: Key) -> Vec<(i64, Value)> {
    use replica::effects::{FIXTURES, State};
    use replica::views::{Redactions, build};
    let h = header();
    let root = h
        .kinds
        .iter()
        .find(|k| k.as_str().starts_with("souls:place@"))
        .expect("the root's kind")
        .clone();
    let start = State::start(h.zone, root);
    let parts: Vec<Part> = [FIXTURES[0].1, DAY]
        .iter()
        .map(|t| Part::read(&fixture_bytes(t).expect("bytes")).expect("a part"))
        .collect();
    let out = build(&start, &h, &parts, &[key], &Redactions::default()).expect("the view");
    out.into_iter().next().expect("one").records
}

/// #3239 A1: the public views of a log with private entries (T7's fixture day: aa:1's notes are entries 7, 8 and 14)
/// skip them; the writer declares each jump, and a player plays every part to the end, holding the writer's state.
/// A2: the same part without its declaration, or with a wrong one, is refused by name and applies nothing.
#[test]
fn a_view_that_skips_private_entries_plays_to_the_end() {
    let h = header();
    let note = encode(&Id::new(Scope([0xee; 16]), 20).expect("an id").to_value()).expect("bytes");
    for (node, level) in [
        (0, Level::Full),
        (0, Level::Sampled),
        (1, Level::Full),
        (7, Level::Full),
        (7, Level::Sampled),
    ] {
        let key = Key {
            node: Id::new(Scope([0xee; 16]), node).expect("an id"),
            level,
            audience: Audience::Everyone,
        };
        let records = fixture_view(key);
        let root = scratch(&format!("gaps-{node}-{}", level.number()));
        let mut w = Writer::create(&root, &h, &key, (0, 0)).expect("a writer");
        for (_, r) in &records {
            w.frame(&frame(vec![r.clone()])).expect("written");
        }
        w.flush().expect("flushed");
        let hb = fs::read(root.join(stream::header_path(&h))).expect("the header");
        let mut p = Player::start(&hb).expect("a player");
        let mut declared = Vec::new();
        let mut carried = 0;
        for i in 0..w.written().parts {
            let bytes = fs::read(w.dir().join(i.to_string())).expect("a part");
            let sp = StreamPart::read(&bytes).expect("reads");
            assert!(
                !sp.part.windows(note.len()).any(|x| x == note.as_slice())
                    && !bytes.windows(note.len()).any(|x| x == note.as_slice()),
                "the public stream names aa:1's note"
            );
            carried += sp.carried.len();
            if !sp.gaps.is_empty() {
                let at = p.replica().version();
                let bare = StreamPart {
                    gaps: Vec::new(),
                    ..sp.clone()
                };
                let e = p
                    .play(&bare.to_bytes().expect("bytes"))
                    .expect_err("undeclared");
                assert_eq!(e.name, "sequence-gap", "{e}");
                let (first, count) = sp.gaps[0];
                let wrong = StreamPart {
                    gaps: vec![(first, count + 1)],
                    ..sp.clone()
                };
                let e = p
                    .play(&wrong.to_bytes().expect("bytes"))
                    .expect_err("wrong");
                assert_eq!(e.name, "sequence-gap", "{e}");
                let extra = StreamPart {
                    gaps: [sp.gaps.clone(), vec![(u64::MAX - 1, 1)]].concat(),
                    ..sp.clone()
                };
                let e = p
                    .play(&extra.to_bytes().expect("bytes"))
                    .expect_err("unmet");
                assert_eq!(e.name, "gap-unmet", "{e}");
                assert_eq!(p.replica().version(), at, "a refused part applies nothing");
                assert_eq!(p.next(), i);
            }
            declared.extend(sp.gaps.iter().copied());
            let played = p.play(&bytes).expect("plays");
            assert_ne!(played.hash, Some(false), "part {i}'s hash");
        }
        let held = replica::hash::state_hash(p.replica().tree()).expect("a hash");
        println!(
            "view_out gaps: node ee:{node} level {}: {} records, {} parts, declared gaps {declared:?}, {carried} subtrees carried in, played to version {}, state hash {held} (writer's {})",
            level.number(),
            records.len(),
            w.written().parts,
            p.replica().version(),
            replica::hash::state_hash(w.copy.tree()).expect("a hash"),
        );
        assert!(!declared.is_empty(), "the view skipped aa:1's entries");
        assert_eq!(
            held,
            replica::hash::state_hash(w.copy.tree()).expect("a hash")
        );
        if node == 7 {
            // #3248 A2: the crate's view held neither leave; the key and the cushion are carried in and land on it.
            assert_eq!(carried, 2, "the key and the cushion are carried in");
            let tree = p.replica().tree();
            for landed in [6, 12] {
                let n = tree
                    .handle(Id::new(Scope([0xee; 16]), landed).expect("an id"))
                    .and_then(|h| tree.node(h))
                    .expect("landed");
                assert_eq!(n.parent(), Some(key.node), "ee:{landed} is on the crate");
            }
        }
        let _ = fs::remove_dir_all(&root);
    }
}

/// #3248 A3: a revision 1 carried record (no destination) still reads, and the writer still refuses it by name, as
/// it does a carried record no arrive follows (aa:1's view of the crate: its note came in a public cushion).
#[test]
fn a_carried_record_without_a_destination_or_an_arrive_is_refused() {
    let h = header();
    let crate_ = Id::new(Scope([0xee; 16]), 7).expect("an id");
    let public = Key {
        node: crate_,
        level: Level::Full,
        audience: Audience::Everyone,
    };
    let old: Vec<Value> = fixture_view(public)
        .into_iter()
        .map(|(_, r)| match r {
            Value::Map(mut m) => {
                if let Some(Value::Map(c)) = m.get_mut(&0) {
                    c.remove(&4);
                }
                Value::Map(m)
            }
            r => r,
        })
        .collect();
    let first = old
        .iter()
        .find_map(|r| replica::views::Carried::read(r).expect("reads"))
        .expect("a carried record");
    assert_eq!(first.pose, None, "revision 1 names no destination");
    assert_eq!(
        first.flight(&h).expect_err("no destination").name,
        "carried-no-destination"
    );
    let root = scratch("carried-rev1");
    let mut w = Writer::create(&root, &h, &public, (0, 0)).expect("a writer");
    let e = old
        .iter()
        .try_for_each(|r| w.frame(&frame(vec![r.clone()])))
        .expect_err("refused");
    assert_eq!(e.name, "stream-carried", "{e}");
    let private = Key {
        audience: Audience::Of(Id::new(Scope([0xaa; 16]), 1).expect("an id")),
        ..public
    };
    let mut w = Writer::create(&root, &h, &private, (0, 0)).expect("a writer");
    let e = fixture_view(private)
        .into_iter()
        .try_for_each(|(_, r)| w.frame(&frame(vec![r])))
        .and_then(|()| w.flush())
        .expect_err("refused");
    println!(
        "view_out: a revision 1 carried record and one with no arrive: both {}",
        e.name
    );
    assert_eq!(e.name, "stream-carried", "{e}");
    let _ = fs::remove_dir_all(&root);
}

/// A2 at R1's replica: a view's part applied as if it skipped nothing is refused as `sequence-gap`.
#[test]
fn an_undeclared_gap_is_refused_by_the_replica() {
    let h = header();
    let key = key(&h);
    let root = scratch("undeclared");
    let mut w = Writer::create(&root, &h, &key, (0, 0)).expect("a writer");
    for (_, r) in fixture_view(key) {
        w.frame(&frame(vec![r])).expect("written");
    }
    w.flush().expect("flushed");
    let mut r = Replica::start(h.stored()).expect("a replica");
    let mut refused = None;
    for i in 0..w.written().parts {
        let sp = StreamPart::read(&fs::read(w.dir().join(i.to_string())).expect("a part"))
            .expect("reads");
        if let Err(e) = r.apply(&Part::read(&sp.part).expect("a part")) {
            refused = Some((i, e.name));
            break;
        }
    }
    println!("view_out: the replica without declarations refused {refused:?}");
    assert!(matches!(refused, Some((_, "sequence-gap"))));
    let _ = fs::remove_dir_all(&root);
}

fn part_of(h: &Header, records: Vec<Value>) -> Part {
    let v = Value::Map(
        [
            (1, Value::Bytes(h.hash().to_bytes())),
            (2, Value::Array(records)),
        ]
        .into(),
    );
    Part::read(&encode(&v).expect("bytes")).expect("a part")
}

/// #3300 A1 and A2: a small world (three things, a link, the root's field, 41 entries) is checkpointed and forked
/// (K6). The writer starts at the fork's head: part 0 holds the fork's state, numbered just below its next sequence
/// with the sequences before declared as one gap, and carries the state hash. Then 10 s of ticks, 20 a second, go
/// through the view tier (R3) to the writer, and a fresh reader plays every part to the live world's state hash.
#[test]
fn a_fork_streams_from_its_head_and_a_fresh_reader_holds_the_live_state() {
    use crate::views::Tier;
    use replica::ids::{Hash, Purpose, Version};
    use replica::tree::Tree;
    use replica::views::Redactions;
    use sim::checkpoint::fork::{Request, fork};
    use sim::checkpoint::{Blobs, Checkpoints};

    let h = header();
    let place = h
        .kinds
        .iter()
        .find(|k| k.as_str().starts_with("souls:place@"))
        .expect("a place kind")
        .clone();
    let n = ids();
    // The parent: three things, a link between two, the root's field, then 36 ticks of changes.
    let mut t = Tree::start(h.zone, place);
    let mut parent: Vec<Value> = n
        .iter()
        .enumerate()
        .map(|(s, i)| entry(s as u64, 0, h.zone, create(&h, *i)))
        .collect();
    let link = Change::Link {
        link: Id::new(Scope([0x71; 16]), 9).expect("an id"),
        ty: replica::encode::Name::new("souls:near").expect("a name"),
        ends: [n[0], n[1]],
        owner: replica::world_model::End::First,
        audience: Audience::Everyone,
    };
    parent.push(entry(3, 0, n[0], link));
    parent.push(entry(4, 0, h.zone, set(h.zone, 3, Value::Uint(7))));
    for s in 5..41u64 {
        let node = n[(s % 3) as usize];
        parent.push(entry(
            s,
            s as i64 * 50_000,
            node,
            set(node, 1, Value::Uint(s)),
        ));
    }
    t.apply(&h, &part_of(&h, parent))
        .expect("the parent applies");
    let d = scratch("fork");
    let mut c = Checkpoints::open(&d.join("parent"), 1 << 20, Blobs::default()).expect("opens");
    let v = Version {
        lineage: h.lineage,
        zone: h.zone,
        epoch: 1,
        sequence: t.next(),
    };
    c.take(&mut t, v, 1, b"the parent's seed").expect("taken");
    c.wait().expect("written");
    let mut f = fork(
        &d.join("parent"),
        &d.join("fork"),
        Request {
            through: Id::new(Scope([0x77; 16]), 1).expect("an id"),
            scope: Scope([0xf3; 16]),
            seed: vec![0xf3; 32],
            real_us: 1_763_337_700_000_000,
            build: Hash::of(Purpose::Fixture, b"souls/3300-test/1").to_bytes(),
            every: 1 << 20,
        },
    )
    .expect("forks");
    let head = f.tree.next();
    assert!(head > 41, "the fork starts mid-sequence, after its head");

    // A1: the writer starts at the fork's head, from the state the tier starts on.
    let key = key(&f.header);
    let tier = Tier::start(
        f.header.clone(),
        f.tree.to_state(),
        Redactions::default(),
        f.log.durable_mark(),
    )
    .expect("a tier");
    let sub = tier.subscribe(vec![key], 1 << 12);
    let root = d.join("stream");
    let w = Writer::fork(&root, &f.header, &key, (0, 1_000_000), &f.tree.to_state())
        .expect("a fork's writer");
    let stop = Arc::new(AtomicBool::new(false));
    // The ticks are offered at once, so the world's clock stands at their start (rule 11 never cuts early here).
    let following = follow(w, sub, stop.clone(), || 0);

    // A2: 10 s of ticks, 20 a second, each written to the fork's log and handed to the tier.
    for tick in 1..=200i64 {
        let seq = f.tree.next();
        let e = if tick % 50 == 0 {
            entry(
                seq,
                tick * 50_000,
                h.zone,
                set(h.zone, 3, Value::Uint(tick as u64)),
            )
        } else {
            let node = n[(tick % 3) as usize];
            entry(
                seq,
                tick * 50_000,
                node,
                set(node, 1, Value::Uint(tick as u64)),
            )
        };
        let p = part_of(&f.header, vec![e]);
        f.tree.apply(&f.header, &p).expect("the tick applies");
        let record = f.log.append(p.stored().to_vec()).expect("appended");
        tier.offer(record, p.stored().to_vec());
    }
    let stats = tier.close();
    assert!(stats.fault.is_none(), "{:?}", stats.fault);
    stop.store(true, Ordering::Relaxed);
    let w = following.join().expect("joined").expect("the writer wrote");

    // A1: part 0 carries the fork's header (its kinds added) and its whole state.
    let hb = fs::read(root.join(stream::header_path(&w.header))).expect("the header");
    let written = Header::read(&hb).expect("a header");
    assert_eq!(
        (written.lineage, written.zone, written.epoch, &written.build),
        (
            f.header.lineage,
            f.header.zone,
            f.header.epoch,
            &f.header.build
        )
    );
    let p0 = StreamPart::read(&fs::read(w.dir().join("0")).expect("part 0")).expect("reads");
    assert!(p0.hash.is_some(), "part 0 carries the state hash");
    assert_eq!(
        p0.first + p0.entries,
        head,
        "part 0 ends at the fork's head"
    );
    assert_eq!(p0.gaps, vec![(0, p0.first)]);

    // A2: a fresh reader plays every part and holds the live world's state.
    let mut p = Player::start(&hb).expect("a player");
    let mut hashed = 0;
    for i in 0..w.written().parts {
        let played = p
            .play(&fs::read(w.dir().join(i.to_string())).expect("a part"))
            .expect("plays");
        if played.hash.is_some() {
            assert_eq!(played.hash, Some(true), "part {i}'s hash");
            hashed += 1;
        }
    }
    let live = replica::hash::state_hash(&f.tree).expect("a hash");
    assert_eq!(p.replica().version(), f.tree.next());
    assert_eq!(
        replica::hash::state_hash(p.replica().tree()).expect("a hash"),
        live
    );
    assert_eq!(
        replica::hash::state_hash(w.copy.tree()).expect("a hash"),
        live
    );
    println!(
        "view_out fork: head at sequence {head}; part 0: {} entries from {} (gap {:?}), {} bytes; {} parts for 10 s, \
         {hashed} hashes checked; the reader at version {} holds the live state {live}",
        p0.entries,
        p0.first,
        p0.gaps,
        w.written().bytes[0],
        w.written().parts,
        p.replica().version()
    );
    let _ = fs::remove_dir_all(&d);
}

/// W3d: a checkpoint is an existing world, not a new motionless fork. Its canonical public seed must carry the
/// recorded hand-off, exact slot, pending timer and mappings, while a pending slowdown governs quiet publication.
#[test]
fn w3d_checkpoint_motion_timers_privacy_and_pending_mapping_play_canonically() {
    use replica::effects::TimerRec;
    use replica::ids::Version;
    use replica::pose::{HandOff, Owner};
    use replica::time::Mapping;
    use replica::tree::Tree;
    use sim::checkpoint::{Blobs, Checkpoints, restore};

    let h = header();
    let root_kind = h
        .kinds
        .iter()
        .find(|k| k.as_str().starts_with("souls:place@"))
        .unwrap()
        .clone();
    let mut tree = Tree::start(h.zone, root_kind);
    let n = ids();
    let private = Audience::Of(n[0]);
    let real = 1_000_000_000_000;
    let timer = Id::new(Scope([0xe6; 16]), 0).unwrap();
    let private_timer = Id::new(Scope([0xe7; 16]), 0).unwrap();
    let public_link = Id::new(Scope([0xe8; 16]), 0).unwrap();
    let private_link = Id::new(Scope([0xe8; 16]), 1).unwrap();
    let seated = Id::new(Scope([0x71; 16]), 3).unwrap();
    let mut child = create(&h, n[1]);
    let Change::Create { pose, .. } = &mut child else {
        unreachable!()
    };
    pose.frame = Frame {
        node: n[0],
        slot: None,
    };
    pose.support = Support::Surface {
        surface: n[0],
        height: 0,
    };
    let recorded = HandOff {
        node: n[1],
        at: 3_000_000,
        from: Owner::Mover,
        to: Owner::Mover,
        pose: *pose,
        linear: Vec3::new(123, 0, 456),
        angular: Vec3::new(0, 789, 0),
    };
    let mut slotted = create(&h, seated);
    let Change::Create { pose, .. } = &mut slotted else {
        unreachable!()
    };
    pose.frame = Frame {
        node: n[0],
        slot: Some(7),
    };
    pose.support = Support::Slot;
    let mut hidden = create(&h, n[2]);
    let Change::Create {
        audience, fields, ..
    } = &mut hidden
    else {
        unreachable!()
    };
    *audience = private;
    fields.insert(
        77,
        Value::Text(Name::new("private:never-published").unwrap()),
    );
    let body = |sequence, at, node, audience, body| {
        Effect {
            envelope: Envelope {
                sequence,
                at,
                cause: Cause::World,
                actor: Actor::World,
                audience,
                node,
            },
            body,
            events: None,
            rest: Rest::new(),
        }
        .to_value()
    };
    let mut hidden_entry = entry(3, 0, h.zone, hidden);
    let Value::Map(m) = &mut hidden_entry else {
        unreachable!()
    };
    m.insert(
        5,
        Value::Map([(1, Value::Uint(2)), (2, n[0].to_value())].into()),
    );
    let mapping = TimeEffect::Mapping(Mapping::new(0, real, 1, 1).unwrap());
    let initial = vec![
        entry(0, 0, h.zone, create(&h, n[0])),
        entry(1, 0, n[0], child),
        entry(2, 0, n[0], slotted),
        hidden_entry,
        entry(4, 3_000_000, n[1], Change::Motion(recorded)),
        body(
            5,
            3_000_000,
            h.zone,
            Audience::Everyone,
            Body::Time(vec![mapping]),
        ),
        body(
            6,
            3_000_000,
            n[1],
            Audience::Everyone,
            Body::Timers(vec![TimerRec::Set {
                timer,
                due: 10_000_000,
                name: Name::new("souls:light").unwrap(),
            }]),
        ),
        body(
            7,
            3_000_000,
            n[2],
            private,
            Body::Timers(vec![TimerRec::Set {
                timer: private_timer,
                due: 10_000_000,
                name: Name::new("private:never-published").unwrap(),
            }]),
        ),
        entry(
            8,
            3_000_000,
            n[0],
            Change::Link {
                link: public_link,
                ty: Name::new("souls:near").unwrap(),
                ends: [n[0], n[1]],
                owner: End::First,
                audience: Audience::Everyone,
            },
        ),
        body(
            9,
            3_000_000,
            n[2],
            private,
            Body::Changes(vec![ChangeRec {
                change: Change::Link {
                    link: private_link,
                    ty: Name::new("private:never-published").unwrap(),
                    ends: [n[2], n[1]],
                    owner: End::First,
                    audience: private,
                },
                rest: Rest::new(),
            }]),
        ),
    ];
    tree.apply(&h, &part_of(&h, initial)).unwrap();
    let d = scratch("w3d-resume");
    let mut checkpoints =
        Checkpoints::open(&d.join("checkpoints"), 1 << 20, Blobs::default()).unwrap();
    let version = Version {
        lineage: h.lineage,
        zone: h.zone,
        epoch: h.epoch,
        sequence: tree.next(),
    };
    checkpoints
        .take(&mut tree, version, 4, b"checkpoint fixture")
        .unwrap();
    checkpoints.wait().unwrap();
    let restored = restore(&d.join("checkpoints")).unwrap().unwrap();
    assert_eq!(restored.root.record, 4);
    let state = restored.tree.to_state();
    let key = key(&h);
    assert!(matches!(
        Writer::fork(&d.join("strict-fork"), &h, &key, (0, 0), &state),
        Err(Refusal {
            name: "stream-start-moving",
            ..
        })
    ));
    assert!(
        !d.join("strict-fork").exists(),
        "the fork guard remains before publication"
    );
    let mut writer = Writer::resume(
        &d.join("views"),
        &h,
        &key,
        (real + 5_000_000, 1_000_005_000),
        &state,
    )
    .unwrap();
    assert_eq!(writer.anchor, (5_000_000, 1_000_005_000));
    let state_copy = writer.copy.tree().to_state();
    assert_eq!(
        state_copy.nodes[&n[1]], state.nodes[&n[1]],
        "exact non-slot frame/pose/nonzero hand-off"
    );
    assert_eq!(state_copy.nodes[&seated], state.nodes[&seated]);
    assert_eq!(state_copy.nodes[&seated].slot, Some(7));
    assert_eq!(state_copy.timers[&timer], state.timers[&timer]);
    assert!(!state_copy.nodes.contains_key(&n[2]));
    assert!(!state_copy.timers.contains_key(&private_timer));
    assert_eq!(state_copy.links[&public_link], state.links[&public_link]);
    assert!(!state_copy.links.contains_key(&private_link));
    assert_eq!(state_copy.time, state.time);

    let slower = TimeEffect::Mapping(Mapping::new(5_000_000, real + 5_000_000, 1, 2).unwrap());
    let changes = vec![
        body(
            10,
            5_000_000,
            n[1],
            Audience::Everyone,
            Body::Timers(vec![TimerRec::Clear { timer }]),
        ),
        body(
            11,
            5_000_000,
            h.zone,
            Audience::Everyone,
            Body::Time(vec![slower]),
        ),
    ];
    tree.apply(&h, &part_of(&h, changes.clone())).unwrap();
    writer.frame(&frame(changes)).unwrap();
    writer.idle_observed(real + 6_000_000).unwrap();
    assert_eq!(
        writer.written().parts,
        1,
        "pending slowdown has not settled window5; old mapping would cut it"
    );
    assert_eq!(writer.quiet_until, None, "no old-mapping future quiet time");
    writer.idle_observed(real + 8_000_000).unwrap();
    assert_eq!(writer.written().parts, 2);
    assert_eq!(writer.quiet_until, Some(6_500_000 - SETTLE_US));
    assert_eq!(writer.copy.tree().time(), tree.time());

    let hb = fs::read(d.join("views").join(stream::header_path(&writer.header))).unwrap();
    let mut player = Player::start(&hb).unwrap();
    for number in 0..writer.written().parts {
        let bytes = fs::read(writer.dir().join(number.to_string())).unwrap();
        let result = player.play(&bytes).unwrap();
        if let Some(hash) = result.hash {
            assert!(hash);
        }
    }
    let played = player.replica().tree().to_state();
    assert_eq!(played.nodes[&n[1]], state.nodes[&n[1]]);
    assert_eq!(played.nodes[&seated], state.nodes[&seated]);
    assert_eq!(played.nodes[&seated].slot, Some(7));
    assert!(!played.nodes.contains_key(&n[2]));
    assert!(!played.timers.contains_key(&timer));
    assert!(!played.timers.contains_key(&private_timer));
    let public = |tree: &Tree| {
        tree.state_hashes_whole()
            .unwrap()
            .into_iter()
            .find(|(audience, _)| *audience == Audience::Everyone)
            .unwrap()
            .1
    };
    assert_eq!(public(player.replica().tree()), public(&tree));
    assert_eq!(player.replica().version(), tree.next());
    fs::remove_dir_all(d).unwrap();
}

/// V5b (#3460) A1 and A3: told the world's time, a writer with nothing to write marks its pointer quiet up to world-now
/// at least once a second and writes no empty part; the stretch of a burst after a still while is written once its time
/// has passed, within the page's lag, and the marks resume after it.
#[test]
fn a_still_world_is_marked_quiet_and_a_burst_after_it_is_written() {
    let h = header();
    let root = scratch("quiet");
    let mut w = Writer::create(&root, &h, &key(&h), (0, 0)).expect("a writer");
    let n = ids();
    let ptr = |w: &Writer| {
        Pointer::read(&fs::read(w.dir().join(POINTER)).expect("a pointer")).expect("read")
    };
    let mut marks: Vec<(i64, i64)> = Vec::new();
    let mut burst_written = None;
    // A record at 0.1 s, then a still world until 30 s, a burst at 30.2 s, still again until 40 s; told every 20 ms.
    for now in (0..=40_000_000i64).step_by(20_000) {
        if now == 100_000 {
            w.frame(&frame(vec![entry(0, now, h.zone, create(&h, n[0]))]))
                .expect("taken");
        }
        if now == 30_200_000 {
            w.frame(&frame(vec![entry(
                1,
                now,
                n[0],
                set(n[0], 1, Value::Uint(7)),
            )]))
            .expect("taken");
        }
        let before = w.written().parts;
        w.idle(now).expect("told");
        if w.written().parts > before && now > 30_000_000 {
            burst_written = Some(now);
        }
        if let Some(q) = ptr(&w).quiet_until {
            assert!(q <= now, "quiet until {q} is past world-now {now}");
            if marks.last().is_none_or(|m| m.1 != q) {
                marks.push((now, q));
            }
        }
    }
    // A1: two parts, the first record's and the burst's; none empty.
    assert_eq!(w.written().parts, 2);
    assert_eq!(w.written().entries, 2);
    assert!(!w.dir().join("2").exists());
    // A1: the pointer says "quiet" at least once a second through each still while, and never more than 1 s behind.
    let still = |from: i64, to: i64| {
        marks
            .iter()
            .filter(|m| m.0 >= from && m.0 <= to)
            .copied()
            .collect::<Vec<_>>()
    };
    for (from, to) in [(1_000_000, 30_000_000), (31_000_000, 40_000_000)] {
        let m = still(from, to);
        assert!(
            m.len() as i64 >= (to - from) / 1_000_000,
            "{} marks in {from}..{to}",
            m.len()
        );
        for p in m.windows(2) {
            assert!(
                p[1].0 - p[0].0 <= 1_000_000,
                "marks at {} and {} are more than 1 s apart",
                p[0].0,
                p[1].0
            );
        }
        for (at, q) in m {
            assert!(
                at - q <= 1_000_000,
                "at {at} the pointer is quiet only until {q}"
            );
        }
    }
    // A3: the burst's part is written within 1 s of its world time (the page plays 2 s behind), its stretch whole.
    let written = burst_written.expect("the burst was written");
    assert!(
        written - 30_200_000 <= 1_000_000,
        "the burst was written at {written}"
    );
    let p = ptr(&w);
    assert_eq!(p.newest, Some(1));
    assert_eq!(p.newest_to, Some(30_500_000));
    assert!(p.quiet_until.is_some_and(|q| q >= 39_000_000));
    println!(
        "V5b: {} quiet marks over 40 s of world time; the burst at 30.2 s written at {:.2} s",
        marks.len(),
        written as f64 / 1e6
    );
}

// #3639: the actual canonical producer and the shared native/WASM observer contract.
fn w3e_packet(h: &Header, effects: Vec<Effect>) -> Vec<u8> {
    wire(Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ])))
    .unwrap()
}
fn w3e_effect(seq: u64, node: Id, audience: Audience, body: Body) -> Effect {
    Effect {
        envelope: Envelope {
            sequence: seq,
            at: seq as i64 * 50_000,
            node,
            audience,
            cause: Cause::World,
            actor: Actor::World,
        },
        body,
        events: None,
        rest: Rest::new(),
    }
}
fn w3e_create(h: &Header, seq: u64, node: Id, parent: Id, audience: Audience) -> Effect {
    let mut change = create(h, node);
    if let Change::Create {
        pose, audience: a, ..
    } = &mut change
    {
        pose.frame.node = parent;
        pose.support = Support::Surface {
            surface: parent,
            height: 0,
        };
        *a = audience;
    }
    w3e_effect(
        seq,
        parent,
        audience,
        Body::Changes(vec![ChangeRec {
            change,
            rest: Rest::new(),
        }]),
    )
}
fn w3e_checkpoint(d: &Path, h: &Header, copy: &mut Replica, record: u64) -> Vec<u8> {
    use replica::ids::Version;
    let mut cp =
        sim::checkpoint::Checkpoints::open(d, 1, sim::checkpoint::Blobs::default()).unwrap();
    let version = Version {
        lineage: h.lineage,
        zone: h.zone,
        epoch: h.epoch,
        sequence: copy.version(),
    };
    cp.take(copy.tree_for_seal(), version, record, &[]).unwrap();
    cp.wait().unwrap();
    fs::read(d.join(format!("ckpt-{record:020}"))).unwrap()
}
fn w3e_query(which: u64, arg: Value) -> Vec<u8> {
    wire(Value::Map(BTreeMap::from([
        (1, Value::Uint(which)),
        (2, arg),
    ])))
    .unwrap()
}
// Canonical query bytes with only the audience projection applied; opaque path references stay explicit.
fn w3e_compare_transfer_queries(public: &PublicPlayer, canonical: &Replica, authorized: &[Id]) {
    for id in authorized {
        let Some(Value::Map(mut node)) = canonical.node(*id) else {
            continue;
        };
        if let Some(Value::Array(links)) = node.get_mut(&9) {
            links.retain(|l| matches!(l,Value::Array(r) if r.get(3)==Some(&Value::Map(BTreeMap::from([(1, Value::Uint(1))]))) && r.get(2).is_some_and(|i| authorized.iter().any(|id|i==&id.to_value()))));
        }
        assert_eq!(
            public.query(&w3e_query(1, id.to_value())).unwrap(),
            wire(Value::Map(node.clone())).unwrap(),
            "canonical node/version bytes"
        );
        node.remove(&10);
        let hash = replica::ids::Hash::of(
            replica::ids::Purpose::StatePublic,
            &wire(Value::Map(node)).unwrap(),
        );
        assert_eq!(
            public.query(&w3e_query(6, id.to_value())).unwrap(),
            wire(Value::Bytes(hash.to_bytes())).unwrap()
        );
        let children = canonical
            .children(*id, None)
            .unwrap()
            .into_iter()
            .filter(|i| authorized.contains(i))
            .map(Id::to_value)
            .collect();
        assert_eq!(
            public.query(&w3e_query(2, id.to_value())).unwrap(),
            wire(Value::Array(children)).unwrap()
        );
        let links = canonical
            .links(*id)
            .into_iter()
            .filter(|l| {
                l.audience == Audience::Everyone && l.ends.iter().all(|i| authorized.contains(i))
            })
            .map(|l| {
                Value::Array(vec![
                    l.link.to_value(),
                    Value::Text(l.ty),
                    Value::Array(l.ends.iter().map(|i| i.to_value()).collect()),
                    Value::Uint(u64::from(l.owner == replica::world_model::End::Second)),
                    Value::Map(BTreeMap::from([(1, Value::Uint(1))])),
                ])
            })
            .collect();
        assert_eq!(
            public.query(&w3e_query(3, id.to_value())).unwrap(),
            wire(Value::Array(links)).unwrap()
        );
        let path = canonical.path(*id).unwrap();
        if path.iter().all(|i| authorized.contains(i)) {
            assert_eq!(
                public.query(&w3e_query(4, id.to_value())).unwrap(),
                canonical.query(&w3e_query(4, id.to_value())).unwrap()
            );
        } else {
            assert_eq!(
                public.query(&w3e_query(4, id.to_value())).unwrap_err().name,
                "frame-unavailable"
            );
        }
    }
    for since in 0..=canonical.version() {
        let changed = canonical
            .changed_since(since)
            .into_iter()
            .filter(|(i, _)| authorized.contains(i))
            .map(|(i, v)| Value::Array(vec![i.to_value(), Value::Uint(v)]))
            .collect();
        assert_eq!(
            public.query(&w3e_query(5, Value::Uint(since))).unwrap(),
            wire(Value::Array(changed)).unwrap(),
            "canonical public changed_since {since}"
        );
    }
}

/// #3574 under #3571's rule: a text file carries the dictionary words of the name references of public nodes only,
/// each verified against its hash; a private node's name, a wrong dictionary entry and an unknown hash add nothing.
#[test]
fn public_place_names_beside_public_nodes_only_and_hash_verified() {
    use replica::ids::sha256;
    let h = header();
    let mut actual = Replica::restored(
        h.clone(),
        replica::tree::Tree::start(h.zone, h.kinds[0].clone()),
        0,
    );
    let d = scratch("public-names");
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let names = Arc::new(crate::views::names::PublicNames::from([
        (sha256(b"Plaza"), "Plaza".to_string()),
        (sha256(b"West lake"), "West lake".to_string()),
        (sha256(b"Secret garden"), "Secret garden".to_string()),
        (sha256(b"Harbour"), "not the harbour".to_string()),
    ]));
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: Some(Arc::clone(&names)),
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let owner = Id::new(Scope([93; 16]), 1).unwrap();
    let named = |seq: u64, n: u64, audience: Audience, name: &[u8]| {
        let node = Id::new(Scope([94; 16]), n).unwrap();
        let mut e = w3e_create(&h, seq, node, h.zone, audience);
        if let Body::Changes(changes) = &mut e.body
            && let Change::Create { fields, .. } = &mut changes[0].change
        {
            fields.insert(4, Value::Bytes(sha256(name).to_vec()));
        }
        e
    };
    let bytes = w3e_packet(
        &h,
        vec![
            named(0, 1, Audience::Everyone, b"West lake"),
            named(1, 2, Audience::Everyone, b"Plaza"),
            named(2, 3, Audience::Of(owner), b"Secret garden"),
            named(3, 4, Audience::Everyone, b"Harbour"),
            named(4, 5, Audience::Everyone, b"Nowhere"),
        ],
    );
    actual.apply_bytes(&bytes).unwrap();
    out.push(0, &bytes).unwrap();
    out.flush().unwrap();
    let text = fs::read(out.generation_dir().join("0.text")).unwrap();
    let Value::Array(text) = decode(&text).unwrap().value else {
        panic!("text")
    };
    let mut want = [
        (sha256(b"Plaza"), "Plaza"),
        (sha256(b"West lake"), "West lake"),
    ];
    want.sort();
    assert_eq!(
        text,
        want.iter()
            .map(|(k, w)| Value::Array(vec![
                Value::Bytes(k.to_vec()),
                Value::Bytes(w.as_bytes().to_vec())
            ]))
            .collect::<Vec<_>>(),
        "only verified names of public nodes"
    );
    // The baseline's text is the same words of the public state (`PublicWriter::words` of the player's state).
    let state = project(&h, &actual.tree().to_state()).unwrap();
    assert_eq!(
        public_names(&state, &names)
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        want.iter().map(|(k, _)| *k).collect::<Vec<_>>()
    );
    // The private node's name is in the source but never in the public projection's names.
    assert!(!public_names(&state, &names).contains_key(&sha256(b"Secret garden")));
}

#[test]
fn w3e_exact_imported_root_frontier_queries_and_whole_part_refusal() {
    let mut value = if let Value::Map(m) = header().to_value() {
        m
    } else {
        unreachable!()
    };
    let root = Name::new(
        "eden:world@1220e1771ee3471091196ed3afb3796e05602c106a5e95aae791d1d5ba0ba5c01b86",
    )
    .unwrap();
    if let Some(Value::Array(kinds)) = value.get_mut(&6) {
        kinds.push(Value::Text(root.clone()));
    }
    let h = Header::read(&wire(Value::Map(value)).unwrap()).unwrap();
    let mut actual = Replica::restored(h.clone(), replica::tree::Tree::start(h.zone, root), 0);
    let d = scratch("w3e-root");
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let private = Id::new(Scope([91; 16]), 1).unwrap();
    let child = Id::new(Scope([92; 16]), 1).unwrap();
    let audience = Audience::Of(private);
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([58; 16]), 0),
        )
        .unwrap(),
    );
    let said = words
        .write(b"public event words", Audience::Everyone, child)
        .unwrap();
    let whisper = words
        .write(b"private never published", audience, private)
        .unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: Some(words),
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let mut secret = w3e_create(&h, 0, private, h.zone, audience);
    let mut public = w3e_create(&h, 1, child, private, Audience::Everyone);
    for (effect, reference) in [(&mut secret, whisper), (&mut public, said)] {
        effect.events = Some(vec![replica::effects::Event {
            name: Name::new("souls:said").unwrap(),
            fields: BTreeMap::from([(1, Value::Map(BTreeMap::from([(21, reference.to_value())])))]),
            changes: Vec::new(),
            rest: Rest::new(),
        }]);
    }
    let bytes = w3e_packet(&h, vec![secret, public]);
    actual.apply_bytes(&bytes).unwrap();
    out.push(0, &bytes).unwrap();
    out.flush().unwrap();
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let text = fs::read(out.generation_dir().join("0.text")).unwrap();
    let Value::Array(text) = decode(&text).unwrap().value else {
        panic!("text")
    };
    assert_eq!(
        text,
        vec![Value::Array(vec![
            said.to_value(),
            Value::Bytes(b"public event words".to_vec())
        ])],
        "actual public event words survive without private event words"
    );
    assert_eq!(out.public_player().events().len(), 1);
    let node = out
        .public_player()
        .query(&w3e_query(1, child.to_value()))
        .unwrap();
    let Value::Map(node) = decode(&node).unwrap().value else {
        panic!("node")
    };
    assert_eq!(node[&3], private.to_value());
    assert_eq!(
        out.public_player()
            .query(&w3e_query(1, private.to_value()))
            .unwrap_err()
            .name,
        "node-missing"
    );
    assert_eq!(
        out.public_player()
            .query(&w3e_query(4, child.to_value()))
            .unwrap_err()
            .name,
        "frame-unavailable"
    );
    for which in [2, 3, 6] {
        out.public_player()
            .query(&w3e_query(which, h.zone.to_value()))
            .unwrap();
    }
    out.public_player()
        .query(&w3e_query(5, Value::Uint(0)))
        .unwrap();
    let before = out.public_player().hash().unwrap();
    let cursor = out.source_cursor();
    let head = store.get(&format!("{}head", out.prefix)).unwrap().unwrap();
    let bad = w3e_packet(
        &h,
        vec![
            w3e_effect(
                2,
                child,
                Audience::Everyone,
                Body::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node: child,
                        field: 77,
                        to: Value::Uint(1),
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
            ),
            w3e_effect(4, child, Audience::Everyone, Body::Changes(Vec::new())),
        ],
    );
    assert_eq!(out.push(1, &bad).unwrap_err().name, "sequence-gap");
    assert_eq!(out.source_cursor(), cursor);
    assert_eq!(out.public_player().hash().unwrap(), before);
    assert_eq!(
        store.get(&format!("{}head", out.prefix)).unwrap().unwrap(),
        head
    );
}

#[test]
fn w3e_public_and_private_root_flights_return_settle_arrive_and_duplicate_events() {
    use replica::effects::{Event, TransferRec};
    for private_root in [false, true] {
        for ending in ["return", "settle", "arrive"] {
            let h = header();
            let d = scratch(&format!("w3e-flight-{private_root}-{ending}"));
            let mut actual = Replica::start(h.stored()).unwrap();
            let carrier = Id::new(Scope([81; 16]), 1).unwrap();
            let child = Id::new(Scope([82; 16]), 1).unwrap();
            let transfer = Id::new(Scope([83; 16]), 1).unwrap();
            let hidden = Audience::Of(carrier);
            let aud = if private_root {
                hidden
            } else {
                Audience::Everyone
            };
            let moving = if private_root { child } else { carrier };
            let parent = if private_root { carrier } else { h.zone };
            let motion = HandOff {
                node: moving,
                at: 100_000,
                from: replica::pose::Owner::Mover,
                to: replica::pose::Owner::Mover,
                pose: Pose {
                    frame: Frame {
                        node: parent,
                        slot: None,
                    },
                    position: Vec3::new(123, 0, 456),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: parent,
                        height: 0,
                    },
                },
                linear: Vec3::new(1000, 0, 2000),
                angular: Vec3::ZERO,
            };
            let slotted = Id::new(Scope([84; 16]), 7).unwrap();
            let mut slot = create(&h, slotted);
            if let Change::Create { pose, .. } = &mut slot {
                pose.frame.slot = Some(7);
                pose.support = Support::Slot;
            }
            let branch = Id::new(Scope([85; 16]), 1).unwrap();
            let frontier = Id::new(Scope([86; 16]), 1).unwrap();
            let public_link = Id::new(Scope([87; 16]), 1).unwrap();
            let private_link = Id::new(Scope([88; 16]), 1).unwrap();
            let link = Change::Link {
                link: public_link,
                ty: Name::new("souls:near").unwrap(),
                ends: [moving, frontier],
                owner: End::First,
                audience: Audience::Everyone,
            };
            let secret = Change::Link {
                link: private_link,
                ty: Name::new("private:never-published").unwrap(),
                ends: [branch, frontier],
                owner: End::First,
                audience: hidden,
            };
            let first = w3e_packet(
                &h,
                vec![
                    w3e_create(&h, 0, carrier, h.zone, aud),
                    w3e_create(
                        &h,
                        1,
                        child,
                        carrier,
                        if private_root {
                            Audience::Everyone
                        } else {
                            hidden
                        },
                    ),
                    w3e_effect(
                        2,
                        moving,
                        Audience::Everyone,
                        Body::Changes(vec![ChangeRec {
                            change: Change::Motion(motion),
                            rest: Rest::new(),
                        }]),
                    ),
                    w3e_effect(
                        3,
                        h.zone,
                        Audience::Everyone,
                        Body::Changes(vec![ChangeRec {
                            change: slot,
                            rest: Rest::new(),
                        }]),
                    ),
                    w3e_create(&h, 4, branch, carrier, hidden),
                    w3e_create(&h, 5, frontier, branch, Audience::Everyone),
                    w3e_effect(
                        6,
                        moving,
                        Audience::Everyone,
                        Body::Changes(vec![ChangeRec {
                            change: link,
                            rest: Rest::new(),
                        }]),
                    ),
                    w3e_effect(
                        7,
                        branch,
                        hidden,
                        Body::Changes(vec![ChangeRec {
                            change: secret,
                            rest: Rest::new(),
                        }]),
                    ),
                ],
            );
            actual.apply_bytes(&first).unwrap();
            let destination = Pose {
                frame: Frame {
                    node: h.zone,
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: h.zone,
                    height: 0,
                },
            };
            let leave = w3e_packet(
                &h,
                vec![w3e_effect(
                    8,
                    carrier,
                    aud,
                    Body::Transfer(TransferRec::Leave {
                        transfer,
                        node: carrier,
                        lineage: h.lineage,
                        zone: h.zone,
                        pose: destination,
                    }),
                )],
            );
            actual.apply_bytes(&leave).unwrap();
            // One real writer retains the validated blobs that earlier seals may reference.
            let cp_dir = d.join("cp");
            let mut checkpoints =
                sim::checkpoint::Checkpoints::open(&cp_dir, 1, sim::checkpoint::Blobs::default())
                    .unwrap();
            let mut checkpoint = |copy: &mut Replica, record: u64| {
                let version = replica::ids::Version {
                    lineage: h.lineage,
                    zone: h.zone,
                    epoch: h.epoch,
                    sequence: copy.version(),
                };
                checkpoints
                    .take(copy.tree_for_seal(), version, record, &[])
                    .unwrap();
                checkpoints
                    .wait()
                    .unwrap_or_else(|e| panic!("flight checkpoint record {record}: {e:?}"));
                fs::read(cp_dir.join(format!("ckpt-{record:020}"))).unwrap()
            };
            let cp = checkpoint(&mut actual, 2);
            // Match the ordinary checkpoint's canonical baseline: live nodes take its version; flying
            // nodes are not fabricated into the restored change index and retain canonical fallback zero.
            let mut actual = Replica::restored(h.clone(), actual.tree().frozen(), actual.version());
            let authorized = [h.zone, moving, frontier, slotted];
            let store = directoryd::directory::store::Memory::default();
            let mut out = PublicWriter::open(
                PublicStart {
                    root: &d.join("views"),
                    header: &h,
                    key: key(&h),
                    initial: actual.frozen(),
                    record: 2,
                    checkpoint: Some(cp),
                    text: None,
                    names: None,
                    clock_seed: None,
                    history: None,
                },
                &store,
            )
            .unwrap();
            let public_bytes = wire(out.public_player().state().clone()).unwrap();
            let snapshot = decode(&out.public_player().snapshot().unwrap())
                .unwrap()
                .value;
            let Value::Array(snapshot) = snapshot else {
                panic!("snapshot")
            };
            assert!(snapshot.iter().any(|n|matches!(n,Value::Map(m) if m.get(&1)==Some(&slotted.to_value())&&m.get(&4)==Some(&Value::Uint(7)))));
            let projection = out.public_player().state();
            assert_eq!(projection, &project(&h, &actual.tree().to_state()).unwrap());
            let contains = |id: Id| {
                let encoded = wire(id.to_value()).unwrap();
                public_bytes.windows(encoded.len()).any(|w| w == encoded)
            };
            assert!(
                contains(public_link),
                "a private-root flight still carries its actual owned public links"
            );
            assert!(!contains(private_link));
            let Value::Map(projection) = projection else {
                panic!("projection")
            };
            let pairs = |v: &Value| {
                let Value::Array(rows) = v else {
                    panic!("pairs")
                };
                rows.iter()
                    .map(|r| {
                        let Value::Array(p) = r else { panic!("pair") };
                        (replica::effects::read_id(&p[0]).unwrap(), p[1].clone())
                    })
                    .collect::<BTreeMap<_, _>>()
            };
            let carried = if private_root {
                assert!(!contains(transfer));
                let nodes = pairs(&projection[&8]);
                assert_eq!(
                    nodes.len(),
                    2,
                    "two independent public frontiers in one private flight"
                );
                nodes
            } else {
                let flight = pairs(&projection[&4]);
                let Value::Map(f) = &flight[&transfer] else {
                    panic!("flight")
                };
                pairs(&f[&5])
            };
            let recorded = NodeState::read(&carried[&moving]).unwrap();
            let state = actual.tree().to_state();
            assert_eq!(recorded, state.in_flight[&transfer].nodes[&moving]);
            assert!(recorded.motion.is_some());
            assert_eq!(
                NodeState::read(&carried[&frontier]).unwrap().parent,
                Some(branch)
            );
            for id in [moving, frontier, h.zone] {
                let query = w3e_query(3, id.to_value());
                assert_eq!(
                    out.public_player().query(&query).unwrap(),
                    actual.query(&query).unwrap(),
                    "flying link query keeps canonical live-index semantics"
                );
            }
            w3e_compare_transfer_queries(out.public_player(), &actual, &authorized);
            // A newer ordinary checkpoint while the transfer is still in flight must not reset public
            // query versions. Remove every local public/recovery file and recover only the original Store.
            let advance = w3e_packet(
                &h,
                vec![w3e_effect(
                    9,
                    h.zone,
                    Audience::Everyone,
                    Body::Changes(Vec::new()),
                )],
            );
            actual.apply_bytes(&advance).unwrap();
            out.push(2, &advance).unwrap();
            out.flush().unwrap();
            let baseline = out.baseline.clone();
            let dir = out.generation_dir();
            let old_part = fs::read(dir.join("0")).unwrap();
            let newer = checkpoint(&mut actual, 3);
            drop(out);
            fs::remove_dir_all(d.join("views")).unwrap();
            let mut out = PublicWriter::open(
                PublicStart {
                    root: &d.join("views"),
                    header: &h,
                    key: key(&h),
                    initial: Replica::restored(h.clone(), actual.tree().frozen(), actual.version()),
                    record: 3,
                    checkpoint: Some(newer),
                    text: None,
                    names: None,
                    clock_seed: None,
                    history: None,
                },
                &store,
            )
            .unwrap();
            assert_eq!(fs::read(dir.join("0")).unwrap(), old_part);
            w3e_compare_transfer_queries(out.public_player(), &actual, &authorized);
            let end = match ending {
                "return" => TransferRec::Return {
                    transfer,
                    reason: Name::new("souls:returned").unwrap(),
                },
                "settle" => TransferRec::Settle { transfer },
                _ => TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                },
            };
            let bytes = w3e_packet(&h, vec![w3e_effect(10, h.zone, aud, Body::Transfer(end))]);
            actual.apply_bytes(&bytes).unwrap();
            out.push(3, &bytes).unwrap();
            out.flush().unwrap();
            w3e_compare_transfer_queries(out.public_player(), &actual, &authorized);
            if ending == "return" {
                let bytes = fs::read(dir.join("1")).unwrap();
                for mode in ["wrong historical", "unrelated", "missing"] {
                    let mut reader = PublicPlayer::start(h.stored(), &baseline).unwrap();
                    reader.play(&old_part).unwrap();
                    let before = reader.hash().unwrap();
                    let before_version = reader.version();
                    let before_next = reader.next();
                    let mut part = object_map(&bytes).unwrap();
                    let mut context = read_context(&obj_bytes(&part, 10).unwrap()).unwrap();
                    let Value::Array(rows) = context.get_mut(&8).unwrap() else {
                        panic!("version rows")
                    };
                    match mode {
                        "wrong historical" => {
                            let row=rows.iter_mut().find(|r|matches!(r,Value::Array(p) if p.first()==Some(&moving.to_value()))).unwrap();
                            let Value::Array(row) = row else {
                                unreachable!()
                            };
                            row[1] = Value::Uint(1);
                        }
                        "unrelated" => {
                            rows.push(Value::Array(vec![slotted.to_value(), Value::Uint(0)]))
                        }
                        _ => rows.retain(
                            |r| !matches!(r,Value::Array(p) if p.first()==Some(&moving.to_value())),
                        ),
                    }
                    part.insert(10, Value::Bytes(wire(Value::Map(context)).unwrap()));
                    assert_eq!(
                        reader
                            .play(&wire(Value::Map(part)).unwrap())
                            .unwrap_err()
                            .name,
                        "public-stream-record",
                        "{mode}"
                    );
                    assert_eq!(reader.hash().unwrap(), before);
                    assert_eq!(reader.version(), before_version);
                    assert_eq!(reader.next(), before_next);
                }
                // A later live->Leave->Return retains a genuine known version, including through a newer
                // checkpoint taken while flying and a second Store-only cold reopen.
                let leave = w3e_packet(
                    &h,
                    vec![w3e_effect(
                        11,
                        carrier,
                        aud,
                        Body::Transfer(TransferRec::Leave {
                            transfer: Id::new(Scope([89; 16]), 1).unwrap(),
                            node: carrier,
                            lineage: h.lineage,
                            zone: h.zone,
                            pose: destination,
                        }),
                    )],
                );
                actual.apply_bytes(&leave).unwrap();
                out.push(4, &leave).unwrap();
                out.flush().unwrap();
                let cp = checkpoint(&mut actual, 5);
                drop(out);
                fs::remove_dir_all(d.join("views")).unwrap();
                let mut recovered = PublicWriter::open(
                    PublicStart {
                        root: &d.join("views"),
                        header: &h,
                        key: key(&h),
                        initial: Replica::restored(
                            h.clone(),
                            actual.tree().frozen(),
                            actual.version(),
                        ),
                        record: 5,
                        checkpoint: Some(cp),
                        text: None,
                        names: None,
                        clock_seed: None,
                        history: None,
                    },
                    &store,
                )
                .unwrap();
                let returned = w3e_packet(
                    &h,
                    vec![w3e_effect(
                        12,
                        h.zone,
                        aud,
                        Body::Transfer(TransferRec::Return {
                            transfer: Id::new(Scope([89; 16]), 1).unwrap(),
                            reason: Name::new("souls:returned").unwrap(),
                        }),
                    )],
                );
                actual.apply_bytes(&returned).unwrap();
                recovered.push(5, &returned).unwrap();
                recovered.flush().unwrap();
                w3e_compare_transfer_queries(recovered.public_player(), &actual, &authorized);
                out = recovered;
            }
            assert_eq!(
                out.public_player().state(),
                &project(&h, &actual.tree().to_state()).unwrap()
            );
            if ending == "arrive" && !private_root {
                let mut duplicate = w3e_effect(
                    11,
                    h.zone,
                    aud,
                    Body::Transfer(TransferRec::Arrive {
                        transfer,
                        carried: Vec::new(),
                    }),
                );
                duplicate.events = Some(vec![Event {
                    name: Name::new("souls:arrived-again").unwrap(),
                    fields: BTreeMap::new(),
                    changes: Vec::new(),
                    rest: Rest::new(),
                }]);
                let bytes = w3e_packet(&h, vec![duplicate]);
                actual.apply_bytes(&bytes).unwrap();
                out.push(4, &bytes).unwrap();
                out.flush().unwrap();
                assert_eq!(out.public_player().events().len(), 1);
                assert_eq!(out.public_player().version(), 12);
                w3e_compare_transfer_queries(out.public_player(), &actual, &authorized);
                assert_eq!(
                    out.public_player().state(),
                    &project(&h, &actual.tree().to_state()).unwrap()
                );
            }
        }
    }
}

#[test]
fn w3e_store_only_restart_preserves_old_bytes_cursor_and_live_reader() {
    let h = header();
    let d = scratch("w3e-cold");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let mut actual = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let body = Id::new(Scope([71; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![w3e_create(&h, 0, body, h.zone, Audience::Everyone)],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let baseline = out.baseline.clone();
    let dir = out.generation_dir();
    let old = fs::read(dir.join("0")).unwrap();
    let header_bytes = fs::read(views.join(stream::header_path(&h))).unwrap();
    let mut open = PublicPlayer::start(&header_bytes, &baseline).unwrap();
    open.play(&old).unwrap();
    drop(out);
    let cp = w3e_checkpoint(&d.join("newer-cp"), &h, &mut actual, 1);
    // No local public files or recovery metadata remain. The newest ordinary checkpoint is deliberately newer
    // than the generation source; recovery must use the Store's exact source and existing immutable bytes.
    fs::remove_dir_all(&views).unwrap();
    let mut recovered = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 1,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    assert_eq!(fs::read(dir.join("0")).unwrap(), old);
    assert_eq!(
        fs::read(views.join(stream::header_path(&h))).unwrap(),
        header_bytes
    );
    assert_eq!(recovered.source_cursor(), 1);
    let next = w3e_packet(
        &h,
        vec![w3e_effect(
            1,
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: body,
                    field: 40,
                    to: Value::Uint(9),
                    by: None,
                },
                rest: Rest::new(),
            }]),
        )],
    );
    actual.apply_bytes(&next).unwrap();
    recovered.push(1, &next).unwrap();
    recovered.flush().unwrap();
    let bytes = fs::read(dir.join("1")).unwrap();
    open.play(&bytes).unwrap();
    assert_eq!(open.state(), recovered.public_player().state());
    let mut fresh = PublicPlayer::start(h.stored(), &baseline).unwrap();
    fresh.play(&old).unwrap();
    fresh.play(&bytes).unwrap();
    assert_eq!(fresh.hash().unwrap(), open.hash().unwrap());
    assert_eq!(fs::read(dir.join("0")).unwrap(), old);
    let mut untouched = PublicPlayer::start(h.stored(), &baseline).unwrap();
    let before = untouched.hash().unwrap();
    let mut corrupted = object_map(&old).unwrap();
    corrupted.insert(7, Value::Bytes(vec![0; 32]));
    assert_eq!(
        untouched
            .play(&wire(Value::Map(corrupted)).unwrap())
            .unwrap_err()
            .name,
        "public-stream-record"
    );
    assert_eq!(untouched.hash().unwrap(), before);
    let mut corrupted = object_map(&old).unwrap();
    let mut context = read_context(&obj_bytes(&corrupted, 10).unwrap()).unwrap();
    context.insert(2, Value::Bytes(vec![0; 32]));
    corrupted.insert(10, Value::Bytes(wire(Value::Map(context)).unwrap()));
    assert_eq!(
        untouched
            .play(&wire(Value::Map(corrupted)).unwrap())
            .unwrap_err()
            .name,
        "public-stream-record"
    );
    assert_eq!(untouched.hash().unwrap(), before);
}

#[test]
fn w3e_complete_query_bytes_keep_nonzero_restored_baseline_and_untouched_node_versions() {
    let h = header();
    let d = scratch("w3e-query");
    let store = directoryd::directory::store::Memory::default();
    let mut actual = Replica::start(h.stored()).unwrap();
    let body = Id::new(Scope([60; 16]), 1).unwrap();
    let other = Id::new(Scope([60; 16]), 2).unwrap();
    let link = Id::new(Scope([60; 16]), 3).unwrap();
    actual
        .apply_bytes(&w3e_packet(
            &h,
            vec![
                w3e_create(&h, 0, body, h.zone, Audience::Everyone),
                w3e_create(&h, 1, other, h.zone, Audience::Everyone),
            ],
        ))
        .unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 1);
    // A public checkpoint is an observation baseline, with the same documented changed-at semantics as the
    // existing canonical restored replica: every live node starts at that baseline version, not a guessed past.
    let mut actual = Replica::restored(h.clone(), actual.tree().frozen(), actual.version());
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 1,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let compare = |public: &PublicPlayer, canonical: &Replica, ids: &[Id]| {
        for id in ids {
            for which in [1, 2, 3, 4, 6] {
                let q = w3e_query(which, id.to_value());
                assert_eq!(
                    public.query(&q).unwrap(),
                    canonical.query(&q).unwrap(),
                    "exact public query {which}"
                );
            }
        }
        for since in [0, 1, 2, 3, 4, 5] {
            let q = w3e_query(5, Value::Uint(since));
            assert_eq!(
                public.query(&q).unwrap(),
                canonical.query(&q).unwrap(),
                "exact change query since {since}"
            );
        }
    };
    compare(out.public_player(), &actual, &[h.zone, body, other]);
    let bytes = w3e_packet(
        &h,
        vec![w3e_effect(
            2,
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: set(body, 40, Value::Uint(7)),
                rest: Rest::new(),
            }]),
        )],
    );
    actual.apply_bytes(&bytes).unwrap();
    out.push(1, &bytes).unwrap();
    out.flush().unwrap();
    compare(out.public_player(), &actual, &[h.zone, body, other]);
    let Value::Map(root) = decode(
        &out.public_player()
            .query(&w3e_query(1, h.zone.to_value()))
            .unwrap(),
    )
    .unwrap()
    .value
    else {
        panic!("root")
    };
    assert_eq!(
        root[&10],
        Value::Uint(2),
        "an untouched root does not advance with the public version"
    );
    let bytes = w3e_packet(
        &h,
        vec![w3e_effect(
            3,
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Link {
                    link,
                    ty: Name::new("souls:near").unwrap(),
                    ends: [body, other],
                    owner: End::First,
                    audience: Audience::Everyone,
                },
                rest: Rest::new(),
            }]),
        )],
    );
    actual.apply_bytes(&bytes).unwrap();
    out.push(2, &bytes).unwrap();
    out.flush().unwrap();
    compare(out.public_player(), &actual, &[h.zone, body, other]);
    let bytes = w3e_packet(
        &h,
        vec![w3e_effect(
            4,
            other,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Remove { node: other },
                rest: Rest::new(),
            }]),
        )],
    );
    actual.apply_bytes(&bytes).unwrap();
    out.push(3, &bytes).unwrap();
    out.flush().unwrap();
    compare(out.public_player(), &actual, &[h.zone, body]);
    assert_eq!(
        out.public_player()
            .query(&w3e_query(1, other.to_value()))
            .unwrap_err()
            .name,
        "node-missing"
    );
}

#[test]
fn w3e_legacy_terminal_inside_source_part_keeps_exact_private_remainder() {
    let h = header();
    let d = scratch("w3e-legacy");
    let views = d.join("views");
    let initial = Replica::start(h.stored()).unwrap();
    let body = Id::new(Scope([61; 16]), 1).unwrap();
    let hidden = Id::new(Scope([62; 16]), 1).unwrap();
    let public = w3e_create(&h, 0, body, h.zone, Audience::Everyone);
    let private = w3e_create(&h, 1, hidden, h.zone, Audience::Of(hidden));
    let original = w3e_packet(&h, vec![public.clone(), private]);
    let mut legacy = Writer::create(&views, &h, &key(&h), (0, 0)).unwrap();
    legacy.frame(&frame(vec![public.to_value()])).unwrap();
    legacy.flush().unwrap();
    let old = fs::read(legacy.dir().join("0")).unwrap();
    let mut old_reader = Player::start(h.stored()).unwrap();
    old_reader.play(&old).unwrap();
    assert_eq!(old_reader.replica().version(), 1);
    let history = sim::log::Recovered {
        header: None,
        first: 0,
        start: 0,
        records: vec![original],
        end: 0,
        last_crc: 0,
        torn: None,
    };
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial,
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: Some(&history),
        },
        &store,
    )
    .unwrap();
    assert_eq!(out.source_cursor(), 1);
    assert_eq!(out.public_player().version(), 1);
    assert_eq!(out.canonical.version(), 2);
    assert_eq!(
        out.player.hash().unwrap(),
        digest(&project(&h, &old_reader.replica().tree().to_state()).unwrap()).unwrap()
    );
    out.flush().unwrap();
    assert_eq!(out.public_player().version(), 2);
    assert!(out.public_player().events().is_empty());
    assert_eq!(fs::read(legacy.dir().join("0")).unwrap(), old);
    let remainder = fs::read(out.generation_dir().join("0")).unwrap();
    let part = StreamPart::read(&remainder).unwrap();
    assert_eq!(part.entries, 0);
    assert_eq!(part.gaps, vec![(1, 1)]);
    drop(out);
    fs::remove_dir_all(&views).unwrap();
    let mut recovered = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: Replica::start(h.stored()).unwrap(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    assert_eq!(recovered.public_player().version(), 2);
    assert_eq!(fs::read(legacy.dir().join("0")).unwrap(), old);
    assert_eq!(
        fs::read(recovered.generation_dir().join("0")).unwrap(),
        remainder
    );
    recovered.flush().unwrap();
}

#[derive(Default)]
struct W3eFaultStore {
    inner: directoryd::directory::store::Memory,
    fail_head: std::cell::Cell<bool>,
    missing: std::cell::RefCell<Option<String>>,
    corrupt: std::cell::RefCell<Option<String>>,
}
impl ObjectStore for W3eFaultStore {
    fn get(&self, key: &str) -> R<Option<directoryd::directory::store::Object>> {
        if self.missing.borrow().as_deref() == Some(key) {
            return Ok(None);
        }
        let mut object = self.inner.get(key)?;
        if self.corrupt.borrow().as_deref() == Some(key)
            && let Some(o) = &mut object
        {
            o.bytes.push(0);
        }
        Ok(object)
    }
    fn put(&self, key: &str, bytes: &[u8], when: When) -> R<String> {
        if key.ends_with("/head") && self.fail_head.get() {
            return Err(fault(
                "store-unreachable",
                "injected publication interruption",
            ));
        }
        self.inner.put(key, bytes, when)
    }
    fn list(&self, prefix: &str) -> R<Vec<String>> {
        self.inner.list(prefix)
    }
}

#[test]
fn w3e_publication_interruptions_and_corrupt_or_missing_recovery_never_publish_false_ready() {
    let h = header();
    let d = scratch("w3e-atomic");
    let views = d.join("views");
    let store = W3eFaultStore::default();
    let actual = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let pointer = fs::read(out.dir.join(POINTER)).unwrap();
    let initial_head = store.get(&format!("{}head", out.prefix)).unwrap().unwrap();
    let body = Id::new(Scope([59; 16]), 1).unwrap();
    let bytes = w3e_packet(
        &h,
        vec![w3e_create(&h, 0, body, h.zone, Audience::Everyone)],
    );
    out.push(0, &bytes).unwrap();
    store.fail_head.set(true);
    assert_eq!(out.flush().unwrap_err().name, "store-unreachable");
    assert_eq!(fs::read(out.dir.join(POINTER)).unwrap(), pointer);
    assert!(!out.generation_dir().join("0").exists());
    assert_eq!(
        store.get(&format!("{}head", out.prefix)).unwrap().unwrap(),
        initial_head
    );
    drop(out);
    store.fail_head.set(false);
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    // The conditional head commits before local publication. An interrupted/mismatched local file is never
    // overwritten; a clean cold restore recovers exactly the committed bytes, including its source cursor.
    out.push(0, &bytes).unwrap();
    let dir = out.generation_dir();
    fs::write(dir.join("0"), b"unpublished interruption").unwrap();
    assert_eq!(out.flush().unwrap_err().name, "stream-immutable");
    assert_eq!(
        fs::read(dir.join("0")).unwrap(),
        b"unpublished interruption"
    );
    drop(out);
    fs::remove_dir_all(&views).unwrap();
    let out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    assert_eq!(out.public_player().version(), 1);
    assert_eq!(out.source_cursor(), 1);
    let valid = fs::read(dir.join("0")).unwrap();
    assert_ne!(valid, b"unpublished interruption");
    let prefix = out.prefix.clone();
    drop(out);
    fs::remove_dir_all(&views).unwrap();
    let head = object_map(&store.get(&format!("{prefix}head")).unwrap().unwrap().bytes).unwrap();
    let required = format!(
        "{prefix}objects/{}",
        replica::encode::to_hex(&obj_bytes(&head, 1).unwrap())
    );
    store.missing.replace(Some(required.clone()));
    let result = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    );
    assert!(matches!(
        result,
        Err(Refusal {
            name: "stream-recovery-missing",
            ..
        })
    ));
    assert!(!views.join(stream::dir(&h, &key(&h))).join(POINTER).exists());
    store.missing.replace(None);
    store.corrupt.replace(Some(required));
    let result = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual,
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    );
    assert!(matches!(
        result,
        Err(Refusal {
            name: "stream-recovery-hash",
            ..
        })
    ));
    assert!(!views.join(stream::dir(&h, &key(&h))).join(POINTER).exists());
}

#[test]
fn w3e_first_durable_mapping_timers_and_pending_slowdown_remain_authoritative() {
    let h = header();
    let d = scratch("w3e-time");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let body = Id::new(Scope([57; 16]), 1).unwrap();
    let timer = Id::new(Scope([57; 16]), 2).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, body, h.zone, Audience::Everyone),
            w3e_effect(
                2,
                body,
                Audience::Everyone,
                Body::Timers(vec![TimerRec::Set {
                    timer,
                    due: 10_000_000,
                    name: Name::new("souls:light").unwrap(),
                }]),
            ),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    for which in [1, 2, 3, 4, 6] {
        assert_eq!(
            out.public_player()
                .query(&w3e_query(which, body.to_value()))
                .unwrap(),
            actual.query(&w3e_query(which, body.to_value())).unwrap(),
            "complete query ABI {which}"
        );
    }
    assert_eq!(
        out.public_player()
            .query(&w3e_query(5, Value::Uint(0)))
            .unwrap(),
        actual.query(&w3e_query(5, Value::Uint(0))).unwrap()
    );
    let mut clear = w3e_effect(
        3,
        body,
        Audience::Everyone,
        Body::Timers(vec![TimerRec::Clear { timer }]),
    );
    clear.envelope.at = 5_000_000;
    let mut slow = w3e_effect(
        4,
        h.zone,
        Audience::Everyone,
        Body::Time(vec![TimeEffect::Mapping(
            Mapping::new(5_000_000, real + 5_000_000, 1, 2).unwrap(),
        )]),
    );
    slow.envelope.at = 5_000_000;
    let later = w3e_packet(&h, vec![clear, slow]);
    actual.apply_bytes(&later).unwrap();
    out.push(1, &later).unwrap();
    let previous = fs::read(out.dir.join(POINTER)).unwrap();
    out.idle(real + 6_000_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        1,
        "pending slowdown has not settled its stretch"
    );
    assert_eq!(
        fs::read(out.dir.join(POINTER)).unwrap(),
        previous,
        "pending visibility cannot publish old-mapping quiet time"
    );
    out.idle(real + 8_000_000).unwrap();
    assert_eq!(out.public_player().next(), 2);
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let pointer = Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap()).unwrap();
    assert_eq!(pointer.quiet_until, Some(6_500_000 - SETTLE_US));
    let mut reader = PublicPlayer::start(h.stored(), &out.baseline).unwrap();
    for n in 0..2 {
        reader
            .play(&fs::read(out.generation_dir().join(n.to_string())).unwrap())
            .unwrap();
    }
    assert_eq!(reader.state(), out.public_player().state());
}

#[test]
fn w3e_older_eligible_checkpoint_and_takeover_aware_original_source_bridge_legacy_terminal() {
    let h = header();
    let d = scratch("w3e-earlier");
    let views = d.join("views");
    let checkpoints = d.join("checkpoints");
    let mut actual = Replica::start(h.stored()).unwrap();
    let older = w3e_checkpoint(&checkpoints, &h, &mut actual, 0);
    let body = Id::new(Scope([55; 16]), 1).unwrap();
    let hidden = Id::new(Scope([56; 16]), 1).unwrap();
    let public = w3e_create(&h, 0, body, h.zone, Audience::Everyone);
    let original = w3e_packet(
        &h,
        vec![
            public.clone(),
            w3e_create(&h, 1, hidden, h.zone, Audience::Of(hidden)),
        ],
    );
    actual.apply_bytes(&original).unwrap();
    let newer = w3e_checkpoint(&checkpoints, &h, &mut actual, 1);
    let mut legacy = Writer::create(&views, &h, &key(&h), (0, 0)).unwrap();
    legacy.frame(&frame(vec![public.to_value()])).unwrap();
    legacy.flush().unwrap();
    let old = fs::read(legacy.dir().join("0")).unwrap();
    let history = sim::log::Recovered {
        header: None,
        first: 2,
        start: 0,
        records: Vec::new(),
        end: 0,
        last_crc: 0,
        torn: None,
    };
    let store = directoryd::directory::store::Memory::default();
    let takeover = replica::durability::Takeover {
        epoch: h.epoch,
        from: 0,
        machine: Name::new("fixture-authority").unwrap(),
        token: replica::durability::Token([7; 16]),
    };
    let successor = replica::durability::Takeover {
        epoch: h.epoch + 1,
        from: 1,
        machine: Name::new("fixture-successor").unwrap(),
        token: replica::durability::Token([8; 16]),
    };
    let authority = replica::directory::WorldRecord {
        lineage: h.lineage.0,
        zone: h.zone,
        takeovers: vec![takeover.clone(), successor.clone()],
        mark: Some(1),
        wake: None,
        build: h.build.clone(),
        writes: 2,
    };
    store
        .put(
            &replica::directory::WorldRecord::key(&h.lineage.0, h.zone),
            &authority.to_bytes().unwrap(),
            When::Absent,
        )
        .unwrap();
    let superseded = w3e_packet(
        &h,
        vec![w3e_effect(
            999,
            body,
            Audience::Everyone,
            Body::Changes(Vec::new()),
        )],
    );
    let piece = crate::shipping::Piece {
        header: h.stored().to_vec(),
        first: 0,
        records: vec![original, superseded],
    };
    let piece_key = replica::durability::part_key(&h.lineage.0, h.zone, &takeover, 0);
    store
        .put(&piece_key, &piece.to_bytes().unwrap(), When::Absent)
        .unwrap();
    let mut start = PublicStart {
        root: &views,
        header: &h,
        key: key(&h),
        initial: actual.frozen(),
        record: 1,
        checkpoint: Some(newer),
        text: None,
        names: None,
        clock_seed: None,
        history: Some(&history),
    };
    start.earlier_legacy_checkpoint(&checkpoints).unwrap();
    assert_eq!(start.record, 0);
    assert_eq!(start.initial.version(), 0);
    assert_eq!(start.checkpoint.as_ref().unwrap(), &older);
    assert_eq!(actual.version(), 2, "the engine's newest copy is untouched");
    // The engine's normal K5 writer retains only its newest two files. Captured public source bytes must survive
    // that pruning; no observer IO is allowed to depend on the earlier pathname after answers starts.
    let restored = sim::checkpoint::read_bytes(start.checkpoint.as_ref().unwrap()).unwrap();
    assert_eq!(
        capture_checkpoint(
            &checkpoints.join("ckpt-00000000000000000000"),
            &restored.root
        )
        .unwrap(),
        older
    );
    let selected_root = restored.root;
    let mut newest = sim::checkpoint::restore(&checkpoints).unwrap().unwrap();
    let mut writer = sim::checkpoint::Checkpoints::open(&checkpoints, 1, newest.blobs).unwrap();
    writer
        .take(&mut newest.tree, newest.root.version, 2, &[])
        .unwrap();
    writer.wait().unwrap();
    assert!(
        !checkpoints.join("ckpt-00000000000000000000").exists(),
        "normal pruning removed the captured source"
    );
    assert_eq!(
        capture_checkpoint(
            &checkpoints.join("ckpt-00000000000000000000"),
            &selected_root
        )
        .unwrap_err()
        .name,
        "stream-source-missing"
    );
    assert_eq!(
        sim::checkpoint::read_bytes(start.checkpoint.as_ref().unwrap())
            .unwrap()
            .root,
        selected_root
    );
    let next = w3e_packet(
        &h,
        vec![w3e_effect(
            2,
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: set(body, 40, Value::Uint(9)),
                rest: Rest::new(),
            }]),
        )],
    );
    let piece = crate::shipping::Piece {
        header: h.stored().to_vec(),
        first: 1,
        records: vec![next],
    };
    store
        .put(
            &replica::durability::part_key(&h.lineage.0, h.zone, &successor, 1),
            &piece.to_bytes().unwrap(),
            When::Absent,
        )
        .unwrap();
    let mut out = PublicWriter::open(start, &store).unwrap();
    assert_eq!(out.public_player().version(), 1);
    assert_eq!(out.source_cursor(), 1);
    out.bridge_to(2).unwrap();
    assert_eq!(out.source_cursor(), 2);
    out.flush().unwrap();
    assert_eq!(out.public_player().version(), 3);
    assert_eq!(fs::read(legacy.dir().join("0")).unwrap(), old);
}

#[test]
fn w3e_bootstrap_source_diagnostics_name_missing_changed_header_and_part() {
    let h = header();
    let d = scratch("w3e-source-stages");
    let views = d.join("views");
    let checkpoints = d.join("checkpoints");
    let mut actual = Replica::start(h.stored()).unwrap();
    let checkpoint = w3e_checkpoint(&checkpoints, &h, &mut actual, 0);
    let root = sim::checkpoint::read_bytes(&checkpoint).unwrap().root;
    let checkpoint_path = checkpoints.join("ckpt-00000000000000000000");
    let mut wrong = root.clone();
    wrong.record = 1;
    assert_eq!(
        capture_checkpoint(&checkpoint_path, &wrong)
            .unwrap_err()
            .name,
        "stream-source-changed"
    );
    fs::write(&checkpoint_path, b"damaged checkpoint").unwrap();
    let invalid = capture_checkpoint(&checkpoint_path, &root).unwrap_err();
    assert_eq!(invalid.name, "stream-source-invalid");
    assert!(
        invalid
            .detail
            .starts_with("selected checkpoint validation:")
    );
    fs::write(&checkpoint_path, &checkpoint).unwrap();
    let body = Id::new(Scope([57; 16]), 1).unwrap();
    let public = w3e_create(&h, 0, body, h.zone, Audience::Everyone);
    let mut legacy = Writer::create(&views, &h, &key(&h), (0, 0)).unwrap();
    legacy.frame(&frame(vec![public.to_value()])).unwrap();
    legacy.flush().unwrap();
    let select = || {
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(checkpoint.clone()),
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        }
        .earlier_legacy_checkpoint(&checkpoints)
    };
    let header_path = views.join(stream::header_path(&h));
    let header_bytes = fs::read(&header_path).unwrap();
    fs::remove_file(&header_path).unwrap();
    let missing = select().unwrap_err();
    assert_eq!(missing.name, "stream-source-missing");
    assert!(missing.detail.starts_with("legacy header bytes:"));
    fs::write(&header_path, b"damaged header").unwrap();
    let invalid = select().unwrap_err();
    assert_eq!(invalid.name, "stream-source-invalid");
    assert!(invalid.detail.starts_with("legacy header validation:"));
    fs::write(&header_path, header_bytes).unwrap();
    fs::write(legacy.dir().join("0"), b"damaged part").unwrap();
    let invalid = select().unwrap_err();
    assert_eq!(invalid.name, "stream-source-invalid");
    assert!(invalid.detail.starts_with("legacy part validation:"));
    fs::remove_file(legacy.dir().join("0")).unwrap();
    let missing = select().unwrap_err();
    assert_eq!(missing.name, "stream-source-missing");
    assert!(missing.detail.starts_with("legacy part bytes:"));
}

/// #3667: the public writer replays a recorded log entry by entry, reading its tree instead of building a whole state
/// per entry. Its public output (every part and text file, the baseline and the public state) is byte-identical to the
/// whole-state replay's (the code before the change, kept as the test's reference), on a log with a migration cut
/// inside a source part, several entries per part, transfers that leave, arrive, arrive again, return and settle, an
/// arrival from another zone and a private entry.
#[test]
fn replay_reads_the_tree_and_publishes_the_same_bytes_as_the_whole_state_path() {
    let reference = replay_output(true);
    let tree = replay_output(false);
    println!(
        "3667 replay output: whole state {} bytes, tree {} bytes, {}",
        reference.len(),
        tree.len(),
        if reference == tree {
            "equal"
        } else {
            "DIFFERENT"
        }
    );
    assert!(reference.len() > 1000, "the log published");
    assert!(reference == tree, "the tree-reading replay differs");
}

fn replay_output(whole_state: bool) -> Vec<u8> {
    use replica::effects::TransferRec;
    WHOLE_STATE.set(whole_state);
    let h = header();
    // Two tests replay it at once: each its own folder.
    let thread =
        format!("{:?}", std::thread::current().id()).replace(|c: char| !c.is_ascii_digit(), "");
    let d = scratch(&format!(
        "3667-replay-{whole_state}-{}-{thread}",
        COPY_PART.get()
    ));
    let views = d.join("views");
    let n = |s: u8| Id::new(Scope([0x90 + s; 16]), 1).unwrap();
    let (body, hidden, carrier, child, foreign) = (n(1), n(2), n(3), n(4), n(5));
    let (t1, t2, t3, t4) = (n(6), n(7), n(8), n(9));
    let everyone = Audience::Everyone;
    let destination = Pose {
        frame: Frame {
            node: h.zone,
            slot: None,
        },
        position: Vec3::new(5, 0, 5),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: h.zone,
            height: 0,
        },
    };
    let leave = |seq: u64, node: Id, transfer: Id| {
        w3e_effect(
            seq,
            node,
            everyone,
            Body::Transfer(TransferRec::Leave {
                transfer,
                node,
                lineage: h.lineage,
                zone: h.zone,
                pose: destination,
            }),
        )
    };
    let end = |seq: u64, rec: TransferRec| w3e_effect(seq, h.zone, everyone, Body::Transfer(rec));
    let change = |seq: u64, node: Id, audience: Audience, c: Change| {
        w3e_effect(
            seq,
            node,
            audience,
            Body::Changes(vec![ChangeRec {
                change: c,
                rest: Rest::new(),
            }]),
        )
    };
    let public = w3e_create(&h, 0, body, h.zone, everyone);
    // The legacy stream ends after entry 0, inside the first source part: the migration cut.
    let original = w3e_packet(
        &h,
        vec![
            public.clone(),
            w3e_create(&h, 1, hidden, h.zone, Audience::Of(hidden)),
            w3e_create(&h, 2, carrier, h.zone, everyone),
            w3e_create(&h, 3, child, carrier, everyone),
        ],
    );
    let mut legacy = Writer::create(&views, &h, &key(&h), (0, 0)).unwrap();
    legacy.frame(&frame(vec![public.to_value()])).unwrap();
    legacy.flush().unwrap();
    let history = sim::log::Recovered {
        header: None,
        first: 0,
        start: 0,
        records: vec![original],
        end: 0,
        last_crc: 0,
        torn: None,
    };
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: Replica::start(h.stored()).unwrap(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: Some(&history),
        },
        &store,
    )
    .unwrap();
    out.flush().unwrap();
    let mut source = Replica::start(h.stored()).unwrap();
    source.apply_bytes(&history.records[0]).unwrap();
    let foreign_create = match w3e_create(&h, 0, foreign, h.zone, everyone).body {
        Body::Changes(cs) => cs,
        _ => unreachable!(),
    };
    let log = vec![
        vec![
            leave(4, carrier, t1),
            change(5, body, everyone, set(body, 1, Value::Uint(7))),
        ],
        vec![end(
            6,
            TransferRec::Arrive {
                transfer: t1,
                carried: Vec::new(),
            },
        )],
        vec![end(
            7,
            TransferRec::Arrive {
                transfer: t1,
                carried: Vec::new(),
            },
        )],
        vec![
            leave(8, child, t2),
            // A return is written by the node the subtree left.
            w3e_effect(
                9,
                carrier,
                everyone,
                Body::Transfer(TransferRec::Return {
                    transfer: t2,
                    reason: Name::new("souls:returned").unwrap(),
                }),
            ),
        ],
        vec![leave(10, body, t3)],
        vec![end(11, TransferRec::Settle { transfer: t3 })],
        vec![end(
            12,
            TransferRec::Arrive {
                transfer: t4,
                carried: foreign_create,
            },
        )],
        vec![change(
            13,
            hidden,
            Audience::Of(hidden),
            set(hidden, 1, Value::Uint(3)),
        )],
    ];
    for (i, effects) in log.into_iter().enumerate() {
        let bytes = w3e_packet(&h, effects);
        source.apply_bytes(&bytes).unwrap();
        out.push(i as u64 + 1, &bytes).unwrap();
        out.flush().unwrap();
    }
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    all.extend(&out.baseline);
    all.extend(wire(out.public_player().state().clone()).unwrap());
    WHOLE_STATE.set(false);
    all
}

/// #3603: a still world costs no projection per idle, and a change the world makes by itself (a field set by the world,
/// no Soul's act) is never passed by the pointer's quiet time: it is published once its stretch settles, and the world
/// is said to be still again only after it. Before, idle projected the whole tree on every call (about 170 ms on full
/// Eden, every 20 ms), so a loaded writer fell behind the log and claimed quiet past what it had not read.
#[test]
fn a_still_world_is_not_projected_again_and_a_world_change_is_never_passed_by_quiet() {
    let h = header();
    let d = scratch("still-at");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let thing = Id::new(Scope([58; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let quiet = |out: &PublicWriter<_>| {
        Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap())
            .unwrap()
            .quiet_until
    };
    let projections = || tests::IDLE_PROJECTIONS.get();
    // Still: the cut has just published the world's state, so no idle projects it again; they only move the quiet
    // time on (C4).
    let before = projections();
    out.idle(real + 2_000_000).unwrap();
    out.idle(real + 3_000_000).unwrap();
    out.idle(real + 4_000_000).unwrap();
    assert_eq!(
        projections() - before,
        0,
        "no projection while nothing changes"
    );
    assert_eq!(quiet(&out), Some(4_000_000 - SETTLE_US));
    // The world sets a field on the thing by itself at 5 s: no Soul, no intent.
    let mut changed = w3e_effect(
        2,
        thing,
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node: thing,
                field: 40,
                to: Value::Uint(7),
                by: None,
            },
            rest: Rest::new(),
        }]),
    );
    changed.envelope.at = 5_000_000;
    let world = w3e_packet(&h, vec![changed]);
    actual.apply_bytes(&world).unwrap();
    out.push(1, &world).unwrap();
    // Before its stretch settles, quiet stays where it was: never past the change it has not published.
    out.idle(real + 5_100_000).unwrap();
    assert_eq!(quiet(&out), Some(4_000_000 - SETTLE_US));
    assert_eq!(out.public_player().next(), 1, "not yet cut");
    // Settled: the change is published, then the world is still again from there.
    out.idle(real + 7_000_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        2,
        "the world's change is a part"
    );
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let after = projections();
    out.idle(real + 8_000_000).unwrap();
    out.idle(real + 9_000_000).unwrap();
    assert_eq!(projections() - after, 0, "still again: no projection");
    assert_eq!(quiet(&out), Some(9_000_000 - SETTLE_US));
    let mut reader = PublicPlayer::start(h.stored(), &out.baseline).unwrap();
    for n in 0..2 {
        reader
            .play(&fs::read(out.generation_dir().join(n.to_string())).unwrap())
            .unwrap();
    }
    assert_eq!(reader.state(), out.public_player().state());
}

/// #6893: on a loaded machine the clock's records reach the stream later than SETTLE_US. Told how far the world has
/// handed its records (`reached`), an idle never cuts a stretch or says the world is still past that: a record late
/// for its half second goes into that half second's one part, never a second part with the same span, and the pointer
/// never called that time still before it. (Cut by the clock alone, as before, the stretch [5.0, 5.5) s was written at
/// 5.7 s and the record at 5.4 s made a second part for the same span.)
#[test]
fn a_stretch_waits_for_what_the_world_has_handed_and_no_two_parts_share_a_span() {
    let h = header();
    let d = scratch("handed-to");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let thing = Id::new(Scope([59; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let quiet = |out: &PublicWriter<_>| {
        Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap())
            .unwrap()
            .quiet_until
    };
    let set = |seq: u64, at: i64, to: u64| {
        let mut e = w3e_effect(
            seq,
            thing,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: thing,
                    field: 40,
                    to: Value::Uint(to),
                    by: None,
                },
                rest: Rest::new(),
            }]),
        );
        e.envelope.at = at;
        w3e_packet(&h, vec![e])
    };
    out.reached(4_000_000);
    out.idle(real + 4_200_000).unwrap();
    let still = quiet(&out);
    // A record at 5.0 s; the world has handed what it wrote up to 5.3 s, while the clock reads 5.7 s.
    let a = set(2, 5_000_000, 7);
    actual.apply_bytes(&a).unwrap();
    out.push(1, &a).unwrap();
    out.reached(5_300_000);
    out.idle(real + 5_700_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        1,
        "the half second is not cut before the world handed all of it"
    );
    assert_eq!(
        quiet(&out),
        still,
        "nor called still past what the world handed"
    );
    // Its last record, at 5.4 s, comes late; then the world has handed up to 6.0 s.
    let b = set(3, 5_400_000, 8);
    actual.apply_bytes(&b).unwrap();
    out.push(2, &b).unwrap();
    out.reached(6_000_000);
    out.idle(real + 6_200_000).unwrap();
    out.idle(real + 7_000_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        2,
        "one part for [5.0, 5.5) s, holding both records"
    );
    let spans: Vec<(i64, i64)> = (0..out.public_player().next())
        .map(|n| {
            let sp = StreamPart::read(&fs::read(out.generation_dir().join(n.to_string())).unwrap())
                .unwrap();
            (sp.from, sp.to)
        })
        .collect();
    assert!(
        spans.windows(2).all(|w| w[0].1 <= w[1].0),
        "no two parts share a span: {spans:?}"
    );
    let q = quiet(&out).expect("still again");
    assert!(
        q >= spans.last().unwrap().1 && q <= 6_000_000,
        "still from its part on, never past what was handed: {q}"
    );
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
}

/// #6893: a half second the world has handed all of is cut as soon as the stream is told so, not SETTLE_US of clock
/// later. Cut on the clock (`now - SETTLE_US`), a half second with no record after it waited ~100 ms more than one
/// cut by its next record, and that swing of a part's lag, on a page's 250 ms poll, gave parts 750 ms apart.
#[test]
fn a_half_second_handed_whole_is_cut_without_waiting_for_the_clock() {
    let h = header();
    let d = scratch("handed-cut");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let thing = Id::new(Scope([59; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let quiet = |out: &PublicWriter<_>| {
        Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap())
            .unwrap()
            .quiet_until
    };
    let set = |seq: u64, at: i64, to: u64| {
        let mut e = w3e_effect(
            seq,
            thing,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: thing,
                    field: 40,
                    to: Value::Uint(to),
                    by: None,
                },
                rest: Rest::new(),
            }]),
        );
        e.envelope.at = at;
        w3e_packet(&h, vec![e])
    };
    let a = set(2, 5_000_000, 7);
    actual.apply_bytes(&a).unwrap();
    out.push(1, &a).unwrap();
    // The world has handed up to 5.52 s; the clock reads 5.53 s, under SETTLE_US past the half second's end.
    out.reached(5_520_000);
    out.idle(real + 5_530_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        2,
        "the half second [5.0, 5.5) s is cut once the world has handed past its end"
    );
    assert!(
        quiet(&out).is_none_or(|q| q <= 5_520_000),
        "never called still past what was handed"
    );
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
}

/// #6893 review: a timer fires in the first tick at or after its due time and its entry keeps that time, so the tick at
/// 5.50 s writes an entry at 5.499 s. What the tick at 5.45 s said it handed ([`crate::answers::handed_after`]) must
/// not let the half second [5.0, 5.5) s be cut before that entry is in hand: it goes into its own half second's one
/// part. (Said as the tick's end, 5.50 s, the half second was cut first and the entry made a second part for its span.)
#[test]
fn a_timer_entry_of_the_next_tick_lands_in_its_own_half_seconds_part() {
    let h = header();
    let d = scratch("handed-timer");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let thing = Id::new(Scope([59; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let set = |seq: u64, at: i64, to: u64| {
        let mut e = w3e_effect(
            seq,
            thing,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: thing,
                    field: 40,
                    to: Value::Uint(to),
                    by: None,
                },
                rest: Rest::new(),
            }]),
        );
        e.envelope.at = at;
        w3e_packet(&h, vec![e])
    };
    use crate::answers::handed_after;
    const TICK: i64 = 50_000;
    let a = set(2, 5_000_000, 7);
    actual.apply_bytes(&a).unwrap();
    out.push(1, &a).unwrap();
    // The tick at 5.45 s, nothing in it: what it handed, with the clock a little into the next tick.
    out.reached(handed_after(5_450_000));
    out.idle(real + 5_450_000 + TICK + 5_000).unwrap();
    // The tick at 5.50 s: a timer due at 5.499 s fires in it, its entry at its due time.
    let b = set(3, 5_499_000, 8);
    actual.apply_bytes(&b).unwrap();
    out.push(2, &b).unwrap();
    out.reached(handed_after(5_500_000));
    out.idle(real + 5_500_000 + TICK + 5_000).unwrap();
    let spans: Vec<(i64, i64)> = (1..out.public_player().next())
        .map(|n| {
            let sp = StreamPart::read(&fs::read(out.generation_dir().join(n.to_string())).unwrap())
                .unwrap();
            (sp.from, sp.to)
        })
        .collect();
    assert_eq!(
        spans,
        vec![(5_000_000, 5_500_000)],
        "one part for [5.0, 5.5) s, the timer's entry in it"
    );
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
}

/// #6893 review: after a start the world has said nothing yet, and the log's catch-up records are queued. Until it
/// says how far it handed, an idle cuts nothing and calls nothing still past what the recovered stream holds, so a
/// half second whose records are still being caught up is not cut early (two parts for one span).
#[test]
fn after_a_restart_idle_stays_within_the_recovered_stream_until_the_world_says() {
    let h = header();
    let d = scratch("restart-reached");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let start = |actual: &Replica, record: u64, checkpoint| PublicStart {
        root: &views,
        header: &h,
        key: key(&h),
        initial: actual.frozen(),
        record,
        checkpoint,
        text: None,
        names: None,
        clock_seed: Some(mapping),
        history: None,
    };
    let mut out = PublicWriter::open(start(&actual, 0, Some(cp)), &store).unwrap();
    let thing = Id::new(Scope([61; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    drop(out);
    let cp = w3e_checkpoint(&d.join("cp-1"), &h, &mut actual, 1);
    let mut out = PublicWriter::open(start(&actual, 1, Some(cp)), &store).unwrap();
    out.reached_restored();
    let parts = out.public_player().next();
    let quiet = |out: &PublicWriter<_>| {
        Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap())
            .unwrap()
            .quiet_until
    };
    let still = quiet(&out);
    let set = |seq: u64, at: i64, to: u64| {
        let mut e = w3e_effect(
            seq,
            thing,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: thing,
                    field: 40,
                    to: Value::Uint(to),
                    by: None,
                },
                rest: Rest::new(),
            }]),
        );
        e.envelope.at = at;
        w3e_packet(&h, vec![e])
    };
    // Catch-up: the half second [5.0, 5.5) s, its first record taken, the rest still queued; the clock is at 5.7 s.
    let a = set(2, 5_000_000, 7);
    actual.apply_bytes(&a).unwrap();
    out.push(1, &a).unwrap();
    out.idle(real + 5_700_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        parts,
        "nothing cut before the world says how far it handed"
    );
    assert_eq!(quiet(&out), still, "nor called still");
    let b = set(3, 5_400_000, 8);
    actual.apply_bytes(&b).unwrap();
    out.push(2, &b).unwrap();
    out.reached(6_000_000);
    out.idle(real + 6_200_000).unwrap();
    assert_eq!(
        out.public_player().next(),
        parts + 1,
        "one part for the half second, both records in it"
    );
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
}

/// #3822: parts played deferred (no digest worked out each) make the same state as parts played checked, and one
/// `verify` refuses a deferred run whose state is not the one the newest part claims.
#[test]
fn i3822_deferred_parts_make_the_checked_state_and_a_wrong_one_is_refused_once_verified() {
    let h = header();
    let d = scratch("i3822-deferred");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let mut actual = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            names: None,
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let body = Id::new(Scope([72; 16]), 1).unwrap();
    let mut packets = vec![w3e_packet(
        &h,
        vec![w3e_create(&h, 0, body, h.zone, Audience::Everyone)],
    )];
    for n in 1..6u64 {
        packets.push(w3e_packet(
            &h,
            vec![w3e_effect(
                n,
                body,
                Audience::Everyone,
                Body::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node: body,
                        field: 40,
                        to: Value::Uint(n),
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
            )],
        ));
    }
    for (n, p) in packets.iter().enumerate() {
        actual.apply_bytes(p).unwrap();
        out.push(n as u64, p).unwrap();
        out.flush().unwrap();
    }
    let baseline = out.baseline.clone();
    let dir = out.generation_dir();
    let parts: Vec<Vec<u8>> = (0..packets.len())
        .map(|n| fs::read(dir.join(n.to_string())).unwrap())
        .collect();
    let mut checked = PublicPlayer::start(h.stored(), &baseline).unwrap();
    let mut deferred = PublicPlayer::start(h.stored(), &baseline).unwrap();
    for p in &parts {
        checked.play(p).unwrap();
    }
    for p in &parts[..parts.len() - 1] {
        deferred.play_deferred(p).unwrap();
    }
    deferred.verify().unwrap();
    // The newest part played checked after deferred ones works the digest out from the state too.
    deferred.play(&parts[parts.len() - 1]).unwrap();
    assert_eq!(deferred.state(), checked.state());
    assert_eq!(deferred.hash().unwrap(), checked.hash().unwrap());
    assert_eq!(
        deferred
            .query(
                &wire(Value::Map(BTreeMap::from([
                    (1, Value::Uint(5)),
                    (2, Value::Uint(0))
                ])))
                .unwrap()
            )
            .unwrap(),
        checked
            .query(
                &wire(Value::Map(BTreeMap::from([
                    (1, Value::Uint(5)),
                    (2, Value::Uint(0))
                ])))
                .unwrap()
            )
            .unwrap()
    );
    // A part whose delta does not make the state its digest claims: played deferred it is taken, and refused at verify.
    // The delta, version and effects stay as written (a valid stream record); only the claimed result digest, in the
    // context (4) and the part's hash (7) alike, is not the state's.
    let last = parts.len() - 1;
    let mut corrupted = object_map(&parts[last]).unwrap();
    let mut context = read_context(&obj_bytes(&corrupted, 10).unwrap()).unwrap();
    let Some(Value::Bytes(claimed)) = context.get(&4).cloned() else {
        panic!("a part's context holds its result digest")
    };
    assert_eq!(claimed.len(), 32);
    let wrong_digest = Value::Bytes(claimed.iter().map(|b| !b).collect());
    context.insert(4, wrong_digest.clone());
    corrupted.insert(7, wrong_digest);
    corrupted.insert(10, Value::Bytes(wire(Value::Map(context)).unwrap()));
    let corrupted = wire(Value::Map(corrupted)).unwrap();
    let mut wrong = PublicPlayer::start(h.stored(), &baseline).unwrap();
    for p in &parts[..last] {
        wrong.play_deferred(p).unwrap();
    }
    wrong.play_deferred(&corrupted).unwrap();
    assert_eq!(wrong.verify().unwrap_err().name, "stream-digest");
    assert_eq!(
        wrong.verify().unwrap_err().name,
        "stream-digest",
        "a refused state stays refused"
    );
    // Played checked, the same part is refused at once.
    let mut strict = PublicPlayer::start(h.stored(), &baseline).unwrap();
    for p in &parts[..last] {
        strict.play(p).unwrap();
    }
    assert_eq!(
        strict.play(&corrupted).unwrap_err().name,
        "public-stream-record"
    );
}

/// #3825: a run of `records` records, one part each, generations of 3 parts, with the writer reopened from the Store
/// after each record listed in `restarts`. Returns every generation's files, the pointer's generation fields and the
/// generations named in the order they began.
#[allow(clippy::type_complexity)]
fn i3825_run(tag: &str, records: u64, restarts: &[u64], grace: Duration) -> I3825Run {
    let h = header();
    let d = scratch(&format!("i3825-{tag}"));
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let open = || {
        let mut w = PublicWriter::open(
            PublicStart {
                names: None,
                root: &views,
                header: &h,
                key: key(&h),
                initial: Replica::start(h.stored()).unwrap(),
                record: 0,
                checkpoint: None,
                text: None,
                clock_seed: None,
                history: None,
            },
            &store,
        )
        .unwrap();
        w.generation_parts = 3;
        w.prune_grace = grace;
        w
    };
    let body = Id::new(Scope([72; 16]), 1).unwrap();
    let mut out = open();
    let mut began = vec![replica::encode::to_hex(&replica::ids::sha256(
        &out.baseline,
    ))];
    for r in 0..records {
        let effect = if r == 0 {
            w3e_create(&h, 0, body, h.zone, Audience::Everyone)
        } else {
            w3e_effect(
                r,
                body,
                Audience::Everyone,
                Body::Changes(vec![ChangeRec {
                    change: set(body, 40, Value::Uint(r)),
                    rest: Rest::new(),
                }]),
            )
        };
        out.push(r, &w3e_packet(&h, vec![effect])).unwrap();
        out.flush().unwrap();
        let g = replica::encode::to_hex(&replica::ids::sha256(&out.baseline));
        if began.last() != Some(&g) {
            began.push(g);
        }
        if restarts.contains(&r) {
            drop(out);
            out = open();
        }
    }
    let mut gens = BTreeMap::new();
    for e in fs::read_dir(views.join(stream::dir(&h, &key(&h))).join("g")).unwrap() {
        let e = e.unwrap();
        gens.insert(e.file_name().into_string().unwrap(), files(&e.path()));
    }
    let pointer =
        object_map(&fs::read(views.join(stream::dir(&h, &key(&h))).join(POINTER)).unwrap())
            .unwrap()
            .into_iter()
            .filter(|(k, _)| [1, 8, 9, 10].contains(k))
            .collect();
    // #3833: what a restart reads, and the state the writer ends at.
    let mut chain = 0;
    let mut at = obj_bytes(
        &object_map(
            &out.store
                .get(&format!("{}head", out.prefix))
                .unwrap()
                .unwrap()
                .bytes,
        )
        .unwrap(),
        1,
    )
    .unwrap();
    while !at.is_empty() {
        chain += 1;
        at = obj_bytes(&object_map(&out.get(&at).unwrap()).unwrap(), 2).unwrap();
    }
    let end = I3825End {
        chain,
        objects: out
            .store
            .list(&format!("{}objects/", out.prefix))
            .unwrap()
            .len(),
        state: out.canonical.tree().state_hashes_whole().unwrap(),
        changed: out.canonical.changed_at().clone(),
        public: out.player.hash().unwrap(),
    };
    I3825Run {
        gens,
        pointer,
        began,
        end,
    }
}
/// #3833: how long the recovery chain a restart reads is, how many recovery objects are kept, and the canonical and
/// public state the writer ends at.
#[derive(Debug, PartialEq)]
struct I3825End {
    chain: usize,
    objects: usize,
    state: Vec<(Audience, replica::ids::Hash)>,
    changed: BTreeMap<Id, u64>,
    public: Vec<u8>,
}
struct I3825Run {
    gens: BTreeMap<String, Vec<(String, Vec<u8>)>>,
    pointer: BTreeMap<u64, Value>,
    began: Vec<String>,
    end: I3825End,
}

/// #3825 A1, A3, A4: the public writer closes a generation every 3 parts and starts the next from a baseline of the
/// public state then, naming the old one and its end in the pointer; a viewer that played the old generation to its
/// end holds the state the new baseline holds (the same digest), and plays on from it with no gap. Generations before
/// the previous one are pruned after the grace, never the previous one. A writer reopened from the Store after every
/// record, across each rollover, writes the same bytes and pointer as one never stopped.
#[test]
fn i3825_generations_roll_over_prune_after_the_grace_and_restart_with_the_same_bytes() {
    let I3825Run {
        gens,
        pointer,
        began,
        end,
    } = i3825_run("straight", 11, &[], Duration::from_secs(3600));
    // 11 parts: generations of 3, 3, 3 and 2 parts.
    assert_eq!(began.len(), 4, "a new generation every 3 parts");
    assert_eq!(gens.len(), 4, "nothing pruned inside the grace");
    for (i, g) in began.iter().enumerate() {
        let names: Vec<&str> = gens[g].iter().map(|(n, _)| n.as_str()).collect();
        let parts = if i == 3 { 2 } else { 3 };
        let mut want = vec!["baseline".to_owned(), "baseline.text".to_owned()];
        for n in 0..parts {
            want.push(n.to_string());
            want.push(format!("{n}.text"));
        }
        want.sort();
        assert_eq!(
            names, want,
            "generation {i} holds its baseline and its parts"
        );
    }
    // The pointer names the newest generation, its newest part, and the handoff from the one before.
    let hex = |v: &Value| match v {
        Value::Bytes(b) => replica::encode::to_hex(b),
        _ => panic!("bytes"),
    };
    assert_eq!(hex(&pointer[&8]), began[3]);
    assert_eq!(hex(&pointer[&10]), began[2]);
    assert_eq!(pointer[&1], Value::Uint(1));
    let Value::Array(handoff) = &pointer[&9] else {
        panic!("a handoff")
    };
    assert_eq!(
        handoff[1],
        Value::Uint(3),
        "the old generation ends after its 3 parts"
    );
    // A live viewer crosses every generation: it drains the old one, its version and digest are the handoff's, and
    // the new baseline's digest is the same; it then plays the new generation's parts from there.
    let h = header();
    let bytes = |g: &str, n: &str| {
        gens[g]
            .iter()
            .find(|(name, _)| name == n)
            .unwrap()
            .1
            .clone()
    };
    let mut live = PublicPlayer::start(h.stored(), &bytes(&began[0], "baseline")).unwrap();
    for (i, g) in began.iter().enumerate() {
        if i > 0 {
            let next = PublicPlayer::start(h.stored(), &bytes(g, "baseline")).unwrap();
            assert_eq!(
                next.hash().unwrap(),
                live.hash().unwrap(),
                "no gap at generation {i}"
            );
            assert_eq!(next.version(), live.version());
            assert_eq!(next.record(), live.record());
            // A live viewer goes on without the new baseline; a wrong digest is refused.
            let id = replica::encode::from_hex(g).unwrap();
            let digest = live.hash().unwrap();
            assert_eq!(
                live.cross(&id, &[0; 32]).unwrap_err().name,
                "stream-handoff-state"
            );
            live.cross(&id, &digest).unwrap();
        }
        let parts = if i == 3 { 2 } else { 3 };
        for n in 0..parts {
            live.play(&bytes(g, &n.to_string())).unwrap();
        }
    }
    assert_eq!(
        handoff[0],
        Value::Uint(
            PublicPlayer::start(h.stored(), &bytes(&began[3], "baseline"))
                .unwrap()
                .version()
        )
    );
    // A writer reopened from the Store after every record, rollovers included, writes the same files and pointer.
    // #3833 A1: each restart reads only the newest generation's chain (its seed and at most 3 parts), and ends at the
    // same canonical state, node versions and public digest as the writer never stopped.
    let again = i3825_run(
        "restarted",
        11,
        &(0..11).collect::<Vec<_>>(),
        Duration::from_secs(3600),
    );
    assert_eq!(again.began, began);
    assert_eq!(again.gens, gens, "a restart publishes the same bytes");
    assert_eq!(again.pointer, pointer);
    assert_eq!(again.end, end, "the same state and the same recovery store");
    assert_eq!(
        end.chain, 3,
        "the chain is cut at the rollover: the seed's manifest and 2 parts"
    );
    // Restarts at a rollover only, each generation's first record.
    let at_rollovers = i3825_run("at-rollovers", 11, &[2, 5, 8], Duration::from_secs(3600));
    assert_eq!(at_rollovers.gens, gens);
    assert_eq!(at_rollovers.end, end);
    // With no grace, only the current and the previous generation stay, on the disk and in the recovery store
    // (#3833 A2); a writer reopened from what is left goes on with the same bytes.
    let pruned_run = i3825_run("pruned", 11, &[10], Duration::ZERO);
    let pruned = pruned_run.gens;
    let kept = again_objects_bound();
    assert!(
        pruned_run.end.objects < end.objects && pruned_run.end.objects <= kept,
        "old generations' recovery objects are deleted: {} kept of {}",
        pruned_run.end.objects,
        end.objects
    );
    assert_eq!(
        pruned.keys().collect::<Vec<_>>(),
        {
            let mut kept = vec![&began[2], &began[3]];
            kept.sort();
            kept
        },
        "the previous generation is kept, older ones pruned"
    );
    assert_eq!(pruned[&began[3]], gens[&began[3]]);
}
/// The most recovery objects two generations of 3 parts keep (#3833): per generation, a record, a seed, its manifest
/// and words, and per part a manifest, a chunk, the part and its words; and the head.
fn again_objects_bound() -> usize {
    2 * (4 + 3 * 4) + 1
}

// ---- #3948: what a closed container holds stays out of the public stream ----------------------------------------

/// The fixture header's crate kind is closed (to its creator alone).
fn i3948_closed(h: &Header) -> Closed {
    let entry = replica::rules::json::parse(
        r#"{"closed": {"audience": {"rule": "creator"}, "fields": []}}"#,
    )
    .unwrap();
    Closed::of(&[(
        replica::world_model::plain(h.kinds[5].as_str()).to_owned(),
        entry,
    )])
}
fn i3948_create(h: &Header, seq: u64, node: Id, parent: Id, kind: usize) -> Effect {
    let mut e = w3e_create(h, seq, node, parent, Audience::Everyone);
    if let Body::Changes(cs) = &mut e.body
        && let Change::Create { kind: k, .. } = &mut cs[0].change
    {
        *k = h.kinds[kind].clone();
    }
    e
}
/// A thing moved to `to` by a Soul, as the gateway moves one: a leave and an arrive in one part.
fn i3948_move(h: &Header, seq: u64, node: Id, to: Id, transfer: Id) -> Vec<Effect> {
    let pose = Pose {
        frame: Frame {
            node: to,
            slot: None,
        },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: to,
            height: 0,
        },
    };
    let soul = Id::new(Scope([0x5a; 16]), 1).unwrap();
    let mut leave = w3e_effect(
        seq,
        node,
        Audience::Everyone,
        Body::Transfer(replica::effects::TransferRec::Leave {
            transfer,
            node,
            lineage: h.lineage,
            zone: h.zone,
            pose,
        }),
    );
    leave.envelope.actor = Actor::Soul(soul);
    let mut arrive = w3e_effect(
        seq + 1,
        to,
        Audience::Everyone,
        Body::Transfer(replica::effects::TransferRec::Arrive {
            transfer,
            carried: Vec::new(),
        }),
    );
    arrive.envelope.actor = Actor::Soul(soul);
    vec![leave, arrive]
}
fn i3948_set(seq: u64, node: Id, to: u64) -> Effect {
    w3e_effect(
        seq,
        node,
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: set(node, 40, Value::Uint(to)),
            rest: Rest::new(),
        }]),
    )
}
/// Whether `bytes` hold `id` as a record names it.
fn i3948_names(bytes: &[u8], id: Id) -> bool {
    let pat = encode(&id.to_value()).unwrap();
    let has = |b: &[u8]| b.windows(pat.len()).any(|w| w == pat);
    // A part's context (10) may travel packed: it is searched unpacked as well.
    let context = object_map(bytes)
        .and_then(|p| obj_bytes(&p, 10))
        .and_then(|c| read_context(&c));
    has(bytes) || context.is_ok_and(|c| has(&wire(Value::Map(c)).unwrap()))
}
/// Whether a public player's node rows name node `id`.
fn i3948_holds(p: &PublicPlayer, id: Id) -> bool {
    let Value::Map(m) = p.state() else {
        unreachable!("a public state is a map")
    };
    i3948_names(&encode(&m[&2]).unwrap(), id)
}

#[test]
/// #3948 A1, A3: a thing in the closed crate is in no public state, no baseline and no entry while it is in it: hidden
/// in the world as built, touched while hidden, taken out (then public), put back (out again), and for a viewer that
/// joins on the next generation; a restart recovers the same stream.
fn i3948_a_closed_containers_contents_stay_out_of_the_public_stream_until_taken_out() {
    let h = header();
    let d = scratch("i3948-hidden");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let id = |n| Id::new(Scope([0x39; 16]), n).unwrap();
    let (crate_, hidden, beside) = (id(1), id(2), id(3));
    // The world as built: the crate, a thing in it and a thing beside it.
    let mut actual = Replica::start(h.stored()).unwrap();
    let built = w3e_packet(
        &h,
        vec![
            i3948_create(&h, 0, crate_, h.zone, 5),
            i3948_create(&h, 1, hidden, crate_, 3),
            i3948_create(&h, 2, beside, h.zone, 3),
        ],
    );
    actual.apply_bytes(&built).unwrap();
    let open = |initial: Replica| {
        let mut w = PublicWriter::open_hiding(
            PublicStart {
                root: &views,
                header: &h,
                key: key(&h),
                initial,
                record: 0,
                checkpoint: None,
                text: None,
                names: None,
                clock_seed: None,
                history: None,
            },
            &store,
            i3948_closed(&h),
        )
        .unwrap();
        w.generation_parts = 4;
        w
    };
    let initial = actual.frozen();
    let mut out = open(actual.frozen());
    let baseline = out.baseline.clone();
    assert!(
        !i3948_names(&baseline, hidden),
        "hidden at start: not in the baseline"
    );
    assert!(i3948_names(&baseline, beside) && i3948_names(&baseline, crate_));
    let header_bytes = fs::read(views.join(stream::header_path(&h))).unwrap();
    let mut viewer = PublicPlayer::start(&header_bytes, &baseline).unwrap();
    assert!(!i3948_holds(&viewer, hidden) && i3948_holds(&viewer, beside));
    let gen0 = out.generation_dir();
    // Record `record` pushed and cut; part `number` of the first generation as written, if it was.
    let mut part = |out: &mut PublicWriter<_>, record: u64, number: u64, effects: Vec<Effect>| {
        let p = w3e_packet(&h, effects);
        actual.apply_bytes(&p).unwrap();
        out.push(record, &p).unwrap();
        out.flush().unwrap();
        fs::read(gen0.join(number.to_string())).ok()
    };
    // Touched while hidden: its entry is not published and its row never appears; the other thing's are.
    let p0 = part(
        &mut out,
        0,
        0,
        vec![i3948_set(3, beside, 7), i3948_set(4, hidden, 8)],
    )
    .unwrap();
    viewer.play(&p0).unwrap();
    assert!(
        !i3948_names(&p0, hidden),
        "a hidden thing touched: its id in no byte of the part"
    );
    assert!(i3948_names(&p0, beside));
    assert!(!i3948_holds(&viewer, hidden));
    // Taken out: public from then on.
    let x1 = Id::new(Scope([0x3a; 16]), 1).unwrap();
    let p1 = part(&mut out, 1, 1, i3948_move(&h, 5, hidden, h.zone, x1)).unwrap();
    viewer.play(&p1).unwrap();
    assert!(
        i3948_holds(&viewer, hidden),
        "revealed: the thing is in the public state"
    );
    let entries = Part::read(&StreamPart::read(&p1).unwrap().part).unwrap();
    assert_eq!(
        entries.effects.len(),
        2,
        "the take-out's leave and arrive are published"
    );
    // Put back: out of the state, and the hide's entries are not published.
    let x2 = Id::new(Scope([0x3a; 16]), 2).unwrap();
    let p2 = part(&mut out, 2, 2, i3948_move(&h, 7, hidden, crate_, x2)).unwrap();
    viewer.play(&p2).unwrap();
    assert!(
        !i3948_holds(&viewer, hidden),
        "hidden again: out of the public state"
    );
    let entries = StreamPart::read(&p2).unwrap().part;
    assert!(
        !i3948_names(&entries, hidden) && !i3948_names(&entries, x2),
        "the hide's entries are not published"
    );
    assert_eq!(Part::read(&entries).unwrap().effects.len(), 0);
    // Touched again while hidden: nothing public happened, so no part is written.
    assert_eq!(part(&mut out, 3, 3, vec![i3948_set(9, hidden, 9)]), None);
    assert_eq!(out.player.next(), 3);
    // The other thing touched: the generation then closes (4 parts). A viewer joining now starts from a baseline
    // without the hidden thing, and a live viewer crosses over.
    let p3 = part(&mut out, 4, 3, vec![i3948_set(10, beside, 9)]).unwrap();
    viewer.play(&p3).unwrap();
    assert!(!i3948_names(&p3, hidden));
    assert_ne!(
        out.generation_dir(),
        gen0,
        "the next generation has started"
    );
    let late = fs::read(out.generation_dir().join("baseline")).unwrap();
    assert!(
        !i3948_names(&late, hidden),
        "a late viewer's baseline does not hold the hidden thing"
    );
    let joiner = PublicPlayer::start(&header_bytes, &late).unwrap();
    assert!(!i3948_holds(&joiner, hidden) && i3948_holds(&joiner, beside));
    assert_eq!(joiner.hash().unwrap(), viewer.hash().unwrap());
    let pointer = object_map(&fs::read(out.dir.join(POINTER)).unwrap()).unwrap();
    assert!(
        pointer.contains_key(&9) && pointer.contains_key(&10),
        "with a hand-off"
    );
    // A restart recovers the stream from its store, the thing still out of it.
    let state = out.player.state().clone();
    drop(out);
    let again = open(initial);
    assert_eq!(again.player.state(), &state);
    assert!(again.hides && !i3948_holds(&again.player, hidden));
}

#[test]
/// #7471: what a thing in a closed container holds is kept out with it. A holder with a thing in hand goes into the
/// crate: an entry about the held thing is not published, as the holder's is not. Taken out again, with what it holds,
/// entries about the held thing are published as usual.
fn i7471_what_a_hidden_thing_holds_stays_out_of_the_public_stream() {
    let h = header();
    let d = scratch("i7471-held");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let id = |n| Id::new(Scope([0x74; 16]), n).unwrap();
    let (crate_, holder, held) = (id(1), id(2), id(3));
    let mut actual = Replica::start(h.stored()).unwrap();
    let built = w3e_packet(
        &h,
        vec![
            i3948_create(&h, 0, crate_, h.zone, 5),
            i3948_create(&h, 1, holder, h.zone, 3),
            i3948_create(&h, 2, held, holder, 3),
        ],
    );
    actual.apply_bytes(&built).unwrap();
    let mut out = PublicWriter::open_hiding(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
        i3948_closed(&h),
    )
    .unwrap();
    out.generation_parts = 16;
    let gen0 = out.generation_dir();
    let mut part = |out: &mut PublicWriter<_>, record: u64, number: u64, effects: Vec<Effect>| {
        let p = w3e_packet(&h, effects);
        actual.apply_bytes(&p).unwrap();
        out.push(record, &p).unwrap();
        out.flush().unwrap();
        fs::read(gen0.join(number.to_string())).ok()
    };
    // A part's entries, not its rows (which may name what leaves the public state).
    let entries = |b: &[u8]| StreamPart::read(b).unwrap().part;
    // In the open: the held thing's entry is published.
    let p0 = part(&mut out, 0, 0, vec![i3948_set(3, held, 1)]).unwrap();
    assert!(i3948_names(&entries(&p0), held), "in the open, published");
    // The holder goes into the crate, the thing in its hand.
    let x1 = Id::new(Scope([0x75; 16]), 1).unwrap();
    let p1 = part(&mut out, 1, 1, i3948_move(&h, 4, holder, crate_, x1));
    assert!(p1.is_none_or(|b| {
        let e = entries(&b);
        !i3948_names(&e, holder) && !i3948_names(&e, held)
    }));
    assert!(!i3948_holds(&out.player, holder) && !i3948_holds(&out.player, held));
    // An entry about the held thing while hidden: not published.
    let n = out.player.next();
    let p2 = part(&mut out, 2, n, vec![i3948_set(6, held, 2)]);
    assert!(
        p2.is_none_or(|b| !i3948_names(&entries(&b), held)),
        "what a hidden thing holds is kept out with it"
    );
    // A take-out whose arrive is refused: back in the crate, so what it holds stays out.
    let x3 = Id::new(Scope([0x75; 16]), 3).unwrap();
    let mut out_and_back = i3948_move(&h, 7, holder, h.zone, x3);
    out_and_back.truncate(1);
    let mut back = w3e_effect(
        8,
        crate_,
        Audience::Everyone,
        Body::Transfer(replica::effects::TransferRec::Return {
            transfer: x3,
            reason: replica::encode::Name::new("souls:refused").unwrap(),
        }),
    );
    back.envelope.actor = Actor::World;
    out_and_back.push(back);
    let n = out.player.next();
    part(&mut out, 3, n, out_and_back);
    assert!(
        !i3948_holds(&out.player, holder) && !i3948_holds(&out.player, held),
        "back in the crate"
    );
    let n = out.player.next();
    let p3 = part(&mut out, 4, n, vec![i3948_set(9, held, 4)]);
    assert!(
        p3.is_none_or(|b| !i3948_names(&entries(&b), held)),
        "a refused take-out stays private"
    );
    // Out again, with what it holds: public from then on.
    let x2 = Id::new(Scope([0x75; 16]), 2).unwrap();
    let n = out.player.next();
    part(&mut out, 5, n, i3948_move(&h, 10, holder, h.zone, x2)).unwrap();
    assert!(i3948_holds(&out.player, holder) && i3948_holds(&out.player, held));
    let n = out.player.next();
    let p4 = part(&mut out, 6, n, vec![i3948_set(12, held, 3)]).unwrap();
    assert!(i3948_names(&entries(&p4), held), "out again, published");
}

/// #3948 with #4192's cuts by rows: a thing put into a closed container in the same cut as a public change leaves the
/// public state (the cut is whole), and taken out with one comes back; the stream's state is always the source's
/// public projection with closed contents left out.
#[test]
fn i3948_a_hide_beside_a_public_change_still_leaves_the_public_state() {
    let h = header();
    let d = scratch("i3948-hide-rows");
    let store = directoryd::directory::store::Memory::default();
    let id = |n| Id::new(Scope([0x3b; 16]), n).unwrap();
    let (crate_, thing, beside) = (id(1), id(2), id(3));
    let mut actual = Replica::start(h.stored()).unwrap();
    let built = w3e_packet(
        &h,
        vec![
            i3948_create(&h, 0, crate_, h.zone, 5),
            i3948_create(&h, 1, thing, h.zone, 3),
            i3948_create(&h, 2, beside, h.zone, 3),
        ],
    );
    actual.apply_bytes(&built).unwrap();
    let mut out = PublicWriter::open_hiding(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
        i3948_closed(&h),
    )
    .unwrap();
    assert!(i3948_holds(&out.player, thing));
    let (x1, x2) = (id(8), id(9));
    // The writer's first cut is whole whatever it holds: a public change first.
    let warm = vec![i3948_set(3, beside, 6)];
    let mut hide = i3948_move(&h, 4, thing, crate_, x1);
    hide.push(i3948_set(6, beside, 7));
    let mut take = i3948_move(&h, 7, thing, h.zone, x2);
    take.push(i3948_set(9, beside, 8));
    for (record, effects, held) in [(0, warm, true), (1, hide, false), (2, take, true)] {
        let p = w3e_packet(&h, effects);
        actual.apply_bytes(&p).unwrap();
        out.push(record, &p).unwrap();
        out.flush().unwrap();
        assert_eq!(i3948_holds(&out.player, thing), held);
        assert_eq!(
            out.player.state(),
            &shown(&h, Some(&i3948_closed(&h)), actual.tree()).unwrap()
        );
    }
}

#[test]
/// #3948: a stream begun before keeps what closed containers hold until its next generation, which starts without
/// it and with no hand-off (a viewer starts again from its baseline); a restart recovers it.
fn i3948_a_stream_begun_before_drops_closed_contents_at_its_next_generation() {
    let h = header();
    let d = scratch("i3948-switch");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let id = |n| Id::new(Scope([0x39; 16]), n).unwrap();
    let (crate_, hidden) = (id(1), id(2));
    let mut actual = Replica::start(h.stored()).unwrap();
    let built = w3e_packet(
        &h,
        vec![
            i3948_create(&h, 0, crate_, h.zone, 5),
            i3948_create(&h, 1, hidden, crate_, 3),
        ],
    );
    actual.apply_bytes(&built).unwrap();
    let initial = actual.frozen();
    let start = |initial: Replica| PublicStart {
        root: &views,
        header: &h,
        key: key(&h),
        initial,
        record: 0,
        checkpoint: None,
        text: None,
        names: None,
        clock_seed: None,
        history: None,
    };
    // As a writer before #3948 ran: the thing is in its baseline and its generation keeps it.
    let mut out = PublicWriter::open(start(actual.frozen()), &store).unwrap();
    out.closed_kinds = i3948_closed(&h);
    out.inside = Inside::new(&out.closed_kinds);
    out.inside.seed(actual.tree());
    out.hides = false;
    out.generation_parts = 1;
    assert!(i3948_names(&out.baseline, hidden));
    let gen0 = out.generation_dir();
    let p = w3e_packet(&h, vec![i3948_set(2, hidden, 1)]);
    actual.apply_bytes(&p).unwrap();
    out.push(0, &p).unwrap();
    out.flush().unwrap();
    assert!(
        i3948_names(&fs::read(gen0.join("0")).unwrap(), hidden),
        "the old generation keeps it"
    );
    assert_ne!(out.generation_dir(), gen0, "rolled over");
    assert!(out.hides);
    let late = fs::read(out.generation_dir().join("baseline")).unwrap();
    assert!(
        !i3948_names(&late, hidden),
        "the new generation leaves the thing out"
    );
    let pointer = object_map(&fs::read(out.dir.join(POINTER)).unwrap()).unwrap();
    assert!(
        !pointer.contains_key(&9) && !pointer.contains_key(&10),
        "no hand-off: a viewer starts again from the new baseline"
    );
    let state = out.player.state().clone();
    drop(out);
    let again = PublicWriter::open_hiding(start(initial), &store, i3948_closed(&h)).unwrap();
    assert!(again.hides && again.handoff.is_none());
    assert_eq!(again.player.state(), &state);
}

#[test]
/// stream-bytes-t3: a generation whose baseline is in format 1 rolls over into format 2 with no hand-off, so a reader
/// of format 1 (a page from before) re-installs from the new baseline, where it finds a format it cannot read and
/// reloads, instead of crossing into packed parts; a restart recovers that; the next rollover hands off again.
fn t3_a_baseline_format_change_has_no_hand_off() {
    use replica::stream::public::{FORMAT, PLAIN_FORMAT, baseline_format};
    let h = header();
    let d = scratch("t3-format");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let thing = Id::new(Scope([0x73; 16]), 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    actual
        .apply_bytes(&w3e_packet(&h, vec![i3948_create(&h, 0, thing, h.zone, 3)]))
        .unwrap();
    let initial = actual.frozen();
    let start = |initial: Replica| PublicStart {
        root: &views,
        header: &h,
        key: key(&h),
        initial,
        record: 0,
        checkpoint: None,
        text: None,
        names: None,
        clock_seed: None,
        history: None,
    };
    let mut out = PublicWriter::open(start(actual.frozen()), &store).unwrap();
    // As a writer before this change wrote it: the generation's baseline names format 1.
    let mut old = object_map(&out.baseline).unwrap();
    old.insert(1, Value::Uint(PLAIN_FORMAT));
    out.set_baseline(&wire(Value::Map(old)).unwrap());
    out.player = PublicPlayer::start(h.stored(), &out.baseline).unwrap();
    let first = out.baseline.clone();
    out.generation_parts = 1;
    let gen0 = out.generation_dir();
    let p = w3e_packet(&h, vec![i3948_set(1, thing, 1)]);
    actual.apply_bytes(&p).unwrap();
    out.push(0, &p).unwrap();
    out.flush().unwrap();
    assert_ne!(out.generation_dir(), gen0, "rolled over");
    let late = fs::read(out.generation_dir().join("baseline")).unwrap();
    assert_eq!(baseline_format(&late), Some(FORMAT));
    assert!(out.handoff.is_none(), "no hand-off across a format change");
    let pointer = object_map(&fs::read(out.dir.join(POINTER)).unwrap()).unwrap();
    assert!(
        !pointer.contains_key(&9) && !pointer.contains_key(&10),
        "a viewer re-installs from the new baseline"
    );
    let state = out.player.state().clone();
    drop(out);
    let mut again = PublicWriter::open(start(initial), &store).unwrap();
    assert!(again.handoff.is_none(), "a restart recovers no hand-off");
    assert_eq!(again.player.state(), &state);
    // A baseline whose state is not the last one is refused whatever its format: only the hand-off is skipped.
    let refused = again.next_generation(first, Vec::new(), false).unwrap_err();
    assert_eq!(refused.name, "stream-rollover");
    // Format 2 to format 2: a viewer crosses as before.
    again.generation_parts = 1;
    let p = w3e_packet(&h, vec![i3948_set(2, thing, 2)]);
    actual.apply_bytes(&p).unwrap();
    again.push(1, &p).unwrap();
    again.flush().unwrap();
    assert!(again.handoff.is_some(), "the same format hands off again");
    let pointer = object_map(&fs::read(again.dir.join(POINTER)).unwrap()).unwrap();
    assert!(pointer.contains_key(&9) && pointer.contains_key(&10));
}

/// #4192: a take or a sit (a leave and its arrive in one cut), links made and ended (one to a private node, which is
/// never public), a node moved with what is under it, and a node made with a link to it (an activity offered) are
/// each published from their rows, not as a whole cut, and
/// the parts and words are the same bytes as when every cut is worked out whole.
#[test]
fn i4192_takes_sits_and_links_are_cuts_by_rows_with_the_same_bytes_as_whole_cuts() {
    let (rows, rows_whole) = i4192_run(true);
    let (whole, whole_whole) = i4192_run(false);
    assert!(whole.len() > 1000, "the log published");
    assert!(rows == whole, "the cuts by rows differ from the whole cuts");
    assert_eq!(whole_whole, 6, "every reference cut is whole");
    assert_eq!(
        rows_whole, 0,
        "a take, a sit, a link or a node made with its link is a cut by rows"
    );
}

fn i4192_run(incremental: bool) -> (Vec<u8>, u64) {
    i4192_run_with(incremental, false)
}

/// The writer's side-by-side writes (a part's recovery objects to the spool, its two files) are done in turn on its own
/// thread when the OS makes none, never a panic of the stream's thread: the same files and spool, byte for byte.
#[test]
fn a_writer_with_no_thread_to_spare_writes_the_same_parts_in_turn() {
    let (beside, _) = i4192_run_with(true, true);
    NO_THREADS.set(true);
    let (in_turn, _) = i4192_run_with(true, true);
    NO_THREADS.set(false);
    assert!(beside.len() > 1000, "the log published");
    assert!(beside == in_turn, "the parts written in turn differ");
}

/// `spooled`: the recovery chain goes to a spool beside the views (R15), as a served world's does, and the spool's
/// files are compared too.
fn i4192_run_with(incremental: bool, spooled: bool) -> (Vec<u8>, u64) {
    use replica::effects::TransferRec;
    let h = header();
    let mut actual = Replica::restored(
        h.clone(),
        replica::tree::Tree::start(h.zone, h.kinds[0].clone()),
        0,
    );
    let d = scratch(&format!(
        "4192-rows-{incremental}-{spooled}-{}",
        NO_THREADS.get()
    ));
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([58; 16]), 0),
        )
        .unwrap(),
    );
    let n = |s: u8| Id::new(Scope([0x90 + s; 16]), 1).unwrap();
    let (carrier, child, foreign, hidden) = (n(1), n(2), n(3), n(4));
    let (l1, l2, t1, t2) = (n(5), n(6), n(7), n(8));
    let (offered, l3) = (n(9), n(10));
    let said = words
        .write(b"words on the child", Audience::Everyone, child)
        .unwrap();
    let mut out = PublicWriter::open_spooled(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: Some(words),
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
        Closed::default(),
        spooled.then(|| (d.join("spool"), "test-store".to_owned())),
    )
    .unwrap();
    out.incremental = incremental;
    let everyone = Audience::Everyone;
    let change = |seq: u64, node: Id, c: Change| {
        w3e_effect(
            seq,
            node,
            everyone,
            Body::Changes(vec![ChangeRec {
                change: c,
                rest: Rest::new(),
            }]),
        )
    };
    let onto = |node: Id| Pose {
        frame: Frame { node, slot: None },
        position: Vec3::new(1, 0, 1),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: node,
            height: 0,
        },
    };
    let move_to = |seq: u64, node: Id, transfer: Id, to: Id| {
        w3e_effect(
            seq,
            node,
            everyone,
            Body::Transfer(TransferRec::Leave {
                transfer,
                node,
                lineage: h.lineage,
                zone: h.zone,
                pose: onto(to),
            }),
        )
    };
    // An arrive is written by the node the subtree arrives under.
    let arrive = |seq: u64, transfer: Id, under: Id| {
        w3e_effect(
            seq,
            under,
            everyone,
            Body::Transfer(TransferRec::Arrive {
                transfer,
                carried: Vec::new(),
            }),
        )
    };
    let link = |seq: u64, link: Id, to: Id| {
        change(
            seq,
            carrier,
            Change::Link {
                link,
                ty: h.kinds[0].clone(),
                ends: [carrier, to],
                owner: replica::world_model::End::First,
                audience: everyone,
            },
        )
    };
    let unlink = |seq: u64, link: Id| change(seq, carrier, Change::Unlink { link });
    let log = vec![
        vec![
            w3e_create(&h, 0, carrier, h.zone, everyone),
            w3e_create(&h, 1, child, carrier, everyone),
            w3e_create(&h, 2, foreign, h.zone, everyone),
            w3e_create(&h, 3, hidden, h.zone, Audience::Of(hidden)),
            change(4, child, set(child, 5, said.to_value())),
        ],
        vec![
            move_to(5, child, t1, foreign),
            arrive(6, t1, foreign),
            change(7, foreign, set(foreign, 1, Value::Uint(9))),
        ],
        vec![link(8, l1, foreign)],
        vec![link(9, l2, hidden)],
        vec![unlink(10, l1), unlink(11, l2)],
        vec![move_to(12, foreign, t2, carrier), arrive(13, t2, carrier)],
        // An activity offered: its node and the asker's member link to it, in one entry.
        vec![
            w3e_create(&h, 14, offered, h.zone, everyone),
            link(15, l3, offered),
        ],
    ];
    let mut whole = 0;
    for (i, effects) in log.into_iter().enumerate() {
        let bytes = w3e_packet(&h, effects);
        actual.apply_bytes(&bytes).unwrap();
        out.push(i as u64, &bytes).unwrap();
        out.flush().unwrap();
        if i == 0 {
            whole = out.whole_cuts;
        }
    }
    // The reader holds the source's public state.
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    all.extend(wire(out.public_player().state().clone()).unwrap());
    if spooled {
        // Every file under the spool, by its path there.
        let mut todo = vec![d.join("spool")];
        let mut spool = Vec::new();
        while let Some(dir) = todo.pop() {
            for e in fs::read_dir(&dir).expect("the spool") {
                let path = e.expect("an entry").path();
                if path.is_dir() {
                    todo.push(path);
                } else {
                    let name = path
                        .strip_prefix(d.join("spool"))
                        .unwrap()
                        .display()
                        .to_string();
                    spool.push((name, fs::read(&path).expect("its bytes")));
                }
            }
        }
        spool.sort();
        assert!(!spool.is_empty(), "the recovery chain went to the spool");
        for (name, bytes) in spool {
            all.extend(name.into_bytes());
            all.extend(bytes);
        }
    }
    (all, out.whole_cuts - whole)
}

/// T-late (0.132): a node made (a take that makes the thing it takes, a Soul arriving) is published from its row, not
/// as a whole cut (679 ms of the writer's time on the A5000 with 100 Souls, which put the take on the page 2.5 s after
/// its receipt): first, last and between the rows there, one made inside another, one made with a field set, and one
/// made private beside them (never public). The parts and the reader's state are the same bytes as when every cut is
/// whole.
#[test]
fn t_late_a_node_made_is_a_cut_by_rows_with_the_same_bytes_as_a_whole_cut() {
    let (rows, rows_whole) = t_late_run(true);
    let (whole, whole_whole) = t_late_run(false);
    assert!(rows == whole, "the cuts by rows differ from the whole cuts");
    assert_eq!(whole_whole, 2, "every reference cut is whole");
    assert_eq!(rows_whole, 0, "a node made is a cut by rows");
}

fn t_late_run(incremental: bool) -> (Vec<u8>, u64) {
    let h = header();
    let mut actual = Replica::restored(
        h.clone(),
        replica::tree::Tree::start(h.zone, h.kinds[0].clone()),
        0,
    );
    let d = scratch(&format!("t-late-rows-{incremental}"));
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let n = |s: u8| Id::new(Scope([s; 16]), 1).unwrap();
    let (carrier, first, last, between, inner, private) =
        (n(0x90), n(0x01), n(0xf0), n(0x91), n(0x92), n(0x93));
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    out.incremental = incremental;
    let everyone = Audience::Everyone;
    let log = vec![
        vec![w3e_create(&h, 0, carrier, h.zone, everyone)],
        vec![
            w3e_create(&h, 1, last, carrier, everyone),
            w3e_create(&h, 2, first, h.zone, everyone),
        ],
        vec![
            w3e_create(&h, 3, between, carrier, everyone),
            w3e_create(&h, 4, inner, between, everyone),
            w3e_effect(
                5,
                inner,
                everyone,
                Body::Changes(vec![ChangeRec {
                    change: set(inner, 1, Value::Uint(7)),
                    rest: Rest::new(),
                }]),
            ),
            w3e_create(&h, 6, private, h.zone, Audience::Of(private)),
        ],
    ];
    let mut whole = 0;
    for (i, effects) in log.into_iter().enumerate() {
        let bytes = w3e_packet(&h, effects);
        actual.apply_bytes(&bytes).unwrap();
        out.push(i as u64, &bytes).unwrap();
        out.flush().unwrap();
        if i == 0 {
            whole = out.whole_cuts;
        }
    }
    // The reader holds the source's public state.
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    all.extend(wire(out.public_player().state().clone()).unwrap());
    (all, out.whole_cuts - whole)
}

/// A remove (a gesture's end, a thing taken away) is published from its rows, not as a whole cut (about 0.6 s of the
/// writer's time a part on Eden's 10,000 nodes): a node taken out with the nodes under it (one private), the links at
/// them (one to a private node, never public) and their timers; an activity's node taken out in the cut that makes
/// another node; a node made under one and taken out with it in one part; a node made with a link and a timer in one
/// part and taken out in the next, one cut; a node made and taken out in one part with a link already made to its id
/// (`Tree` rule 7); a node holding words taken out; and a node alone. The parts, the words and the reader's state are
/// the same bytes as when every cut is whole.
#[test]
fn removes_are_cuts_by_rows_with_the_same_bytes_as_whole_cuts() {
    let (rows, rows_whole) = removes_run(true);
    let (whole, whole_whole) = removes_run(false);
    assert!(rows == whole, "the cuts by rows differ from the whole cuts");
    assert_eq!(whole_whole, 7, "every reference cut is whole");
    assert_eq!(rows_whole, 0, "a remove is a cut by rows");
}

fn removes_run(incremental: bool) -> (Vec<u8>, u64) {
    use replica::effects::TimerRec;
    let h = header();
    let mut actual = Replica::restored(
        h.clone(),
        replica::tree::Tree::start(h.zone, h.kinds[0].clone()),
        0,
    );
    let d = scratch(&format!("removes-rows-{incremental}"));
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let n = |s: u8| Id::new(Scope([0xB0 + s; 16]), 1).unwrap();
    let (carrier, child, grand, secret, other, activity, stand, fresh, late) =
        (n(1), n(2), n(3), n(4), n(5), n(6), n(7), n(8), n(9));
    let (l1, l2, l3, t1, t2) = (n(10), n(11), n(12), n(13), n(14));
    let (brief, l4, t3) = (n(15), n(16), n(17));
    let (ghost, l5) = (n(18), n(19));
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([59; 16]), 0),
        )
        .unwrap(),
    );
    let said = words
        .write(b"words on the fresh node", Audience::Everyone, fresh)
        .unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: Some(words),
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    out.incremental = incremental;
    let everyone = Audience::Everyone;
    let private = Audience::Of(secret);
    let change = |seq: u64, node: Id, audience: Audience, c: Change| {
        w3e_effect(
            seq,
            node,
            audience,
            Body::Changes(vec![ChangeRec {
                change: c,
                rest: Rest::new(),
            }]),
        )
    };
    let link = |seq: u64, link: Id, ends: [Id; 2]| {
        change(
            seq,
            ends[0],
            everyone,
            Change::Link {
                link,
                ty: h.kinds[0].clone(),
                ends,
                owner: replica::world_model::End::First,
                audience: everyone,
            },
        )
    };
    let timer = |seq: u64, timer: Id, node: Id, audience: Audience| {
        w3e_effect(
            seq,
            node,
            audience,
            Body::Timers(vec![TimerRec::Set {
                timer,
                due: 10_000_000,
                name: Name::new("souls:light").unwrap(),
            }]),
        )
    };
    let remove = |seq: u64, node: Id| change(seq, node, everyone, Change::Remove { node });
    let log = vec![
        vec![
            w3e_create(&h, 0, carrier, h.zone, everyone),
            w3e_create(&h, 1, child, carrier, everyone),
            w3e_create(&h, 2, grand, child, everyone),
            w3e_create(&h, 3, secret, carrier, private),
            w3e_create(&h, 4, other, h.zone, everyone),
            w3e_create(&h, 5, activity, h.zone, everyone),
            w3e_create(&h, 6, stand, h.zone, everyone),
            link(7, l1, [other, child]),
            link(8, l2, [carrier, secret]),
            // A member's link to an activity's node.
            link(9, l3, [other, activity]),
            timer(10, t1, child, everyone),
            timer(11, t2, secret, private),
        ],
        // The carrier with its child, the child's child, the private node, the links at them and their timers.
        vec![remove(12, carrier)],
        // An activity ends as another node is made, and its member's row changes.
        vec![
            w3e_create(&h, 13, fresh, h.zone, everyone),
            remove(14, activity),
            change(15, other, everyone, set(other, 1, Value::Uint(7))),
        ],
        // A node made under one taken out with it, in one part: never public.
        vec![w3e_create(&h, 16, late, stand, everyone), remove(17, stand)],
        // A node made with a link to it and a timer, then taken out in the next part of the same cut: never public.
        vec![
            w3e_create(&h, 18, brief, h.zone, everyone),
            link(19, l4, [fresh, brief]),
            timer(20, t3, brief, everyone),
        ],
        vec![remove(21, brief)],
        vec![remove(22, other)],
        // A link to an id no node has yet, and words on the node that owns it.
        vec![
            link(23, l5, [fresh, ghost]),
            change(24, fresh, everyone, set(fresh, 5, said.to_value())),
        ],
        // The node is made, which takes the link in, and taken out with it, in one part.
        vec![
            w3e_create(&h, 25, ghost, h.zone, everyone),
            remove(26, ghost),
        ],
        vec![remove(27, fresh)],
    ];
    // The whole cuts of the cuts that take nothing out are not counted: the first, and the one that links to an id
    // that is no node yet (a cut whole, as before).
    let mut other_cuts = 0;
    for (i, effects) in log.into_iter().enumerate() {
        let bytes = w3e_packet(&h, effects);
        actual.apply_bytes(&bytes).unwrap();
        out.push(i as u64, &bytes).unwrap();
        let before = out.whole_cuts;
        // The part that makes `brief` is cut with the one that takes it out.
        if i != 4 {
            out.flush().unwrap();
        }
        if i == 0 || i == 7 {
            other_cuts += out.whole_cuts - before;
        }
    }
    // The reader holds the source's public state.
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    all.extend(wire(out.public_player().state().clone()).unwrap());
    (all, out.whole_cuts - other_cuts)
}

/// #2731 (0.133 S4): before a still world exits to sleep, its writer writes what is open and leaves a pointer that
/// says the world is quiet up to now and still until its next due change (field 11: `[t]`, or `[]` when nothing is
/// due); once it is awake again its pointer has no field 11.
#[test]
fn s4_a_sleeping_worlds_pointer_says_it_is_still_until_its_next_due_change() {
    let h = header();
    let d = scratch("s4-asleep");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let thing = Id::new(Scope([59; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    // A change at 5 s, not yet cut when the world goes to sleep at 5.1 s.
    let mut changed = w3e_effect(
        2,
        thing,
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: set(thing, 40, Value::Uint(7)),
            rest: Rest::new(),
        }]),
    );
    changed.envelope.at = 5_000_000;
    let p = w3e_packet(&h, vec![changed]);
    actual.apply_bytes(&p).unwrap();
    out.push(1, &p).unwrap();
    let pointer = |out: &PublicWriter<_>| {
        let bytes = fs::read(out.dir.join(POINTER)).unwrap();
        (
            Pointer::read(&bytes).unwrap(),
            object_map(&bytes).unwrap().get(&11).cloned(),
        )
    };
    out.sleep(real + 5_100_000, Some(60_000_000)).unwrap();
    let (p, asleep) = pointer(&out);
    assert_eq!(
        p.newest,
        Some(1),
        "what was open is written before it sleeps"
    );
    assert_eq!(
        p.quiet_until,
        Some(5_100_000 - SETTLE_US),
        "quiet up to now"
    );
    assert_eq!(
        asleep,
        Some(Value::Array(vec![Value::Uint(60_000_000)])),
        "still until the next due change"
    );
    // Nothing due: still with no end.
    out.sleep(real + 6_000_000, None).unwrap();
    assert_eq!(pointer(&out).1, Some(Value::Array(Vec::new())));
    // Awake again: the pointer it writes has no field 11.
    out.idle(real + 7_000_000).unwrap();
    let (p, asleep) = pointer(&out);
    assert_eq!(p.quiet_until, Some(7_000_000 - SETTLE_US));
    assert_eq!(asleep, None);
    // Rule 11: a still world's public pointer moves on every PUBLIC_QUIET_EVERY_US of world time, not at each idle
    // (every 20 ms): each write is synced, and a storm of them held back the parts after an activity accept.
    out.idle(real + 7_050_000).unwrap();
    assert_eq!(pointer(&out).0.quiet_until, Some(7_000_000 - SETTLE_US));
    out.idle(real + 7_000_000 + PUBLIC_QUIET_EVERY_US).unwrap();
    assert_eq!(
        pointer(&out).0.quiet_until,
        Some(7_000_000 + PUBLIC_QUIET_EVERY_US - SETTLE_US)
    );
}

/// C5: a creator defining a kind never stops the public stream. A `souls:kind` node the header does not pin is public,
/// and so is a thing of the kind it defines; a thing of a kind only a private definition names (which a public reader
/// cannot check) is left out, logged by name, and the stream goes on, touched or taken out.
#[test]
fn c5_a_kind_defined_in_the_world_never_stops_the_public_stream() {
    let h = header();
    let definition = Name::new(&replica::kinds::defined::kind().0).unwrap();
    assert!(
        !h.kinds.contains(&definition),
        "the header does not pin souls:kind"
    );
    let d = scratch("c5-defined");
    let store = directoryd::directory::store::Memory::default();
    let mut actual = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let id = |n| Id::new(Scope([0xc5; 16]), n).unwrap();
    let (def, boxed, secret_def, secret, owner) = (id(1), id(2), id(3), id(4), id(5));
    let kind = |k: &str| Name::new(&format!("c5:{k}@1220{}", "ab".repeat(32))).unwrap();
    // A node of `kind` under the zone's root, of `audience`, with `fields`.
    let made = |seq: u64, node: Id, k: Name, audience: Audience, fields: BTreeMap<u64, Value>| {
        let mut e = w3e_create(&h, seq, node, h.zone, audience);
        if let Body::Changes(cs) = &mut e.body
            && let Change::Create {
                kind: kk,
                fields: f,
                ..
            } = &mut cs[0].change
        {
            *kk = k;
            *f = fields;
        }
        e
    };
    let named = |k: &Name| BTreeMap::from([(1, Value::Text(k.clone()))]);
    let (shown_kind, hidden_kind) = (kind("box"), kind("secret"));
    let records = vec![
        vec![made(
            0,
            def,
            definition.clone(),
            Audience::Everyone,
            named(&shown_kind),
        )],
        vec![made(
            1,
            boxed,
            shown_kind,
            Audience::Everyone,
            BTreeMap::new(),
        )],
        vec![made(
            2,
            secret_def,
            definition,
            Audience::Of(owner),
            named(&hidden_kind),
        )],
        vec![made(
            3,
            secret,
            hidden_kind,
            Audience::Everyone,
            BTreeMap::new(),
        )],
        vec![i3948_set(4, secret, 1), i3948_set(5, boxed, 2)],
        // The left-out node taken out: by rows, naming no version for it, as the whole cut names none.
        vec![w3e_effect(
            6,
            secret,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Remove { node: secret },
                rest: Rest::new(),
            }]),
        )],
    ];
    let mut whole = 0;
    // The private definition changes nothing public: no part for it.
    for (n, (effects, parts)) in records.into_iter().zip([1, 2, 2, 3, 4, 5]).enumerate() {
        if n == 5 {
            whole = out.whole_cuts;
        }
        let p = w3e_packet(&h, effects);
        actual.apply_bytes(&p).unwrap();
        out.push(n as u64, &p).unwrap();
        out.flush().unwrap();
        assert_eq!(out.player.next(), parts, "after record {n}");
    }
    assert_eq!(out.whole_cuts, whole, "the remove is a cut by rows");
    assert_eq!(
        out.player.state(),
        &out.shown(out.canonical.tree()).unwrap()
    );
    assert!(i3948_holds(&out.player, def) && i3948_holds(&out.player, boxed));
    assert!(
        !i3948_holds(&out.player, secret),
        "left out: its kind is not public"
    );
    assert!(
        !i3948_holds(&out.player, secret_def),
        "a private definition is private"
    );
    // A reader that plays the parts from the baseline holds the same state.
    let mut reader = PublicPlayer::start(h.stored(), &out.baseline).unwrap();
    for n in 0..5 {
        reader
            .play(&fs::read(out.generation_dir().join(n.to_string())).unwrap())
            .unwrap();
    }
    assert_eq!(reader.state(), out.player.state());
}

/// B1-5: a writer killed mid-write leaves its `.tmp`, never a short or zero-filled file under the final name, so the
/// next start writes the name whole instead of refusing `stream-immutable` for ever (a world that could not restart).
#[test]
fn an_immutable_file_killed_mid_write_leaves_only_its_tmp_and_the_next_write_completes_it() {
    let dir = scratch("immutable-tmp");
    let path = dir.join("g").join("baseline");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    // What a kill between create and write left before: a torn temporary, and no final name.
    fs::write(dir.join("g").join("baseline.tmp"), [0u8; 3]).unwrap();
    immutable(&path, b"the whole baseline").unwrap();
    assert_eq!(fs::read(&path).unwrap(), b"the whole baseline");
    assert!(
        !dir.join("g").join("baseline.tmp").exists(),
        "no temporary is left"
    );
    // The same bytes again are fine; other bytes under a written name are still refused.
    immutable(&path, b"the whole baseline").unwrap();
    assert_eq!(
        immutable(&path, b"other bytes").unwrap_err().name,
        "stream-immutable"
    );
    fs::remove_dir_all(&dir).unwrap();
}

/// B1-7: `write_whole` (the pointer, `world.json`) leaves the whole new file under its name, synced, and no temporary.
#[test]
fn write_whole_leaves_the_whole_file_and_no_temporary() {
    let dir = scratch("write-whole");
    let path = dir.join("world.json");
    fs::write(&path, b"old").unwrap();
    let new = b"{\"stream\":\"views/a/\",\"history\":\"h\"}\n".repeat(200);
    write_whole(&path, &new).unwrap();
    assert_eq!(fs::read(&path).unwrap(), new);
    assert!(!dir.join("world.json.tmp").exists());
    fs::remove_dir_all(&dir).unwrap();
}

fn t_late_made_end(incremental: bool) -> (Vec<u8>, Value, Value) {
    let h = header();
    let mut actual = Replica::restored(
        h.clone(),
        replica::tree::Tree::start(h.zone, h.kinds[0].clone()),
        0,
    );
    let d = scratch(&format!("t-late-elsewhere-{incremental}"));
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let n = |s: u8| Id::new(Scope([s; 16]), 1).unwrap();
    let (carrier, x, l) = (n(0x90), n(0x95), n(0xa0));
    let mut out = PublicWriter::open(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    out.incremental = incremental;
    let everyone = Audience::Everyone;
    let log = vec![
        vec![w3e_create(&h, 0, carrier, h.zone, everyone)],
        vec![w3e_effect(
            1,
            carrier,
            everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Link {
                    link: l,
                    ty: h.kinds[0].clone(),
                    ends: [carrier, x],
                    owner: replica::world_model::End::First,
                    audience: everyone,
                },
                rest: Rest::new(),
            }]),
        )],
        // The link's far end, not a node until now, is made here, private.
        vec![
            w3e_create(&h, 2, x, h.zone, Audience::Of(x)),
            w3e_effect(
                3,
                carrier,
                everyone,
                Body::Changes(vec![ChangeRec {
                    change: set(carrier, 1, Value::Uint(7)),
                    rest: Rest::new(),
                }]),
            ),
        ],
    ];
    for (i, effects) in log.into_iter().enumerate() {
        let bytes = w3e_packet(&h, effects);
        actual.apply_bytes(&bytes).unwrap();
        out.push(i as u64, &bytes).unwrap();
        out.flush().unwrap();
    }
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    (
        all,
        out.public_player().state().clone(),
        project(&h, &actual.tree().to_state()).unwrap(),
    )
}

/// T-late review: a public link made to an id that is not a node yet is attached to it when it is made; made private,
/// the link is no longer public. The cut that makes it is whole, so the link leaves the public state as it should.
#[test]
fn t_late_a_node_made_at_the_end_of_a_link_already_made_is_a_whole_cut() {
    let (rows, rows_state, truth) = t_late_made_end(true);
    let (whole, whole_state, _) = t_late_made_end(false);
    assert_eq!(whole_state, truth, "the whole cuts hold the public state");
    assert_eq!(rows_state, truth, "the cuts by rows hold the public state");
    assert!(rows == whole, "the cuts by rows differ from the whole cuts");
}

fn t_late_taken_out(incremental: bool) -> (Vec<u8>, Value, u64) {
    let h = header();
    let d = scratch(&format!("t-late-closed-{incremental}"));
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let id = |n| Id::new(Scope([0x39; 16]), n).unwrap();
    let (crate_, hidden, beside, l) = (id(1), id(2), id(3), id(4));
    let mut actual = Replica::start(h.stored()).unwrap();
    let built = w3e_packet(
        &h,
        vec![
            i3948_create(&h, 0, crate_, h.zone, 5),
            i3948_create(&h, 1, hidden, crate_, 3),
            i3948_create(&h, 2, beside, h.zone, 3),
            w3e_effect(
                3,
                beside,
                Audience::Everyone,
                Body::Changes(vec![ChangeRec {
                    change: Change::Link {
                        link: l,
                        ty: h.kinds[0].clone(),
                        ends: [beside, hidden],
                        owner: replica::world_model::End::First,
                        audience: Audience::Everyone,
                    },
                    rest: Rest::new(),
                }]),
            ),
        ],
    );
    actual.apply_bytes(&built).unwrap();
    let mut out = PublicWriter::open_hiding(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
        i3948_closed(&h),
    )
    .unwrap();
    out.incremental = incremental;
    let p = w3e_packet(&h, vec![i3948_set(4, beside, 7)]);
    actual.apply_bytes(&p).unwrap();
    out.push(0, &p).unwrap();
    out.flush().unwrap();
    let before = out.whole_cuts;
    let x1 = Id::new(Scope([0x3a; 16]), 1).unwrap();
    let p = w3e_packet(&h, i3948_move(&h, 5, hidden, h.zone, x1));
    actual.apply_bytes(&p).unwrap();
    out.push(1, &p).unwrap();
    out.flush().unwrap();
    assert!(
        i3948_holds(out.public_player(), hidden),
        "taken out, it is public"
    );
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    (
        all,
        out.public_player().state().clone(),
        out.whole_cuts - before,
    )
}

/// T-late review (#3948): a thing taken out of a closed container comes back with its links; its row is not a node
/// made, so the cut is whole and the link is published with it.
#[test]
fn t_late_a_thing_taken_out_of_a_closed_container_is_still_a_whole_cut() {
    let (rows, rows_state, rows_whole) = t_late_taken_out(true);
    let (whole, whole_state, _) = t_late_taken_out(false);
    assert_eq!(rows_state, whole_state);
    assert!(rows == whole, "the cuts by rows differ from the whole cuts");
    assert_eq!(rows_whole, 1, "taking out is a whole cut");
}

/// soul.game's store move (25 Nov 2026): a world whose store moves to a new bucket, with no copy of its recovery chain
/// there, restarts on this machine from its spool and backs its whole chain up to the new store: after one pass the new
/// store holds a head and every object of the chain, and a writer on a fresh disk (a new machine) recovers from it.
/// Before, the new store got the head alone (its objects were already in `kept/`, never queued again), and a new
/// machine's recovery was refused `stream-recovery-missing`.
#[test]
fn a_store_move_backs_the_whole_chain_up_to_the_new_store() {
    use directoryd::directory::store::{Memory, Store as _};
    let h = header();
    let d = scratch("store-move");
    let (views, spool) = (d.join("views"), d.join("spool"));
    let old: &'static Memory = Box::leak(Box::default());
    let new: &'static Memory = Box::leak(Box::default());
    fn start<'a>(
        root: &'a Path,
        h: &'a Header,
        initial: Replica,
        record: u64,
        checkpoint: Option<Vec<u8>>,
    ) -> PublicStart<'a> {
        PublicStart {
            root,
            header: h,
            key: key(h),
            initial,
            record,
            checkpoint,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        }
    }
    let mut actual = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open_spooled(
        start(&views, &h, actual.frozen(), 0, None),
        old,
        Closed::default(),
        Some((spool.clone(), "old-store".to_owned())),
    )
    .unwrap();
    let body = Id::new(Scope([72; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![w3e_create(&h, 0, body, h.zone, Audience::Everyone)],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    out.back_up(old, old, Box::new(|_| {})).unwrap();
    assert!(
        out.drainer().unwrap().drain(Duration::from_secs(20)),
        "the old store holds the spool's head"
    );
    drop(out);
    let chain = old.list("").unwrap();
    assert!(chain.iter().any(|k| k.ends_with("head")), "{chain:?}");
    assert!(
        chain.iter().filter(|k| k.contains("objects/")).count() > 1,
        "{chain:?}"
    );
    // The move: the same machine, its views and spool, on a new and empty store.
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 1);
    let mut moved = PublicWriter::open_spooled(
        start(&views, &h, actual.frozen(), 1, Some(cp.clone())),
        new,
        Closed::default(),
        Some((spool.clone(), "new-store".to_owned())),
    )
    .unwrap();
    moved.back_up(new, new, Box::new(|_| {})).unwrap();
    assert!(
        moved.drainer().unwrap().drain(Duration::from_secs(20)),
        "the new store holds the spool's head"
    );
    let state = moved.public_player().state().clone();
    drop(moved);
    let there = new.list("").unwrap();
    for key in &chain {
        assert!(there.contains(key), "the new store lacks {key}: {there:?}");
    }
    // A new machine: no views, no spool; the chain from the new store alone.
    let fresh = PublicWriter::open_spooled(
        start(&d.join("fresh-views"), &h, actual.frozen(), 1, Some(cp)),
        new,
        Closed::default(),
        Some((d.join("fresh-spool"), "new-store".to_owned())),
    )
    .unwrap();
    assert_eq!(fresh.public_player().state(), &state);
    assert_eq!(fresh.source_cursor(), 1);
}

/// 0.136 review: a subtree in flight across parts (its leave in one record, its arrive in the next) is landed and then
/// walked again in the same part, removed or sent off. The writer takes the part on its own tree, reading who was
/// public before it only for what the part can change: it must take both as a copy of the whole tree did, byte for
/// byte, and never refuse them (`stream-poisoned`).
#[test]
fn a_flight_landed_and_walked_in_one_part_is_taken_as_a_copy_took_it() {
    for linked in [false, true] {
        for then in ["remove", "leave"] {
            let reference = flight_output(true, then, linked);
            let tree = flight_output(false, then, linked);
            assert!(
                reference == tree,
                "{then} (linked {linked}): the in-place part differs"
            );
        }
    }
}

/// 0.136: #3667's replay log (moves, leaves, arrives, returns, settles, carried arrives, creates), taken in place,
/// publishes the same bytes as taken on a copy of the whole tree per part.
#[test]
fn replay_in_place_publishes_the_same_bytes_as_a_copy_per_part() {
    COPY_PART.set(true);
    let reference = replay_output(false);
    COPY_PART.set(false);
    let tree = replay_output(false);
    assert!(reference.len() > 1000, "the log published");
    assert!(reference == tree, "the in-place replay differs");
}

fn flight_output(copy: bool, then: &str, linked: bool) -> Vec<u8> {
    use replica::effects::TransferRec;
    COPY_PART.set(copy);
    let h = header();
    let views = scratch(&format!("flight-{copy}-{then}-{linked}")).join("views");
    let store = directoryd::directory::store::Memory::default();
    let n = |s: u8| Id::new(Scope([0xA0 + s; 16]), 1).unwrap();
    let (carrier, child, t1, t2, stay) = (n(1), n(2), n(3), n(4), n(5));
    let everyone = Audience::Everyone;
    let mut source = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: source.frozen(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let destination = Pose {
        frame: Frame {
            node: h.zone,
            slot: None,
        },
        position: Vec3::new(5, 0, 5),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: h.zone,
            height: 0,
        },
    };
    let leave = |seq: u64, transfer: Id| {
        w3e_effect(
            seq,
            carrier,
            everyone,
            Body::Transfer(TransferRec::Leave {
                transfer,
                node: carrier,
                lineage: h.lineage,
                zone: h.zone,
                pose: destination,
            }),
        )
    };
    // With `linked`, a node that stays owns a link to the child, which stays indexed at both ends while it flies.
    let o = if linked { 2 } else { 0 };
    let last = if then == "remove" {
        w3e_effect(
            4 + o,
            carrier,
            everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Remove { node: carrier },
                rest: Rest::new(),
            }]),
        )
    } else {
        leave(4 + o, t2)
    };
    let arrive = w3e_effect(
        3 + o,
        h.zone,
        everyone,
        Body::Transfer(TransferRec::Arrive {
            transfer: t1,
            carried: Vec::new(),
        }),
    );
    let mut first = vec![
        w3e_create(&h, 0, carrier, h.zone, everyone),
        w3e_create(&h, 1, child, carrier, everyone),
    ];
    if linked {
        first.push(w3e_create(&h, 2, stay, h.zone, everyone));
        first.push(w3e_effect(
            3,
            stay,
            everyone,
            Body::Changes(vec![ChangeRec {
                change: Change::Link {
                    link: n(6),
                    ty: Name::new("souls:near").unwrap(),
                    ends: [stay, child],
                    owner: replica::world_model::End::First,
                    audience: everyone,
                },
                rest: Rest::new(),
            }]),
        ));
    }
    let log = vec![first, vec![leave(2 + o, t1)], vec![arrive, last]];
    for (i, effects) in log.into_iter().enumerate() {
        let bytes = w3e_packet(&h, effects);
        source.apply_bytes(&bytes).unwrap();
        out.push(i as u64, &bytes)
            .unwrap_or_else(|e| panic!("{then} record {i}: {e}"));
        out.flush().unwrap();
    }
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    all.extend(wire(out.public_player().state().clone()).unwrap());
    COPY_PART.set(false);
    all
}

/// W7 (#2826): a text file purged of a removed reference stays purged when the writer starts again from its recovery
/// chain (never refused as `stream-immutable`), its part and the other words untouched; a restored reference's row is
/// written again by the next start.
#[test]
fn w7_a_purged_text_file_is_written_again_without_its_removed_words_on_a_start() {
    use sim::text::Grade;
    let h = header();
    let d = scratch("w7-purge");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([59; 16]), 0),
        )
        .unwrap(),
    );
    let (a, b) = (
        Id::new(Scope([93; 16]), 1).unwrap(),
        Id::new(Scope([94; 16]), 1).unwrap(),
    );
    let gone = words
        .write(b"words to be removed", Audience::Everyone, a)
        .unwrap();
    let kept = words
        .write(b"words that stay", Audience::Everyone, b)
        .unwrap();
    let open = || {
        PublicWriter::open(
            PublicStart {
                root: &views,
                header: &h,
                key: key(&h),
                initial: Replica::start(h.stored()).unwrap(),
                record: 0,
                checkpoint: None,
                text: Some(words.clone()),
                names: None,
                clock_seed: None,
                history: None,
            },
            &store,
        )
        .unwrap()
    };
    let mut out = open();
    for (seq, body, reference) in [(0, a, gone), (1, b, kept)] {
        let mut e = w3e_create(&h, seq, body, h.zone, Audience::Everyone);
        e.events = Some(vec![replica::effects::Event {
            name: Name::new("souls:said").unwrap(),
            fields: BTreeMap::from([(1, Value::Map(BTreeMap::from([(21, reference.to_value())])))]),
            changes: Vec::new(),
            rest: Rest::new(),
        }]);
        out.push(seq, &w3e_packet(&h, vec![e])).unwrap();
        out.flush().unwrap();
    }
    let g = out.generation_dir();
    drop(out);
    let rows = |name: &str| -> Vec<Id> {
        let Value::Array(rows) = decode(&fs::read(g.join(name)).unwrap()).unwrap().value else {
            panic!("a text file is a list")
        };
        rows.iter()
            .map(|r| match r {
                Value::Array(p) => replica::effects::read_id(&p[0]).unwrap(),
                _ => panic!("a row"),
            })
            .collect()
    };
    let parts = || {
        (
            fs::read(g.join("0")).unwrap(),
            fs::read(g.join("1")).unwrap(),
        )
    };
    assert_eq!((rows("0.text"), rows("1.text")), (vec![gone], vec![kept]));
    let (before, baseline) = (parts(), fs::read(g.join("baseline")).unwrap());

    words.remove(gone, a, 1, Grade::Hidden).unwrap();
    assert_eq!(
        crate::removal::purge(&views, &words.redactions(), true).unwrap(),
        (1, 1),
        "a dry run counts"
    );
    assert_eq!(rows("0.text"), vec![gone], "and writes nothing");
    assert_eq!(
        crate::removal::purge(&views, &words.redactions(), false).unwrap(),
        (1, 1)
    );
    assert_eq!((rows("0.text"), rows("1.text")), (vec![], vec![kept]));

    // A start recovers from the chain, whose object still holds the row: the file stays without it.
    let again = open();
    assert_eq!((rows("0.text"), rows("1.text")), (vec![], vec![kept]));
    assert_eq!(parts(), before, "parts never change");
    assert_eq!(fs::read(g.join("baseline")).unwrap(), baseline);
    drop(again);

    // Hidden words shown again come back in the next start's files.
    words.restore(gone, a, 2).unwrap();
    let again = open();
    assert_eq!((rows("0.text"), rows("1.text")), (vec![gone], vec![kept]));
    drop(again);
}

/// #7986: a part's text holds only the words a reader of its generation does not hold yet: a reference new to the
/// state, one back in it, one restored after a removal, and its records' own; never the whole table again. A writer
/// started again holds nothing, so its first part's text is whole, as every part's was before.
#[test]
fn a_part_text_holds_only_the_words_new_to_its_generation() {
    use sim::text::Grade;
    let h = header();
    let d = scratch("part-words");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([61; 16]), 0),
        )
        .unwrap(),
    );
    let author = Id::new(Scope([95; 16]), 1).unwrap();
    let [first, second, line] = [&b"a first name"[..], b"a second name", b"a said line"]
        .map(|w| words.write(w, Audience::Everyone, author).unwrap());
    let open = || {
        PublicWriter::open(
            PublicStart {
                root: &views,
                header: &h,
                key: key(&h),
                initial: Replica::start(h.stored()).unwrap(),
                record: 0,
                checkpoint: None,
                text: Some(words.clone()),
                names: None,
                clock_seed: None,
                history: None,
            },
            &store,
        )
        .unwrap()
    };
    let named = Id::new(Scope([96; 16]), 1).unwrap();
    let node = |seq: u64| Id::new(Scope([97; 16]), seq + 1).unwrap();
    let name = |r: Id| Value::Map(BTreeMap::from([(21, r.to_value())]));
    let renamed = |seq: u64, r: Id| {
        w3e_effect(
            seq,
            named,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: set(named, 30, name(r)),
                rest: Rest::new(),
            }]),
        )
    };
    let mut out = open();
    let g = out.generation_dir();
    let rows = |n: u64| -> Vec<Id> {
        let Value::Array(rows) = decode(&fs::read(g.join(format!("{n}.text"))).unwrap())
            .unwrap()
            .value
        else {
            panic!("a text file is a list")
        };
        rows.iter()
            .map(|r| match r {
                Value::Array(p) => replica::effects::read_id(&p[0]).unwrap(),
                _ => panic!("a row"),
            })
            .collect()
    };
    let mut made = w3e_create(&h, 0, named, h.zone, Audience::Everyone);
    if let Body::Changes(c) = &mut made.body
        && let Change::Create { fields, .. } = &mut c[0].change
    {
        fields.insert(30, name(first));
    }
    let mut said = w3e_create(&h, 4, node(4), h.zone, Audience::Everyone);
    said.events = Some(vec![replica::effects::Event {
        name: Name::new("souls:said").unwrap(),
        fields: BTreeMap::from([(1, Value::Map(BTreeMap::from([(21, line.to_value())])))]),
        changes: Vec::new(),
        rest: Rest::new(),
    }]);
    let steps: Vec<(Effect, Vec<Id>, &str)> = vec![
        (made, vec![first], "a name new to the state"),
        (
            w3e_create(&h, 1, node(1), h.zone, Audience::Everyone),
            vec![],
            "nothing new: no table again",
        ),
        (renamed(2, second), vec![second], "another name"),
        (renamed(3, first), vec![first], "a name back in the state"),
        (said, vec![line], "a said line's words"),
    ];
    for (seq, (e, want, why)) in steps.into_iter().enumerate() {
        out.push(seq as u64, &w3e_packet(&h, vec![e])).unwrap();
        out.flush().unwrap();
        assert_eq!(rows(seq as u64), want, "{why}");
    }
    // Removed, then shown again: its words are new to a reader once more.
    words.remove(first, author, 1, Grade::Hidden).unwrap();
    out.push(
        5,
        &w3e_packet(
            &h,
            vec![w3e_create(&h, 5, node(5), h.zone, Audience::Everyone)],
        ),
    )
    .unwrap();
    out.flush().unwrap();
    assert_eq!(rows(5), vec![], "removed words are not written");
    words.restore(first, author, 2).unwrap();
    out.push(
        6,
        &w3e_packet(
            &h,
            vec![w3e_create(&h, 6, node(6), h.zone, Audience::Everyone)],
        ),
    )
    .unwrap();
    out.flush().unwrap();
    assert_eq!(rows(6), vec![first], "restored words are written again");
    // Hidden and shown again with no part between: the list is as it was, but a purge may have taken the words out of
    // the files a reader reads, so the next part writes the whole table again.
    words.remove(first, author, 3, Grade::Hidden).unwrap();
    words.restore(first, author, 4).unwrap();
    out.push(
        7,
        &w3e_packet(
            &h,
            vec![w3e_create(&h, 7, node(7), h.zone, Audience::Everyone)],
        ),
    )
    .unwrap();
    out.flush().unwrap();
    assert_eq!(
        rows(7),
        vec![first],
        "a hide and restore between parts: the whole table"
    );
    drop(out);
    // Started again, a writer holds nothing: its first part's text is the whole table.
    let mut again = open();
    again
        .push(
            8,
            &w3e_packet(
                &h,
                vec![w3e_create(&h, 8, node(8), h.zone, Audience::Everyone)],
            ),
        )
        .unwrap();
    again.flush().unwrap();
    assert_eq!(rows(8), vec![first]);
}

/// #7986: a viewer that crosses a hand-off reads no new baseline: it holds what it held of the old generation. The
/// new generation's parts write the words of the state's references it lacks, never assume the new baseline's text.
#[test]
fn a_hand_off_keeps_what_a_crossing_reader_holds() {
    let h = header();
    let d = scratch("part-words-handoff");
    let views = d.join("views");
    let store = directoryd::directory::store::Memory::default();
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([62; 16]), 0),
        )
        .unwrap(),
    );
    let author = Id::new(Scope([95; 16]), 1).unwrap();
    let first = words
        .write(b"a first name", Audience::Everyone, author)
        .unwrap();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: Replica::start(h.stored()).unwrap(),
            record: 0,
            checkpoint: None,
            text: Some(words.clone()),
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
    )
    .unwrap();
    let named = Id::new(Scope([96; 16]), 1).unwrap();
    let mut made = w3e_create(&h, 0, named, h.zone, Audience::Everyone);
    if let Body::Changes(c) = &mut made.body
        && let Change::Create { fields, .. } = &mut c[0].change
    {
        fields.insert(30, Value::Map(BTreeMap::from([(21, first.to_value())])));
    }
    let node = |seq: u64| Id::new(Scope([97; 16]), seq + 1).unwrap();
    out.push(0, &w3e_packet(&h, vec![made])).unwrap();
    out.flush().unwrap();
    // A reader that, as far as the writer knows, holds none of the state's words (as one whose read of part 0's text
    // was the whole table it lost is not; this stands for any held set smaller than the state's).
    out.held = Some(std::collections::BTreeSet::new());
    let before = out.generation_dir();
    out.rollover().unwrap();
    out.flush().unwrap();
    assert_ne!(out.generation_dir(), before, "the generation rolled over");
    assert!(out.handoff.is_some(), "with a hand-off a viewer crosses");
    assert_eq!(
        out.held,
        Some(std::collections::BTreeSet::new()),
        "what a crossing reader holds: the old held set, within the new state"
    );
    // So the new generation's next part writes the state's words that reader lacks.
    out.push(
        1,
        &w3e_packet(
            &h,
            vec![w3e_create(&h, 1, node(1), h.zone, Audience::Everyone)],
        ),
    )
    .unwrap();
    out.flush().unwrap();
    let text = fs::read(out.generation_dir().join("0.text")).unwrap();
    let Value::Array(rows) = decode(&text).unwrap().value else {
        panic!("a text file is a list")
    };
    let ids: Vec<Id> = rows
        .iter()
        .map(|r| match r {
            Value::Array(p) => replica::effects::read_id(&p[0]).unwrap(),
            _ => panic!("a row"),
        })
        .collect();
    assert_eq!(
        ids,
        vec![first],
        "the crossing reader is given the name's words"
    );
}

/// W7 (#2826): a text file whose words and list were read before a removal, and written after it (a part cut as the
/// removal ran, so the removal's own pass found no file), is settled by its writer without the removed row.
#[test]
fn w7_a_text_file_written_as_a_removal_lands_is_settled_without_its_words() {
    use sim::text::Grade;
    let d = scratch("w7-settle");
    let words = Store::open_dir(
        &d.join("words"),
        replica::ids::Minter::at(Scope([60; 16]), 0),
    )
    .unwrap();
    let a = Id::new(Scope([95; 16]), 1).unwrap();
    let gone = words
        .write(b"cut before the removal", Audience::Everyone, a)
        .unwrap();
    let kept = words.write(b"stays", Audience::Everyone, a).unwrap();
    let row = |r: Id, w: &[u8]| Value::Array(vec![r.to_value(), Value::Bytes(w.to_vec())]);
    let bytes = wire(Value::Array(vec![
        row(gone, b"cut before the removal"),
        row(kept, b"stays"),
    ]))
    .unwrap();
    let path = d.join("g").join("7.text");
    let rows = || -> Vec<Id> {
        let Value::Array(rows) = decode(&fs::read(&path).unwrap()).unwrap().value else {
            panic!("a text file is a list")
        };
        rows.iter()
            .map(|r| match r {
                Value::Array(p) => replica::effects::read_id(&p[0]).unwrap(),
                _ => panic!("a row"),
            })
            .collect()
    };
    let list = words.redactions();
    words.remove(gone, a, 1, Grade::Hidden).unwrap();
    derive(
        &path,
        purge_text(&bytes, &list)
            .unwrap()
            .as_deref()
            .unwrap_or(&bytes),
    )
    .unwrap();
    assert_eq!(
        rows(),
        vec![gone, kept],
        "written with the list read before"
    );
    settle(&words, &path, &bytes, list).unwrap();
    assert_eq!(rows(), vec![kept], "settled with the list now");
    let settled = fs::read(&path).unwrap();
    settle(&words, &path, &bytes, words.redactions()).unwrap();
    assert_eq!(fs::read(&path).unwrap(), settled, "nothing changed since");
    words.close();
    fs::remove_dir_all(&d).unwrap();
}

/// A part's group (#2803 follow-up, review finding 4) names its files in the order they were added, each synced
/// first, and the pointer (`last`) only once every other is named. A rename refused part way leaves the files before
/// it named, none after it, and no temporary file at all.
#[test]
fn a_group_names_its_files_in_order_and_a_refused_one_leaves_no_temporary() {
    NO_THREADS.set(true);
    let d = scratch("group-order");
    let (a, b, c, p) = (d.join("a"), d.join("b"), d.join("c"), d.join("pointer"));
    let mut g = Group::default();
    g.whole(&a, b"a").unwrap();
    g.immutable(&b, b"b").unwrap();
    g.whole(&c, b"c").unwrap();
    g.last(&p, b"p").unwrap();
    g.sync().unwrap();
    for f in [&a, &b, &c, &p] {
        assert!(!f.exists(), "{f:?} named before the group is");
    }
    g.name().unwrap();
    assert_eq!(fs::read(&a).unwrap(), b"a");
    assert_eq!(fs::read(&b).unwrap(), b"b");
    assert_eq!(fs::read(&c).unwrap(), b"c");
    assert!(!p.exists(), "the pointer named with the others");
    g.name_last().unwrap();
    assert_eq!(fs::read(&p).unwrap(), b"p");
    drop(g);
    // The second file's name is a folder holding a file, so its rename is refused.
    let (x, y, z, q) = (d.join("x"), d.join("y"), d.join("z"), d.join("q"));
    fs::create_dir_all(y.join("in")).unwrap();
    let mut g = Group::default();
    g.whole(&x, b"x").unwrap();
    g.whole(&y, b"y").unwrap();
    g.whole(&z, b"z").unwrap();
    g.last(&q, b"q").unwrap();
    g.sync().unwrap();
    assert!(g.name().is_err(), "a folder is not renamed over");
    drop(g);
    NO_THREADS.set(false);
    assert_eq!(fs::read(&x).unwrap(), b"x", "the file before it is named");
    assert!(y.is_dir() && !z.exists() && !q.exists(), "none after it is");
    let left: Vec<_> = fs::read_dir(&d)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".tmp"))
        .collect();
    assert!(left.is_empty(), "temporary files left: {left:?}");
    fs::remove_dir_all(&d).unwrap();
}

/// A writer killed during a part's group (#2803 follow-up, review finding 6) leaves up to one temporary file a file of
/// the group: the next open removes them, in the spool and in the views, and leaves a text write's own, which a
/// removal may be writing at once.
#[test]
fn a_writer_opening_removes_what_a_killed_group_left() {
    use directoryd::directory::store::Memory;
    let h = header();
    let d = scratch("group-temporaries");
    let (views, spool) = (d.join("views"), d.join("spool"));
    let store = Memory::default();
    let start = |initial, record, checkpoint| PublicStart {
        root: &views,
        header: &h,
        key: key(&h),
        initial,
        record,
        checkpoint,
        text: None,
        names: None,
        clock_seed: None,
        history: None,
    };
    let mut actual = Replica::start(h.stored()).unwrap();
    let mut out = PublicWriter::open_spooled(
        start(actual.frozen(), 0, None),
        &store,
        Closed::default(),
        Some((spool.clone(), "store".to_owned())),
    )
    .unwrap();
    let body = Id::new(Scope([73; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![w3e_create(&h, 0, body, h.zone, Audience::Everyone)],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let base = spool.join(&out.prefix);
    let (stream_dir, generation) = (out.dir.clone(), out.generation_dir());
    drop(out);
    let left = [
        base.join("objects")
            .join(format!("{}.tmp", "ab".repeat(32))),
        base.join("head.tmp"),
        stream_dir.join(format!("{POINTER}.tmp")),
        generation.join("7.tmp"),
        generation.join("7.text.tmp"),
    ];
    let text_write = generation.join("7.text.123-0.tmp");
    for f in left.iter().chain([&text_write]) {
        fs::write(f, b"torn").unwrap();
    }
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 1);
    let again = PublicWriter::open_spooled(
        start(actual.frozen(), 1, Some(cp)),
        &store,
        Closed::default(),
        Some((spool.clone(), "store".to_owned())),
    )
    .unwrap();
    drop(again);
    for f in &left {
        assert!(!f.exists(), "{f:?} is left");
    }
    assert!(
        text_write.exists(),
        "a text write's temporary is not the group's"
    );
    fs::remove_dir_all(&d).unwrap();
}

/// #5282: the stream writer's cuts at 1,000 agents were made cheaper without changing a byte. A fixed seed's log (Souls
/// made, words said, fields set, links and timers made and ended, things taken out, parts cut by world time) is
/// written by the public writer, and every file of its generation, its baseline and the reader's state hash to what
/// main wrote before the change (e72df671e). Also: every part read back in place says the sequences and times
/// `stream_effect` reads whole, and the references found in place are `references`'.
///
/// The pin was taken by running this test on main's writer: `view_out/mod.rs` as at e72df671e, with this branch's
/// `seq_at`, `refs_into` and `refs_of` appended (the test calls them; the writer there does not), and this
/// `tests.rs`. The test then fails only on the pin, printing main's hash.
#[test]
fn i5282_a_fixed_seed_writes_the_parts_main_wrote() {
    let (all, parts, whole) = i5282_run();
    assert!(parts > 40, "parts written: {parts}");
    assert!(
        whole > 0 && whole < parts,
        "both kinds of cut: {whole} whole of {parts}"
    );
    let got = replica::encode::to_hex(&replica::ids::sha256(&all));
    println!(
        "5282 fixed seed: {parts} parts, {whole} whole, {} bytes, sha256 {got}",
        all.len()
    );
    assert_eq!(got, I5282_MAIN, "the parts differ from main's");
}

/// The SHA-256 of [`i5282_run`]'s files: as on main (e72df671e) before #5282, except that contexts travel packed in
/// baseline format 2 and parts take the chain packer (stream-bytes-t3).
const I5282_MAIN: &str = "78fb99450f7fbc357cbc4604b0422b77616705eab8e66dbd2b7aa1e2d908d42f";

fn i5282_run() -> (Vec<u8>, u64, u64) {
    let h = header();
    let mut actual = Replica::restored(
        h.clone(),
        replica::tree::Tree::start(h.zone, h.kinds[0].clone()),
        0,
    );
    let d = scratch("5282-fixed-seed");
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let words = Arc::new(
        Store::open_dir(
            &d.join("words"),
            replica::ids::Minter::at(Scope([59; 16]), 0),
        )
        .unwrap(),
    );
    let mut out = PublicWriter::open_spooled(
        PublicStart {
            root: &d.join("views"),
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: Some(words.clone()),
            names: None,
            clock_seed: None,
            history: None,
        },
        &store,
        Closed::default(),
        None,
    )
    .unwrap();
    let everyone = Audience::Everyone;
    let id = |space: u8, n: u64| Id::new(Scope([space; 16]), n + 1).unwrap();
    let change = |seq: u64, node: Id, audience: Audience, c: Change| {
        w3e_effect(
            seq,
            node,
            audience,
            Body::Changes(vec![ChangeRec {
                change: c,
                rest: Rest::new(),
            }]),
        )
    };
    // A fixed seed (a 64-bit LCG): which Soul acts, and how.
    let mut seed: u64 = 5282;
    let mut next = |n: u64| {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (seed >> 33) % n
    };
    let souls = 24u64;
    let (mut live, mut links, mut timers) = (
        vec![false; souls as usize],
        std::collections::BTreeMap::new(),
        std::collections::BTreeMap::new(),
    );
    // Soul 0 now and then flies to a spot of the zone and lands a second later: the cuts it spans are whole.
    let destination = Pose {
        frame: Frame {
            node: h.zone,
            slot: None,
        },
        position: Vec3::new(5, 0, 5),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: h.zone,
            height: 0,
        },
    };
    let mut flight: Option<(Id, u64)> = None;
    // Souls 20 to 23 hold no links or timers; now and then one is taken out, for good.
    let mut gone = vec![false; souls as usize];
    let mut seq = 0u64;
    for record in 0..400u64 {
        let mut effects = Vec::new();
        if let Some((transfer, due)) = flight
            && record == due
        {
            effects.push(w3e_effect(
                seq,
                h.zone,
                everyone,
                Body::Transfer(replica::effects::TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ));
            seq += 1;
            flight = None;
        } else if flight.is_none() && live[0] && record % 37 == 36 {
            let transfer = id(0xd0, seq);
            let node = id(0xa0, 0);
            effects.push(w3e_effect(
                seq,
                node,
                everyone,
                Body::Transfer(replica::effects::TransferRec::Leave {
                    transfer,
                    node,
                    lineage: h.lineage,
                    zone: h.zone,
                    pose: destination,
                }),
            ));
            seq += 1;
            flight = Some((transfer, record + 20));
        }
        for _ in 0..1 + next(4) {
            let mut s = next(souls);
            if s == 0 && flight.is_some() || gone[s as usize] {
                s = 1;
            }
            let node = id(0xa0, s);
            if !live[s as usize] {
                // A Soul made, public or (one in five) private, with words on it.
                let audience = if s % 5 == 4 {
                    Audience::Of(node)
                } else {
                    everyone
                };
                effects.push(w3e_create(&h, seq, node, h.zone, audience));
                seq += 1;
                let said = words
                    .write(
                        format!("words of {s} at {record}").as_bytes(),
                        audience,
                        node,
                    )
                    .unwrap();
                effects.push(change(seq, node, audience, set(node, 5, said.to_value())));
                seq += 1;
                live[s as usize] = true;
            } else {
                let audience = if s % 5 == 4 {
                    Audience::Of(node)
                } else {
                    everyone
                };
                let plain = s < 20;
                if !plain && record % 53 == 52 {
                    effects.push(change(seq, node, audience, Change::Remove { node }));
                    gone[s as usize] = true;
                    seq += 1;
                    continue;
                }
                match next(20) {
                    0..=11 => effects.push(change(
                        seq,
                        node,
                        audience,
                        set(node, 1, Value::Uint(next(1000))),
                    )),
                    12..=13 => {
                        let said = words
                            .write(
                                format!("more of {s} at {record}").as_bytes(),
                                audience,
                                node,
                            )
                            .unwrap();
                        effects.push(change(seq, node, audience, set(node, 5, said.to_value())));
                    }
                    14..=15 => {
                        // A link between two public Souls.
                        let t = next(souls);
                        let to = id(0xa0, t);
                        if t != s
                            && live[t as usize]
                            && s % 5 != 4
                            && t % 5 != 4
                            && s != 0
                            && t != 0
                            && plain
                            && t < 20
                        {
                            let link = id(0xb0, seq);
                            links.insert(link, node);
                            effects.push(change(
                                seq,
                                node,
                                everyone,
                                Change::Link {
                                    link,
                                    ty: h.kinds[0].clone(),
                                    ends: [node, to],
                                    owner: replica::world_model::End::First,
                                    audience: everyone,
                                },
                            ));
                        } else {
                            effects.push(change(seq, node, audience, set(node, 1, Value::Uint(1))));
                        }
                    }
                    16 => match links.pop_first() {
                        Some((link, owner)) => {
                            effects.push(change(seq, owner, everyone, Change::Unlink { link }))
                        }
                        None => {
                            effects.push(change(seq, node, audience, set(node, 1, Value::Uint(2))))
                        }
                    },
                    17..=18 if s != 0 && plain => {
                        let timer = id(0xc0, seq);
                        timers.insert(timer, node);
                        effects.push(w3e_effect(
                            seq,
                            node,
                            audience,
                            Body::Timers(vec![replica::effects::TimerRec::Set {
                                timer,
                                due: 100_000_000 + seq as i64,
                                name: Name::new("souls:light").unwrap(),
                            }]),
                        ));
                    }
                    17..=18 => {
                        effects.push(change(seq, node, audience, set(node, 1, Value::Uint(4))))
                    }
                    _ => match timers.pop_first() {
                        Some((timer, owner)) => effects.push(w3e_effect(
                            seq,
                            owner,
                            if (0..souls).any(|i| id(0xa0, i) == owner && i % 5 == 4) {
                                Audience::Of(owner)
                            } else {
                                everyone
                            },
                            Body::Timers(vec![replica::effects::TimerRec::Clear { timer }]),
                        )),
                        None => {
                            effects.push(change(seq, node, audience, set(node, 1, Value::Uint(3))))
                        }
                    },
                }
                seq += 1;
            }
        }
        let bytes = w3e_packet(&h, effects);
        actual.apply_bytes(&bytes).unwrap();
        // Each record read back in place says what it says whole.
        for e in &Part::read(&bytes).unwrap().effects {
            let v = e.to_value();
            assert_eq!(
                seq_at(&h, &v).unwrap(),
                (e.envelope.sequence, e.envelope.at)
            );
            assert_eq!(refs_of(&v), references(&v));
        }
        out.push(record, &bytes).unwrap();
    }
    out.flush().unwrap();
    assert_eq!(
        out.public_player().state(),
        &project(&h, &actual.tree().to_state()).unwrap()
    );
    let state = out.public_player().state().clone();
    assert_eq!(refs_of(&state), references(&state));
    let mut all = Vec::new();
    for (name, bytes) in files(&out.generation_dir()) {
        all.extend(name.into_bytes());
        all.extend(bytes);
    }
    all.extend(&out.baseline);
    all.extend(wire(state).unwrap());
    let parts = out.public_player().next();
    let _ = fs::remove_dir_all(&d);
    (all, parts, out.whole_cuts)
}

/// The part writer's tests (2 Dec: at 1,000 agents the stream's thread was busy 98 % of its time, mostly waiting on
/// its parts' syncs, and viewers fell minutes behind): a spooled public writer, `generation_parts` a part (0: never),
/// and record `r` of a fixed log (a node made, then a field set to `r`).
fn beside_writer<'a>(
    views: &Path,
    spool: &Path,
    store: &'a directoryd::directory::store::Memory,
    h: &Header,
    generation_parts: u64,
) -> PublicWriter<&'a directoryd::directory::store::Memory> {
    let mut w = PublicWriter::open_spooled(
        PublicStart {
            root: views,
            header: h,
            key: key(h),
            initial: Replica::start(h.stored()).unwrap(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: None,
            history: None,
        },
        store,
        Closed::default(),
        Some((spool.to_owned(), "store".to_owned())),
    )
    .unwrap();
    w.generation_parts = generation_parts;
    // As a writer opened with this generation size: one stopped between a generation's last part and its rollover
    // rolls over at the open, at the same place (`open_spooled`).
    if w.rollover_due() && !w.fresh {
        w.rollover().unwrap();
        w.prune().unwrap();
        w.prune_store().unwrap();
        w.pointer(None).unwrap();
    }
    w
}

/// What a viewer reads now is on the disk: the generation the pointer names has its baseline, and its newest part,
/// with its text.
fn beside_shown_is_written(views: &Path, at: &str) {
    let pointer = fs::read(views.join(POINTER)).unwrap();
    let generation = match object_map(&pointer).unwrap().get(&8) {
        Some(Value::Bytes(id)) => replica::encode::to_hex(id),
        other => panic!("{at}: the pointer names no generation: {other:?}"),
    };
    let dir = views.join("g").join(generation);
    assert!(
        dir.join("baseline").is_file(),
        "{at}: the pointer's baseline"
    );
    if let Some(n) = stream::Pointer::read(&pointer).unwrap().newest {
        assert!(
            dir.join(n.to_string()).is_file(),
            "{at}: the pointer's part {n}"
        );
        assert!(
            dir.join(format!("{n}.text")).is_file(),
            "{at}: the pointer's part {n}'s text"
        );
    }
}

fn beside_record(h: &Header, r: u64) -> Vec<u8> {
    let body = Id::new(Scope([74; 16]), 1).unwrap();
    let effect = if r == 0 {
        w3e_create(h, 0, body, h.zone, Audience::Everyone)
    } else {
        w3e_effect(
            r,
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: set(body, 40, Value::Uint(r)),
                rest: Rest::new(),
            }]),
        )
    };
    w3e_packet(h, vec![effect])
}

/// Every file of every generation, by generation: what a viewer can read (the pointer aside, whose anchor is the
/// wall clock's).
fn beside_generations<S>(w: &PublicWriter<S>) -> BTreeMap<String, Vec<(String, Vec<u8>)>> {
    let mut out = BTreeMap::new();
    for e in fs::read_dir(w.dir.join("g")).unwrap() {
        let e = e.unwrap();
        out.insert(e.file_name().into_string().unwrap(), files(&e.path()));
    }
    out
}

/// A slow disk holds back the part writer's thread, never the stream's: with the part writer's own syncs taking 300 ms
/// each (at least one a part), the stream's thread cuts eight parts in far less time than one such sync a part would
/// take, while its parts are still being written; no record is acknowledged before its part is named; once written,
/// every part is on the disk, in order, and the pointer names the last.
#[test]
#[allow(clippy::disallowed_methods)]
fn a_slow_disk_holds_the_part_writer_not_the_stream_thread() {
    use directoryd::directory::store::Memory;
    let h = header();
    let d = scratch("beside-slow-disk");
    let store = Memory::default();
    let mut out = beside_writer(&d.join("views"), &d.join("spool"), &store, &h, 0);
    let opened = out.durable_cursor();
    super::io::SLOW_SYNC_MS.set(300);
    out.write_beside().unwrap();
    assert_eq!(
        super::io::SLOW_SYNC_MS.get(),
        0,
        "the slow disk is the part writer's"
    );
    let began = std::time::Instant::now();
    for r in 0..8 {
        out.push(r, &beside_record(&h, r)).unwrap();
        out.flush().unwrap();
        let acked = out.durable_cursor();
        assert!(acked <= out.source_cursor());
        // A record a part, record `n` in part `n`: an acknowledged record's part is named.
        if acked > opened {
            assert!(
                out.generation_dir().join((acked - 1).to_string()).is_file(),
                "record {} acknowledged before its part is named",
                acked - 1
            );
        }
    }
    let cut = began.elapsed();
    let behind = out.durable_cursor();
    out.wait_written().unwrap();
    let written = began.elapsed();
    println!(
        "8 parts cut in {cut:?}, written in {written:?}; acknowledged at the last cut: {behind}"
    );
    assert_eq!(out.public_player().next(), 8, "a part a record");
    assert!(
        written >= Duration::from_millis(8 * 300),
        "each part waited on a slow sync: {written:?}"
    );
    assert!(
        cut < Duration::from_millis(4 * 300),
        "the stream's thread waited on the disk: {cut:?} for 8 parts"
    );
    assert!(
        behind < 8 && behind >= opened,
        "acknowledged ahead of the disk: {behind}"
    );
    assert_eq!(
        out.durable_cursor(),
        8,
        "every record acknowledged once written"
    );
    for n in 0..8 {
        assert!(
            out.generation_dir().join(n.to_string()).is_file(),
            "part {n}"
        );
    }
    let pointer = stream::Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap()).unwrap();
    assert_eq!(pointer.newest, Some(7), "the pointer names the last part");
    drop(out);
    fs::remove_dir_all(&d).unwrap();
}

/// A spooled public writer on a wall clock the test moves ([`super::io::TEST_WALL`]), its world begun at `real`, and
/// its own count of how late its parts were named (#8091).
fn named_writer<'a>(
    d: &Path,
    store: &'a directoryd::directory::store::Memory,
    h: &Header,
    real: i64,
) -> (
    PublicWriter<&'a directoryd::directory::store::Memory>,
    Arc<std::sync::atomic::AtomicI64>,
) {
    let wall = Arc::new(std::sync::atomic::AtomicI64::new(real));
    super::io::TEST_WALL.set(Some(Arc::clone(&wall)));
    let mut w = PublicWriter::open_spooled(
        PublicStart {
            root: &d.join("views"),
            header: h,
            key: key(h),
            initial: Replica::start(h.stored()).unwrap(),
            record: 0,
            checkpoint: None,
            text: None,
            names: None,
            clock_seed: Some(Mapping::new(0, real, 1, 1).unwrap()),
            history: None,
        },
        store,
        Closed::default(),
        Some((d.join("spool"), "store".to_owned())),
    )
    .unwrap();
    w.named = Arc::default();
    (w, wall)
}

/// Record `r` cut as a part, `after` µs after its half second ended by the test's clock.
fn named_part<S: ObjectStore>(
    w: &mut PublicWriter<S>,
    wall: &std::sync::atomic::AtomicI64,
    h: &Header,
    real: i64,
    r: u64,
    after: i64,
) {
    w.push(r, &beside_record(h, r)).unwrap();
    let end = (w.window.expect("an open half second") + 1) * stream::PERIOD_US;
    wall.store(real + end + after, std::sync::atomic::Ordering::Relaxed);
    w.flush().unwrap();
}

/// What `stream_named` says of a writer's parts: its count, max (µs), and how many over 250 ms and 500 ms.
fn named_says<S>(w: &PublicWriter<S>) -> [i128; 4] {
    let mut o = String::new();
    w.named.json(&mut o);
    let v = replica::rules::json::parse(&o).expect("json");
    ["count", "max_us", "over_250_ms", "over_500_ms"].map(|k| match v.get(k) {
        Some(replica::rules::json::Value::Int(n)) => *n,
        other => panic!("{k}: {other:?} in {o}"),
    })
}

/// #8091 A1: each part is counted when its pointer is in place, by how long after its half second ended. Three on time
/// (one closed before its end is 0, not a wrap), then one cut on time whose files the disk holds 300 ms on the part
/// writer's thread: late by what a viewer waited, not by when it was cut.
#[test]
fn a_part_is_counted_by_how_late_its_pointer_was_put_in_place() {
    let real = 1_000_000_000_000;
    let h = header();
    let d = scratch("named-late");
    let store = directoryd::directory::store::Memory::default();
    let (mut out, wall) = named_writer(&d, &store, &h, real);
    assert_eq!(named_says(&out), [0, 0, 0, 0], "no part yet");
    for (r, after) in [(0, 40_000), (1, -100_000), (2, 250_000)] {
        named_part(&mut out, &wall, &h, real, r, after);
    }
    assert_eq!(named_says(&out), [3, 250_000, 0, 0], "three on time");
    super::io::SLOW_SYNC_MS.set(300);
    out.write_beside().unwrap();
    named_part(&mut out, &wall, &h, real, 3, 40_000);
    out.wait_written().unwrap();
    assert_eq!(named_says(&out), [4, 340_000, 1, 0], "one named late");
    drop(out);
    fs::remove_dir_all(&d).unwrap();
}

/// #8091: only parts are counted. A still world's quiet pointers, however late, and the pointer an open writes again
/// over old parts are not; a part whose pointer waits for a new generation's baseline is, once.
#[test]
fn a_quiet_pointer_is_not_a_part_named_and_a_rollovers_part_is_one() {
    let real = 1_000_000_000_000;
    let h = header();
    let d = scratch("named-quiet");
    let store = directoryd::directory::store::Memory::default();
    let (mut out, wall) = named_writer(&d, &store, &h, real);
    out.generation_parts = 2;
    for r in 0..5 {
        named_part(&mut out, &wall, &h, real, r, 600_000);
    }
    assert_eq!(
        named_says(&out),
        [5, 600_000, 5, 5],
        "two rollovers in five parts"
    );
    let quiet = |out: &PublicWriter<_>| {
        Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap())
            .unwrap()
            .quiet_until
    };
    assert_eq!(quiet(&out), None);
    for s in 10..20 {
        wall.store(real + s * 1_000_000, std::sync::atomic::Ordering::Relaxed);
        out.idle(real + s * 1_000_000).unwrap();
    }
    assert!(
        quiet(&out).is_some(),
        "the world is still, and its pointer says so"
    );
    assert_eq!(named_says(&out), [5, 600_000, 5, 5], "no part, no count");
    drop(out);
    let (again, _) = named_writer(&d, &store, &h, real);
    assert_eq!(
        named_says(&again),
        [0, 0, 0, 0],
        "the same parts, not named anew"
    );
    drop(again);
    fs::remove_dir_all(&d).unwrap();
}

/// Record `r` of a world that stands still between its records: the node made, then a field set to `r`, at world time
/// `at`.
fn still_record(h: &Header, r: u64, at: i64) -> Vec<u8> {
    let body = Id::new(Scope([74; 16]), 1).unwrap();
    let mut effect = if r == 0 {
        w3e_create(h, 0, body, h.zone, Audience::Everyone)
    } else {
        w3e_effect(
            r,
            body,
            Audience::Everyone,
            Body::Changes(vec![ChangeRec {
                change: set(body, 40, Value::Uint(r)),
                rest: Rest::new(),
            }]),
        )
    };
    effect.envelope.at = at;
    w3e_packet(h, vec![effect])
}

/// The steps the part writer's thread has not done, the one at hand included.
fn undone<S>(w: &PublicWriter<S>) -> u64 {
    let files = w.files.as_ref().expect("a part writer's thread");
    files.undone.load(std::sync::atomic::Ordering::Acquire)
}

/// #8092: on a disk whose sync takes longer than a still world's pointers are apart, they never queue ahead of the next
/// part. Six still seconds, an idle every 20 ms as the stream's thread makes them: at most the one step at hand is ever
/// undone, so the part after them waits for that one alone. Counted in steps, not seconds: a faster or a slower machine
/// only has fewer to count. Before, 59 of them were written ahead of the part, 220 ms each.
#[test]
fn a_still_spell_on_a_slow_disk_never_queues_ahead_of_the_next_part() {
    let real = 1_000_000_000_000;
    let h = header();
    let d = scratch("still-slow-disk");
    let store = directoryd::directory::store::Memory::default();
    let (mut out, _) = named_writer(&d, &store, &h, real);
    // A sync on this disk takes its time, and is not a step of a test's clock.
    super::io::TEST_WALL.set(None);
    super::io::SLOW_SYNC_MS.set(220);
    out.write_beside().unwrap();
    out.push(0, &still_record(&h, 0, 0)).unwrap();
    out.idle(real + 600_000).unwrap();
    assert_eq!(out.public_player().next(), 1, "the first part is cut");
    out.wait_written().unwrap();
    let mut most = 0;
    for ms in (600..6_600).step_by(20) {
        out.idle(real + ms * 1_000).unwrap();
        most = most.max(undone(&out));
    }
    // A body moves: its half second is cut behind at most the step at hand.
    out.push(1, &still_record(&h, 1, 6_550_000)).unwrap();
    out.idle(real + 7_200_000).unwrap();
    assert_eq!(out.public_player().next(), 2, "the next part is cut");
    let ahead = undone(&out).saturating_sub(1);
    println!("steps undone at most in the still spell: {most}; ahead of the part: {ahead}");
    assert!(most <= 1, "{most} steps undone in a still spell");
    assert!(ahead <= 1, "the part waits behind {ahead} steps");
    out.wait_written().unwrap();
    let shown =
        |out: &PublicWriter<_>| Pointer::read(&fs::read(out.dir.join(POINTER)).unwrap()).unwrap();
    assert_eq!(shown(&out).newest, Some(1), "the part is named");
    // The world is still again: the first idle after the writer is done says so, up to then.
    assert!(out.quiet_now(real + 9_100_000).unwrap());
    // Going to sleep, its pointer is made though the writer is at the one before.
    out.sleep(real + 9_200_000, None).unwrap();
    assert_eq!(shown(&out).quiet_until, Some(9_100_000));
    drop(out);
    fs::remove_dir_all(&d).unwrap();
}

/// #8092: a disk that keeps up sees no change: a still minute's pointers are one each 100 ms of world time, as before.
#[test]
fn a_still_minute_on_a_disk_that_keeps_up_has_every_pointer() {
    let real = 1_000_000_000_000;
    let h = header();
    let d = scratch("still-fast-disk");
    let store = directoryd::directory::store::Memory::default();
    let (mut out, _) = named_writer(&d, &store, &h, real);
    out.write_beside().unwrap();
    out.push(0, &still_record(&h, 0, 0)).unwrap();
    out.idle(real + 600_000).unwrap();
    let mut made = 0;
    for ms in (620..=60_600).step_by(20) {
        // The disk has done what it was given 20 ms ago.
        out.wait_written().unwrap();
        made += u64::from(out.quiet_now(real + ms * 1_000).unwrap());
    }
    assert_eq!(made, 600);
    drop(out);
    fs::remove_dir_all(&d).unwrap();
}

/// #8092: what a viewer reads never goes back, on a slow disk, through still spells, parts and generation changes: the
/// generation, its newest part and how far the world is told of only go on, and what the pointer names is on the disk.
/// After a restart the generation and its newest part are no older, and the first still pointer is past the last.
#[test]
fn a_pointer_never_goes_back_on_a_slow_disk() {
    let real = 1_000_000_000_000;
    let h = header();
    let d = scratch("still-no-return");
    let store = directoryd::directory::store::Memory::default();
    let (mut out, _) = named_writer(&d, &store, &h, real);
    out.generation_parts = 3;
    super::io::TEST_WALL.set(None);
    super::io::SLOW_SYNC_MS.set(3);
    out.write_beside().unwrap();
    let mut generations: Vec<Vec<u8>> = Vec::new();
    let mut last = (0, None, i64::MIN);
    let mut look = |out: &PublicWriter<_>, through: bool, at: &str| {
        let Ok(bytes) = fs::read(out.dir.join(POINTER)) else {
            return;
        };
        let p = Pointer::read(&bytes).unwrap();
        let Some(Value::Bytes(id)) = object_map(&bytes).unwrap().remove(&8) else {
            panic!("{at}: no generation");
        };
        let g = generations
            .iter()
            .position(|x| *x == id)
            .unwrap_or_else(|| {
                generations.push(id);
                generations.len() - 1
            });
        let to = p.newest_to.max(p.quiet_until).unwrap_or(i64::MIN);
        assert!(
            (g, p.newest) >= (last.0, last.1),
            "{at}: {g} {:?} after {last:?}",
            p.newest
        );
        assert!(
            !through || to >= last.2,
            "{at}: told to {to} after {last:?}"
        );
        beside_shown_is_written(&out.dir, at);
        last = (g, p.newest, to.max(last.2));
    };
    // A move every 1.3 s of a world otherwise still, for 13 s.
    let mut r = 0;
    for ms in (0..13_000).step_by(20) {
        if ms == r * 1_300 {
            // The writer has caught up before each move, so no part's pointer goes unseen.
            out.wait_written().unwrap();
            look(&out, true, &format!("before the move at {ms} ms"));
            out.push(r as u64, &still_record(&h, r as u64, ms * 1_000))
                .unwrap();
            r += 1;
        }
        out.idle(real + ms * 1_000).unwrap();
        look(&out, true, &format!("{ms} ms"));
    }
    out.wait_written().unwrap();
    look(&out, true, "written");
    drop(out);
    let (mut again, _) = named_writer(&d, &store, &h, real);
    super::io::TEST_WALL.set(None);
    again.write_beside().unwrap();
    look(&again, false, "started again");
    assert!(again.quiet_now(real + 14_000_000).unwrap());
    again.wait_written().unwrap();
    look(&again, true, "still after the restart");
    assert!(generations.len() >= 3, "{} generations", generations.len());
    drop(again);
    fs::remove_dir_all(&d).unwrap();
}

/// A kill anywhere in the part writer's work (before any of its files is named, between a part's recovery objects,
/// its head, its files and its pointer, inside a rollover) loses nothing it acknowledged: the records it said were in
/// published parts ([`PublicWriter::durable_cursor`]) are in what a restart recovers from the disk, and once the
/// restart has taken the log again from there, every generation's files are, byte for byte, those of a writer that
/// was never killed (none lost, none twice, in the same order), and its public state is the same.
#[test]
fn a_kill_in_the_part_writer_loses_nothing_it_acknowledged() {
    use directoryd::directory::store::Memory;
    const RECORDS: u64 = 10;
    let h = header();
    let d = scratch("beside-kill");
    // The reference: written here, never killed, a generation every 3 parts (so rollovers are among the kill points).
    let reference = {
        let store = Memory::default();
        let mut w = beside_writer(&d.join("ref-views"), &d.join("ref-spool"), &store, &h, 3);
        for r in 0..RECORDS {
            w.push(r, &beside_record(&h, r)).unwrap();
            w.flush().unwrap();
        }
        (
            beside_generations(&w),
            w.public_player().hash().unwrap(),
            w.public_player().next(),
        )
    };
    assert!(reference.0.len() >= 3, "rollovers: {}", reference.0.len());
    let mut kills = 0;
    for at in 1..=120u64 {
        let run = d.join(format!("kill-{at}"));
        let (views, spool) = (run.join("views"), run.join("spool"));
        let store = Memory::default();
        let mut out = beside_writer(&views, &spool, &store, &h, 3);
        super::io::KILL_AT.set(at);
        out.write_beside().unwrap();
        let mut stopped = None;
        for r in 0..RECORDS {
            let step = out
                .push(r, &beside_record(&h, r))
                .and_then(|()| out.flush());
            if let Err(e) = step {
                stopped = Some(e);
                break;
            }
        }
        if stopped.is_none()
            && let Err(e) = out.wait_written()
        {
            stopped = Some(e);
        }
        let acknowledged = out.durable_cursor();
        if let Some(e) = &stopped {
            kills += 1;
            assert_eq!(e.name, "stream-write", "a kill stops the stream: {e:?}");
            assert!(acknowledged < RECORDS, "kill {at}: all acknowledged");
        }
        // The disk at the kill, before a restart writes anything: what the pointer shows is there.
        beside_shown_is_written(&out.dir, &format!("kill at name {at}"));
        drop(out);
        let mut again = beside_writer(&views, &spool, &store, &h, 3);
        assert!(
            again.source_cursor() >= acknowledged,
            "kill at name {at}: {acknowledged} acknowledged, {} recovered",
            again.source_cursor()
        );
        for r in again.source_cursor()..RECORDS {
            again.push(r, &beside_record(&h, r)).unwrap();
            again.flush().unwrap();
        }
        assert_eq!(
            again.public_player().next(),
            reference.2,
            "kill at name {at}: parts"
        );
        assert_eq!(
            again.public_player().hash().unwrap(),
            reference.1,
            "kill at name {at}: public state"
        );
        assert_eq!(
            beside_generations(&again),
            reference.0,
            "kill at name {at}: the files on the disk"
        );
    }
    println!("{kills} kills, each recovered to the reference");
    assert!(kills >= 10, "kills staged: {kills}");
    fs::remove_dir_all(&d).unwrap();
}

/// #6010 M23.3: a writer killed mid-part (records pushed, not yet cut) and reopened from the Store with its views gone
/// writes every part of its generation again byte for byte, holding none of the replayed parts' entries, and with the
/// killed records pushed again cuts what a writer never stopped cuts. Parts of several records each, structural
/// (creates) and simple (fields set), so both ways a record is taken are replayed.
#[test]
fn m23_a_writer_killed_mid_part_writes_the_same_files_again() {
    let h = header();
    let a = Id::new(Scope([73; 16]), 1).unwrap();
    let b = Id::new(Scope([74; 16]), 1).unwrap();
    let record = |r: u64| {
        let node = if r.is_multiple_of(2) { a } else { b };
        let effect = match r {
            0 | 1 => w3e_create(&h, r, node, h.zone, Audience::Everyone),
            _ => w3e_effect(
                r,
                node,
                Audience::Everyone,
                Body::Changes(vec![ChangeRec {
                    change: set(node, 40, Value::Uint(r)),
                    rest: Rest::new(),
                }]),
            ),
        };
        w3e_packet(&h, vec![effect])
    };
    // Cut after records 1, 3 and 4; records 5 and 6 are pushed when the writer is killed.
    const CUTS: [u64; 3] = [1, 3, 4];
    const RECORDS: u64 = 7;
    let run = |tag: &str, kill: bool| {
        let d = scratch(tag);
        let views = d.join("views");
        let store = directoryd::directory::store::Memory::default();
        let open = || {
            PublicWriter::open(
                PublicStart {
                    root: &views,
                    header: &h,
                    key: key(&h),
                    initial: Replica::start(h.stored()).unwrap(),
                    record: 0,
                    checkpoint: None,
                    text: None,
                    names: None,
                    clock_seed: None,
                    history: None,
                },
                &store,
            )
            .unwrap()
        };
        let mut out = open();
        for r in 0..RECORDS {
            out.push(r, &record(r)).unwrap();
            if CUTS.contains(&r) {
                out.flush().unwrap();
            }
        }
        if kill {
            let dir = out.generation_dir();
            let published = files(&dir);
            assert!(published.len() >= 3, "parts published: {published:?}");
            assert!(!out.records.is_empty(), "the killed part holds entries");
            drop(out);
            fs::remove_dir_all(&views).unwrap();
            out = open();
            assert_eq!(files(&dir), published, "the parts written again");
            assert!(out.records.is_empty(), "no replayed entry is held");
            assert_eq!(out.source_cursor(), 5);
            for r in out.source_cursor()..RECORDS {
                out.push(r, &record(r)).unwrap();
            }
        }
        out.flush().unwrap();
        let written = (
            files(&out.generation_dir()),
            out.public_player().hash().unwrap(),
        );
        drop(out);
        fs::remove_dir_all(&d).unwrap();
        written
    };
    assert_eq!(run("m23-killed", true), run("m23-straight", false));
}

/// #6010 M23.3: a legacy seed's bootstrap records keep their entries through a restart: a writer killed before it cut
/// the remainder, reopened from the Store, cuts the same remainder as one never stopped, its public entry in it.
#[test]
fn m23_a_legacy_seed_still_cuts_its_remainder_after_a_restart() {
    let h = header();
    let body = Id::new(Scope([75; 16]), 1).unwrap();
    let hidden = Id::new(Scope([76; 16]), 1).unwrap();
    let public = w3e_create(&h, 0, body, h.zone, Audience::Everyone);
    let later = w3e_effect(
        2,
        body,
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: set(body, 40, Value::Uint(7)),
            rest: Rest::new(),
        }]),
    );
    let original = w3e_packet(
        &h,
        vec![
            public.clone(),
            w3e_create(&h, 1, hidden, h.zone, Audience::Of(hidden)),
            later,
        ],
    );
    let run = |tag: &str, kill: bool| {
        let d = scratch(tag);
        let views = d.join("views");
        let mut legacy = Writer::create(&views, &h, &key(&h), (0, 0)).unwrap();
        legacy.frame(&frame(vec![public.to_value()])).unwrap();
        legacy.flush().unwrap();
        let history = sim::log::Recovered {
            header: None,
            first: 0,
            start: 0,
            records: vec![original.clone()],
            end: 0,
            last_crc: 0,
            torn: None,
        };
        let store = directoryd::directory::store::Memory::default();
        let open = |history| {
            PublicWriter::open(
                PublicStart {
                    root: &views,
                    header: &h,
                    key: key(&h),
                    initial: Replica::start(h.stored()).unwrap(),
                    record: 0,
                    checkpoint: None,
                    text: None,
                    names: None,
                    clock_seed: None,
                    history,
                },
                &store,
            )
            .unwrap()
        };
        let mut out = open(Some(&history));
        if kill {
            drop(out);
            fs::remove_dir_all(&views).unwrap();
            out = open(None);
        }
        out.flush().unwrap();
        let remainder = fs::read(out.generation_dir().join("0")).unwrap();
        drop(out);
        fs::remove_dir_all(&d).unwrap();
        remainder
    };
    let remainder = run("m23-legacy-straight", false);
    assert_eq!(StreamPart::read(&remainder).unwrap().entries, 1);
    assert_eq!(run("m23-legacy-killed", true), remainder);
}

#[test]
/// M25 (#6012): a still interval projects the world once and reads the published state in place, never a copy of it;
/// a rollover reads its new baseline into a player once and copies the published state once, for that baseline.
fn m25_a_still_interval_and_a_rollover_copy_the_published_state_at_most_once() {
    let h = header();
    let d = scratch("m25-copies");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let initial = actual.frozen();
    let start = |initial: Replica| PublicStart {
        root: &views,
        header: &h,
        key: key(&h),
        initial,
        record: 0,
        checkpoint: Some(cp.clone()),
        text: None,
        names: None,
        clock_seed: Some(mapping),
        history: None,
    };
    let mut out = PublicWriter::open(start(actual.frozen()), &store).unwrap();
    // What the writer keeps of its baseline is that of the bytes it wrote, at the open and at each rollover.
    let kept = |out: &PublicWriter<_>| {
        let file = fs::read(out.generation_dir().join("baseline")).unwrap();
        assert_eq!(file, out.baseline, "the baseline file is the generation's");
        assert_eq!(out.baseline_id, baseline_identity(&file));
    };
    kept(&out);
    let thing = Id::new(Scope([0x25; 16]), 1).unwrap();
    let first = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            w3e_create(&h, 1, thing, h.zone, Audience::Everyone),
        ],
    );
    actual.apply_bytes(&first).unwrap();
    out.push(0, &first).unwrap();
    out.flush().unwrap();
    let counts = || {
        (
            tests::IDLE_PROJECTIONS.get(),
            tests::STATE_COPIES.get(),
            tests::BASELINE_STARTS.get(),
        )
    };
    // One still interval: the world is projected once and compared with the published state in place.
    out.still_at = None;
    let before = counts();
    assert!(out.quiet_now(real + 2_000_000).unwrap(), "still");
    let after = counts();
    assert_eq!(after.0 - before.0, 1, "one projection");
    assert_eq!(after.1 - before.1, 0, "no copy of the published state");
    // One rollover, after the next part: its baseline is read into a player once, the state copied once for it.
    out.generation_parts = 2;
    let gen0 = out.generation_dir();
    let p = w3e_packet(&h, vec![i3948_set(2, thing, 1)]);
    actual.apply_bytes(&p).unwrap();
    out.push(1, &p).unwrap();
    let before = counts();
    out.flush().unwrap();
    let after = counts();
    assert_ne!(out.generation_dir(), gen0, "rolled over");
    assert_eq!(after.2 - before.2, 1, "one start of the new baseline");
    assert_eq!(after.1 - before.1, 1, "one copy of the published state");
    kept(&out);
    let state = out.player.state().clone();
    drop(out);
    // A restart reads the baseline from the generation's seed: the same one, and the same state.
    let again = PublicWriter::open(start(initial), &store).unwrap();
    kept(&again);
    assert_eq!(again.player.state(), &state);
    drop(again);
    fs::remove_dir_all(&d).unwrap();
}

/// #6808 A1 and A4: the public writer counts the started joint activities with two or more members, of any kind,
/// from its own copy: a started two-member activity is one; a proposed one, a started one left with one member and a
/// private one are not; a world with none is 0. It counts at most every 10 s of world time.
#[test]
fn the_started_joint_activities_with_two_members_are_counted_every_ten_seconds() {
    use replica::activity::{Member, Node, State};
    let h = header();
    let d = scratch("activities");
    let views = d.join("views");
    let real = 1_000_000_000_000;
    let mapping = Mapping::new(0, real, 1, 1).unwrap();
    let mut actual = Replica::start(h.stored()).unwrap();
    let cp = w3e_checkpoint(&d.join("cp"), &h, &mut actual, 0);
    let store = directoryd::directory::store::Memory::default();
    let mut out = PublicWriter::open(
        PublicStart {
            root: &views,
            header: &h,
            key: key(&h),
            initial: actual.frozen(),
            record: 0,
            checkpoint: Some(cp),
            text: None,
            names: None,
            clock_seed: Some(mapping),
            history: None,
        },
        &store,
    )
    .unwrap();
    let id = |i| Id::new(Scope([0x68; 16]), i).unwrap();
    let member = |i| Member {
        role: Name::new("souls:any").unwrap(),
        body: id(100 + i),
        soul: id(200 + i),
        link: id(300 + i),
        intent: id(400 + i),
    };
    let activity = |state, members: u64| {
        Node {
            revision: 1,
            state,
            expires: 0,
            members: (0..members).map(member).collect(),
            pairs: Vec::new(),
        }
        .fields()
    };
    // An activity node of the fixture's first kind (no kind is named): `fields` its activity fields.
    let made = |seq, node, audience, fields| {
        let mut e = w3e_create(&h, seq, node, h.zone, audience);
        if let Body::Changes(c) = &mut e.body
            && let Change::Create { fields: f, .. } = &mut c[0].change
        {
            *f = fields;
        }
        e
    };
    // The first count is at once (the writer's clock seed maps world time from the start).
    assert_eq!(out.activities(real), Some(0), "a world with none is 0");
    assert_eq!(
        out.activities(real + 1_000_000),
        None,
        "not again within 10 s"
    );
    let packet = w3e_packet(
        &h,
        vec![
            w3e_effect(
                0,
                h.zone,
                Audience::Everyone,
                Body::Time(vec![TimeEffect::Mapping(mapping)]),
            ),
            made(1, id(1), Audience::Everyone, activity(State::Started, 2)),
            made(2, id(2), Audience::Everyone, activity(State::Proposed, 2)),
            made(3, id(3), Audience::Everyone, activity(State::Started, 1)),
            made(4, id(4), Audience::Of(id(1)), activity(State::Started, 2)),
        ],
    );
    actual.apply_bytes(&packet).unwrap();
    out.push(0, &packet).unwrap();
    out.flush().unwrap();
    assert_eq!(
        out.activities(real + 9_999_999),
        None,
        "at most every 10 s of world time"
    );
    assert_eq!(out.activities(real + 10_000_000), Some(1));
    // The one left alone is joined again: counted at the next count, not before.
    let mut joined = w3e_effect(
        5,
        id(3),
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: set(id(3), replica::activity::F_MEMBERS, {
                let mut two = activity(State::Started, 2);
                two.remove(&replica::activity::F_MEMBERS).unwrap()
            }),
            rest: Rest::new(),
        }]),
    );
    joined.envelope.at = 11_000_000;
    let packet = w3e_packet(&h, vec![joined]);
    actual.apply_bytes(&packet).unwrap();
    out.push(1, &packet).unwrap();
    out.flush().unwrap();
    assert_eq!(out.activities(real + 12_000_000), None);
    assert_eq!(out.activities(real + 20_000_000), Some(2));
}
