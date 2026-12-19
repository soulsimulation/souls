//! The stream writer (Engine v2 V1, #2710): it follows one key of the view tier (R3) and writes its frames as the
//! numbered files of `replica::stream`, which a reader plays with no other connection. The formats and the reader are
//! there; this is the writer.
//!
//! 1. **Only what is on the disk.** The writer is a subscriber of the tier, which reads ticks once K4 has synced them,
//!    so a part never holds an effect the log could lose.
//! 2. **Decoded once before publishing.** The records of a stretch are assembled into one T6 part, read back
//!    (`Part::read`) and applied to the writer's own copy of the view (R1's replica): a part the copy refuses is never
//!    written, and the copy's state hash is what every tenth part carries.
//! 3. **A part is cut by world time**, every [`stream::PERIOD_US`], when the first record of a later stretch arrives
//!    (or once its time has passed, rule 11, or on [`Writer::flush`]); it is numbered in the order written. A stretch
//!    with no records writes no part.
//! 4. **Temporary name, then rename.** Each file is written whole under `<name>.tmp` and renamed to its name, so a
//!    writer killed mid-write leaves no broken file under a final name, and a cache never keeps half a part. The
//!    pointer is written after its part, the same way.
//! 5. **No wall clock here.** The world's clock hands the writer its anchor (a world time and the wall time it fell
//!    at) when the writer starts; the writer copies it into the pointer and never reads a clock (K7).
//! 6. **A gap ends the stream.** A subscriber that fell behind is handed a snapshot (R3 rule 6), which a numbered
//!    stream cannot carry yet: the writer stops with `stream-gap` rather than write a stream that skips.
//!
//! 7. **The view's gaps are declared.** A view skips the entries it does not hold (another audience's, or outside its
//!    node), so its records' sequences jump. Each jump is written in the part that holds the record after it
//!    (`replica::stream` rule 6), and the writer's copy applies the part with those gaps and no others.
//! 8. **A fork's stream starts at its head** (#3300; [`Writer::fork`]). A fork (K6) starts mid-sequence, with a state
//!    that a reader starting from the root alone has never seen. Its part 0 carries that state as ordinary T6
//!    entries: one that sets the root's fields, creates the view's nodes (parents first) and its links; one with the
//!    zone's time effects; one per node with timers. They are numbered just below the fork's next sequence, the
//!    sequences before them declared as one gap (rule 7), so any reader plays part 0 as it plays any part, and part 0
//!    always carries the state hash. The header written is the fork's, with the kinds the state rests on added, the
//!    root's first, when it does not list them (K6's head lists none). The view's nodes are its key's subtree in its
//!    audience, as a snapshot holds them (R3 rule 6), so the key must be the zone's root (`stream-start-node`); a node
//!    in motion is refused as `stream-start-moving` (a fork has removed its bodies), and a link whose owning end is
//!    not in the view is left out.
//!    A checkpoint continuation uses [`Writer::resume`]: its exact recorded hand-offs are seeded canonically,
//!    and its real-time observations are mapped through published and pending mapping records. The new-fork
//!    moving-state guard remains unchanged. Transfer checkpoint state is explicitly refused until it has a seed.
//! 9. **A subtree carried in goes with its arrive.** A view that did not hold an arrival's leave writes the subtree as
//!    it was in flight, and where it lands, just before the arrive (T7 rule 4). The writer puts that record in the
//!    part that holds the arrive (`replica::stream` rule 7), and its copy lands it as a reader does. A carried record
//!    that names no destination (views revision 1), or one with no arrive after it (a view of another audience than
//!    the arrival's), is refused as `stream-carried`.
//!
//! 10. **Words beside the public parts** (V1b, #3361). A writer given K16's store ([`Writer::fork_with_text`]) of a
//!     public view writes, before each part, its text file `<number>.text`: the words of the part's references
//!     (`{21: id}`) as `[[reference, words], ...]` in reference order, the words as bytes, each read from the store as
//!     the public audience reads it (`Store::read` with no ids), so a removed reference (the redaction list) and words
//!     of any other audience are never in it. A whisper's entry is not in a public view at all, so its reference is
//!     not either. The file is written whole and renamed (rule 4) before the part, so a reader that finds a part finds
//!     its words. The public writer ([`PublicWriter`]) given the importer's name dictionary also writes the words of
//!     the place names its public nodes reference (import-eden's field 4, a SHA-256 of the words; #3574) as
//!     `[hash, words]` rows: the baseline's for its state, a part's for the nodes its records create, each checked
//!     against its hash (#3571's rule). A public part's text holds only the words a reader of its generation does not
//!     hold yet (#7986): the baseline's text holds its state's, and a part's those of references new to the state (or
//!     back in it, or restored), and of its records; a writer started again writes its first part's whole. A reader
//!     keeps the words of the generation's files it has read. A text file is derived from the store, not exact (W7,
//!     #2826): a removal after it was written takes the removed references' rows out of it ([`purge_text`],
//!     `worldd::removal`), and a text file written again from the recovery chain on a start is written without them,
//!     replacing what the disk holds when it differs ([`PublicWriter`]'s `text_again`), so a restart never brings
//!     removed words back and never refuses a purged file as `stream-immutable`. Parts, baselines and their recovery
//!     objects are never changed.
//! 11. **A still world says so** (V5b, #3460). [`follow`] is handed the world's clock and tells the writer the world's
//!     time now ([`Writer::idle`]) after each frame, and at least every 20 ms without one. Once a stretch's time has
//!     passed, with [`SETTLE_US`] more for its last records to be synced, the open stretch is written, so a burst after a
//!     still while is on the page within the usual lag rather than waiting for the next record. With nothing open, the
//!     pointer says the world is still up to world-now less [`SETTLE_US`] (`quiet(until)`), every [`QUIET_EVERY_US`] of
//!     world time (the public stream's every [`PUBLIC_QUIET_EVERY_US`], and only once its part writer has nothing
//!     left to write, so on a slow disk none waits ahead of a part, #8092); a page plays a still world to there, and no
//!     empty part is ever written (rule 3). A record that reaches the writer later than [`SETTLE_US`] after its world
//!     time is still written, in its own stretch; a page that has drawn past it has missed only its motion, never its
//!     state. The public writer, told how far the world has handed its records ([`PublicWriter::reached`]), waits for
//!     that instead of [`SETTLE_US`]: a stretch is written once the world has handed past its end (#6893).
//! 12. **A hiding place's contents stay out** (#3948). The public writer opened with the world's closed kinds
//!     ([`PublicWriter::open_hiding`]) leaves what a closed container holds out of its state and baselines
//!     ([`crate::closed::Closed::hides`]) and its entries ([`crate::closed::Inside`], the hub's rule), until it is
//!     taken out. A generation's recovery seed says so (field 17); one begun before keeps them until the next.
//! 13. **A sleeping world is still until its next due change** (#2731, 0.133 S4). Before a still world exits to sleep,
//!     [`PublicWriter::sleep`] writes its pointer once more, as `idle` would (field 7 quiet up to world-now less
//!     [`SETTLE_US`]), with field 11: `[]` when nothing is due, or `[t]`, the world time (µs) of its next due change.
//!     Nothing changes in the world before `t`, so a page may play it as still, its time moving on, up to `t`; the
//!     world is woken before then and writes its pointer again, without field 11. A viewer's read wakes nothing.
//!
//! Not here: serving (V2), history (V3), snapshot chunks for a reader that joins late, and drawing the words (W4).

mod backup;
#[cfg(test)]
mod tests;

pub use backup::{Drain as BackupDrain, State as BackupState, beside as backup_beside};

use std::fs;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread::JoinHandle;
use std::time::Duration;

use replica::apply::Replica;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, NodeState, Part, Refusal,
    Rest, State, TimerRec,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::Id;
use replica::pose::{HandOff, Pose};
use replica::stream::{self, HASH_EVERY, POINTER, Pointer, StreamPart};
use replica::time::{Mapping, Micros, TimeEffect};
use replica::views::{Carried, Key};
use replica::world_model::{Audience, End};

use crate::views::{Delivery, Subscriber};
use sim::text::Store;

/// Where the public writer's core goes (#4192): with `STREAM_PROFILE=1`, each stage's wall time on the writer's
/// thread, summed and printed to stderr every 10 s with the thread's own processor time. A measurement only: it never
/// changes a byte written, and off (the default) it reads no clock.
/// Where a part waits on its way out (C8): with `STREAM_TRACE=1`, a line per source record as it reaches the public
/// writer (when, and how far behind its newest effect's world time) and per part written (its span, when its cut
/// began and when it was written), and per step of the part writer's thread (its kind and bytes, when it was handed
/// over, begun and done: #8092). Off (the default), it reads no clock and writes nothing.
mod trace {
    pub fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("STREAM_TRACE").is_ok_and(|v| v == "1"))
    }
    /// Wall time now, ms.
    pub fn now_ms() -> i64 {
        crate::answers::now().div_euclid(1000)
    }
}

/// What the public stream's thread, and the threads it writes beside it, write and sync (#2803 follow-up): bytes, files
/// synced, the waits for them and parts published, counted always (`stream_io` in `health.json`, the served check of
/// how many syncs a part costs) and the syncs timed with `STREAM_PROFILE=1`. A thread counts once [`io::count_here`]
/// is called on it, and the threads [`beside`] starts from one: the views' writers and other threads are not counted.
pub mod io {
    // The sync time is wall time, off unless the profile asks for it (K7 allows it, as in `measures`).
    #![allow(clippy::disallowed_methods)]
    use std::cell::Cell;
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    // 1 on the stream's thread, 2 on a thread writing beside it, 0 elsewhere.
    thread_local!(static HERE: Cell<u8> = const { Cell::new(0) });
    // On the stream's thread, inside `stage`: its syncs are one wait, counted when it ends.
    thread_local!(static STAGED: Cell<u32> = const { Cell::new(0) });
    /// Bytes written, files synced, sync waits, parts published, and the files synced and waits while writing a part
    /// (from its recovery objects to its pointer), in that order.
    static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
    /// Nanoseconds spent in syncs, summed over the threads that synced (profile only).
    static SYNC_NS: AtomicU64 = AtomicU64::new(0);
    /// Counts what this thread writes and syncs from now on: the stream's own thread, and the part writer's
    /// ([`super::PublicWriter::write_beside`]), whose waits are a part's now.
    pub fn count_here() {
        HERE.set(1);
    }
    /// What a thread started from this one to write beside it is counted as.
    pub(super) fn kind() -> u8 {
        HERE.get().min(1) * 2
    }
    pub(super) fn set_kind(k: u8) {
        HERE.set(k);
    }
    pub(super) fn wrote(n: usize) {
        if HERE.get() > 0 {
            COUNTS[0].fetch_add(n as u64, Relaxed);
        }
    }
    #[cfg(test)]
    thread_local! {
        /// Each sync on this thread waits this long first, ms: a slow disk.
        pub(super) static SLOW_SYNC_MS: Cell<u64> = const { Cell::new(0) };
        /// Staged kill: the `n`th file this thread names, and every one after, is refused (0: none), as if the
        /// process died just before it.
        pub(super) static KILL_AT: Cell<u64> = const { Cell::new(0) };
        /// The machine's wall clock as a test sets it, µs, shared with the part writer's thread; a slow disk moves it
        /// on instead of waiting. None: the machine's own.
        pub(super) static TEST_WALL: std::cell::RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicI64>>> =
            const { std::cell::RefCell::new(None) };
    }
    /// The machine's wall clock now, µs, and how far the world's clock runs ahead of it, ms
    /// ([`crate::measures::CLOCK_AHEAD_MS`]).
    pub(super) fn wall() -> (i64, i64) {
        #[cfg(test)]
        if let Some(at) = TEST_WALL.with_borrow(|w| w.as_ref().map(|w| w.load(Relaxed))) {
            return (at, 0);
        }
        (
            crate::answers::now(),
            crate::measures::CLOCK_AHEAD_MS.load(Relaxed),
        )
    }
    /// A file is about to get its final name: refused from a staged kill on (tests only).
    pub(super) fn naming() -> std::io::Result<()> {
        #[cfg(test)]
        {
            let at = KILL_AT.get();
            if at == 1 {
                return Err(std::io::Error::other("killed (test)"));
            }
            if at > 1 {
                KILL_AT.set(at - 1);
            }
        }
        Ok(())
    }
    /// A file's sync, counted, and a wait of the stream's own unless inside a [`stage`]; timed when the profile is on.
    pub(super) fn sync(f: &std::fs::File) -> std::io::Result<()> {
        #[cfg(test)]
        if SLOW_SYNC_MS.get() > 0 {
            let ms = SLOW_SYNC_MS.get();
            match TEST_WALL.with_borrow(Clone::clone) {
                Some(w) => _ = w.fetch_add(ms as i64 * 1000, Relaxed),
                None => std::thread::sleep(std::time::Duration::from_millis(ms)),
            }
        }
        let here = HERE.get();
        if here == 0 {
            return f.sync_all();
        }
        COUNTS[1].fetch_add(1, Relaxed);
        if here == 1 && STAGED.get() == 0 {
            COUNTS[2].fetch_add(1, Relaxed);
        }
        let t = super::prof::on().then(std::time::Instant::now);
        let done = f.sync_all();
        if let Some(t) = t {
            SYNC_NS.fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
        }
        done
    }
    /// `write`, whose syncs (here and on threads beside it, joined in it) the stream's thread waits for as one.
    pub(super) fn stage<T>(write: impl FnOnce() -> T) -> T {
        if HERE.get() != 1 {
            return write();
        }
        let before = COUNTS[1].load(Relaxed);
        STAGED.set(STAGED.get() + 1);
        let done = write();
        STAGED.set(STAGED.get() - 1);
        if STAGED.get() == 0 && COUNTS[1].load(Relaxed) > before {
            COUNTS[2].fetch_add(1, Relaxed);
        }
        done
    }
    /// A part begins to be written: the syncs and waits so far.
    pub(super) fn part_begins() -> [u64; 2] {
        [COUNTS[1].load(Relaxed), COUNTS[2].load(Relaxed)]
    }
    /// The part begun at `at` is written: one part, and its syncs and waits.
    pub(super) fn part_written(at: [u64; 2]) {
        if HERE.get() == 1 {
            // The part last, so a reading never has more parts than their syncs and waits.
            COUNTS[4].fetch_add(COUNTS[1].load(Relaxed).saturating_sub(at[0]), Relaxed);
            COUNTS[5].fetch_add(COUNTS[2].load(Relaxed).saturating_sub(at[1]), Relaxed);
            COUNTS[3].fetch_add(1, Relaxed);
        }
    }
    /// `[bytes, syncs, waits, parts, part syncs, part waits]` so far, and the syncs' time (ns, profile only).
    pub fn totals() -> ([u64; 6], u64) {
        (
            std::array::from_fn(|i| COUNTS[i].load(Relaxed)),
            SYNC_NS.load(Relaxed),
        )
    }
    /// The part writer's thread (`stream_files` in `health.json`): the steps waiting for it and their bytes, the steps
    /// it has done, and the wall time it spent doing them (ns). Always counted: two clock reads a step.
    static FILES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
    /// A step of `bytes` handed to the part writer.
    pub(super) fn files_queued(bytes: u64) {
        FILES[0].fetch_add(1, Relaxed);
        FILES[1].fetch_add(bytes, Relaxed);
    }
    /// A step of `bytes` taken off the part writer's queue (to run, or to drop after a refusal).
    pub(super) fn files_taken(bytes: u64) {
        FILES[0].fetch_sub(1, Relaxed);
        FILES[1].fetch_sub(bytes, Relaxed);
    }
    /// `step` run on the part writer's thread, timed.
    pub(super) fn files_run<T>(step: impl FnOnce() -> T) -> T {
        let t = std::time::Instant::now();
        let done = step();
        FILES[3].fetch_add(t.elapsed().as_nanos() as u64, Relaxed);
        FILES[2].fetch_add(1, Relaxed);
        done
    }
    /// `[waiting, waiting bytes, done, busy ns]`.
    pub fn files() -> [u64; 4] {
        std::array::from_fn(|i| FILES[i].load(Relaxed))
    }
}

mod prof {
    // A profile is wall time on the writer's thread, off unless asked for (K7 allows it, as in `measures`).
    #![allow(clippy::disallowed_methods)]
    use std::cell::RefCell;
    use std::time::Instant;
    pub const NAMES: [&str; 13] = [
        "push.apply",
        "flush.state",
        "flush.context",
        "flush.encode",
        "flush.put",
        "flush.words",
        "flush.play",
        "flush.commit",
        "flush.files",
        "flush.prune",
        "flush.pointer",
        "idle.check",
        "idle.pointer",
    ];
    struct P {
        ns: [u128; 13],
        /// Per stage: bytes written, files synced, sync waits and the syncs' time (ns), from [`super::io`].
        io: [[u64; 4]; 13],
        records: u64,
        parts: u64,
        whole: u64,
        since: Instant,
        cpu0: u64,
        causes: std::collections::BTreeMap<&'static str, u64>,
    }
    thread_local!(static P_: RefCell<Option<P>> = const { RefCell::new(None) });
    pub(super) fn on() -> bool {
        static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
        *ON.get_or_init(|| std::env::var("STREAM_PROFILE").is_ok_and(|v| v == "1"))
    }
    fn cpu() -> u64 {
        std::fs::read_to_string("/proc/thread-self/stat")
            .ok()
            .and_then(|s| {
                let f: Vec<&str> = s[s.rfind(')')? + 2..].split(' ').collect();
                Some(f.get(11)?.parse::<u64>().ok()? + f.get(12)?.parse::<u64>().ok()?)
            })
            .unwrap_or(0)
    }
    pub struct Lap(Option<(Instant, [u64; 4])>);
    fn io_now() -> [u64; 4] {
        let ([bytes, syncs, waits, ..], ns) = super::io::totals();
        [bytes, syncs, waits, ns]
    }
    impl Lap {
        pub fn start() -> Lap {
            Lap(on().then(|| (Instant::now(), io_now())))
        }
        pub fn mark(&mut self, stage: usize) {
            let Some((t, io0)) = self.0 else { return };
            let now = Instant::now();
            let d = now.duration_since(t).as_nanos();
            let io1 = io_now();
            self.0 = Some((now, io1));
            P_.with(|p| {
                let mut p = p.borrow_mut();
                let p = p.get_or_insert_with(|| P {
                    ns: [0; 13],
                    io: [[0; 4]; 13],
                    records: 0,
                    parts: 0,
                    whole: 0,
                    since: now,
                    cpu0: cpu(),
                    causes: Default::default(),
                });
                p.ns[stage] += d;
                for (k, v) in p.io[stage].iter_mut().enumerate() {
                    *v += io1[k].saturating_sub(io0[k]);
                }
            });
        }
    }
    /// What made a record's cut whole (`structural`), by change kind.
    pub fn cause(name: &'static str) {
        if !on() {
            return;
        }
        P_.with(|p| {
            if let Some(p) = p.borrow_mut().as_mut() {
                *p.causes.entry(name).or_default() += 1;
            }
        });
    }
    pub fn count(records: u64, parts: u64, whole: u64) {
        if !on() {
            return;
        }
        P_.with(|p| {
            let mut g = p.borrow_mut();
            let Some(p) = g.as_mut() else { return };
            p.records += records; p.parts += parts; p.whole += whole;
            let wall = p.since.elapsed();
            if wall.as_secs() < 10 { return; }
            let c = cpu();
            let ms = |n: u128| n as f64 / 1e6;
            let busy: u128 = p.ns.iter().sum();
            let mut line = format!(
                "public-stream profile: wall {:.1}s cpu {:.2}s staged {:.0}ms records {} parts {} whole-cuts {}",
                wall.as_secs_f64(), (c - p.cpu0) as f64 / 100.0, ms(busy), p.records, p.parts, p.whole
            );
            for (i, n) in NAMES.iter().enumerate() { line += &format!(" {n} {:.0}ms", ms(p.ns[i])); }
            line += &format!(" structural-by {:?}", p.causes);
            // Per stage that wrote: bytes, files synced, waits, and the syncs' summed time (beside threads overlap).
            line += " io";
            for (i, n) in NAMES.iter().enumerate() {
                let [b, s, w, t] = p.io[i];
                if b + s + w > 0 {
                    line += &format!(" {n} {b}B {s}syncs {w}waits {:.0}ms", t as f64 / 1e6);
                }
            }
            eprintln!("{line}");
            *g = None;
        });
    }
}

type R<T> = Result<T, Refusal>;

enum Start {
    Fork,
    Resume(Option<Mapping>),
}

/// How long past a stretch's world time the writer waits for its last records before writing it (rule 11): records
/// reach the writer once K4 has synced them, a little after the world time they carry. A stretch no later record cuts
/// (a quiet spell, a few Souls) reaches the page this much after its end, so it is kept short (0.133 L1: was 250 ms).
pub const SETTLE_US: Micros = 100_000;
/// How often, in world time, a still world's pointer moves its "quiet until" on (rule 11).
pub const QUIET_EVERY_US: Micros = stream::PERIOD_US;
/// The same for the public stream, the pointer every page polls. A record that arrives holds it until its stretch is
/// cut, so this step adds to the longest wait a page sees between two writes: kept to [`SETTLE_US`]. Each write is
/// synced; before this the writer wrote it at each idle (every 20 ms), and on a busy disk that storm of syncs held
/// back the parts after it (the page held, then skipped, after each activity accept).
pub const PUBLIC_QUIET_EVERY_US: Micros = SETTLE_US;

/// How often the public writer counts the world's started joint activities, µs of world time (#6808, 10 s): the world
/// list's `activities`, at most this stale plus the health file's and the directory's own.
pub const ACTIVITIES_EVERY_US: Micros = 10_000_000;

/// Parts in one public generation before the next baseline (#3825): 2 minutes of a busy world at 2 parts a second,
/// so a new viewer fetches the baseline and at most 2 minutes of parts.
pub const GENERATION_PARTS: u64 = 240;
/// Recovery-store objects of old generations deleted after each published part (#3833): a generation's few hundred
/// objects go in about a minute of a busy world, and no part waits on more than this many deletes.
const DELETES_PER_PART: usize = 16;
/// How long a public generation older than the previous one is kept after its last write (#3825).
pub const PRUNE_GRACE: Duration = Duration::from_secs(600);

fn env_u64(name: &str) -> Option<u64> {
    std::env::var(name).ok()?.parse().ok()
}

/// Whether a structural part is taken on a copy of the whole tree, as before 0.136 (a test's reference only).
#[cfg(test)]
fn copy_part() -> bool {
    tests::COPY_PART.get()
}
#[cfg(not(test))]
fn copy_part() -> bool {
    false
}

fn fault(name: &'static str, detail: impl Into<String>) -> Refusal {
    Refusal {
        name,
        detail: detail.into(),
    }
}

fn io(e: std::io::Error) -> Refusal {
    fault("stream-write", e.to_string())
}

// Source diagnostics name the bootstrap stage, never a device path. Required sources must not silently vanish.
fn source_io(stage: &'static str, error: std::io::Error) -> Refusal {
    let name = if error.kind() == std::io::ErrorKind::NotFound {
        "stream-source-missing"
    } else {
        "stream-source-io"
    };
    fault(name, format!("{stage}: {:?}", error.kind()))
}
fn source_invalid(stage: &'static str, error: Refusal) -> Refusal {
    fault("stream-source-invalid", format!("{stage}: {}", error.name))
}
/// Own the selected engine checkpoint bytes before its writer can prune files. CRC, hashes and the complete root
/// must still match the actual selected restore; neither a changed source nor a missing one is a fresh bootstrap.
pub fn capture_checkpoint(path: &Path, expected: &sim::checkpoint::Root) -> R<Vec<u8>> {
    let bytes = fs::read(path).map_err(|e| source_io("selected checkpoint bytes", e))?;
    let captured = sim::checkpoint::read_bytes(&bytes)
        .map_err(|e| source_invalid("selected checkpoint validation", e))?;
    if captured.root != *expected {
        return Err(fault(
            "stream-source-changed",
            "selected checkpoint root differs",
        ));
    }
    Ok(bytes)
}

/// Writes `bytes` to `path` under a temporary name, synced, then renames it (rule 4).
pub fn write_whole(path: &Path, bytes: &[u8]) -> R<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    whole_via(path, &PathBuf::from(tmp), bytes)
}

/// As [`write_whole`], for a text file (rule 10), under a temporary name of this write alone (W7, #2826): a removal's
/// purge and a writer may write one text file at once, each whole, the last rename standing, never one's bytes in
/// the other's file. A write killed midway leaves its own `.tmp` behind, which the origin never serves.
pub fn write_text(path: &Path, bytes: &[u8]) -> R<()> {
    static WRITES: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        WRITES.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    ));
    whole_via(path, &PathBuf::from(tmp), bytes)
}

fn whole_via(path: &Path, tmp: &Path, bytes: &[u8]) -> R<()> {
    let mut f = fs::File::create(tmp).map_err(io)?;
    f.write_all(bytes).map_err(io)?;
    self::io::wrote(bytes.len());
    // Synced before the rename (B1-7): after a power cut the name holds the old bytes or the new, never a short file.
    self::io::sync(&f).map_err(io)?;
    drop(f);
    self::io::naming().map_err(io)?;
    fs::rename(tmp, path).map_err(io)
}

/// After a text file was written from `bytes` without the rows `list` names (rule 10, W7 #2826): while the store's
/// list has changed since, the file again with the list now. A removal after the last read finds the file there and
/// purges it itself (`worldd::removal`), so no removal lands between and is missed.
fn settle(store: &Store, path: &Path, bytes: &[u8], mut list: Redactions) -> R<()> {
    loop {
        let now = store.redactions();
        if now == list {
            return Ok(());
        }
        derive(path, purge_text(bytes, &now)?.as_deref().unwrap_or(bytes))?;
        list = now;
    }
}

/// Writes a text file derived from the store (rule 10): whole, unless the disk holds these bytes already.
fn derive(path: &Path, bytes: &[u8]) -> R<()> {
    if fs::read(path).is_ok_and(|on_disk| on_disk == bytes) {
        return Ok(());
    }
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(io)?;
    }
    write_text(path, bytes)
}

/// A text file (rule 10) without the rows of the references `redactions` names (W7, #2826), or `None` when it holds
/// none of them. A place name's row, keyed by its hash, is kept.
pub fn purge_text(bytes: &[u8], redactions: &Redactions) -> R<Option<Vec<u8>>> {
    let Value::Array(rows) = decode(bytes)
        .map_err(|e| fault("stream-words", e.to_string()))?
        .value
    else {
        return Err(fault("stream-words", "a text file is a list"));
    };
    let held = rows.len();
    let removed = |row: &Value| match row {
        Value::Array(p) => p
            .first()
            .and_then(|k| replica::effects::read_id(k).ok())
            .is_some_and(|r| redactions.contains(r)),
        _ => false,
    };
    let kept: Vec<Value> = rows.into_iter().filter(|row| !removed(row)).collect();
    if kept.len() == held {
        return Ok(None);
    }
    wire(Value::Array(kept)).map(Some)
}

/// What a writer has written.
#[derive(Clone, Debug, Default)]
pub struct Written {
    pub parts: u64,
    pub entries: u64,
    /// Each part's file size, in number order.
    pub bytes: Vec<u64>,
}

/// One key's stream writer.
pub struct Writer {
    dir: PathBuf,
    header: Header,
    copy: Replica,
    anchor: (Micros, u64),
    quiet_until: Option<Micros>,
    window: Option<i64>,
    pending: Vec<Value>,
    /// The open stretch's declared gaps (rule 7), and the sequence the view's next record would have with none.
    gaps: Vec<(u64, u64)>,
    expect: u64,
    /// A carried record waiting for its arrive, and the open stretch's carried records (rule 9).
    lead: Option<(u64, Value)>,
    carried: Vec<Value>,
    last_to: Option<Micros>,
    written: Written,
    /// K16's store, for the text file beside each part of a public view (rule 10).
    text: Option<Arc<Store>>,
    public: bool,
    /// A resumed stream observes the supplied real clock through its recorded mappings.
    mapped_clock: bool,
    /// Observer-only provenance from a canonically validated durable head, when the checkpoint precedes it.
    clock_seed: Option<Mapping>,
}

impl Writer {
    /// A writer of `key`'s stream under `root`: writes the bundle's header once and an empty pointer. `anchor` is a
    /// world time and the wall time, in ms since the Unix epoch, it fell at (rule 5).
    pub fn create(root: &Path, header: &Header, key: &Key, anchor: (Micros, u64)) -> R<Writer> {
        // The header first, then the stream's folder: a writer killed between the two leaves no folder without its
        // header (rule 4).
        let hp = root.join(stream::header_path(header));
        if let Some(parent) = hp.parent() {
            fs::create_dir_all(parent).map_err(io)?;
        }
        if !hp.exists() {
            write_whole(&hp, header.stored())?;
        }
        let dir = root.join(stream::dir(header, key));
        fs::create_dir_all(&dir).map_err(io)?;
        let w = Writer {
            dir,
            header: header.clone(),
            copy: Replica::start(header.stored())?,
            anchor,
            quiet_until: None,
            window: None,
            pending: Vec::new(),
            gaps: Vec::new(),
            expect: 0,
            lead: None,
            carried: Vec::new(),
            last_to: None,
            written: Written::default(),
            text: None,
            public: key.audience == Audience::Everyone,
            mapped_clock: false,
            clock_seed: None,
        };
        w.pointer()?;
        Ok(w)
    }

    /// A writer of `key`'s stream for a world whose log continues from `state` (a fork's state after the head of its
    /// log), and its part 0, which holds that state (rule 8). The records it is handed next start at `state.next`.
    pub fn fork(
        root: &Path,
        header: &Header,
        key: &Key,
        anchor: (Micros, u64),
        state: &State,
    ) -> R<Writer> {
        Writer::fork_with_text(root, header, key, anchor, state, None)
    }

    /// As [`Writer::fork`], with K16's store from part 0 on (rule 10): a state's references get their words too.
    pub fn fork_with_text(
        root: &Path,
        header: &Header,
        key: &Key,
        anchor: (Micros, u64),
        state: &State,
        text: Option<Arc<Store>>,
    ) -> R<Writer> {
        Self::seed(root, header, key, anchor, state, text, Start::Fork)
    }

    /// A checkpoint continuation, including recorded motion. `anchor`'s first value is real time; the public
    /// stream's anchor and subsequent idle observations are mapped into world time by the recorded timeline.
    /// Unlike a new fork, this represents an existing body's exact canonical hand-off, not a new movement.
    pub fn resume(
        root: &Path,
        header: &Header,
        key: &Key,
        anchor: (Micros, u64),
        state: &State,
    ) -> R<Writer> {
        Self::seed(root, header, key, anchor, state, None, Start::Resume(None))
    }

    /// As [`Writer::resume`], when the authoritative checkpoint precedes its first mapping. The caller has
    /// canonically applied the durable post-base part containing `mapping`; it seeds the observer only, never the
    /// replica state. That part must still be replayed once at its original physical/effect position.
    pub fn resume_with_mapping(
        root: &Path,
        header: &Header,
        key: &Key,
        anchor: (Micros, u64),
        state: &State,
        mapping: Mapping,
    ) -> R<Writer> {
        Self::seed(
            root,
            header,
            key,
            anchor,
            state,
            None,
            Start::Resume(Some(mapping)),
        )
    }

    fn seed(
        root: &Path,
        header: &Header,
        key: &Key,
        anchor: (Micros, u64),
        state: &State,
        text: Option<Arc<Store>>,
        start: Start,
    ) -> R<Writer> {
        let (resume, clock_seed) = match start {
            Start::Fork => (false, None),
            Start::Resume(mapping) => (true, mapping),
        };
        if key.node != state.root {
            return Err(fault(
                "stream-start-node",
                "a fork's stream starts at the zone's root",
            ));
        }
        let top = state
            .nodes
            .get(&state.root)
            .ok_or_else(|| fault("stream-start-root", "the state has no root"))?;
        if !top.kind.as_str().starts_with("souls:place@") {
            return Err(fault("stream-start-root", "the root is not a souls:place"));
        }
        // The view's nodes, parents first.
        let mut viewed: Vec<(usize, Id, &NodeState)> = state
            .nodes
            .iter()
            .filter(|(id, n)| **id != state.root && n.audience == key.audience)
            .filter_map(|(id, n)| depth(state, *id).map(|d| (d, *id, n)))
            .collect();
        viewed.sort_by_key(|(d, id, _)| (*d, *id));
        if !resume && viewed.iter().any(|(_, _, n)| n.motion.is_some()) {
            return Err(fault(
                "stream-start-moving",
                "a node of the view is in motion",
            ));
        }
        if resume && (!state.in_flight.is_empty() || !state.arrived.is_empty()) {
            return Err(fault(
                "stream-start-transfer",
                "a checkpoint with transfer state needs a canonical transfer seed",
            ));
        }
        let header = with_kinds(header, &top.kind, viewed.iter().map(|(_, _, n)| &n.kind))?;

        let mut at = state
            .time
            .iter()
            .rev()
            .find_map(|t| match t {
                TimeEffect::Mapping(m) => Some(m.world_us),
                _ => None,
            })
            .unwrap_or(0);
        let everyone = key.audience == Audience::Everyone;
        let mut changes = Vec::new();
        let mut motions = Vec::new();
        if everyone {
            for (f, v) in &top.fields {
                changes.push(Change::Set {
                    node: state.root,
                    field: *f,
                    to: v.clone(),
                    by: None,
                });
            }
        }
        for (_, id, n) in &viewed {
            let mut frame = vec![n.parent.unwrap_or(state.root).to_value()];
            frame.extend(n.slot.map(Value::Uint));
            let Some(Value::Map(mut place)) = n.place.clone() else {
                return Err(fault("stream-start-place", "a node with no place"));
            };
            place.insert(1, Value::Array(frame));
            let pose = Pose::from_value(&Value::Map(place))
                .map_err(|e| fault("stream-start-place", e.name()))?;
            if let Some(Value::Map(m)) = &n.motion {
                if m.len() != 4 || !(1..=4).all(|k| m.contains_key(&k)) {
                    return Err(fault(
                        "stream-start-motion",
                        "a recorded motion has four fields",
                    ));
                }
                let handoff = Value::Map(
                    [
                        (1, id.to_value()),
                        (2, m[&1].clone()),
                        (3, m[&4].clone()),
                        (4, m[&4].clone()),
                        (5, pose.to_value()),
                        (6, m[&2].clone()),
                        (7, m[&3].clone()),
                    ]
                    .into(),
                );
                let handoff = HandOff::from_value(&handoff)
                    .map_err(|e| fault("stream-start-motion", e.name()))?;
                at = at.max(handoff.at);
                motions.push(Change::Motion(handoff));
            } else if n.motion.is_some() {
                return Err(fault("stream-start-motion", "a recorded motion is a map"));
            }
            changes.push(Change::Create {
                node: *id,
                kind: n.kind.clone(),
                pose,
                audience: n.audience,
                fields: n.fields.clone(),
            });
        }
        changes.extend(motions);
        let made =
            |e: &Id| viewed.iter().any(|(_, id, _)| id == e) || (everyone && *e == state.root);
        for (id, l) in &state.links {
            let owning = l.ends[usize::from(l.owner == End::Second)];
            if l.audience == key.audience && made(&owning) {
                changes.push(Change::Link {
                    link: *id,
                    ty: l.ty.clone(),
                    ends: l.ends,
                    owner: l.owner,
                    audience: l.audience,
                });
            }
        }
        let mut seed: Vec<(Id, Audience, Body)> = Vec::new();
        if !changes.is_empty() {
            let recs = changes.into_iter().map(|change| ChangeRec {
                change,
                rest: Rest::new(),
            });
            seed.push((state.root, key.audience, Body::Changes(recs.collect())));
        }
        if everyone && !state.time.is_empty() {
            seed.push((
                state.root,
                Audience::Everyone,
                Body::Time(state.time.clone()),
            ));
        }
        let mut timers: std::collections::BTreeMap<Id, Vec<TimerRec>> = Default::default();
        for (timer, t) in &state.timers {
            if made(&t.node) {
                timers.entry(t.node).or_default().push(TimerRec::Set {
                    timer: *timer,
                    due: t.due,
                    name: t.name.clone(),
                });
            }
        }
        for (node, list) in timers {
            let audience = state.nodes.get(&node).map_or(key.audience, |n| n.audience);
            seed.push((node, audience, Body::Timers(list)));
        }

        let k = u64::try_from(seed.len()).unwrap_or(u64::MAX);
        let first = state.next.checked_sub(k).ok_or_else(|| {
            fault(
                "stream-start-short",
                format!("{k} entries of state below sequence {}", state.next),
            )
        })?;
        // Validate every projected pose and motion, and the mapped anchor, before publishing any output.
        let anchor = if resume {
            (mapped_now(&state.time, clock_seed, anchor.0)?, anchor.1)
        } else {
            anchor
        };
        let mut w = Writer::create(root, &header, key, anchor)?;
        w.text = text;
        w.mapped_clock = resume;
        w.clock_seed = clock_seed;
        if seed.is_empty() {
            // The root alone: the first part declares the sequences before the fork (rule 7).
            return Ok(w);
        }
        let records = seed
            .into_iter()
            .zip(first..)
            .map(|((node, audience, body), sequence)| {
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
            })
            .collect();
        let gaps = if first > 0 {
            vec![(0, first)]
        } else {
            Vec::new()
        };
        w.write(
            at.div_euclid(stream::PERIOD_US),
            records,
            gaps,
            Vec::new(),
            true,
        )?;
        w.expect = state.next;
        Ok(w)
    }

    /// The stream's directory.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn written(&self) -> &Written {
        &self.written
    }

    /// Takes one frame of the tier's key (R3 rule 5) and writes every stretch it closes.
    pub fn frame(&mut self, bytes: &[u8]) -> R<()> {
        let v = decode(bytes)
            .map_err(|e| fault("encoding", e.to_string()))?
            .value;
        let Value::Map(mut m) = v else {
            return Err(fault("stream-frame", "a frame is a map"));
        };
        let Some(Value::Array(records)) = m.remove(&8) else {
            return Err(fault("stream-frame", "a frame has no records"));
        };
        for r in records {
            let Value::Map(rm) = &r else {
                return Err(fault("stream-frame", "a record is a map"));
            };
            if let Some(c) = Carried::read(&r)? {
                if c.pose.is_none() {
                    return Err(fault(
                        "stream-carried",
                        "a carried subtree (an arrival) does not name where it lands (a views revision 1 record)",
                    ));
                }
                if self.lead.is_some() {
                    return Err(fault(
                        "stream-carried",
                        "a carried subtree lands only with its arrive",
                    ));
                }
                self.lead = Some((c.sequence, r));
                continue;
            }
            let at = match rm.get(&2) {
                Some(Value::Uint(u)) => i64::try_from(*u).unwrap_or(i64::MAX),
                Some(Value::Nint(n)) => -1 - i64::try_from(*n).unwrap_or(i64::MAX - 1),
                _ => return Err(fault("stream-frame", "a record has no world time")),
            };
            let Some(Value::Uint(seq)) = rm.get(&1) else {
                return Err(fault("stream-frame", "a record has no sequence"));
            };
            let seq = *seq;
            if seq < self.expect {
                return Err(fault(
                    "stream-frame",
                    format!("record {seq} after {}", self.expect - 1),
                ));
            }
            let w = at.div_euclid(stream::PERIOD_US);
            if self.window.is_some_and(|x| x != w) {
                self.cut()?;
            }
            self.window = Some(w);
            if seq > self.expect {
                // The view skipped these (rule 7): said in the part, never left for the reader to guess.
                self.gaps.push((self.expect, seq - self.expect));
            }
            self.expect = seq + 1;
            if let Some((s, c)) = self.lead.take() {
                if s != seq {
                    return Err(fault(
                        "stream-carried",
                        format!(
                            "the subtree carried in at {s} has no arrive (record {seq} came next)"
                        ),
                    ));
                }
                // Into the part that holds its arrive (rule 9).
                self.carried.push(c);
            }
            self.pending.push(r);
        }
        Ok(())
    }

    /// Writes the open stretch, if any.
    pub fn flush(&mut self) -> R<()> {
        if let Some((s, _)) = self.lead {
            return Err(fault(
                "stream-carried",
                format!("the subtree carried in at {s} has no arrive"),
            ));
        }
        self.cut()
    }

    /// Says in the pointer that the world is still until `until` (world time); it writes nothing until then.
    pub fn quiet(&mut self, until: Option<Micros>) -> R<()> {
        self.quiet_until = until;
        self.pointer()
    }

    /// Told the world's time `now` (rule 11): writes the open stretch once its time and [`SETTLE_US`] have passed, and,
    /// with nothing open, marks the pointer quiet up to `now - SETTLE_US` every [`QUIET_EVERY_US`].
    pub fn idle(&mut self, now: Micros) -> R<()> {
        if self.lead.is_some() {
            // A carried subtree waits for its arrive, which belongs to the open stretch or a later one.
            return Ok(());
        }
        let settled = now.saturating_sub(SETTLE_US);
        if let Some(w) = self.window {
            if (w + 1) * stream::PERIOD_US > settled {
                return Ok(());
            }
            self.cut()?;
        }
        let due = match (self.quiet_until, self.last_to) {
            (Some(q), _) => settled >= q.saturating_add(QUIET_EVERY_US),
            (None, Some(to)) => settled > to,
            (None, None) => true,
        };
        if due {
            self.quiet(Some(settled))
        } else {
            Ok(())
        }
    }

    /// Includes mappings already accepted by the tier but not yet cut into a published part. A slowdown in the
    /// pending stretch must govern that stretch's settlement; the old published mapping cannot advance quiet time.
    fn observed_now(&self, real: Micros) -> R<Micros> {
        let mut mapping = mapping_at(self.copy.tree().time(), real)
            .or_else(|| self.clock_seed.filter(|m| m.real_us <= real));
        for value in &self.pending {
            if let Value::Map(record) = value
                && let Some(Value::Array(effects)) = record.get(&10)
            {
                for value in effects {
                    let effect = TimeEffect::from_value(value)
                        .map_err(|e| fault("stream-clock", e.name()))?;
                    if effect.to_value() != *value {
                        return Err(fault("stream-clock", "a noncanonical time effect"));
                    }
                    if let TimeEffect::Mapping(m) = effect
                        && m.real_us <= real
                    {
                        mapping = Some(m);
                    }
                }
            }
        }
        mapping
            .ok_or_else(|| fault("stream-clock", "no mapping at the observed real time"))?
            .world_at(real)
            .map_err(|e| fault("stream-clock", e.name()))
    }

    fn idle_observed(&mut self, now: Micros) -> R<()> {
        if !self.mapped_clock {
            return self.idle(now);
        }
        if self.lead.is_some() {
            return Ok(());
        }
        let settled = self.observed_now(now)?.saturating_sub(SETTLE_US);
        if let Some(window) = self.window {
            if (window + 1) * stream::PERIOD_US > settled {
                return Ok(());
            }
            self.cut()?;
        }
        // cut() validates and applies the pending mapping; observe again before any quiet publication.
        self.idle(self.observed_now(now)?)
    }

    fn pointer(&self) -> R<()> {
        let p = Pointer {
            newest: self.written.parts.checked_sub(1),
            period: stream::PERIOD_US,
            header: self.header.hash().to_bytes(),
            newest_to: self.last_to,
            anchor_world: self.anchor.0,
            anchor_wall_ms: self.anchor.1,
            quiet_until: self.quiet_until,
        };
        write_whole(&self.dir.join(POINTER), &p.to_bytes()?)
    }

    fn cut(&mut self) -> R<()> {
        let Some(w) = self.window.take() else {
            return Ok(());
        };
        let records = std::mem::take(&mut self.pending);
        let gaps = std::mem::take(&mut self.gaps);
        let carried = std::mem::take(&mut self.carried);
        if records.is_empty() {
            return Ok(());
        }
        self.write(w, records, gaps, carried, false)
    }

    /// Writes one part of `records` in world-time window `w`, with the carried records its arrives land (rule 9),
    /// carrying the state hash when due or when `hashed`.
    fn write(
        &mut self,
        w: i64,
        records: Vec<Value>,
        gaps: Vec<(u64, u64)>,
        carried: Vec<Value>,
        hashed: bool,
    ) -> R<()> {
        let first = match records.first() {
            Some(Value::Map(m)) => match m.get(&1) {
                Some(Value::Uint(s)) => *s,
                _ => return Err(fault("stream-frame", "a record has no sequence")),
            },
            _ => return Err(fault("stream-frame", "a record is a map")),
        };
        let entries = u64::try_from(records.len()).unwrap_or(u64::MAX);
        let text = match (&self.text, self.public) {
            (Some(store), true) => {
                let refs = replica::audience::references(&Value::Array(records.clone()));
                let words: Vec<Value> = refs
                    .into_iter()
                    .filter_map(|r| {
                        let w = store.read(r, &[]).ok()?;
                        Some(Value::Array(vec![r.to_value(), Value::Bytes(w)]))
                    })
                    .collect();
                Some(words)
            }
            _ => None,
        };
        let raw = encode(&Value::Map(
            [
                (1, Value::Bytes(self.header.hash().to_bytes())),
                (2, Value::Array(records)),
            ]
            .into(),
        ))
        .map_err(|e| fault("encoding", e.to_string()))?;
        let (from, to) = (w * stream::PERIOD_US, (w + 1) * stream::PERIOD_US);
        let mut sp = StreamPart {
            number: self.written.parts,
            from,
            to,
            first,
            entries,
            part: raw,
            hash: None,
            gaps,
            carried,
        };
        // Decoded once, and applied to the view's copy, before it is published (rule 2).
        let part = Part::read(&sp.part)?;
        self.copy
            .apply_view(&part, &sp.gaps, &sp.flights(&self.header)?)?;
        let number = sp.number;
        if hashed || (number + 1).is_multiple_of(HASH_EVERY) {
            sp.hash = Some(replica::hash::state_hash(self.copy.tree())?.to_bytes());
        }
        let bytes = sp.to_bytes()?;
        if let Some(words) = text {
            let b = encode(&Value::Array(words)).map_err(|e| fault("encoding", e.to_string()))?;
            write_whole(&self.dir.join(format!("{number}.text")), &b)?;
        }
        write_whole(&self.dir.join(number.to_string()), &bytes)?;
        self.written.parts += 1;
        self.written.entries += entries;
        self.written
            .bytes
            .push(u64::try_from(bytes.len()).unwrap_or(u64::MAX));
        self.last_to = Some(to);
        self.quiet_until = None;
        self.pointer()
    }
}

fn mapping_at(time: &[TimeEffect], real: Micros) -> Option<Mapping> {
    time.iter().rev().find_map(|t| match t {
        TimeEffect::Mapping(m) if m.real_us <= real => Some(*m),
        _ => None,
    })
}

fn mapped_now(time: &[TimeEffect], seed: Option<Mapping>, real: Micros) -> R<Micros> {
    let mapping = mapping_at(time, real)
        .or_else(|| seed.filter(|m| m.real_us <= real))
        .ok_or_else(|| fault("stream-clock", "no mapping at the observed real time"))?;
    mapping
        .world_at(real)
        .map_err(|e| fault("stream-clock", e.name()))
}

/// How far `id` is below the root, or none when it is not in the state's tree.
fn depth(state: &State, id: Id) -> Option<usize> {
    let mut at = id;
    for d in 0..=state.nodes.len() {
        if at == state.root {
            return Some(d);
        }
        at = state.nodes.get(&at)?.parent?;
    }
    None
}

/// `h` with `root` as its first kind and every kind in `used` listed (rule 8); `h` itself when it already is so.
fn with_kinds<'a>(h: &Header, root: &Name, used: impl Iterator<Item = &'a Name>) -> R<Header> {
    let mut missing: Vec<&Name> = Vec::new();
    for k in used {
        if !h.kinds.contains(k) && !missing.contains(&k) && k != root {
            missing.push(k);
        }
    }
    let first = h
        .kinds
        .iter()
        .find(|k| k.as_str().starts_with("souls:place@"));
    if first == Some(root) && missing.is_empty() {
        return Ok(h.clone());
    }
    let kinds = std::iter::once(root)
        .chain(h.kinds.iter().filter(|k| *k != root))
        .chain(missing)
        .map(|k| Value::Text(k.clone()))
        .collect();
    let Value::Map(mut m) = h.to_value() else {
        return Err(fault("encoding", "a header is a map"));
    };
    m.insert(6, Value::Array(kinds));
    Header::read(&encode(&Value::Map(m)).map_err(|e| fault("encoding", e.to_string()))?)
}

/// Follows `sub`, writing each frame, on its own thread, until `stop` is set and the queue is empty; then writes the
/// open stretch and gives the writer back. A snapshot delivery ends it with `stream-gap` (rule 6). `now` is the world's
/// clock, read only to tell the writer the world's time (rule 11), never by the writer itself (rule 5).
pub fn follow(
    mut writer: Writer,
    sub: Subscriber,
    stop: Arc<AtomicBool>,
    mut now: impl FnMut() -> Micros + Send + 'static,
) -> JoinHandle<R<Writer>> {
    std::thread::spawn(move || {
        loop {
            match sub.recv_timeout(Duration::from_millis(20)) {
                Some(Delivery::Frame { bytes, .. }) => writer.frame(&bytes)?,
                Some(Delivery::Snapshot { .. }) => {
                    return Err(fault(
                        "stream-gap",
                        "the writer fell behind the tier and was handed a snapshot",
                    ));
                }
                // A view's subscriber is never sent the index (E1).
                Some(Delivery::Index { .. }) => {}
                None if stop.load(Ordering::Relaxed) => break,
                None => {}
            }
            writer.idle_observed(now())?;
        }
        writer.flush()?;
        Ok(writer)
    })
}

// A stream observer has its own durable publication cursor. The canonical source copy validates WHOLE parts
// before any projection is exposed; the public copy never receives the source's private ledger.
use directoryd::directory::store::{Store as ObjectStore, When};
use replica::stream::public::{PublicPlayer, digest, project};
use replica::views::{Redactions, View};

use crate::closed::{Closed, Inside};

/// The public projection of `tree` (#3948): with `closed`, what a closed container holds is left out, its links and
/// its timers with it, as a Soul's copy leaves it out (#3915; `closed`). Without, the projection as before.
fn shown(header: &Header, closed: Option<&Closed>, tree: &replica::tree::Tree) -> R<Value> {
    let mut state = tree.to_state();
    let hidden = closed.map(|c| c.hidden(tree)).unwrap_or_default();
    leave_out(&mut state, &hidden);
    // A node the public state cannot hold (a kind it cannot check, a frame or pose it cannot read) is left out and
    // logged by name, never the stream stopped for every viewer (C5). Leaving one out can leave out another (a
    // definition), so until none is left.
    loop {
        let bad = replica::stream::public::unplaceable(header, &state);
        if bad.is_empty() {
            break;
        }
        for (id, e) in &bad {
            left_out(*id, e);
        }
        leave_out(&mut state, &bad.into_iter().map(|(id, _)| id).collect());
    }
    project(header, &state)
}

/// `state` without `ids`, the links with an end in them and their timers.
fn leave_out(state: &mut replica::effects::State, ids: &std::collections::BTreeSet<Id>) {
    if ids.is_empty() {
        return;
    }
    state.nodes.retain(|id, _| !ids.contains(id));
    state
        .links
        .retain(|_, l| !l.ends.iter().any(|e| ids.contains(e)));
    state.timers.retain(|_, t| !ids.contains(&t.node));
}

/// Logs a node the public stream leaves out, once per node a process (C5).
fn left_out(id: Id, e: &Refusal) {
    static LOGGED: std::sync::Mutex<std::collections::BTreeSet<Id>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    if LOGGED.lock().is_ok_and(|mut l| l.insert(id)) {
        eprintln!(
            "worldd: the public stream leaves out {}: {} ({})",
            replica::world_model::show(id),
            e.name,
            e.detail
        );
    }
}

/// The public place names a value's public nodes reference (#3574), under #3571's rule: a node of the public
/// audience whose name reference (its field 4, import-eden's 32-byte hash) is in the importer's dictionary with words
/// of exactly that hash. A node is one in the state layout (kind 1, audience 4, fields 5), as a baseline holds it, or
/// a create in a part's records (change 1, kind 3, audience 5, fields 6). Rows go after the K16 words in a text file
/// as `[hash, words]`, in hash order, each once; a node of any other audience, or a hash the dictionary's words do
/// not match, adds nothing.
fn public_names(
    value: &Value,
    names: &crate::views::names::PublicNames,
) -> BTreeMap<[u8; 32], Vec<u8>> {
    fn walk(
        v: &Value,
        names: &crate::views::names::PublicNames,
        out: &mut BTreeMap<[u8; 32], Vec<u8>>,
    ) {
        match v {
            Value::Map(m) => {
                let public = |k| matches!(m.get(&k), Some(Value::Map(a)) if a.len() == 1 && a.get(&1) == Some(&Value::Uint(1)));
                let node = matches!(m.get(&1), Some(Value::Text(_))) && public(4);
                let create = m.get(&1) == Some(&Value::Uint(1))
                    && matches!(m.get(&3), Some(Value::Text(_)))
                    && public(5);
                let fields = match (node, create) {
                    (true, _) => m.get(&5),
                    (_, true) => m.get(&6),
                    _ => None,
                };
                if let Some(Value::Map(fields)) = fields
                    && let Some(Value::Bytes(r)) = fields.get(&4)
                    && let Ok(key) = <[u8; 32]>::try_from(r.as_slice())
                    && let Some(text) = names
                        .get(&key)
                        .filter(|t| replica::ids::sha256(t.as_bytes()) == key)
                {
                    out.insert(key, text.as_bytes().to_vec());
                }
                m.values().for_each(|x| walk(x, names, out));
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, names, out)),
            _ => {}
        }
    }
    let mut out = BTreeMap::new();
    walk(value, names, &mut out);
    out
}

/// Public baseline stream plus exact immutable recovery records in the world's existing Store.
/// The caller owns this off-clock follower; no engine acknowledgement or checkpoint policy changes.
pub struct PublicWriter<S> {
    store: S,
    prefix: String,
    dir: PathBuf,
    root: PathBuf,
    header: Header,
    canonical: Replica,
    player: PublicPlayer,
    /// The current generation's baseline as the writer reads it once written (#6012): its SHA-256, the generation's
    /// id, and its format ([`baseline_identity`]). Its bytes are in its file and the recovery seed, not held here.
    baseline_id: ([u8; 32], Option<u64>),
    /// In tests only, a copy of the baseline's bytes ([`PublicWriter::set_baseline`] writes it), which they compare
    /// with the files.
    #[cfg(test)]
    baseline: Vec<u8>,
    seed: Vec<u8>,
    head: Option<Vec<u8>>,
    etag: Option<String>,
    cursor: u64,
    chunk_start: u64,
    chunks: Vec<Vec<u8>>,
    records: Vec<Value>,
    /// While a restart replays a part already published (#6010): each record's public entries are checked as when it
    /// was made and dropped, as the part's end would clear them.
    replaying: bool,
    duplicates: Vec<(u64, Id)>,
    changes: BTreeMap<Id, u64>,
    view: View,
    window: Option<i64>,
    last_to: Option<i64>,
    text: Option<Arc<Store>>,
    names: Option<Arc<crate::views::names::PublicNames>>,
    clock_seed: Option<Mapping>,
    migration_cut: Option<u64>,
    migration_state: Option<Value>,
    legacy: Option<(u64, u64, Vec<u8>)>,
    /// The generation this one took over from (#3825): `(old generation id, public version, its next part, digest)`.
    handoff: Option<(Vec<u8>, u64, u64, Vec<u8>)>,
    /// The recovery object holding the current generation's `baseline.text` (#3825).
    baseline_text: Vec<u8>,
    /// After how many parts a generation closes and the next starts from a fresh baseline (#3825; 0: never).
    /// Read from `SOULS_STREAM_GENERATION_PARTS` at open; the boundary is a part count, so a restart cuts at the same
    /// place. A rollover is recorded in the recovery chain, so a restart with another setting replays it exactly.
    pub generation_parts: u64,
    /// How long a generation older than the previous one is kept after its last file was written (#3825), so a live
    /// viewer can drain it. `SOULS_STREAM_PRUNE_GRACE_S`, default [`PRUNE_GRACE`].
    pub prune_grace: Duration,
    force_remainder: bool,
    /// Every recovery object the current generation's chain names (#3833): never deleted.
    live: std::collections::BTreeSet<Vec<u8>>,
    /// The records of the generations before this one still in the recovery store, newest first (#3833):
    /// `(record hash, when that generation closed, wall µs)`.
    closed: Vec<(Vec<u8>, i64)>,
    /// Recovery-store keys waiting to be deleted, a few after each part (#3833); none once the store refused one.
    deletes: std::collections::VecDeque<String>,
    deleting: bool,
    /// Off: every cut works out the public state whole (the reference the incremental cut is compared with, #3799).
    pub incremental: bool,
    /// Whether the open cut holds anything but motion and fields set on nodes; else the nodes it set (#3799).
    structural: bool,
    touched: std::collections::BTreeSet<Id>,
    /// The nodes the open cut made (T-late): the only rows a cut by rows may add.
    made: std::collections::BTreeSet<Id>,
    /// The timers the open cut set or cleared (#3799).
    timers: std::collections::BTreeSet<Id>,
    /// The links the open cut made or ended, the transfers it began and the nodes they moved, with what is under
    /// them (#4192): a take or a sit, a leave and its arrive in the same cut, changes only these rows.
    links: std::collections::BTreeSet<Id>,
    left: std::collections::BTreeSet<Id>,
    moved: std::collections::BTreeSet<Id>,
    /// The nodes the open cut's removes took out, each with what was under it, read before each part applied: their
    /// rows go, and the links and timers that went with them are among `links` and `timers` (a gesture's end).
    gone: std::collections::BTreeSet<Id>,
    /// Cuts worked out whole since the writer opened (#4192).
    pub whole_cuts: u64,
    /// The references each node row of the published state holds, and those of the rest of it (#3799).
    /// Kept with the version of the state they are of.
    #[allow(clippy::type_complexity)]
    refs: Option<(
        u64,
        BTreeMap<Id, std::collections::BTreeSet<Id>>,
        std::collections::BTreeSet<Id>,
    )>,
    /// #7986: the references of the published state whose words a reader of this generation already holds, from its
    /// baseline's text or a part's since: a part's text holds the words of the others only. `None` (a writer reopened
    /// mid-generation) until a part writes the whole table again.
    held: Option<std::collections::BTreeSet<Id>>,
    /// #7986: the redaction list's entries ([`Store::list_entries`]) when `held` was worked out. A list changed since,
    /// even by a hide and its restore with no part between, makes `held` unknown: a reader may have lost words a
    /// purge took out of the files, so the next part writes the whole table again.
    held_at: Option<usize>,
    /// The entries the last part's words were worked out at, for `held_at` once the part is written.
    cut_at: Option<usize>,
    /// Where [`PublicWriter::idle`] last found the published state equal to the source's: the source's version and
    /// the published version and part count then (#3603). While all three stand nothing new can be public, so the
    /// whole tree is not projected again: on full Eden one projection is about 170 ms, and idle runs every 20 ms.
    still_at: Option<(u64, u64, u64)>,
    /// The world time the joint activities were last counted at (#6808, [`PublicWriter::activities`]).
    counted_at: Option<Micros>,
    /// While [`PublicWriter::sleep`] writes its pointer: the next due change's world time, or none (#2731).
    asleep: Option<Option<Micros>>,
    /// The world time a still world's pointer was last brought up to (its quiet time, or the newest part's end), so
    /// [`PublicWriter::idle`] writes it every [`PUBLIC_QUIET_EVERY_US`] (rule 11), not each 20 ms.
    quiet_from: Option<Micros>,
    /// #6893: the world time every record before which the stream has taken ([`PublicWriter::reached`]), when the
    /// world says so. An idle never cuts a stretch or says the world is still past it: on a loaded machine the clock's
    /// records reach the stream later than [`SETTLE_US`], and a stretch cut by the clock alone was followed by a second
    /// part for the same half second, its records in time the pointer had already called still.
    reached: Option<Micros>,
    /// The wall time, ms, at which the newest world time the pointer last published (its newest part's end, or the
    /// quiet time it is still up to) fell, by that pointer's own anchor; `i64::MIN` before the first. How far a viewer
    /// is behind the world is the wall time now less this (`stream_behind_ms` in `health.json`).
    /// Shared with the part writer's thread ([`PublicWriter::write_beside`]), which sets it once the pointer is named.
    shown_wall_ms: Arc<std::sync::atomic::AtomicI64>,
    /// How late each part was named (#8091): the process's count, or a test's own.
    named: Arc<crate::measures::Named>,
    /// Beside ([`PublicWriter::write_beside`]): the part writer's thread, which writes, syncs and names what this one
    /// cuts, in the order cut. None: written here, in turn, as before.
    files: Option<FilesThread>,
    /// A part was played into the published state and its files were not all written (a refused write, #2803
    /// follow-up): the writer's memory is ahead of the disk, so it writes nothing more (`stream-write`).
    broken: bool,
    /// The world's closed kinds (#3948) and the containers and things it follows them by, for the entries.
    closed_kinds: Closed,
    inside: Inside,
    /// Whether this generation keeps what closed containers hold out (#3948): its recovery seed's field 17. A stream
    /// begun before keeps it all until its next generation ([`PublicWriter::rollover`]).
    hides: bool,
    /// R15: the recovery chain written here first and backed up to the store behind the stream ([`backup`]); none:
    /// written to the store before each part is published, as before.
    spool: Option<backup::Spool>,
    /// R15: after a recovery from the store alone, the next cut is a fresh generation, once the source cursor has
    /// passed `fresh_at`, the cursor recovered ([`PublicWriter::fresh_generation`]).
    fresh: bool,
    fresh_at: u64,
    /// A part refused part way through on the writer's own tree (0.136): every later record is refused with it.
    poisoned: Option<Refusal>,
}
use std::collections::BTreeMap;
/// What the public view reads of the source just before one entry (#3667): the parent chains of the nodes the entry
/// names, removes or sends away, and the one transfer it names, taken from the tree before the entry applies. The
/// writer's view is the full public view of the zone (checked at open), whose step reads nothing else before an entry.
struct Before {
    parents: BTreeMap<Id, Option<Id>>,
    flight: Option<(Id, replica::effects::Flight)>,
}

impl Before {
    fn of(tree: &replica::tree::Tree, entry: &Effect) -> Before {
        use replica::effects::TransferRec;
        use replica::views::Read as _;
        let mut parents = BTreeMap::new();
        let mut chain = |node: Id| {
            let mut at = Some(node);
            for _ in 0..=replica::world_model::DEPTH_LIMIT {
                let Some(n) = at else { break };
                if parents.contains_key(&n) {
                    break;
                }
                let Some(parent) = tree.parent_of(n) else {
                    break;
                };
                parents.insert(n, parent);
                at = parent;
            }
        };
        chain(entry.envelope.node);
        let transfer = match &entry.body {
            Body::Changes(cs) => {
                for c in cs {
                    if let Change::Remove { node } = &c.change {
                        chain(*node);
                    }
                }
                None
            }
            Body::Transfer(TransferRec::Leave { transfer, node, .. }) => {
                chain(*node);
                Some(*transfer)
            }
            Body::Transfer(
                TransferRec::Arrive { transfer, .. }
                | TransferRec::Return { transfer, .. }
                | TransferRec::Settle { transfer },
            ) => Some(*transfer),
            _ => None,
        };
        let flight = transfer.and_then(|t| tree.flight(t).map(|f| (t, f)));
        Before { parents, flight }
    }
}

impl replica::views::Read for Before {
    fn parent_of(&self, node: Id) -> Option<Option<Id>> {
        self.parents.get(&node).copied()
    }

    fn flight(&self, transfer: Id) -> Option<std::borrow::Cow<'_, replica::effects::Flight>> {
        self.flight
            .as_ref()
            .filter(|(t, _)| *t == transfer)
            .map(|(_, f)| std::borrow::Cow::Borrowed(f))
    }

    fn live(&self, _: Audience, _: Id) -> u64 {
        unreachable!("the public writer's full view counts nothing before an entry")
    }
}

fn stream_effect(header: &Header, value: Value) -> R<Effect> {
    let bytes = wire(Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (2, Value::Array(vec![value])),
    ])))?;
    Part::read(&bytes)?
        .effects
        .pop()
        .ok_or_else(|| fault("stream-frame", "missing effect"))
}
/// A public record's sequence and world time (its envelope's fields 1 and 2), read in place (#5282): [`stream_effect`]
/// encodes the record, reads it back whole and checks its names, a part of the stream's core at 1,000 agents for two
/// numbers. A record whose two fields are not plain integers is read whole, refused as before. Every record is still
/// read whole, names checked, when the writer's player plays its part, before any of its files is named.
fn seq_at(header: &Header, record: &Value) -> R<(u64, i64)> {
    if let Value::Map(m) = record
        && let Some(Value::Uint(seq)) = m.get(&1)
        && let Some(at) = match m.get(&2) {
            Some(Value::Uint(n)) => i64::try_from(*n).ok(),
            Some(Value::Nint(n)) => i64::try_from(*n).ok().map(|n| -1 - n),
            _ => None,
        }
    {
        // A debug build (the tests) still reads it whole and checks the two agree.
        debug_assert!(
            stream_effect(header, record.clone())
                .is_ok_and(|e| (e.envelope.sequence, e.envelope.at) == (*seq, at))
        );
        return Ok((*seq, at));
    }
    let e = stream_effect(header, record.clone())?;
    Ok((e.envelope.sequence, e.envelope.at))
}
/// Adds every reference in `v` to `out`: the set `replica::audience::references` finds, read in place (#5282). That
/// walk rebuilds a copy of the value it reads, and the words of each part read the whole public state's references.
fn refs_into(v: &Value, out: &mut std::collections::BTreeSet<Id>) {
    let mut todo = vec![v];
    while let Some(v) = todo.pop() {
        if let Some(r) = replica::audience::reference(v) {
            out.insert(r);
            continue;
        }
        match v {
            Value::Array(a) => todo.extend(a.iter()),
            Value::Map(m) => todo.extend(m.values()),
            _ => {}
        }
    }
}
fn refs_of(v: &Value) -> std::collections::BTreeSet<Id> {
    let mut out = std::collections::BTreeSet::new();
    refs_into(v, &mut out);
    out
}
fn int(n: i64) -> Value {
    u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
}
/// A baseline's SHA-256, its generation's id, and its format (a viewer crosses between generations only when the
/// two name the same): all the writer reads of it once it is written (#6012).
fn baseline_identity(bytes: &[u8]) -> ([u8; 32], Option<u64>) {
    (
        replica::ids::sha256(bytes),
        replica::stream::public::baseline_format(bytes),
    )
}
/// Whether the published state is the projection `current` but for its version (field 1), as the state with
/// `current`'s version put in compares: read in place, never copied (#6012; a copy was 49 MB on Eden content).
fn same_but_version(published: &Value, current: &Value) -> bool {
    match (published, current) {
        (Value::Map(a), Value::Map(b)) => {
            b.contains_key(&1)
                && a.len() - usize::from(a.contains_key(&1)) + 1 == b.len()
                && a.iter().all(|(k, v)| *k == 1 || b.get(k) == Some(v))
        }
        _ => published == current,
    }
}
fn wire(v: Value) -> R<Vec<u8>> {
    encode(&v).map_err(|e| fault("encoding", e.to_string()))
}
fn object_map(bytes: &[u8]) -> R<BTreeMap<u64, Value>> {
    match decode(bytes)
        .map_err(|e| fault("stream-recovery", e.to_string()))?
        .value
    {
        Value::Map(m) => Ok(m),
        _ => Err(fault("stream-recovery", "expected map")),
    }
}
fn obj_bytes(m: &BTreeMap<u64, Value>, k: u64) -> R<Vec<u8>> {
    match m.get(&k) {
        Some(Value::Bytes(b)) => Ok(b.clone()),
        _ => Err(fault("stream-recovery", "missing object bytes")),
    }
}
/// [`obj_bytes`], moved out of `m` (#6010).
fn take_bytes(m: &mut BTreeMap<u64, Value>, k: u64) -> R<Vec<u8>> {
    match m.remove(&k) {
        Some(Value::Bytes(b)) => Ok(b),
        _ => Err(fault("stream-recovery", "missing object bytes")),
    }
}
fn obj_uint(m: &BTreeMap<u64, Value>, k: u64) -> R<u64> {
    match m.get(&k) {
        Some(Value::Uint(n)) => Ok(*n),
        _ => Err(fault("stream-recovery", "missing object integer")),
    }
}
fn id_of(header: &Header) -> String {
    format!(
        "{}/{}-{}/{}",
        replica::encode::to_hex(&header.lineage.0),
        replica::encode::to_hex(&header.zone.scope().0),
        header.zone.counter(),
        header.epoch
    )
}
/// Writes `bytes` under `path` once (rule 4): whole and synced under `<name>.tmp`, then linked to its name, which fails
/// if the name exists. A writer killed mid-write leaves only its `.tmp`, which the next write of that name replaces; a
/// file under a final name is always whole. A name already written must hold the same bytes.
/// A write the public writer runs beside its own on a scoped thread, or here, in turn, when the OS makes no thread:
/// a refused thread costs only the overlap, as the writes were before, never the stream (`Scope::spawn` would
/// panic the writer's thread outside its refusals, and its health would still say serving).
enum Beside<'scope, T> {
    Thread(std::thread::ScopedJoinHandle<'scope, R<T>>),
    Here(R<T>),
}

fn beside<'scope, T: Send + 'scope>(
    s: &'scope std::thread::Scope<'scope, '_>,
    write: impl Fn() -> R<T> + Send + Copy + 'scope,
) -> Beside<'scope, T> {
    #[cfg(test)]
    if tests::NO_THREADS.get() {
        return Beside::Here(write());
    }
    let kind = self::io::kind();
    match std::thread::Builder::new().spawn_scoped(s, move || {
        self::io::set_kind(kind);
        write()
    }) {
        Ok(h) => Beside::Thread(h),
        Err(_) => Beside::Here(write()),
    }
}

impl<T> Beside<'_, T> {
    /// The write's outcome; a panic on its thread is a refused write (`stream-write`).
    fn join(self, panicked: &'static str) -> R<T> {
        match self {
            Beside::Thread(h) => h
                .join()
                .unwrap_or_else(|_| Err(fault("stream-write", panicked))),
            Beside::Here(done) => done,
        }
    }
}

fn immutable(path: &Path, bytes: &[u8]) -> R<()> {
    if let Some(p) = path.parent() {
        fs::create_dir_all(p).map_err(io)?;
    }
    let same = |path: &Path| same_bytes(path, bytes);
    if path.exists() {
        return same(path);
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let written = fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        self::io::wrote(bytes.len());
        self::io::sync(&f)
    });
    if let Err(e) = written.and_then(|()| self::io::naming()) {
        let _ = fs::remove_file(&tmp);
        return Err(io(e));
    }
    let linked = fs::hard_link(&tmp, path);
    let _ = fs::remove_file(&tmp);
    match linked {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => same(path),
        Err(e) => Err(io(e)),
    }
}

/// Whether `path` is a plain file holding `bytes`: an immutable file already there (`stream-immutable` if not).
fn same_bytes(path: &Path, bytes: &[u8]) -> R<()> {
    let meta = fs::symlink_metadata(path).map_err(io)?;
    if !meta.is_file() || meta.file_type().is_symlink() || fs::read(path).map_err(io)? != bytes {
        return Err(fault("stream-immutable", "existing bytes differ"));
    }
    Ok(())
}

/// One part's files (#2803 follow-up): each written under its temporary name with no sync, then all synced together,
/// the stream's thread waiting once ([`Group::sync`]), then named in the order they were added ([`Group::name`]), the
/// last ([`Group::last`], the pointer) on its own ([`Group::name_last`]). So every file is still synced before its
/// name (B1-7) and named after the files it names, as [`write_whole`] and [`immutable`] each do one at a time. What is
/// not named when the group is dropped (a refused write) leaves no temporary file.
#[derive(Default)]
struct Group<'a> {
    files: Vec<Pending<'a>>,
    last: Option<Pending<'a>>,
}

struct Pending<'a> {
    tmp: PathBuf,
    path: PathBuf,
    file: Option<fs::File>,
    /// An immutable file's bytes: linked to its name, which may only ever hold them ([`immutable`]). None: renamed
    /// over its name ([`write_whole`]).
    immutable: Option<&'a [u8]>,
}

impl<'a> Group<'a> {
    fn written(path: &Path, bytes: &[u8], immutable: Option<&'a [u8]>) -> R<Pending<'a>> {
        let mut tmp = path.as_os_str().to_owned();
        tmp.push(".tmp");
        let tmp = PathBuf::from(tmp);
        let file = fs::File::create(&tmp).and_then(|mut f| f.write_all(bytes).map(|_| f));
        match file {
            Ok(f) => {
                self::io::wrote(bytes.len());
                Ok(Pending {
                    tmp,
                    path: path.to_owned(),
                    file: Some(f),
                    immutable,
                })
            }
            Err(e) => {
                let _ = fs::remove_file(&tmp);
                Err(io(e))
            }
        }
    }
    /// `bytes` to go whole over `path`, as [`write_whole`].
    fn whole(&mut self, path: &Path, bytes: &[u8]) -> R<()> {
        self.files.push(Self::written(path, bytes, None)?);
        Ok(())
    }
    /// The immutable file `path`, as [`immutable`]: one already there must hold `bytes`, and is not written again.
    fn immutable(&mut self, path: &Path, bytes: &'a [u8]) -> R<()> {
        if let Some(p) = path.parent() {
            fs::create_dir_all(p).map_err(io)?;
        }
        if path.exists() {
            return same_bytes(path, bytes);
        }
        self.files.push(Self::written(path, bytes, Some(bytes))?);
        Ok(())
    }
    /// `bytes` to go whole over `path` after every other file of the group is named.
    fn last(&mut self, path: &Path, bytes: &[u8]) -> R<()> {
        self.last = Some(Self::written(path, bytes, None)?);
        Ok(())
    }
    /// Every file synced, each on a thread of its own beside this one: one wait.
    fn sync(&mut self) -> R<()> {
        let files: Vec<&fs::File> = self
            .files
            .iter()
            .chain(&self.last)
            .filter_map(|p| p.file.as_ref())
            .collect();
        let Some((first, rest)) = files.split_first() else {
            return Ok(());
        };
        self::io::stage(|| {
            std::thread::scope(|s| {
                let others: Vec<_> = rest
                    .iter()
                    .map(|f| beside(s, move || self::io::sync(f).map_err(io)))
                    .collect();
                let mut done = self::io::sync(first).map_err(io);
                for h in others {
                    done = done.and(h.join("a file's sync panicked"));
                }
                done
            })
        })
    }
    fn name_one(p: Pending<'_>) -> R<()> {
        drop(p.file);
        if let Err(e) = self::io::naming() {
            let _ = fs::remove_file(&p.tmp);
            return Err(io(e));
        }
        match p.immutable {
            None => fs::rename(&p.tmp, &p.path).map_err(|e| {
                let _ = fs::remove_file(&p.tmp);
                io(e)
            }),
            Some(bytes) => {
                let linked = fs::hard_link(&p.tmp, &p.path);
                let _ = fs::remove_file(&p.tmp);
                match linked {
                    Ok(()) => Ok(()),
                    Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                        same_bytes(&p.path, bytes)
                    }
                    Err(e) => Err(io(e)),
                }
            }
        }
    }
    /// The files named, in the order they were added; the last is kept for [`Group::name_last`].
    fn name(&mut self) -> R<()> {
        while !self.files.is_empty() {
            Self::name_one(self.files.remove(0))?;
        }
        Ok(())
    }
    fn name_last(&mut self) -> R<()> {
        self.last.take().map_or(Ok(()), Self::name_one)
    }
}

impl Drop for Group<'_> {
    fn drop(&mut self) {
        for p in self.files.drain(..).chain(self.last.take()) {
            let _ = fs::remove_file(&p.tmp);
        }
    }
}

/// The steps the part writer's thread may have waiting at most ([`PublicWriter::write_beside`]): past it, the stream's
/// thread waits to hand it the next, so the writer's memory is bounded (a part is a few hundred KB, a rollover's
/// baseline and seed tens of MB) and a disk slower than the stream holds the stream back as before, never drops a part.
/// What waits is in `health.json` (`stream_files`).
pub const FILES_WINDOW: usize = 64;

/// One step of the public stream's disk writes, in the order the stream's thread made it: done by the part writer's
/// thread ([`PublicWriter::write_beside`]) one after another, or here, at once, when there is none. Either way the disk
/// is written in the same order, so a stop or a crash at any moment leaves on it a prefix of these steps, as a writer
/// killed in its own thread did before.
enum Op {
    /// A part's files ([`PartFiles`]).
    Part(Box<PartFiles>),
    /// A recovery object to the spool, written whole once ([`backup::Spool::object`]): a rollover's.
    Object(String, Vec<u8>),
    /// The chain's head to the spool, then the backup told ([`backup::Spool::head`]): a rollover's.
    Head(String, Vec<u8>),
    /// After a rollover's head: the new chain handed to the clean-up, and the old generations' records it may delete
    /// ([`backup::Spool::live`], [`backup::Spool::prune`]). After the head, so the clean-up never deletes while the
    /// spool's head still names the chain before.
    Chain(
        std::collections::BTreeSet<String>,
        Vec<(String, std::collections::BTreeSet<Vec<u8>>)>,
    ),
    /// An immutable file ([`immutable`]): a new generation's baseline.
    Immutable(PathBuf, Vec<u8>),
    /// A text file written again from the store ([`text_again`]): a new generation's words.
    TextAgain(PathBuf, Vec<u8>),
    /// Old generations' folders, removed on the stream's clean-up thread ([`backup::Spool::prune_folders`]).
    Prune(OldGenerations),
    /// The pointer, whole, and what it shows.
    Pointer(PathBuf, Vec<u8>, Shown),
    /// The records before this are in published parts ([`PublicWriter::durable_cursor`]).
    Durable(u64),
    /// Answered once every step before it is done or refused ([`PublicWriter::wait_written`]).
    Done(std::sync::mpsc::SyncSender<()>),
}

impl Op {
    /// Its kind, for the trace.
    fn kind(&self) -> &'static str {
        match self {
            Op::Part(_) => "part",
            Op::Object(..) => "object",
            Op::Head(..) => "head",
            Op::Chain(..) => "chain",
            Op::Immutable(..) => "immutable",
            Op::TextAgain(..) => "text",
            Op::Prune(_) => "prune",
            Op::Pointer(..) => "pointer",
            Op::Durable(_) => "durable",
            Op::Done(_) => "done",
        }
    }
    /// The bytes it holds, for the gauge.
    fn bytes(&self) -> u64 {
        let n = match self {
            Op::Part(p) => {
                p.objects.iter().map(|o| o.1.len()).sum::<usize>()
                    + p.head.as_ref().map_or(0, |h| h.1.len())
                    + p.files.iter().map(|f| f.1.len()).sum::<usize>()
                    + p.pointer.as_ref().map_or(0, |p| p.1.len())
                    + p.text.as_ref().map_or(0, |t| t.words.len())
            }
            Op::Object(_, b)
            | Op::Head(_, b)
            | Op::Immutable(_, b)
            | Op::TextAgain(_, b)
            | Op::Pointer(_, b, _) => b.len(),
            Op::Chain(..) | Op::Prune(_) | Op::Durable(_) | Op::Done(_) => 0,
        };
        n as u64
    }
}

/// What a pointer shows, by its own anchor.
#[derive(Clone, Copy)]
struct Shown {
    /// The wall time, ms, at which the newest world time it names fell; none before the first part or quiet time.
    wall_ms: Option<i64>,
    /// #8091: the pointer names a new part, whose half second ended at this wall time, µs. None: a still world's, or
    /// one written again over parts already named.
    part_ended: Option<i64>,
}

/// A part's files (#2803 follow-up): its recovery objects (spool keys, each once) and the chain's head, the part and
/// its text file, and the pointer, written, synced together in one wait and named in that order ([`Group`]); then the
/// part's text written again without the rows a removal took out while it was cut (W7), and the pointer named last.
#[derive(Default)]
struct PartFiles {
    objects: Vec<(String, Vec<u8>)>,
    head: Option<(String, Vec<u8>)>,
    files: Vec<(PathBuf, Vec<u8>)>,
    pointer: Option<(PathBuf, Vec<u8>, Shown)>,
    text: Option<PartText>,
    /// The records before this are in published parts once it is named.
    durable: u64,
}

/// A part's text file (rule 10): its path, its words as cut, those words purged of the removals known at the cut (then
/// written in place of the cut's), and the removals known then.
struct PartText {
    path: PathBuf,
    words: Vec<u8>,
    derived: Option<Vec<u8>>,
    list: Option<Redactions>,
}

/// Old generations' folders to remove (#3825): the stream's `g/`, the generations always kept (the current one and
/// the one before it, which a live viewer may still drain), and how long another is kept after its last write.
pub(super) struct OldGenerations {
    g: PathBuf,
    keep: Vec<String>,
    grace: Duration,
}

/// Removes the generations in `old.g` other than those kept whose last write is older than the grace (#3825). Best
/// effort: a generation that cannot be read or removed now is tried again at the next rollover or start.
pub(super) fn remove_old_generations(old: &OldGenerations) {
    let Ok(entries) = fs::read_dir(&old.g) else {
        return;
    };
    let now = crate::answers::now();
    let grace = i64::try_from(old.grace.as_micros()).unwrap_or(i64::MAX);
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if old.keep.contains(&name) {
            continue;
        }
        let stale = entry
            .metadata()
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .and_then(|t| i64::try_from(t.as_micros()).ok())
            .is_some_and(|at| now.saturating_sub(at) >= grace);
        if stale {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// Writes a text file again (rule 10, W7 #2826): `recovered` without the rows of references removed since it was
/// published, written whole when the disk holds other bytes (a purge, or a hidden reference since restored). With no
/// store the file is exact, as a part is.
fn text_again(store: Option<&Store>, path: &Path, recovered: &[u8]) -> R<()> {
    let Some(store) = store else {
        return immutable(path, recovered);
    };
    let list = store.redactions();
    derive(
        path,
        purge_text(recovered, &list)?
            .as_deref()
            .unwrap_or(recovered),
    )?;
    settle(store, path, recovered, list)
}

/// What a step is done with: the spool, the words' store, and where the pointer's lag and the durable cursor go.
struct Disk<'a> {
    spool: Option<&'a backup::Spool>,
    text: Option<&'a Store>,
    shown: &'a std::sync::atomic::AtomicI64,
    named: &'a crate::measures::Named,
    durable: &'a std::sync::atomic::AtomicU64,
}

impl Disk<'_> {
    fn spool(&self) -> R<&backup::Spool> {
        self.spool
            .ok_or_else(|| fault("stream-write", "a spool step with no spool"))
    }

    fn run(&self, op: Op) -> R<()> {
        use std::sync::atomic::Ordering::Release;
        match op {
            Op::Part(p) => self.part(p),
            Op::Object(key, bytes) => self.spool()?.object(&key, &bytes),
            Op::Head(key, bytes) => self.spool()?.head(&key, &bytes),
            Op::Chain(live, records) => {
                let spool = self.spool()?;
                spool.live(live);
                for (record, live) in records {
                    spool.prune(record, live);
                }
                Ok(())
            }
            Op::Immutable(path, bytes) => immutable(&path, &bytes),
            Op::TextAgain(path, bytes) => text_again(self.text, &path, &bytes),
            Op::Prune(old) => {
                match self.spool {
                    Some(spool) => spool.prune_folders(old),
                    None => remove_old_generations(&old),
                }
                Ok(())
            }
            Op::Pointer(path, bytes, shown) => {
                write_whole(&path, &bytes)?;
                self.shown(shown);
                Ok(())
            }
            Op::Durable(at) => {
                self.durable.store(at, Release);
                Ok(())
            }
            Op::Done(answer) => {
                let _ = answer.send(());
                Ok(())
            }
        }
    }

    /// A pointer showing `shown` is in place, after every file it names: where a viewer stands, and how late the part
    /// it names is (#8091).
    fn shown(&self, shown: Shown) {
        if let Some(ended) = shown.part_ended {
            self.named.part(ended, self::io::wall().0);
        }
        if let Some(at) = shown.wall_ms {
            self.shown.store(at, std::sync::atomic::Ordering::Relaxed);
        }
    }

    /// A part's files ([`PartFiles`]): one wait for their syncs, each named after the files it names.
    fn part(&self, p: Box<PartFiles>) -> R<()> {
        let begun = self::io::part_begins();
        let mut group = Group::default();
        if let Some(spool) = self.spool {
            for (key, bytes) in &p.objects {
                spool.object_into(key, bytes, &mut group)?;
            }
            if let Some((key, bytes)) = &p.head {
                spool.head_into(key, bytes, &mut group)?;
            }
        }
        for (path, bytes) in &p.files {
            group.immutable(path, bytes)?;
        }
        if let Some((path, bytes, _)) = &p.pointer {
            group.last(path, bytes)?;
        }
        group.sync()?;
        group.name()?;
        if let Some(spool) = self.spool {
            spool.poke();
        }
        if let Some(t) = &p.text {
            if let Some(purged) = &t.derived {
                derive(&t.path, purged)?;
            }
            if let (Some(store), Some(list)) = (self.text, &t.list) {
                settle(store, &t.path, &t.words, list.clone())?;
            }
        }
        if let Some((_, _, shown)) = &p.pointer {
            group.name_last()?;
            self.shown(*shown);
        }
        self.durable
            .store(p.durable, std::sync::atomic::Ordering::Release);
        self::io::part_written(begun);
        Ok(())
    }
}

/// A step handed to the part writer's thread: its bytes, and when, wall ms (read for the trace only, else 0).
type Handed = (Op, u64, i64);

/// The part writer's thread ([`PublicWriter::write_beside`]): its queue, the first step it refused, and the cursor of
/// the records in published parts. Dropped, it is handed nothing more and joined once it has done what it holds.
struct FilesThread {
    tx: Option<std::sync::mpsc::SyncSender<Handed>>,
    /// The steps handed over and not done yet, the one it is at included ([`PublicWriter::quiet_now`]); a wait for it
    /// ([`Op::Done`]) writes nothing and is not counted.
    undone: Arc<std::sync::atomic::AtomicU64>,
    refused: Arc<std::sync::Mutex<Option<Refusal>>>,
    durable: Arc<std::sync::atomic::AtomicU64>,
    thread: Option<JoinHandle<()>>,
}

impl FilesThread {
    /// The first step the thread refused: once one is, it does nothing more, and the stream stops (`stream-write`).
    fn refused(&self) -> R<()> {
        match &*self
            .refused
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
        {
            Some(e) => Err(e.clone()),
            None => Ok(()),
        }
    }

    /// Whether a step handed over is not done yet.
    fn busy(&self) -> bool {
        self.undone.load(Ordering::Acquire) > 0
    }

    /// `op` handed to the thread, waiting while its queue is full ([`FILES_WINDOW`]).
    fn send(&self, op: Op) -> R<()> {
        self.refused()?;
        let bytes = op.bytes();
        self::io::files_queued(bytes);
        let counted = u64::from(!matches!(op, Op::Done(_)));
        self.undone.fetch_add(counted, Ordering::AcqRel);
        let at = if trace::on() { trace::now_ms() } else { 0 };
        let sent = self
            .tx
            .as_ref()
            .is_some_and(|tx| tx.send((op, bytes, at)).is_ok());
        if !sent {
            self.undone.fetch_sub(counted, Ordering::AcqRel);
            self::io::files_taken(bytes);
            return Err(fault("stream-write", "the part writer's thread is gone"));
        }
        Ok(())
    }
}

impl Drop for FilesThread {
    fn drop(&mut self) {
        drop(self.tx.take());
        if let Some(t) = self.thread.take() {
            let _ = t.join();
        }
    }
}

/// A writer killed during a [`Group`] leaves up to one temporary file a file of the group, and an object's re-cut may
/// never write that name again: the writer removes them as it opens, before it writes. Only the group's own names
/// (`<hex or number>.tmp`, `<number>.text.tmp`, `head.tmp`, the pointer's), never a text write's
/// (`<name>.<pid>-<n>.tmp`, [`write_text`]), which a removal may be writing at once.
fn sweep_temporaries(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let hex = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit());
    for e in entries.flatten() {
        let name = e.file_name();
        let Some(stem) = name.to_str().and_then(|n| n.strip_suffix(".tmp")) else {
            continue;
        };
        let ours = hex(stem)
            || stem == "head"
            || stem == POINTER
            || stem
                .strip_suffix(".text")
                .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
        if ours && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = fs::remove_file(e.path());
        }
    }
}
pub struct PublicStart<'a> {
    pub root: &'a Path,
    pub header: &'a Header,
    pub key: Key,
    pub initial: Replica,
    pub record: u64,
    pub checkpoint: Option<Vec<u8>>,
    pub text: Option<Arc<Store>>,
    /// The importer's immutable name dictionary (#3571): its words go beside the public nodes that reference them.
    pub names: Option<Arc<crate::views::names::PublicNames>>,
    pub clock_seed: Option<Mapping>,
    pub history: Option<&'a dyn History>,
}

/// The world's log records from its first kept one on, as a reader recovering from them needs them (#2803): held in
/// memory ([`sim::log::Recovered`], a test's), or read from the disk a batch at a time (`worldd serve`'s), so a
/// restart never holds the whole log.
pub trait History {
    /// The first record held.
    fn first(&self) -> u64;
    /// Hands each record from `from` on to `each`, in order, while it returns `Ok(true)`.
    fn each_from(&self, from: u64, each: &mut dyn FnMut(u64, &[u8]) -> R<bool>) -> R<()>;
}

impl History for sim::log::Recovered {
    fn first(&self) -> u64 {
        self.first
    }
    fn each_from(&self, from: u64, each: &mut dyn FnMut(u64, &[u8]) -> R<bool>) -> R<()> {
        let from = from.max(self.first);
        for (n, raw) in (from..).zip(self.after(from)) {
            if !each(n, raw)? {
                break;
            }
        }
        Ok(())
    }
}
impl PublicStart<'_> {
    /// Only the public legacy transition may choose an older retained source. The engine's newest restore stays
    /// unchanged; each eligible checkpoint is independently CRC/hash/root checked before it can become a base.
    pub fn earlier_legacy_checkpoint(&mut self, checkpoints: &Path) -> R<()> {
        let path = self
            .root
            .join(stream::dir(self.header, &self.key))
            .join(POINTER);
        let bytes = match fs::read(&path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(source_io("legacy pointer", e)),
        };
        if object_map(&bytes)
            .map_err(|e| source_invalid("legacy pointer map", e))?
            .contains_key(&8)
        {
            return Ok(());
        }
        let pointer = Pointer::read(&bytes).map_err(|e| source_invalid("legacy pointer", e))?;
        let header = fs::read(self.root.join(format!(
            "{}/headers/{}",
            id_of(self.header),
            replica::encode::to_hex(&pointer.header)
        )))
        .map_err(|e| source_io("legacy header bytes", e))?;
        let old =
            Header::read(&header).map_err(|e| source_invalid("legacy header validation", e))?;
        if old.lineage != self.header.lineage
            || old.zone != self.header.zone
            || old.epoch != self.header.epoch
        {
            return Err(fault(
                "stream-legacy-identity",
                "source selection header differs",
            ));
        }
        let mut reader = replica::stream::Player::start(&header)
            .map_err(|e| source_invalid("legacy header player", e))?;
        if let Some(last) = pointer.newest {
            for n in 0..=last {
                let bytes = fs::read(path.parent().expect("pointer parent").join(n.to_string()))
                    .map_err(|e| source_io("legacy part bytes", e))?;
                if reader
                    .play(&bytes)
                    .map_err(|e| source_invalid("legacy part validation", e))?
                    .hash
                    == Some(false)
                {
                    return Err(fault("stream-legacy-hash", "legacy part differs"));
                }
            }
        }
        let target = reader.replica().version();
        if self.initial.version() <= target {
            return Ok(());
        }
        let mut selected = None;
        for entry in
            fs::read_dir(checkpoints).map_err(|e| source_io("legacy checkpoint directory", e))?
        {
            let entry = entry.map_err(|e| source_io("legacy checkpoint entry", e))?;
            let name = entry.file_name();
            let name = name.to_string_lossy();
            let Some(number) = name
                .strip_prefix("ckpt-")
                .filter(|n| n.len() == 20 && n.bytes().all(|b| b.is_ascii_digit()))
            else {
                continue;
            };
            let Ok(number) = number.parse::<u64>() else {
                continue;
            };
            let meta = fs::symlink_metadata(entry.path())
                .map_err(|e| source_io("legacy checkpoint metadata", e))?;
            if !meta.is_file() || meta.file_type().is_symlink() {
                continue;
            }
            let bytes =
                fs::read(entry.path()).map_err(|e| source_io("legacy checkpoint bytes", e))?;
            let Ok(restored) = sim::checkpoint::read_bytes(&bytes) else {
                continue;
            };
            let v = restored.root.version;
            if restored.root.record != number
                || v.lineage != self.header.lineage
                || v.zone != self.header.zone
                || v.epoch != self.header.epoch
                || v.sequence > target
                || restored.tree.next() != v.sequence
            {
                continue;
            }
            let state = restored.tree.to_state();
            if state
                .nodes
                .values()
                .chain(state.in_flight.values().flat_map(|f| f.nodes.values()))
                .any(|n| !self.header.kinds.contains(&n.kind))
            {
                continue;
            }
            if selected
                .as_ref()
                .is_none_or(|(seq, _, _, _)| v.sequence > *seq)
            {
                selected = Some((v.sequence, number, restored.tree, bytes));
            }
        }
        let Some((sequence, record, tree, bytes)) = selected else {
            return Err(fault(
                "stream-legacy-source-missing",
                "no eligible earlier canonical checkpoint",
            ));
        };
        self.initial = Replica::restored(self.header.clone(), tree, sequence);
        self.record = record;
        self.checkpoint = Some(bytes);
        Ok(())
    }
}
impl<S: ObjectStore> PublicWriter<S> {
    fn put(&self, bytes: &[u8]) -> R<Vec<u8>> {
        let hash = replica::ids::sha256(bytes).to_vec();
        let key = format!("{}objects/{}", self.prefix, replica::encode::to_hex(&hash));
        if self.spool.is_some() {
            self.send(Op::Object(key, bytes.to_vec()))?;
            return Ok(hash);
        }
        match self.store.put(&key, bytes, When::Absent) {
            Ok(_) => {}
            Err(e) if e.name == "precondition-failed" => {
                if self.store.get(&key)?.is_none_or(|o| o.bytes != bytes) {
                    return Err(fault("stream-immutable", "store bytes differ"));
                }
            }
            Err(e) => return Err(e),
        }
        Ok(hash)
    }
    /// [`PublicWriter::put`] of each of `objects` into a part's files (#2803 follow-up): to the spool, each object is
    /// written, if not there yet, to be synced with the part's other files; to a store, put one by one now.
    fn put_all_into(&self, objects: &[&[u8]], part: &mut PartFiles) -> R<()> {
        if self.spool.is_none() {
            for o in objects {
                self.put(o)?;
            }
            return Ok(());
        }
        // The same bytes twice are one object, written once (two writers would share its temporary name).
        let mut unique: Vec<&[u8]> = objects.to_vec();
        unique.sort_unstable();
        unique.dedup();
        for o in unique {
            let key = format!(
                "{}objects/{}",
                self.prefix,
                replica::encode::to_hex(&replica::ids::sha256(o))
            );
            part.objects.push((key, o.to_vec()));
        }
        Ok(())
    }
    /// [`PublicWriter::commit`] into a part's files: to the spool, the head is written to be synced with the part's
    /// other files and named after its objects; to a store, put now, as before.
    fn commit_into(&mut self, manifest: &[u8], part: &mut PartFiles) -> R<()> {
        if self.spool.is_none() {
            return self.commit(manifest);
        }
        // Its object is in the part's already ([`PublicWriter::put_all_into`]).
        let hash = replica::ids::sha256(manifest).to_vec();
        self.name_live(&hash, &object_map(manifest)?);
        let bytes = wire(Value::Map(BTreeMap::from([(
            1,
            Value::Bytes(hash.clone()),
        )])))?;
        part.head = Some((format!("{}head", self.prefix), bytes));
        self.head = Some(hash);
        Ok(())
    }
    /// `op` done here at once, or handed to the part writer's thread ([`PublicWriter::write_beside`]).
    fn send(&self, op: Op) -> R<()> {
        match &self.files {
            Some(f) => f.send(op),
            None => Disk {
                spool: self.spool.as_ref(),
                text: self.text.as_deref(),
                shown: &self.shown_wall_ms,
                named: &self.named,
                durable: &std::sync::atomic::AtomicU64::new(0),
            }
            .run(op),
        }
    }
    /// From now on, every part's files, and the pointer, a rollover's writes and old generations' deletes, are
    /// written by a thread of their own, `stream-files`, in the order this one cuts them (one at a time, so the order
    /// on the disk is the same as before), while this one cuts the next: before, the stream's thread waited on each
    /// part's syncs, and on a shared disk it fell minutes behind the world (2 Dec, 1,000 agents: busy 98 % of its
    /// time, mostly waiting). What was published as durable ([`PublicWriter::durable_cursor`]) is what that thread has
    /// named; a viewer sees a part only once its pointer is named, after the part. A writer opened with no spool
    /// writes to its store here, as before. Call after [`PublicWriter::back_up`], whose thread it tells.
    pub fn write_beside(&mut self) -> R<()> {
        let Some(spool) = &self.spool else {
            return Ok(());
        };
        if self.files.is_some() {
            return Ok(());
        }
        let (tx, rx) = std::sync::mpsc::sync_channel::<Handed>(FILES_WINDOW);
        let undone = Arc::new(std::sync::atomic::AtomicU64::new(0));
        let undone_w = Arc::clone(&undone);
        let spool = spool.clone();
        let text = self.text.clone();
        let shown = Arc::clone(&self.shown_wall_ms);
        let named = Arc::clone(&self.named);
        let durable = Arc::new(std::sync::atomic::AtomicU64::new(self.chunk_start));
        // A test's slow disk or staged kill is the part writer's, not this thread's.
        #[cfg(test)]
        let staged = (
            self::io::SLOW_SYNC_MS.replace(0),
            self::io::KILL_AT.replace(0),
            self::io::TEST_WALL.with_borrow(Clone::clone),
        );
        let refused: Arc<std::sync::Mutex<Option<Refusal>>> = Arc::default();
        let (durable_w, refused_w) = (Arc::clone(&durable), Arc::clone(&refused));
        let thread = std::thread::Builder::new()
            .name("stream-files".into())
            .spawn(move || {
                self::io::count_here();
                #[cfg(test)]
                {
                    self::io::SLOW_SYNC_MS.set(staged.0);
                    self::io::KILL_AT.set(staged.1);
                    self::io::TEST_WALL.set(staged.2);
                }
                let disk = Disk {
                    spool: Some(&spool),
                    text: text.as_deref(),
                    shown: &shown,
                    named: &named,
                    durable: &durable_w,
                };
                let mut stopped = false;
                for (op, bytes, handed) in rx {
                    self::io::files_taken(bytes);
                    if stopped {
                        // Nothing after a refused step is written; a wait is still answered.
                        if let Op::Done(answer) = op {
                            let _ = answer.send(());
                        }
                        continue;
                    }
                    let counted = u64::from(!matches!(op, Op::Done(_)));
                    let traced = trace::on().then(|| (op.kind(), trace::now_ms()));
                    if let Err(e) = self::io::files_run(|| disk.run(op)) {
                        *refused_w
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(e);
                        stopped = true;
                    }
                    undone_w.fetch_sub(counted, Ordering::AcqRel);
                    if let Some((kind, begun)) = traced {
                        eprintln!(
                            "stream-trace step {kind}, {bytes} bytes: handed at {handed} ms, begun {} ms later, done in {} ms",
                            begun - handed,
                            trace::now_ms() - begun
                        );
                    }
                }
            })
            .map_err(io)?;
        self.files = Some(FilesThread {
            tx: Some(tx),
            undone,
            refused,
            durable,
            thread: Some(thread),
        });
        Ok(())
    }
    /// Waits until the part writer's thread has written everything handed to it; refused (`stream-write`) when it
    /// refused a step. At once with no such thread.
    pub fn wait_written(&self) -> R<()> {
        let Some(f) = &self.files else {
            return Ok(());
        };
        let (tx, rx) = std::sync::mpsc::sync_channel(1);
        f.send(Op::Done(tx))?;
        rx.recv()
            .map_err(|_| fault("stream-write", "the part writer's thread is gone"))?;
        f.refused()
    }
    fn get(&self, hash: &[u8]) -> R<Vec<u8>> {
        if hash.len() != 32 {
            return Err(fault("stream-recovery", "invalid object hash"));
        }
        let key = format!("{}objects/{}", self.prefix, replica::encode::to_hex(hash));
        // R15: read from this disk, the spool or its copy of what the store holds; the store only for what it lacks.
        let bytes = match self.spool.as_ref().and_then(|s| s.read(&key)) {
            Some(bytes) => bytes,
            None => {
                let bytes = self
                    .store
                    .get(&key)?
                    .ok_or_else(|| fault("stream-recovery-missing", "required immutable object"))?
                    .bytes;
                // Read from the store once (a chain this machine did not write): kept on this disk, where the next
                // restart reads it, once it is the bytes its name says.
                if let Some(spool) = &self.spool
                    && replica::ids::sha256(&bytes).as_slice() == hash
                {
                    spool.keep(&key, &bytes);
                }
                bytes
            }
        };
        if replica::ids::sha256(&bytes).as_slice() != hash {
            return Err(fault(
                "stream-recovery-hash",
                "object does not match its name",
            ));
        }
        Ok(bytes)
    }
    /// `checkpoint` is the exact selected canonical K5 file, or none only for an ordinary root at record zero.
    /// Existing recovery state wins over a newer supplied checkpoint; its header/identity must match.
    pub fn open(start: PublicStart<'_>, store: S) -> R<Self> {
        Self::open_hiding(start, store, Closed::default())
    }
    /// [`PublicWriter::open`] for a world whose kinds declare `closed` (#3948): what such a container holds is kept
    /// out of the stream, its state and its entries, until it is taken out.
    pub fn open_hiding(start: PublicStart<'_>, store: S, closed: Closed) -> R<Self> {
        Self::open_spooled(start, store, closed, None)
    }
    /// [`PublicWriter::open_hiding`] with its recovery chain in `spool` first (R15, [`backup`]): it recovers from the
    /// spool's head where there is one, and writes no part's recovery objects to the store itself;
    /// [`PublicWriter::back_up`] starts the thread that does.
    pub fn open_spooled(
        start: PublicStart<'_>,
        store: S,
        closed: Closed,
        spool: Option<(PathBuf, String)>,
    ) -> R<Self> {
        let PublicStart {
            root,
            header,
            key,
            initial,
            record,
            checkpoint,
            text,
            names,
            clock_seed,
            history,
        } = start;
        if key.node != header.zone
            || key.audience != Audience::Everyone
            || key.level != replica::views::Level::Full
        {
            return Err(fault("public-stream-key", "requires the full public root"));
        }
        if initial.header().stored() != header.stored() {
            return Err(fault("header-mismatch", "stream initial header"));
        }
        let baseline = replica::stream::public::baseline_from_projection(
            header,
            shown(header, Some(&closed), initial.tree())?,
            record,
        )?;
        let player = PublicPlayer::start(header.stored(), &baseline)?;
        let mut inside = Inside::new(&closed);
        inside.seed(initial.tree());
        let prefix = format!("stream-recovery/{}/", id_of(header));
        let dir = root.join(stream::dir(header, &key));
        let mut w = Self {
            store,
            prefix,
            dir,
            root: root.to_owned(),
            header: header.clone(),
            canonical: initial,
            player,
            baseline_id: baseline_identity(&baseline),
            #[cfg(test)]
            baseline: baseline.clone(),
            seed: Vec::new(),
            head: None,
            etag: None,
            cursor: record,
            chunk_start: record,
            chunks: Vec::new(),
            records: Vec::new(),
            replaying: false,
            duplicates: Vec::new(),
            changes: BTreeMap::new(),
            view: View::new(key, header, &Redactions::default()),
            window: None,
            last_to: None,
            text,
            names,
            clock_seed,
            migration_cut: None,
            migration_state: None,
            legacy: None,
            handoff: None,
            baseline_text: Vec::new(),
            generation_parts: env_u64("SOULS_STREAM_GENERATION_PARTS").unwrap_or(GENERATION_PARTS),
            prune_grace: Duration::from_secs(
                env_u64("SOULS_STREAM_PRUNE_GRACE_S").unwrap_or(PRUNE_GRACE.as_secs()),
            ),
            force_remainder: false,
            live: std::collections::BTreeSet::new(),
            closed: Vec::new(),
            deletes: std::collections::VecDeque::new(),
            deleting: true,
            // SOULS_STREAM_WHOLE set: every cut worked out whole, the reference a recorded log is compared with.
            incremental: std::env::var_os("SOULS_STREAM_WHOLE").is_none(),
            structural: true,
            touched: std::collections::BTreeSet::new(),
            made: std::collections::BTreeSet::new(),
            timers: std::collections::BTreeSet::new(),
            links: std::collections::BTreeSet::new(),
            left: std::collections::BTreeSet::new(),
            moved: std::collections::BTreeSet::new(),
            gone: std::collections::BTreeSet::new(),
            whole_cuts: 0,
            refs: None,
            held: None,
            held_at: None,
            cut_at: None,
            still_at: None,
            counted_at: None,
            asleep: None,
            quiet_from: None,
            reached: None,
            shown_wall_ms: Arc::new(std::sync::atomic::AtomicI64::new(i64::MIN)),
            named: Arc::clone(&crate::measures::STREAM_NAMED),
            files: None,
            broken: false,
            closed_kinds: closed,
            inside,
            hides: true,
            spool: spool.map(|(dir, store)| backup::Spool::new(dir, store)),
            fresh: false,
            fresh_at: 0,
            poisoned: None,
        };
        // The baseline's bytes, held only until its file is written below (#6012).
        let mut opened = baseline;
        // What a part's group killed midway left (#2803 follow-up): its recovery objects and head in the spool, its
        // pointer and its generations' part files.
        if let Some(spool) = &w.spool {
            let base = spool.dir.join(&w.prefix);
            sweep_temporaries(&base);
            sweep_temporaries(&base.join("objects"));
        }
        sweep_temporaries(&w.dir);
        if let Ok(generations) = fs::read_dir(w.dir.join("g")) {
            for g in generations.flatten() {
                sweep_temporaries(&g.path());
            }
        }
        let head_key = format!("{}head", w.prefix);
        // R15: the spool's head is the newest (written before the store's); its ETag is the backup's to learn.
        let (head, from_store) = match w.spool.as_ref().and_then(|s| s.read(&head_key)) {
            Some(bytes) => (
                Some(directoryd::directory::store::Object {
                    etag: String::new(),
                    bytes,
                }),
                false,
            ),
            None => (w.store.get(&head_key)?, true),
        };
        // R15: a spooled writer that recovered from the store alone (a new machine, or a spool lost) may be behind
        // what an earlier writer published from its own spool: it starts a new generation below, so it never cuts a
        // part at an address of that lost tail (rule: exact bytes before exposure).
        let mut fresh = false;
        if let Some(head) = head {
            let h = object_map(&head.bytes)?;
            let hash = obj_bytes(&h, 1)?;
            opened = w.recover(&hash)?;
            if from_store && let Some(spool) = &w.spool {
                // The store's head as this writer found it: what its backup writes against, and fences on.
                spool.confirm(&head_key, &head.bytes, &head.etag)?;
                fresh = true;
            }
            w.etag = Some(head.etag);
            w.head = Some(hash);
        } else {
            if let Some(spool) = &w.spool {
                // A new chain: the store had no head, and its backup's first head is created, not put over one.
                spool.confirm(&head_key, &[], "")?;
            }
            if record != 0 && checkpoint.is_none() {
                return Err(fault(
                    "stream-recovery-checkpoint",
                    "a nonzero source needs a checkpoint",
                ));
            }
            if let Some(bytes) = &checkpoint {
                let restored = sim::checkpoint::read_bytes(bytes)?;
                if restored.root.record != record
                    || restored.root.version.sequence != w.canonical.version()
                    || restored.root.version.lineage != header.lineage
                    || restored.root.version.zone != header.zone
                    || restored.tree.to_state() != w.canonical.tree().to_state()
                {
                    return Err(fault(
                        "stream-recovery-checkpoint",
                        "source checkpoint differs",
                    ));
                }
            }
            let mut bootstrap = Vec::new();
            let mut legacy_files = Vec::new();
            let mut legacy_header = Vec::new();
            if w.dir.join(POINTER).exists() {
                let pointer = fs::read(w.dir.join(POINTER)).map_err(io)?;
                if object_map(&pointer)?.contains_key(&8) {
                    return Err(fault(
                        "stream-recovery-missing",
                        "public pointer has no recovery head",
                    ));
                }
                let old = Pointer::read(&pointer)?;
                let old_header = fs::read(w.root.join(format!(
                    "{}/headers/{}",
                    id_of(header),
                    replica::encode::to_hex(&old.header)
                )))
                .map_err(io)?;
                let oh = Header::read(&old_header)?;
                if oh.lineage != header.lineage
                    || oh.zone != header.zone
                    || oh.epoch != header.epoch
                    || oh.kinds.iter().collect::<std::collections::BTreeSet<_>>()
                        != header.kinds.iter().collect()
                {
                    return Err(fault("stream-legacy-identity", "legacy header differs"));
                }
                let mut reader = replica::stream::Player::start(&old_header)?;
                if let Some(last) = old.newest {
                    for n in 0..=last {
                        let bytes = fs::read(w.dir.join(n.to_string())).map_err(io)?;
                        let played = reader.play(&bytes)?;
                        legacy_files.push(Value::Array(vec![
                            Value::Text(Name::new(&n.to_string()).expect("part name")),
                            Value::Bytes(w.put(&bytes)?),
                        ]));
                        let file = format!("{n}.text");
                        match fs::read(w.dir.join(&file)) {
                            Ok(bytes) => legacy_files.push(Value::Array(vec![
                                Value::Text(Name::new(&file).expect("text name")),
                                Value::Bytes(w.put(&bytes)?),
                            ])),
                            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                            Err(e) => return Err(io(e)),
                        };
                        if played.hash == Some(false) {
                            return Err(fault("stream-legacy-hash", "legacy part hash differs"));
                        }
                    }
                }
                legacy_header = old_header.clone();
                // A legacy stream holds what closed containers hold (#3948): kept until its next generation.
                w.hides = false;
                let target = reader.replica().version();
                let expected = project(header, &reader.replica().tree().to_state())?;
                if w.canonical.version() > target {
                    return Err(fault(
                        "stream-legacy-source-missing",
                        "source checkpoint is newer than precise legacy terminal",
                    ));
                }
                w.migration_cut = Some(target);
                if w.canonical.version() == target {
                    w.migration_state = Some(w.shown(w.canonical.tree())?);
                }
                let history = history.ok_or_else(|| {
                    fault(
                        "stream-legacy-source-missing",
                        "canonical original records required",
                    )
                })?;
                if w.migration_state.is_none() {
                    w.bridge_to(history.first())?;
                }
                history.each_from(w.cursor, &mut |n, raw| {
                    if n < w.cursor {
                        return Ok(true);
                    }
                    if w.migration_state.is_some() {
                        return Ok(false);
                    }
                    w.apply_record(n, raw)?;
                    Ok(true)
                })?;
                let prefix = w.migration_state.take().ok_or_else(|| {
                    fault(
                        "stream-legacy-source-missing",
                        "legacy terminal is not in validated source",
                    )
                })?;
                if prefix != expected {
                    return Err(fault(
                        "stream-legacy-state",
                        "actual legacy public terminal differs from canonical prefix",
                    ));
                }
                // The whole original Part was validated before this prefix was selected. The source-applied cursor
                // is complete; baseline/public cursor may precede its retained genuine remainder.
                let public_record = if w.cursor > record {
                    w.cursor - 1
                } else {
                    record
                };
                opened = replica::stream::public::baseline_from_projection(
                    header,
                    prefix,
                    public_record,
                )?;
                w.set_baseline(&opened);
                w.player = PublicPlayer::start(header.stored(), &opened)?;
                w.legacy = Some((target, reader.next(), digest(&expected)?));
                w.force_remainder = w.canonical.version() > target;
                bootstrap = std::mem::take(&mut w.chunks);
                w.chunk_start = w.cursor;
            }
            let legacy = w
                .legacy
                .as_ref()
                .map(|(v, n, h)| {
                    Value::Array(vec![
                        Value::Uint(*v),
                        Value::Uint(*n),
                        Value::Bytes(h.clone()),
                    ])
                })
                .unwrap_or(Value::Array(Vec::new()));
            let mut seed = BTreeMap::from([
                (1, Value::Bytes(header.stored().to_vec())),
                (2, Value::Bytes(checkpoint.unwrap_or_default())),
                (3, Value::Uint(record)),
                (4, Value::Bytes(opened.clone())),
                (
                    5,
                    Value::Array(bootstrap.iter().map(|b| Value::Bytes(b.clone())).collect()),
                ),
                (6, legacy),
                (7, Value::Array(legacy_files)),
                (8, Value::Bytes(legacy_header)),
                (9, {
                    let at = w.text.as_ref().map(|s| s.list_entries());
                    let (words, held) = w.words_held(w.player.state(), w.player.state())?;
                    w.held = Some(held);
                    w.held_at = at;
                    Value::Bytes(w.put(&words)?)
                }),
            ]);
            if w.hides {
                seed.insert(17, Value::Uint(1));
            }
            let seed = wire(Value::Map(seed))?;
            w.baseline_text = obj_bytes(&object_map(&seed)?, 9)?;
            w.seed = w.put(&seed)?;
            let manifest = wire(Value::Map(BTreeMap::from([
                (1, Value::Bytes(w.seed.clone())),
                (2, Value::Bytes(Vec::new())),
                (3, Value::Bytes(Vec::new())),
                (4, Value::Uint(0)),
                (5, Value::Bytes(Vec::new())),
                (6, Value::Bytes(Vec::new())),
                (7, Value::Uint(w.cursor)),
            ])))?;
            w.commit(&manifest)?;
        }
        immutable(&w.root.join(stream::header_path(header)), header.stored())?;
        immutable(&w.generation_dir().join("baseline"), &opened)?;
        drop(opened);
        w.text_again(
            &w.generation_dir().join("baseline.text"),
            &w.get(&w.baseline_text)?,
        )?;
        w.closed_generations();
        // A writer stopped between a generation's last part and its rollover rolls over now, at the same place.
        // A fresh writer cuts no part, and rolls over at no cursor the store names: its new generation waits for the
        // source to move on ([`PublicWriter::fresh_generation`]).
        let fresh = fresh && !w.force_remainder && w.migration_cut.is_none();
        w.fresh = fresh;
        w.fresh_at = w.cursor;
        if w.rollover_due() && !fresh {
            w.rollover()?;
        }
        w.prune()?;
        w.prune_store()?;
        w.pointer(None)?;
        Ok(w)
    }
    /// The words file of a cut (#3799): the references of the state after it and of its records, as
    /// `replica::audience::references` finds them in the two whole, each node row's kept from the last cut that set it;
    /// of those, only the ones a reader does not hold yet (#7986), and with them what a reader holds after the cut.
    /// `whole_delta`, with a whole `after`: the rows of `after` that differ from the published state (the context's
    /// delta), so the index of the published state is brought up to date from them rather than rebuilt (#4192).
    fn words_after(
        &mut self,
        after: Option<&Value>,
        delta: Option<&Value>,
        whole_delta: Option<&Value>,
    ) -> R<(Vec<u8>, std::collections::BTreeSet<Id>)> {
        if self.text.is_none() {
            // No text store: no reference words to keep, but a part's own place names are still published (#3574).
            return self.words_read(
                std::collections::BTreeSet::new(),
                &Value::Array(self.records.clone()),
            );
        }
        let row_refs = |row: &Value| -> R<(Id, std::collections::BTreeSet<Id>)> {
            let Value::Array(p) = row else {
                return Err(fault("stream-words", "a row is a pair"));
            };
            let id = replica::effects::read_id(&p[0])?;
            // A node taken out is a row of its id alone: no references.
            Ok((id, p.get(1).map(refs_of).unwrap_or_default()))
        };
        // From a whole state: the one after a whole cut, or the one before the first cut by rows.
        let version = |v: &Value| match v {
            Value::Map(m) => match m.get(&1) {
                Some(Value::Uint(n)) => *n,
                _ => u64::MAX,
            },
            _ => u64::MAX,
        };
        let stale = self
            .refs
            .as_ref()
            .is_none_or(|r| r.0 != self.player.version());
        if let (Some(after), Some(Value::Map(d)), false) = (after, whole_delta, stale) {
            // The node rows from the delta (a removed node is a row of its id alone), the rest of the state's
            // references read field by field, never copying the node rows.
            let Value::Map(a) = after else {
                return Err(fault("stream-words", "a state is a map"));
            };
            let changed: &[Value] = match d.get(&2) {
                Some(Value::Array(c)) => c,
                _ => &[],
            };
            let Some((at, rows, rest)) = &mut self.refs else {
                unreachable!("not stale")
            };
            for row in changed {
                let Value::Array(p) = row else {
                    return Err(fault("stream-words", "a row is a pair"));
                };
                let id = replica::effects::read_id(&p[0])?;
                let r = match p.get(1) {
                    Some(v) => refs_of(v),
                    None => Default::default(),
                };
                if r.is_empty() {
                    rows.remove(&id);
                } else {
                    rows.insert(id, r);
                }
            }
            rest.clear();
            for (_, v) in a.iter().filter(|(k, _)| **k != 2) {
                refs_into(v, rest);
            }
            *at = version(after);
        } else if after.is_some() || stale {
            let whole = after.unwrap_or(self.player.state());
            let at = version(whole);
            let Value::Map(m) = whole else {
                return Err(fault("stream-words", "a state is a map"));
            };
            // Read in place (#5282): the node rows' references by node, the rest's together.
            let (mut rows, mut rest) = (BTreeMap::new(), std::collections::BTreeSet::new());
            for (k, v) in m {
                match (k, v) {
                    (2, Value::Array(nodes)) => {
                        for row in nodes {
                            let (id, r) = row_refs(row)?;
                            if !r.is_empty() {
                                rows.insert(id, r);
                            }
                        }
                    }
                    (2, _) => {}
                    (_, v) => refs_into(v, &mut rest),
                }
            }
            self.refs = Some((at, rows, rest));
        }
        if after.is_none()
            && let (Some((at, rows, rest)), Some(d)) = (&mut self.refs, delta)
        {
            *at = version(d);
            let Value::Map(d) = d else {
                return Err(fault("stream-words", "a delta is a map"));
            };
            // Links or timers changed (#4192): the rest of the state's references, read again from the published
            // state with the delta's rows of them in place. The node rows are not copied.
            if d.contains_key(&3) || d.contains_key(&6) {
                let Value::Map(st) = self.player.state() else {
                    return Err(fault("stream-words", "a state is a map"));
                };
                // Read in place (#5282), never copying the state: each key but the node rows as it is, and the links
                // and timers with the delta's rows in place of theirs (a row with no value is gone).
                rest.clear();
                for (k, v) in st.iter().filter(|(k, _)| **k != 2) {
                    let (Some(Value::Array(rows)), Value::Array(old), 3 | 6) = (d.get(k), v, *k)
                    else {
                        refs_into(v, rest);
                        continue;
                    };
                    // The order of the rows does not matter to a set of references.
                    let mut by: BTreeMap<Id, (&Value, Option<&Value>)> = BTreeMap::new();
                    for r in old.iter().chain(rows) {
                        let Value::Array(p) = r else {
                            return Err(fault("stream-words", "a row is a pair"));
                        };
                        let id = replica::effects::read_id(&p[0])?;
                        match p.get(1) {
                            Some(v) => by.insert(id, (&p[0], Some(v))),
                            None => by.remove(&id),
                        };
                    }
                    for (id, v) in by.values() {
                        refs_into(id, rest);
                        if let Some(v) = v {
                            refs_into(v, rest);
                        }
                    }
                }
            }
            let changed: &[Value] = match d.get(&2) {
                Some(Value::Array(c)) => c,
                _ => &[],
            };
            for row in changed {
                let (id, r) = row_refs(row)?;
                if r.is_empty() {
                    rows.remove(&id);
                } else {
                    rows.insert(id, r);
                }
            }
        }
        let Some((_, rows, rest)) = &self.refs else {
            unreachable!("kept above")
        };
        let mut state = rest.clone();
        state.extend(rows.values().flatten().copied());
        // #7986: only the words a reader of this generation does not hold yet: the state's references that are not
        // held (new to the state, back in it, or restored after a removal), and those of the records. Held are those
        // the baseline's text or a part since wrote and the state still names; unknown, the whole table, as before.
        let at = self.text.as_ref().map(|store| store.list_entries());
        self.cut_at = at;
        let list = self.text.as_ref().map(|store| store.redactions());
        let held = self.held.as_ref().filter(|_| self.held_at == at).map(|h| {
            h.iter()
                .filter(|r| state.contains(r) && !list.as_ref().is_some_and(|l| l.contains(**r)))
                .copied()
                .collect::<std::collections::BTreeSet<Id>>()
        });
        let mut want: std::collections::BTreeSet<Id> = match &held {
            Some(h) => state.difference(h).copied().collect(),
            None => state.clone(),
        };
        let mut said = std::collections::BTreeSet::new();
        for r in &self.records {
            refs_into(r, &mut said);
        }
        want.extend(
            said.into_iter()
                .filter(|r| !held.as_ref().is_some_and(|h| h.contains(r))),
        );
        // A part's names are those its own records create; the baseline's text holds the rest (#3574). The records
        // are lent to the value the names are read from, never copied (#5282).
        let records = Value::Array(std::mem::take(&mut self.records));
        let words = self.words_read(want, &records);
        let Value::Array(records) = records else {
            unreachable!("made above")
        };
        self.records = records;
        let (words, written) = words?;
        let mut held = held.unwrap_or_default();
        held.extend(written.into_iter().filter(|r| state.contains(r)));
        Ok((words, held))
    }
    /// A whole state's words (a baseline's text), and the references among them a reader then holds (#7986).
    fn words_held(
        &self,
        value: &Value,
        named: &Value,
    ) -> R<(Vec<u8>, std::collections::BTreeSet<Id>)> {
        self.words_read(replica::audience::references(value), named)
    }
    /// The words of `refs` the public audience can read, then the place names `named` creates; and the references
    /// whose words it holds.
    fn words_read(
        &self,
        refs: std::collections::BTreeSet<Id>,
        named: &Value,
    ) -> R<(Vec<u8>, std::collections::BTreeSet<Id>)> {
        let mut written = std::collections::BTreeSet::new();
        let words = if let Some(store) = &self.text {
            refs.into_iter()
                .filter_map(|r| {
                    let w = store.read(r, &[]).ok()?;
                    written.insert(r);
                    Some(Value::Array(vec![r.to_value(), Value::Bytes(w)]))
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut words = words;
        if let Some(names) = &self.names {
            words.extend(public_names(named, names).into_iter().map(|(key, text)| {
                Value::Array(vec![Value::Bytes(key.to_vec()), Value::Bytes(text)])
            }));
        }
        Ok((wire(Value::Array(words))?, written))
    }
    fn generation_dir(&self) -> PathBuf {
        self.dir
            .join("g")
            .join(replica::encode::to_hex(&self.baseline_id().0))
    }
    /// The current generation's baseline's SHA-256 and format ([`baseline_identity`]).
    fn baseline_id(&self) -> ([u8; 32], Option<u64>) {
        self.baseline_id
    }
    /// Makes `bytes` the current generation's baseline: the writer keeps what it reads of them, not them (#6012).
    fn set_baseline(&mut self, bytes: &[u8]) {
        self.baseline_id = baseline_identity(bytes);
        #[cfg(test)]
        {
            self.baseline = bytes.to_vec();
        }
    }
    pub fn source_cursor(&self) -> u64 {
        self.cursor
    }
    /// Records `..durable_cursor()` are in published parts: a reopen needs the log from here on (#3837). With the part
    /// writer's thread, parts named by it, never a part still waiting for it.
    pub fn durable_cursor(&self) -> u64 {
        match &self.files {
            Some(f) => f.durable.load(std::sync::atomic::Ordering::Acquire),
            None => self.chunk_start,
        }
    }
    /// Whether the current generation is full and nothing is open (#3825).
    fn rollover_due(&self) -> bool {
        self.generation_parts > 0
            && self.player.next() >= self.generation_parts
            && self.chunks.is_empty()
            && !self.force_remainder
    }
    /// The sequences of `part`'s entries that put a thing into a closed container or touch one in it, as the view
    /// hub keeps them to their actor (#3915, [`Inside`]): the public is nobody's, so they are left out (#3948). Each
    /// part is followed once, in order, whether or not this generation keeps them out.
    fn kept_out(&mut self, part: &Part) -> std::collections::BTreeSet<u64> {
        let mut out = std::collections::BTreeSet::new();
        for e in &part.effects {
            if self.inside.apply(e) && self.hides {
                out.insert(e.envelope.sequence);
            }
        }
        out
    }
    /// The public projection of `tree` by this generation's rule (#3948).
    fn shown(&self, tree: &replica::tree::Tree) -> R<Value> {
        shown(&self.header, self.hides.then_some(&self.closed_kinds), tree)
    }
    /// Whether node `id` of `tree` is kept out of this generation as in a closed container (#3948).
    fn hidden(&self, tree: &replica::tree::Tree, id: Id) -> bool {
        self.hides && self.closed_kinds.hides(tree, id)
    }
    /// The next generation's baseline: the public state now, at the source cursor (#3825).
    fn generation_baseline(&self) -> R<Vec<u8>> {
        #[cfg(test)]
        tests::STATE_COPIES.set(tests::STATE_COPIES.get() + 1);
        replica::stream::public::baseline_from_projection(
            &self.header,
            self.player.state().clone(),
            self.cursor,
        )
    }
    /// Starts the next generation from `baseline` (#3825), keeping how a live viewer crosses over: the old
    /// generation, the public version and part count it ends at, and its state's digest, which the new baseline's is.
    fn next_generation(
        &mut self,
        baseline: impl AsRef<[u8]>,
        text: Vec<u8>,
        switch: bool,
    ) -> R<()> {
        #[cfg(test)]
        tests::BASELINE_STARTS.set(tests::BASELINE_STARTS.get() + 1);
        let player = PublicPlayer::start(self.header.stored(), baseline.as_ref())?;
        self.next_generation_with(baseline.as_ref(), player, text, switch)
    }
    /// [`PublicWriter::next_generation`] with its player already started from `baseline` (#6012).
    fn next_generation_with(
        &mut self,
        baseline: &[u8],
        player: PublicPlayer,
        text: Vec<u8>,
        switch: bool,
    ) -> R<()> {
        let handoff = self.handoff_now()?;
        // A generation that begins to keep closed contents out (#3948) holds less than the last: no hand-off, so a
        // viewer starts again from its baseline, as a new viewer does.
        // A baseline in another format has no hand-off either: a viewer re-installs, and a page that cannot read the
        // new format reloads there instead of crossing into parts it cannot read (stream-bytes-t3).
        let digest_same = player.hash()? == handoff.3;
        if !digest_same && !switch {
            return Err(fault("stream-rollover", "baseline digest differs"));
        }
        let same = self.baseline_id().1 == replica::stream::public::baseline_format(baseline);
        let handoff = (same && digest_same).then_some(handoff);
        self.set_baseline(baseline);
        self.player = player;
        self.baseline_text = text;
        self.handoff = handoff;
        self.legacy = None;
        self.migration_cut = None;
        Ok(())
    }
    /// Closes the current generation and starts the next one from the public state now (#3825). The rollover is
    /// committed to the recovery store first, then the new generation's baseline files are written; the pointer that
    /// names it is written after them by the caller. World time and the source cursor are untouched.
    ///
    /// The new generation's recovery chain starts afresh (#3833): its seed holds the canonical copy and what the
    /// writer carries at this place, so a restart reads only the newest generation. A record of the closed chain's
    /// objects is kept beside it, for [`PublicWriter::prune_store`].
    fn rollover(&mut self) -> R<()> {
        let number = self.player.next();
        // A generation begun before #3948 keeps closed contents out from the next one on: its baseline is the state
        // with them left out, and, when that differs from the last state, it has no hand-off.
        // R15: a fresh generation (after a recovery from the store alone) starts from the source's state too, with the
        // records it took since in its baseline, and no hand-off.
        let switch = !self.hides || self.fresh;
        let hides = self.hides;
        // A new generation's baseline text holds every public name, as the first baseline's does (#3574). The state
        // is lent to the words and the baseline, copied once at most (#6012).
        let at = self.text.as_ref().map(|s| s.list_entries());
        let (baseline, words) = if switch {
            let state = shown(
                &self.header,
                Some(&self.closed_kinds),
                self.canonical.tree(),
            )?;
            let words = self.words_held(&state, &state)?;
            let baseline = replica::stream::public::baseline_from_projection(
                &self.header,
                state,
                self.cursor,
            )?;
            (baseline, words)
        } else {
            let words = self.words_held(self.player.state(), self.player.state())?;
            (self.generation_baseline()?, words)
        };
        let (words, held) = words;
        let text = self.put(&words)?;
        let closed_at = crate::answers::now();
        let record = self.put(&wire(Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(self.closed.first().map(|c| c.0.clone()).unwrap_or_default()),
            ),
            (2, int(closed_at)),
            (
                3,
                Value::Array(self.live.iter().map(|h| Value::Bytes(h.clone())).collect()),
            ),
        ])))?)?;
        let handoff = self.handoff_now()?;
        // The next generation's player, started once: it says whether a viewer crosses, then plays on (#6012).
        #[cfg(test)]
        tests::BASELINE_STARTS.set(tests::BASELINE_STARTS.get() + 1);
        let player = PublicPlayer::start(self.header.stored(), &baseline)?;
        let crosses = self.baseline_id().1 == replica::stream::public::baseline_format(&baseline)
            && player.hash()? == handoff.3;
        self.hides = true;
        let seed_hash = {
            let seed =
                self.generation_seed(&baseline, &text, crosses.then_some(&handoff), &record)?;
            self.put(&seed)?
        };
        let manifest = wire(Value::Map(BTreeMap::from([
            (1, Value::Bytes(seed_hash.clone())),
            (2, Value::Bytes(Vec::new())),
            (3, Value::Bytes(Vec::new())),
            (4, Value::Uint(number)),
            (5, Value::Bytes(Vec::new())),
            (6, Value::Bytes(Vec::new())),
            (7, Value::Uint(self.cursor)),
        ])))?;
        let live = std::mem::take(&mut self.live);
        self.live = [seed_hash.clone(), text.clone()].into();
        if let Err(e) = self.commit(&manifest) {
            self.live = live;
            self.hides = hides;
            return Err(e);
        }
        self.seed = seed_hash;
        self.closed.insert(0, (record, closed_at));
        self.next_generation_with(&baseline, player, text, switch)?;
        // #7986: the new baseline's text holds every reference of its state a reader can read. A viewer that crosses
        // over at a hand-off reads no new baseline: it holds what it held of the old generation, and only what the new
        // state still names is kept as held (unknown stays unknown).
        if crosses {
            self.held = self
                .held
                .take()
                .filter(|_| self.held_at == at)
                .map(|old| old.intersection(&held).copied().collect());
        } else {
            self.held = Some(held);
        }
        self.held_at = at;
        self.send(Op::Immutable(
            self.generation_dir().join("baseline"),
            baseline,
        ))?;
        self.send(Op::TextAgain(
            self.generation_dir().join("baseline.text"),
            words,
        ))?;
        self.prune()?;
        self.prune_store()?;
        // Its seed holds the records up to the cursor: from here a reopen needs the log only from it.
        self.send(Op::Durable(self.cursor))
    }
    /// R15: the fresh generation of a writer recovered from the store alone, once the source has moved past the
    /// recovered cursor: its baseline holds the records taken since, at a later cursor than any the store names, so
    /// it is not the id of a generation an earlier writer may have published from its own spool. Those records are in
    /// the baseline, not in a part.
    fn fresh_generation(&mut self) -> R<()> {
        self.rollover()?;
        self.fresh = false;
        self.clear_pending();
        self.still_at = None;
        self.pointer(None)
    }
    /// How a live viewer crosses from the current generation (#3825): its id, the public version and part count it
    /// ends at, and its state's digest.
    fn handoff_now(&self) -> R<(Vec<u8>, u64, u64, Vec<u8>)> {
        Ok((
            self.baseline_id().0.to_vec(),
            self.player.version(),
            self.player.next(),
            self.player.hash()?,
        ))
    }
    /// A generation's recovery seed (#3833): the fields of the first seed (`1` header, `3` source cursor, `4`
    /// baseline, `9` its words; no checkpoint, bootstrap or legacy), and what the writer carries at the rollover: `10`
    /// the canonical tree as a checkpoint's records `{1: [[audience, state hash], ...], 2: [[hash, record], ...]}`,
    /// `11` its version, `12` each node's last change `[[id, version], ...]`, `13` the public view's carried state,
    /// `14` the hand-off `[old generation, public version, its next part, digest]`, `15` the last part's end, `16`
    /// the record of the chain it closed.
    fn generation_seed(
        &self,
        baseline: &[u8],
        text: &[u8],
        handoff: Option<&(Vec<u8>, u64, u64, Vec<u8>)>,
        record: &[u8],
    ) -> R<Vec<u8>> {
        let sealed = self.canonical.tree().seal_whole()?;
        let audience = |a: Audience| match a {
            Audience::Everyone => Value::Map(BTreeMap::from([(1, Value::Uint(1))])),
            Audience::Of(id) => {
                Value::Map(BTreeMap::from([(1, Value::Uint(2)), (2, id.to_value())]))
            }
        };
        let tree = Value::Map(BTreeMap::from([
            (
                1,
                Value::Array(
                    sealed
                        .audiences
                        .iter()
                        .map(|(a, h, _)| {
                            Value::Array(vec![audience(*a), Value::Bytes(h.to_bytes())])
                        })
                        .collect(),
                ),
            ),
            (
                2,
                Value::Array(
                    sealed
                        .audiences
                        .into_iter()
                        .map(|(_, h, b)| (h, b))
                        .chain(sealed.nodes)
                        .map(|(h, b)| {
                            Value::Array(vec![Value::Bytes(h.to_bytes()), Value::Bytes(b)])
                        })
                        .collect(),
                ),
            ),
        ]));
        let mut m = BTreeMap::from([
            (1, Value::Bytes(self.header.stored().to_vec())),
            (2, Value::Bytes(Vec::new())),
            (3, Value::Uint(self.cursor)),
            (4, Value::Bytes(baseline.to_vec())),
            (5, Value::Array(Vec::new())),
            (6, Value::Array(Vec::new())),
            (7, Value::Array(Vec::new())),
            (8, Value::Bytes(Vec::new())),
            (9, Value::Bytes(text.to_vec())),
            (10, tree),
            (11, Value::Uint(self.canonical.version())),
            (
                12,
                Value::Array(
                    self.canonical
                        .changed_at()
                        .iter()
                        .map(|(id, v)| Value::Array(vec![id.to_value(), Value::Uint(*v)]))
                        .collect(),
                ),
            ),
            (13, self.view.carried()),
            (
                14,
                Value::Array(handoff.map_or_else(Vec::new, |h| {
                    vec![
                        Value::Bytes(h.0.clone()),
                        Value::Uint(h.1),
                        Value::Uint(h.2),
                        Value::Bytes(h.3.clone()),
                    ]
                })),
            ),
            (16, Value::Bytes(record.to_vec())),
        ]);
        if self.hides {
            m.insert(17, Value::Uint(1));
        }
        if let Some(to) = self.last_to {
            m.insert(15, int(to));
        }
        wire(Value::Map(m))
    }
    /// Takes back what a generation's seed carries (#3833; [`PublicWriter::generation_seed`]).
    /// The tree's records are moved out of `seed`, not copied (#6010).
    fn carry(&mut self, seed: &mut BTreeMap<u64, Value>) -> R<Replica> {
        let bad = |what: &str| fault("stream-recovery", format!("generation seed: {what}"));
        let Some(Value::Map(mut tree)) = seed.remove(&10) else {
            return Err(bad("tree"));
        };
        let (Some(Value::Array(tops)), Some(Value::Array(records))) =
            (tree.remove(&1), tree.remove(&2))
        else {
            return Err(bad("tree fields"));
        };
        let mut audiences = Vec::new();
        for top in tops {
            let Value::Array(p) = top else {
                return Err(bad("audience"));
            };
            let [Value::Map(a), Value::Bytes(h)] = p.as_slice() else {
                return Err(bad("audience"));
            };
            let a = match (a.get(&1), a.get(&2)) {
                (Some(Value::Uint(1)), None) => Audience::Everyone,
                (Some(Value::Uint(2)), Some(id)) => Audience::Of(replica::effects::read_id(id)?),
                _ => return Err(bad("audience")),
            };
            audiences.push((a, h.clone()));
        }
        let mut stored = BTreeMap::new();
        for r in records {
            let Value::Array(p) = r else {
                return Err(bad("record"));
            };
            let Ok::<[Value; 2], _>([Value::Bytes(h), Value::Bytes(b)]) = p.try_into() else {
                return Err(bad("record"));
            };
            stored.insert(h, b);
        }
        let tree = replica::tree::Tree::unseal(&audiences, &mut |h| {
            stored
                .get(h)
                .cloned()
                .ok_or_else(|| fault("stream-recovery", "generation seed: a record is missing"))
        })?;
        drop(stored);
        let Some(Value::Array(changed)) = seed.get(&12) else {
            return Err(bad("versions"));
        };
        let mut changed_at = BTreeMap::new();
        for c in changed {
            let Value::Array(p) = c else {
                return Err(bad("version"));
            };
            let [id, Value::Uint(v)] = p.as_slice() else {
                return Err(bad("version"));
            };
            changed_at.insert(replica::effects::read_id(id)?, *v);
        }
        let canonical =
            Replica::restored_at(self.header.clone(), tree, obj_uint(seed, 11)?, changed_at);
        self.view.carry(seed.get(&13).ok_or_else(|| bad("view"))?)?;
        let Some(Value::Array(h)) = seed.get(&14) else {
            return Err(bad("hand-off"));
        };
        // None when the generation began to keep closed contents out (#3948).
        self.handoff = match h.as_slice() {
            [] => None,
            [
                Value::Bytes(from),
                Value::Uint(version),
                Value::Uint(next),
                Value::Bytes(hash),
            ] => Some((from.clone(), *version, *next, hash.clone())),
            _ => return Err(bad("hand-off")),
        };
        self.last_to = match seed.get(&15) {
            None => None,
            Some(Value::Uint(u)) => Some(i64::try_from(*u).map_err(|_| bad("last end"))?),
            Some(Value::Nint(n)) => Some(-1 - i64::try_from(*n).map_err(|_| bad("last end"))?),
            Some(_) => return Err(bad("last end")),
        };
        Ok(canonical)
    }
    /// The records of the closed generations still in the recovery store, from the current seed back (#3833).
    /// Best effort: a record that cannot be read ends the list, and its generation's objects are left where they are.
    fn closed_generations(&mut self) {
        self.closed.clear();
        let Ok(seed) = self.get(&self.seed).and_then(|b| object_map(&b)) else {
            return;
        };
        let mut at = match seed.get(&16) {
            Some(Value::Bytes(h)) => h.clone(),
            _ => return,
        };
        while !at.is_empty() && self.closed.iter().all(|c| c.0 != at) {
            let Ok(r) = self.get(&at).and_then(|b| object_map(&b)) else {
                break;
            };
            let closed = match r.get(&2) {
                Some(Value::Uint(u)) => i64::try_from(*u).unwrap_or(i64::MAX),
                _ => break,
            };
            self.closed.push((at, closed));
            at = match r.get(&1) {
                Some(Value::Bytes(h)) => h.clone(),
                _ => break,
            };
        }
    }
    /// Queues for deletion the recovery chains of the generations before the previous one that closed longer than
    /// the grace ago (#3833), as [`PublicWriter::prune`] removes their files: each chain's objects the current chain
    /// does not name, then the record that lists them, oldest generation first. A restart reads only the current
    /// chain; the grace leaves time to look into a recent one.
    fn prune_store(&mut self) -> R<()> {
        if !self.deleting || !self.deletes.is_empty() {
            return Ok(());
        }
        if self.spool.is_some() {
            // R15: read and deleted by the backup's thread, never on the stream's; handed over after the new chain's
            // head is in the spool, in the order of the stream's writes ([`Op::Chain`]).
            let gone = {
                let now = crate::answers::now();
                let grace = i64::try_from(self.prune_grace.as_micros()).unwrap_or(i64::MAX);
                let keep = self
                    .closed
                    .iter()
                    .enumerate()
                    .position(|(i, c)| i > 0 && now.saturating_sub(c.1) >= grace)
                    .unwrap_or(self.closed.len());
                self.closed.split_off(keep)
            };
            // The current chain, which the backup's clean-up never deletes (#4954).
            let live = self.live.iter().map(|h| self.object_key(h)).collect();
            let records = gone
                .iter()
                .rev()
                .map(|(record, _)| (self.object_key(record), self.live.clone()))
                .collect();
            return self.send(Op::Chain(live, records));
        }
        let now = crate::answers::now();
        let grace = i64::try_from(self.prune_grace.as_micros()).unwrap_or(i64::MAX);
        let keep = self
            .closed
            .iter()
            .enumerate()
            .position(|(i, c)| i > 0 && now.saturating_sub(c.1) >= grace)
            .unwrap_or(self.closed.len());
        let gone = self.closed.split_off(keep);
        for (record, _) in gone.iter().rev() {
            let Ok(r) = self.get(record).and_then(|b| object_map(&b)) else {
                continue;
            };
            if let Some(Value::Array(objects)) = r.get(&3) {
                for o in objects {
                    if let Value::Bytes(h) = o
                        && !self.live.contains(h)
                    {
                        self.deletes.push_back(self.object_key(h));
                    }
                }
            }
            self.deletes.push_back(self.object_key(record));
        }
        Ok(())
    }
    fn object_key(&self, hash: &[u8]) -> String {
        format!("{}objects/{}", self.prefix, replica::encode::to_hex(hash))
    }
    /// Deletes up to `n` queued recovery objects (#3833). A store that cannot delete is left as it is.
    fn delete_some(&mut self, n: usize) {
        for _ in 0..n {
            let Some(key) = self.deletes.pop_front() else {
                return;
            };
            if self.store.delete(&key).is_err() {
                self.deletes.clear();
                self.deleting = false;
                return;
            }
        }
    }
    /// Removes the generations before the previous one whose last write is older than the grace (#3825). The
    /// current and the previous generation are always kept, so a live viewer can drain the one it is on. Best effort:
    /// a generation that cannot be read or removed now is tried again at the next rollover or start. In the order of
    /// the stream's writes, after the new generation's baseline, and removed on the stream's clean-up thread once its
    /// backup runs ([`remove_old_generations`]), never on the stream's.
    fn prune(&self) -> R<()> {
        let keep: Vec<String> = std::iter::once(self.baseline_id().0.to_vec())
            .chain(self.handoff.as_ref().map(|h| h.0.clone()))
            .map(|h| replica::encode::to_hex(&h))
            .collect();
        self.send(Op::Prune(OldGenerations {
            g: self.dir.join("g"),
            keep,
            grace: self.prune_grace,
        }))
    }
    /// A newest-only O3 restore may begin after the observer's last publication. Recover the intervening actual
    /// immutable pieces through the existing takeover-aware reader; never jump to a newer checkpoint's state.
    pub fn bridge_to(&mut self, target: u64) -> R<()> {
        if self.cursor >= target {
            return Ok(());
        }
        let key = replica::directory::WorldRecord::key(&self.header.lineage.0, self.header.zone);
        let object = self.store.get(&key)?.ok_or_else(|| {
            fault(
                "stream-recovery-source-missing",
                "world source directory record",
            )
        })?;
        let authority = replica::directory::WorldRecord::read(&object.bytes)?;
        let prefix = format!("part/{}/", key.trim_start_matches("world/"));
        let keys = self.store.list(&prefix)?;
        while self.cursor < target {
            let mut found = None;
            for key in &keys {
                let bytes = self
                    .store
                    .get(key)?
                    .ok_or_else(|| {
                        fault("stream-recovery-source-missing", "source piece disappeared")
                    })?
                    .bytes;
                let piece = crate::shipping::Piece::read(&bytes)?;
                if piece.first <= self.cursor
                    && self.cursor < piece.first + piece.records.len() as u64
                    && let Some((_, actual, _)) =
                        crate::shipping::piece_at(&self.store, &authority, piece.first)?
                {
                    if actual != piece {
                        continue;
                    }
                    // An older piece may physically extend past a later claim's actual first upload. The
                    // existing no-first-upload fallback still applies; never replay that superseded suffix.
                    let mut end = piece.first + piece.records.len() as u64;
                    let mut superseded = false;
                    for takeover in authority.takeovers.iter().filter(|t| t.from > piece.first) {
                        let key = replica::durability::part_key(
                            &authority.lineage,
                            authority.zone,
                            takeover,
                            takeover.from,
                        );
                        if self.store.get(&key)?.is_some() {
                            if takeover.from <= self.cursor {
                                superseded = true;
                                break;
                            }
                            end = end.min(takeover.from);
                        }
                    }
                    if !superseded {
                        found = Some((piece, end));
                        break;
                    }
                }
            }
            let (piece, end) = found.ok_or_else(|| {
                fault(
                    "stream-recovery-source-missing",
                    "canonical source range is incomplete",
                )
            })?;
            if piece.header != self.header.stored() {
                return Err(fault("header-mismatch", "canonical source bridge"));
            }
            let start = usize::try_from(self.cursor - piece.first)
                .map_err(|_| fault("stream-recovery", "source range overflow"))?;
            for raw in &piece.records[start..] {
                if self.cursor >= target || self.cursor >= end || self.migration_state.is_some() {
                    break;
                }
                if self.migration_cut.is_some() {
                    self.apply_record(self.cursor, raw)?;
                } else {
                    self.push(self.cursor, raw)?;
                }
            }
            if self.migration_state.is_some() {
                break;
            }
        }
        Ok(())
    }
    /// R15: backs this writer's spooled recovery chain up to `store` on its own thread ([`backup`]), telling `report`
    /// how it stands, and deletes old generations from it through `cleanup`, another client, on a thread of their own
    /// (#4954). A writer opened without a spool has nothing to back up.
    pub fn back_up<T: ObjectStore + Send + 'static, C: ObjectStore + Send + 'static>(
        &mut self,
        store: T,
        cleanup: C,
        report: Box<dyn Fn(BackupState) + Send>,
    ) -> R<()> {
        let prefix = self.prefix.clone();
        match &mut self.spool {
            Some(spool) => backup::start(spool, store, cleanup, prefix, report),
            None => Ok(()),
        }
    }
    /// R15: what a stop waits on, bounded, for the backup to hold the spool's head; none before [`Self::back_up`].
    pub fn drainer(&self) -> Option<BackupDrain> {
        self.spool.as_ref()?.drainer()
    }
    pub fn public_player(&self) -> &PublicPlayer {
        &self.player
    }
    fn commit(&mut self, manifest: &[u8]) -> R<()> {
        let hash = self.put(manifest)?;
        self.name_live(&hash, &object_map(manifest)?);
        let bytes = wire(Value::Map(BTreeMap::from([(
            1,
            Value::Bytes(hash.clone()),
        )])))?;
        if self.spool.is_some() {
            self.send(Op::Head(format!("{}head", self.prefix), bytes))?;
            self.head = Some(hash);
            return Ok(());
        }
        let etag = self.store.put(
            &format!("{}head", self.prefix),
            &bytes,
            match self.etag.as_deref() {
                Some(e) => When::Is(e),
                None => When::Absent,
            },
        )?;
        self.etag = Some(etag);
        self.head = Some(hash);
        Ok(())
    }
    /// Notes a manifest of the current chain and the objects it names (#3833).
    fn name_live(&mut self, hash: &[u8], m: &BTreeMap<u64, Value>) {
        self.live.insert(hash.to_vec());
        for k in [1, 3, 5, 6, 9] {
            if let Some(Value::Bytes(h)) = m.get(&k)
                && !h.is_empty()
            {
                self.live.insert(h.clone());
            }
        }
    }
    /// Replays the recovery chain from `head`: the current generation's baseline's bytes, which the open writes to
    /// its file again (#6012).
    fn recover(&mut self, head: &[u8]) -> R<Vec<u8>> {
        let mut chain = Vec::new();
        let mut h = head.to_vec();
        let mut seen = std::collections::BTreeSet::new();
        while !h.is_empty() {
            if !seen.insert(h.clone()) {
                return Err(fault("stream-recovery", "manifest cycle"));
            }
            let m = object_map(&self.get(&h)?)?;
            self.name_live(&h, &m);
            h = obj_bytes(&m, 2)?;
            chain.push(m);
        }
        chain.reverse();
        let first = chain
            .first()
            .ok_or_else(|| fault("stream-recovery", "empty chain"))?;
        self.seed = obj_bytes(first, 1)?;
        // The seed's large fields (the baseline, the tree's records) are moved out, never copied, and the seed is gone
        // before the chain is replayed (#6010).
        let mut seed = object_map(&self.get(&self.seed)?)?;
        if obj_bytes(&seed, 1)? != self.header.stored() {
            return Err(fault("header-mismatch", "recovery seed"));
        }
        let mut baseline = take_bytes(&mut seed, 4)?;
        self.set_baseline(&baseline);
        self.baseline_text = take_bytes(&mut seed, 9)?;
        self.hides = seed.get(&17) == Some(&Value::Uint(1));
        self.live.insert(self.baseline_text.clone());
        self.player = PublicPlayer::start(self.header.stored(), &baseline)?;
        let checkpoint = take_bytes(&mut seed, 2)?;
        let record = obj_uint(&seed, 3)?;
        self.canonical = if seed.contains_key(&10) {
            // A generation's seed (#3833): the copy and what the writer carried at its rollover.
            self.carry(&mut seed)?
        } else if checkpoint.is_empty() {
            if record != 0 {
                return Err(fault("stream-recovery", "empty nonzero checkpoint"));
            }
            Replica::start(self.header.stored())?
        } else {
            let r = sim::checkpoint::read_bytes(&checkpoint)?;
            if r.root.record != record
                || r.root.version.lineage != self.header.lineage
                || r.root.version.zone != self.header.zone
            {
                return Err(fault("stream-recovery", "checkpoint identity"));
            }
            Replica::restored(self.header.clone(), r.tree, r.root.version.sequence)
        };
        self.inside = Inside::new(&self.closed_kinds);
        self.inside.seed(self.canonical.tree());
        self.cursor = record;
        self.chunk_start = record;
        if let Some(Value::Bytes(old_header)) = seed.get(&8)
            && !old_header.is_empty()
        {
            let old = Header::read(old_header)?;
            if old.lineage != self.header.lineage
                || old.zone != self.header.zone
                || old.epoch != self.header.epoch
            {
                return Err(fault("stream-legacy-identity", "recovery legacy header"));
            }
            immutable(&self.root.join(stream::header_path(&old)), old_header)?;
        }
        if let Some(Value::Array(files)) = seed.get(&7) {
            for row in files {
                let Value::Array(row) = row else {
                    return Err(fault("stream-recovery", "legacy file shape"));
                };
                let [Value::Text(name), Value::Bytes(hash)] = row.as_slice() else {
                    return Err(fault("stream-recovery", "legacy file fields"));
                };
                let number = name.as_str().strip_suffix(".text").unwrap_or(name.as_str());
                if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
                    return Err(fault("stream-recovery", "invalid legacy file name"));
                }
                let path = self.dir.join(name.as_str());
                if name.as_str().ends_with(".text") {
                    self.text_again(&path, &self.get(hash)?)?;
                } else {
                    immutable(&path, &self.get(hash)?)?;
                }
                self.live.insert(hash.clone());
            }
        }
        if let Some(Value::Array(legacy)) = seed.get(&6)
            && !legacy.is_empty()
        {
            let [Value::Uint(v), Value::Uint(n), Value::Bytes(hash)] = legacy.as_slice() else {
                return Err(fault("stream-recovery", "legacy cursor shape"));
            };
            self.legacy = Some((*v, *n, hash.clone()));
            self.migration_cut = Some(*v);
            if self.canonical.version() == *v {
                self.migration_state = Some(self.shown(self.canonical.tree())?);
            }
        }
        if let Some(Value::Array(bootstrap)) = seed.get(&5) {
            for raw in bootstrap {
                let Value::Bytes(raw) = raw else {
                    return Err(fault("stream-recovery", "bootstrap original bytes"));
                };
                self.apply_record(self.cursor, raw)?;
            }
        }
        drop(seed);
        let expected = self
            .migration_state
            .take()
            .unwrap_or(self.shown(self.canonical.tree())?);
        if expected != *self.player.state() {
            return Err(fault(
                "stream-recovery",
                "baseline differs from canonical prefix",
            ));
        }
        self.chunks.clear();
        self.chunk_start = self.cursor;
        self.force_remainder = self.canonical.version() > self.player.version();

        // Only the current generation's files are written again; older ones are on the disk or pruned (#3825).
        let current = chain.iter().rposition(|m| m.contains_key(&8)).unwrap_or(0);
        let mut played = false;
        let mut files = Vec::new();
        for (i, m) in chain.into_iter().enumerate() {
            if obj_bytes(&m, 1)? != self.seed {
                return Err(fault("stream-recovery", "generation source changed"));
            }
            let chunk = obj_bytes(&m, 3)?;
            if chunk.is_empty() {
                if obj_uint(&m, 7)? != self.cursor {
                    return Err(fault("stream-recovery", "initial cursor"));
                }
                if let Some(id) = m.get(&8) {
                    // A rollover (#3825): the same baseline worked out again from the same state.
                    self.player.verify()?;
                    if obj_uint(&m, 4)? != self.player.next() {
                        return Err(fault("stream-recovery", "rollover part number"));
                    }
                    let next = self.generation_baseline()?;
                    if *id != Value::Bytes(replica::ids::sha256(&next).to_vec()) {
                        return Err(fault("stream-recovery", "rollover baseline differs"));
                    }
                    self.next_generation(&next, obj_bytes(&m, 9)?, false)?;
                    baseline = next;
                }
                continue;
            }
            let write = i > current;
            let c = object_map(&self.get(&chunk)?)?;
            if obj_uint(&c, 1)? != self.cursor {
                return Err(fault("stream-recovery", "source record gap"));
            }
            let Some(Value::Array(records)) = c.get(&2) else {
                return Err(fault("stream-recovery", "source records missing"));
            };
            // The part is published: its records' entries are checked and dropped, not held to the part's end (#6010).
            self.replaying = true;
            let replayed = records.iter().try_for_each(|raw| {
                let Value::Bytes(raw) = raw else {
                    return Err(fault("stream-recovery", "source record bytes"));
                };
                self.apply_record(self.cursor, raw)
            });
            self.replaying = false;
            replayed?;
            if self.cursor != obj_uint(&m, 7)? {
                return Err(fault("stream-recovery", "manifest source cursor"));
            }
            let number = obj_uint(&m, 4)?;
            if number != self.player.next() {
                return Err(fault("stream-recovery", "part number"));
            }
            let part = obj_bytes(&m, 5)?;
            let bytes = self.get(&part)?;
            self.player.play_deferred(&bytes)?;
            played = true;
            let text = obj_bytes(&m, 6)?;
            // Each file's name and object, read again when it is written (#6010): a generation's bytes are not held.
            if write {
                files.push((number.to_string(), part));
            }
            if write && !text.is_empty() {
                // Read now as before, so a missing text is refused before any file is written.
                self.get(&text)?;
                files.push((format!("{number}.text"), text));
            }
            self.last_to = Some(StreamPart::read(&bytes)?.to);
            self.clear_pending();
        }
        // The parts' digests (#3822's deferred play) and the canonical copy's projection are checked once, for the
        // state the parts make together, before any file is written again (#3833): a whole digest and a whole
        // projection of a large world per part made a restart's time grow with the parts it reads.
        self.player.verify()?;
        if played && self.shown(self.canonical.tree())? != *self.player.state() {
            return Err(fault("stream-recovery", "canonical projection differs"));
        }
        for (name, hash) in files {
            let path = self.generation_dir().join(&name);
            let bytes = self.get(&hash)?;
            if name.ends_with(".text") {
                self.text_again(&path, &bytes)?;
            } else {
                immutable(&path, &bytes)?;
            }
        }
        Ok(baseline)
    }
    /// Writes a text file again (rule 10, W7 #2826): `recovered` without the rows of references removed since it was
    /// published, written whole when the disk holds other bytes (a purge, or a hidden reference since restored). With
    /// no store the file is exact, as a part is.
    fn text_again(&self, path: &Path, recovered: &[u8]) -> R<()> {
        text_again(self.text.as_deref(), path, recovered)
    }
    /// A node is a row of the public projection when it is live in `t` and public (#3667).
    fn visible(&self, t: &replica::tree::Tree, id: Id) -> bool {
        t.handle(id)
            .and_then(|h| t.node(h))
            .is_some_and(|n| n.audience() == Audience::Everyone)
            && !self.hidden(t, id)
    }
    /// A part's entries, one at a time, on the writer's own tree, as a viewer applies them; the view steps around each.
    fn take_in_place(
        &mut self,
        part: &Part,
        kept: &std::collections::BTreeSet<u64>,
        view: &mut View,
        duplicates: &mut Vec<(u64, Id)>,
        migration_state: &mut Option<Value>,
        was: &mut BTreeMap<Id, bool>,
    ) -> R<()> {
        let header = self.header.hash().to_bytes();
        for effect in &part.effects {
            // Each node this entry changes that the part's start did not list (`may_change`) is read as it is now,
            // before the entry: nothing before it in the part changed it, or it would have been listed.
            for id in self.canonical.touches(effect) {
                if let std::collections::btree_map::Entry::Vacant(v) = was.entry(id) {
                    v.insert(self.visible(self.canonical.tree(), id));
                }
            }
            let before = Before::of(self.canonical.tree(), effect);
            if effect.envelope.audience == Audience::Everyone
                && let Body::Transfer(replica::effects::TransferRec::Arrive { transfer, .. }) =
                    &effect.body
                && self.canonical.tree().arrived().contains(transfer)
                && !kept.contains(&effect.envelope.sequence)
            {
                duplicates.push((effect.envelope.sequence, *transfer));
            }
            let one = wire(Value::Map(BTreeMap::from([
                (1, Value::Bytes(header.clone())),
                (2, Value::Array(vec![effect.to_value()])),
            ])))?;
            self.canonical.apply(&Part::read(&one)?)?;
            if self.migration_cut == Some(self.canonical.version()) {
                *migration_state = Some(self.shown(self.canonical.tree())?);
            }
            view.step(
                &before,
                effect,
                self.canonical.tree(),
                &Redactions::default(),
            )?;
        }
        Ok(())
    }
    fn apply_record(&mut self, record: u64, raw: &[u8]) -> R<()> {
        if let Some(e) = &self.poisoned {
            return Err(e.clone());
        }
        if record != self.cursor {
            return Err(fault(
                "stream-source-gap",
                "physical record does not follow",
            ));
        }
        // A record refused once it began may leave the writer's tree part changed (0.136): the writer is poisoned and
        // refuses every later record with the same refusal, so nothing is published from it.
        let taken = self.apply_part_record(record, raw);
        if let Err(e) = &taken {
            self.poisoned = Some(e.clone());
        }
        taken
    }
    fn apply_part_record(&mut self, record: u64, raw: &[u8]) -> R<()> {
        // Read only by the whole-state reference (tests).
        let _ = record;
        #[cfg(test)]
        if tests::WHOLE_STATE.get() {
            return self.apply_record_whole_state(record, raw);
        }
        if !sim::recorder::is_input(raw) {
            let part = Part::read(raw)?;
            // The entries that put a thing into a closed container or touch one in it (#3948): never published.
            let kept = self.kept_out(&part);
            let waiting = if self.incremental {
                self.note_removed(&part)
            } else {
                Vec::new()
            };
            // Whole canonical validation first. Never publish a partial producer result or private ledger. The part is
            // taken entry by entry, as a viewer applies it; the view, the duplicates and the cut's state are kept only
            // when every entry applied, and a part refused part way poisons the writer. The view reads the writer's tree
            // around each entry: no whole state is built per entry (#3667).
            // A part of motion, fields and timers only (#3799) changes no node's parent and brings no node, so each
            // entry's view reads the same parent chains before and after it: the view steps over the tree as it stands,
            // and the part is applied to the one tree, all of it or none, with no copy. Any other part is taken entry by
            // entry on the one tree too (below); only an empty part or another header's is checked on a copy.
            let simple = self.incremental
                && self.migration_cut.is_none()
                && !part.effects.is_empty()
                && part.header == self.header.hash().to_bytes()
                && part.effects.iter().all(|e| match &e.body {
                    Body::Changes(cs) => cs.iter().all(|c| match &c.change {
                        replica::effects::Change::Motion(_)
                        | replica::effects::Change::Set { .. }
                        | replica::effects::Change::Rows { .. } => true,
                        // A body set still where it is: its frame unchanged.
                        replica::effects::Change::Reparent { from, pose, .. } => {
                            *from == pose.frame
                        }
                        _ => false,
                    }),
                    Body::Timers(_) => true,
                    _ => false,
                });
            if simple {
                let before_version = self.canonical.version();
                let mut view = self.view.clone();
                for effect in &part.effects {
                    let before = Before::of(self.canonical.tree(), effect);
                    view.step(&before, effect, &before, &Redactions::default())?;
                }
                self.canonical.apply(&part)?;
                self.view = view;
                for (_, record) in self.view.take() {
                    if Carried::read(&record)?.is_none()
                        && (kept.is_empty() || !kept.contains(&seq_at(&self.header, &record)?.0))
                    {
                        self.keep(record)
                    }
                }
                let tree = self.canonical.tree();
                let changed: Vec<(Id, u64)> = self
                    .canonical
                    .changed_since(before_version)
                    .into_iter()
                    .filter(|(id, _)| {
                        tree.handle(*id)
                            .and_then(|h| tree.node(h))
                            .is_some_and(|n| n.audience() == Audience::Everyone)
                            && !self.hidden(tree, *id)
                    })
                    .collect();
                self.changes.extend(changed);
            } else if part.header == self.header.hash().to_bytes() && !copy_part() {
                // Any other part is taken entry by entry on the one tree (0.136: a copy of the whole tree per part made
                // a rebuild of Eden's 77k records take 906 s); a part with no entries is checked whole on it, as
                // `Replica::apply` takes a part whole or not at all. Who was public before it is read first, for
                // every node it can change (`may_change`). An entry refused part way leaves the tree part changed:
                // the writer is poisoned ([`PublicWriter::apply_record`]), so nothing is published from it; the
                // world's stream thread ends with it, as it did on any refusal.
                let mut was: BTreeMap<Id, bool> = self
                    .canonical
                    .may_change(&part)
                    .into_iter()
                    .map(|id| (id, self.visible(self.canonical.tree(), id)))
                    .collect();
                let before_version = self.canonical.version();
                let mut view = self.view.clone();
                let (mut duplicates, mut migration_state) = (Vec::new(), None);
                if part.effects.is_empty() {
                    self.canonical.apply(&part)?;
                }
                self.take_in_place(
                    &part,
                    &kept,
                    &mut view,
                    &mut duplicates,
                    &mut migration_state,
                    &mut was,
                )?;
                self.view = view;
                self.duplicates.extend(duplicates);
                if migration_state.is_some() {
                    self.migration_state = migration_state;
                }
                for (_, record) in self.view.take() {
                    if Carried::read(&record)?.is_none() {
                        let seq = seq_at(&self.header, &record)?.0;
                        if self.migration_cut.is_none_or(|v| seq >= v) && !kept.contains(&seq) {
                            self.keep(record)
                        }
                    }
                }
                let mut changed = Vec::new();
                for (id, v) in self.canonical.changed_since(before_version) {
                    let Some(&before) = was.get(&id) else {
                        return Err(fault(
                            "stream-poisoned",
                            format!("a node changed that the part could not change: {id:?}"),
                        ));
                    };
                    if (before || self.visible(self.canonical.tree(), id))
                        && self.migration_cut.is_none_or(|cut| v > cut)
                    {
                        changed.push((id, v));
                    }
                }
                self.changes.extend(changed);
                self.duplicates
                    .retain(|(seq, _)| self.migration_cut.is_none_or(|cut| *seq >= cut));
            } else {
                let mut checked = self.canonical.frozen();
                if part.effects.is_empty() || part.header != self.header.hash().to_bytes() {
                    checked.apply(&part)?;
                }
                let before_version = self.canonical.version();
                let mut view = self.view.clone();
                let mut duplicates = Vec::new();
                let mut migration_state = None;
                for effect in &part.effects {
                    let before = Before::of(checked.tree(), effect);
                    if effect.envelope.audience == Audience::Everyone
                        && let Body::Transfer(replica::effects::TransferRec::Arrive {
                            transfer,
                            ..
                        }) = &effect.body
                        && checked.tree().arrived().contains(transfer)
                        && !kept.contains(&effect.envelope.sequence)
                    {
                        duplicates.push((effect.envelope.sequence, *transfer));
                    }
                    let one = wire(Value::Map(BTreeMap::from([
                        (1, Value::Bytes(self.header.hash().to_bytes())),
                        (2, Value::Array(vec![effect.to_value()])),
                    ])))?;
                    checked.apply(&Part::read(&one)?)?;
                    if self.migration_cut == Some(checked.version()) {
                        migration_state = Some(self.shown(checked.tree())?);
                    }
                    view.step(&before, effect, checked.tree(), &Redactions::default())?;
                }
                self.view = view;
                self.duplicates.extend(duplicates);
                if migration_state.is_some() {
                    self.migration_state = migration_state;
                }
                for (_, record) in self.view.take() {
                    if Carried::read(&record)?.is_none() {
                        let seq = seq_at(&self.header, &record)?.0;
                        if self.migration_cut.is_none_or(|v| seq >= v) && !kept.contains(&seq) {
                            self.keep(record)
                        }
                    }
                }
                // A node is a row of the public projection when it is live here and public: read from the two trees,
                // never by projecting either whole (#3667).
                let visible = |t: &replica::tree::Tree, id: Id| {
                    t.handle(id)
                        .and_then(|h| t.node(h))
                        .is_some_and(|n| n.audience() == Audience::Everyone)
                        && !self.hidden(t, id)
                };
                let changed: Vec<(Id, u64)> = checked
                    .changed_since(before_version)
                    .into_iter()
                    .filter(|(id, v)| {
                        (visible(self.canonical.tree(), *id) || visible(checked.tree(), *id))
                            && self.migration_cut.is_none_or(|cut| *v > cut)
                    })
                    .collect();
                self.changes.extend(changed);
                self.duplicates
                    .retain(|(seq, _)| self.migration_cut.is_none_or(|cut| *seq >= cut));
                self.canonical = checked;
            }
            // What the cut can be published from (#3799): motion, fields set and nodes set in a slot touch only their
            // rows; links made or ended only theirs; a leave whose arrive is in the same cut only the rows of what it
            // moved (#4192); a remove only the rows of what it took out.
            for e in &part.effects {
                match &e.body {
                    Body::Changes(cs) => {
                        for c in cs {
                            match &c.change {
                                replica::effects::Change::Motion(h) => {
                                    self.touched.insert(h.node);
                                }
                                // A node made touches only its own row (T-late: a take that makes the thing it
                                // takes, a Soul arriving), and so does the source's Create of a private node, which the
                                // rows leave out.
                                replica::effects::Change::Set { node, .. }
                                | replica::effects::Change::Rows { node, .. }
                                | replica::effects::Change::Reparent { node, .. } => {
                                    self.touched.insert(*node);
                                }
                                replica::effects::Change::Create { node, .. } => {
                                    self.touched.insert(*node);
                                    self.made.insert(*node);
                                }
                                replica::effects::Change::Link { link, .. }
                                | replica::effects::Change::Unlink { link } => {
                                    self.links.insert(*link);
                                }
                                // A node taken out with what is under it, its links and its timers: their rows, noted
                                // before the part applied (`note_removed`).
                                replica::effects::Change::Remove { .. } => {}
                            }
                        }
                    }
                    Body::Transfer(replica::effects::TransferRec::Leave {
                        transfer, node, ..
                    }) => {
                        self.left.insert(*transfer);
                        self.moved.insert(*node);
                    }
                    Body::Transfer(replica::effects::TransferRec::Arrive { transfer, carried })
                        if carried.is_empty() && self.left.contains(transfer) => {}
                    Body::Timers(recs) => {
                        for r in recs {
                            match r {
                                replica::effects::TimerRec::Set { timer, .. }
                                | replica::effects::TimerRec::Clear { timer } => {
                                    self.timers.insert(*timer);
                                }
                            }
                        }
                    }
                    b => {
                        prof::cause(match b {
                            Body::Transfer(_) => "transfer",
                            Body::Time(_) => "time",
                            _ => "other-body",
                        });
                        self.structural = true
                    }
                }
            }
            self.note_landed(waiting);
            let at = part.effects.last().map(|e| e.envelope.at);
            if let Some(at) = at {
                let win = at.div_euclid(stream::PERIOD_US);
                self.window.get_or_insert(win);
            }
        }
        self.cursor = self
            .cursor
            .checked_add(1)
            .ok_or_else(|| fault("stream-source-gap", "cursor overflow"))?;
        self.chunks.push(raw.to_vec());
        Ok(())
    }
    /// The replay as it was before #3667, a whole state and projection per entry: the reference the regression
    /// compares the tree-reading replay with, byte for byte.
    #[cfg(test)]
    fn apply_record_whole_state(&mut self, record: u64, raw: &[u8]) -> R<()> {
        if record != self.cursor {
            return Err(fault(
                "stream-source-gap",
                "physical record does not follow",
            ));
        }
        self.structural = true;
        if !sim::recorder::is_input(raw) {
            let part = Part::read(raw)?;
            let kept = self.kept_out(&part);
            let mut checked = self.canonical.frozen();
            checked.apply(&part)?;
            let before_version = self.canonical.version();
            let mut walk = self.canonical.frozen();
            for effect in &part.effects {
                let before = walk.tree().to_state();
                if effect.envelope.audience == Audience::Everyone
                    && let Body::Transfer(replica::effects::TransferRec::Arrive {
                        transfer, ..
                    }) = &effect.body
                    && before.arrived.contains(transfer)
                    && !kept.contains(&effect.envelope.sequence)
                {
                    self.duplicates.push((effect.envelope.sequence, *transfer));
                }
                let one = wire(Value::Map(BTreeMap::from([
                    (1, Value::Bytes(self.header.hash().to_bytes())),
                    (2, Value::Array(vec![effect.to_value()])),
                ])))?;
                walk.apply(&Part::read(&one)?)?;
                if self.migration_cut == Some(walk.version()) {
                    self.migration_state = Some(self.shown(walk.tree())?);
                }
                self.view.step(
                    &before,
                    effect,
                    &walk.tree().to_state(),
                    &Redactions::default(),
                )?;
            }
            for (_, record) in self.view.take() {
                if Carried::read(&record)?.is_none() {
                    let seq = seq_at(&self.header, &record)?.0;
                    if self.migration_cut.is_none_or(|v| seq >= v) && !kept.contains(&seq) {
                        self.records.push(record)
                    }
                }
            }
            let old = self.shown(self.canonical.tree())?;
            let new = self.shown(checked.tree())?;
            let visible = |v: &Value, id: Id| matches!(v,Value::Map(m) if matches!(m.get(&2),Some(Value::Array(rows)) if rows.iter().any(|r|matches!(r,Value::Array(p) if p.first()==Some(&id.to_value())))));
            for (id, v) in checked.changed_since(before_version) {
                if (visible(&old, id) || visible(&new, id))
                    && self.migration_cut.is_none_or(|cut| v > cut)
                {
                    self.changes.insert(id, v);
                }
            }
            self.duplicates
                .retain(|(seq, _)| self.migration_cut.is_none_or(|cut| *seq >= cut));
            self.canonical = checked;
            let at = part.effects.last().map(|e| e.envelope.at);
            if let Some(at) = at {
                let win = at.div_euclid(stream::PERIOD_US);
                self.window.get_or_insert(win);
            }
        }
        self.cursor = self
            .cursor
            .checked_add(1)
            .ok_or_else(|| fault("stream-source-gap", "cursor overflow"))?;
        self.chunks.push(raw.to_vec());
        Ok(())
    }
    pub fn push(&mut self, record: u64, raw: &[u8]) -> R<()> {
        self.whole_on_disk()?;
        let window = self.window;
        let mut lap = prof::Lap::start();
        self.apply_record(record, raw)?;
        if trace::on() && !sim::recorder::is_input(raw) {
            let newest = Part::read(raw)?.effects.iter().map(|e| e.envelope.at).max();
            let wall = trace::now_ms();
            eprintln!(
                "stream-trace record {record} in at {wall} ms, {} ms behind its newest effect; public entries open {}",
                newest.map_or(0, |at| wall - at.div_euclid(1000)),
                self.records.len()
            );
        }
        lap.mark(0);
        prof::count(1, 0, 0);
        if let (Some(before), Some(last)) = (window, self.records.last())
            && seq_at(&self.header, last)?.1.div_euclid(stream::PERIOD_US) > before
        {
            self.flush()?;
        }
        Ok(())
    }
    /// Keeps a public entry for the next cut; one of a part a restart replays is dropped, as the part's end clears it
    /// ([`Self::clear_pending`]), so a whole first generation's picture is never held at once (#6010).
    fn keep(&mut self, record: Value) {
        if !self.replaying {
            self.records.push(record)
        }
    }
    fn clear_pending(&mut self) {
        self.chunk_start = self.cursor;
        self.chunks.clear();
        self.records.clear();
        self.duplicates.clear();
        self.changes.clear();
        self.window = None;
        self.force_remainder = false;
        self.structural = false;
        self.touched.clear();
        self.made.clear();
        self.timers.clear();
        self.links.clear();
        self.left.clear();
        self.moved.clear();
        self.gone.clear();
    }
    /// Notes what each remove in `part` takes out, read on the writer's tree before the part applies: the node and
    /// every node under it in `gone`, the links at any of them in `links` and their timers in `timers`, so the cut can
    /// publish their rows gone rather than work out the public state whole. A node put under one of them earlier in
    /// the same part is not noted: one made in the cut was never public, and one moved there is not live at the cut,
    /// which is then worked out whole.
    ///
    /// A node made in the part takes in the links already made to its id (`Tree` rule 7), public until then: the
    /// nodes made and the links waiting for each are returned, so that those of one taken out in the same part are
    /// noted once it has applied ([`PublicWriter::note_landed`]). One that stays makes the cut whole (`bare`).
    fn note_removed(&mut self, part: &Part) -> Vec<(Id, Vec<Id>)> {
        let tree = self.canonical.tree();
        let mut gone = std::collections::BTreeSet::new();
        let mut waiting = Vec::new();
        let removes = part.effects.iter().any(|e| {
            matches!(&e.body, Body::Changes(cs)
                if cs.iter().any(|c| matches!(c.change, replica::effects::Change::Remove { .. })))
        });
        if !removes {
            return waiting;
        }
        for e in &part.effects {
            let Body::Changes(cs) = &e.body else {
                continue;
            };
            for c in cs {
                if let replica::effects::Change::Create { node, .. } = &c.change {
                    let links = tree.links_at(*node);
                    if !links.is_empty() {
                        waiting.push((*node, links.iter().map(|e| e.link).collect()));
                    }
                }
                let replica::effects::Change::Remove { node } = &c.change else {
                    continue;
                };
                let mut todo: Vec<_> = tree.handle(*node).into_iter().collect();
                while let Some(h) = todo.pop() {
                    if let Some(n) = tree.node(h) {
                        gone.insert(n.id());
                    }
                    self.links
                        .extend(tree.links_of(h).unwrap_or(&[]).iter().map(|e| e.link));
                    todo.extend_from_slice(tree.children(h).unwrap_or(&[]));
                }
            }
        }
        self.timers.extend(
            tree.timers()
                .iter()
                .filter(|(_, t)| gone.contains(&t.node))
                .map(|(id, _)| *id),
        );
        self.gone.extend(gone);
        waiting
    }
    /// After a part applied: the links that waited for a node it made ([`PublicWriter::note_removed`]) are noted
    /// when the part also took that node out, so the cut publishes them gone.
    fn note_landed(&mut self, waiting: Vec<(Id, Vec<Id>)>) {
        for (node, links) in waiting {
            if self.canonical.tree().handle(node).is_none() {
                self.links.extend(links);
            }
        }
    }
    /// Refused (`stream-write`) once a part's write was refused after it was played ([`PublicWriter::flush`]): what
    /// it would write next would name a part, or a chain, that is not on the disk. A restart recovers from the disk.
    fn whole_on_disk(&self) -> R<()> {
        if let Some(f) = &self.files {
            f.refused()?;
        }
        if self.broken {
            return Err(fault(
                "stream-write",
                "a part's write was refused after it was played",
            ));
        }
        Ok(())
    }
    pub fn flush(&mut self) -> R<()> {
        self.whole_on_disk()?;
        if self.chunks.is_empty() && !self.force_remainder {
            return Ok(());
        }
        if self.fresh && self.cursor > self.fresh_at {
            return self.fresh_generation();
        }
        let began = trace::on().then(trace::now_ms);
        let mut lap = prof::Lap::start();
        // A cut of motion and fields set only (#3799): the published state with the touched nodes' rows replaced, its
        // digest worked out in place; any other cut, the public state whole. The same bytes either way.
        let delta = if self.incremental
            && !self.structural
            && !self.force_remainder
            && !self.records.is_empty()
            && self.migration_cut.is_none()
        {
            let tree = self.canonical.tree();
            // A moved node's row and those under it (#4192), each read once.
            let mut ids = self.touched.clone();
            let mut todo: Vec<Id> = self.moved.iter().copied().collect();
            while let Some(id) = todo.pop() {
                ids.insert(id);
                if let Some(h) = tree.handle(id) {
                    todo.extend(
                        tree.children(h)
                            .unwrap_or(&[])
                            .iter()
                            .filter_map(|c| tree.node(*c).map(|n| n.id())),
                    );
                }
            }
            // A node a remove took out: its row gone; one the cut made and took out was never public. Any other not
            // live here (sent away, or moved under one taken out before it went) is left to the whole cut.
            ids.extend(&self.gone);
            let mut sure = true;
            let rows = ids
                .iter()
                .filter_map(|id| match tree.node_state_of(*id) {
                    Some(n) => (n.audience == Audience::Everyone && !self.hidden(tree, *id))
                        .then(|| (*id, Some(n.to_value()))),
                    None if self.gone.contains(id) || self.made.contains(id) => Some((*id, None)),
                    None => {
                        sure = false;
                        None
                    }
                })
                .collect();
            // A node taken out while a public flight is open is left to the whole cut: a flight's link to it, or a
            // flying node framed by it, is in rows (keys 4, 8 and 9) this cut does not hold. No flying node, no flight.
            sure &= self.gone.is_empty()
                || replica::stream::public::flying_ids(self.player.state())?.is_empty();
            // A link's row as the public state holds it: public, with no end a node here that is not public or is
            // hidden in a closed container (#3948); none once ended. One with an end not live here (a node in flight,
            // or gone) is left to the whole cut.
            let links: Option<Vec<(Id, Option<Value>)>> = self
                .links
                .iter()
                .map(|id| match tree.link(*id) {
                    None => Some((*id, None)),
                    Some((ty, ends, owner, audience)) => {
                        let mut public = audience == Audience::Everyone;
                        for e in ends {
                            public &= tree.node_state_of(e)?.audience == Audience::Everyone
                                && !self.hidden(tree, e);
                        }
                        Some((
                            *id,
                            public.then(|| {
                                replica::effects::LinkState {
                                    ty: ty.clone(),
                                    ends,
                                    owner,
                                    audience,
                                }
                                .to_value()
                            }),
                        ))
                    }
                })
                .collect();
            // Every leave of the cut arrived in it: no flight is open at the cut. A thing put into a closed container
            // leaves the public state with what is under it, its links and its timers (#3948): the whole cut. One taken
            // out is not in the published state, so its row makes the cut whole too: `row_delta` takes a row it does not
            // hold as a node made only when the cut made it (`made`).
            let landed = self.left.iter().all(|t| tree.flight(*t).is_none())
                && !self.moved.iter().any(|id| self.hidden(tree, *id));
            // A node made with links or timers already on it (a link made to its id before it was a node is attached
            // to it when it is made, `Tree` rule 7) makes the cut whole: those rows are not in this cut's, and whether
            // they are public changes with it (T-late review). Links and timers set in this cut are in its rows (an
            // activity offered: its node and the asker's member link, in one entry), so they leave it by rows.
            let bare = self.made.iter().all(|id| {
                tree.links_at(*id)
                    .iter()
                    .all(|e| self.links.contains(&e.link))
                    && tree
                        .timers()
                        .iter()
                        .all(|(timer, t)| t.node != *id || self.timers.contains(timer))
            });
            // A timer's row as the public state holds it: of a public live owner; none once cleared. One whose
            // owner is not live here (in flight) is left to the whole cut.
            let int = |n: i64| {
                u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint)
            };
            let timers: Option<Vec<(Id, Option<Value>)>> = self
                .timers
                .iter()
                .map(|id| match tree.timers().get(id) {
                    None => Some((*id, None)),
                    Some(t) => {
                        let owner = tree.node_state_of(t.node)?;
                        Some((
                            *id,
                            (owner.audience == Audience::Everyone && !self.hidden(tree, t.node))
                                .then(|| {
                                    Value::Map(BTreeMap::from([
                                        (1, t.node.to_value()),
                                        (2, int(t.due)),
                                        (3, Value::Text(t.name.clone())),
                                    ]))
                                }),
                        ))
                    }
                })
                .collect();
            // Why a cut is whole, for the profile (#5282): it changes nothing written.
            prof::cause(match (&timers, &links, landed, bare, sure) {
                (None, ..) => "whole:timer-owner-not-live",
                (_, None, ..) => "whole:link-end-not-live",
                (_, _, false, ..) => "whole:not-landed",
                (_, _, _, false, _) => "whole:made-with-links-or-timers",
                (_, _, _, _, false) => "whole:row-not-live",
                _ => "rows",
            });
            match (timers, links, landed && bare && sure) {
                (Some(timers), Some(links), true) => {
                    let d = self
                        .player
                        .row_delta(tree.next(), rows, timers, links, &self.made)?;
                    if d.is_none() {
                        prof::cause("whole:rows-not-in-place");
                    }
                    d
                }
                _ => None,
            }
        } else {
            prof::cause(if self.structural {
                "whole:structural"
            } else if self.force_remainder {
                "whole:remainder"
            } else if self.records.is_empty() {
                "whole:no-records"
            } else {
                "whole:other"
            });
            None
        };
        let (after, after_digest) = match &delta {
            Some(d) => (None, self.player.digest_with(d)?),
            None => {
                let a = self.shown(self.canonical.tree())?;
                let h = digest(&a)?;
                (Some(a), h)
            }
        };
        lap.mark(1);
        prof::count(0, 0, after.is_some() as u64);
        self.whole_cuts += after.is_some() as u64;
        if self.records.is_empty()
            && let Some(after) = &after
            && same_but_version(self.player.state(), after)
            && !self.force_remainder
        {
            return Ok(());
        }
        let expected = self.player.version();
        let version = self.canonical.version();
        let mut cursor = expected;
        let mut gaps = Vec::new();
        for record in &self.records {
            let seq = seq_at(&self.header, record)?.0;
            if seq < cursor {
                return Err(fault("stream-sequence", "public entry order"));
            }
            if seq > cursor {
                gaps.push((cursor, seq - cursor));
            }
            cursor = seq
                .checked_add(1)
                .ok_or_else(|| fault("stream-sequence", "overflow"))?;
        }
        if cursor < version {
            gaps.push((cursor, version - cursor));
        }
        // The records are lent to the part's value, never copied (#5282).
        let value = Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header.hash().to_bytes())),
            (2, Value::Array(std::mem::take(&mut self.records))),
        ]));
        let part = encode(&value).map_err(|e| fault("encoding", e.to_string()));
        if let Value::Map(mut m) = value
            && let Some(Value::Array(records)) = m.remove(&2)
        {
            self.records = records;
        }
        let part = part?;
        let at = self
            .canonical
            .tree()
            .time()
            .iter()
            .rev()
            .find_map(|t| {
                if let TimeEffect::Mapping(m) = t {
                    Some(m.world_us)
                } else {
                    None
                }
            })
            .unwrap_or(0);
        let window = self.window.unwrap_or(at.div_euclid(stream::PERIOD_US));
        let mut sp = StreamPart {
            number: self.player.next(),
            from: window * stream::PERIOD_US,
            to: (window + 1) * stream::PERIOD_US,
            first: self
                .records
                .first()
                .and_then(|r| {
                    if let Value::Map(m) = r {
                        if let Some(Value::Uint(n)) = m.get(&1) {
                            Some(*n)
                        } else {
                            None
                        }
                    } else {
                        None
                    }
                })
                .unwrap_or(version),
            entries: self.records.len() as u64,
            part,
            hash: Some(after_digest.clone()),
            gaps,
            carried: Vec::new(),
        };
        // The end covers every actual public effect in this cut, even across a still interval.
        if let Some(last) = self.records.last() {
            sp.to = sp.to.max(seq_at(&self.header, last)?.1);
        }
        // A returned public child can become live without being canonically touched by Return. Bind its
        // actual query version, including zero for an ordinary checkpoint's formerly flying child.
        // A cut by rows (#3799) lands no flight, so no flying child becomes live in it.
        let flying = replica::stream::public::flying_ids(self.player.state())?;
        if let Some(after) = after.as_ref().filter(|_| !flying.is_empty()) {
            let before = object_map(&wire(self.player.state().clone())?)?;
            let Value::Array(old_rows) = &before[&2] else {
                unreachable!("validated projection")
            };
            let Value::Map(after_map) = after else {
                unreachable!("validated projection")
            };
            let Value::Array(new_rows) = &after_map[&2] else {
                unreachable!("validated projection")
            };
            for row in new_rows {
                let Value::Array(row) = row else {
                    unreachable!("validated pair")
                };
                let id = replica::effects::read_id(&row[0])?;
                // Only a flying id is looked up among the old rows: a scan per row is quadratic in the view (#3799).
                if !flying.contains(&id) || self.changes.contains_key(&id) {
                    continue;
                }
                let existed = old_rows
                    .iter()
                    .any(|r| matches!(r,Value::Array(p) if p.first()==Some(&id.to_value())));
                if !existed {
                    let query = wire(Value::Map(BTreeMap::from([
                        (1, Value::Uint(1)),
                        (2, id.to_value()),
                    ])))?;
                    let node = object_map(&self.canonical.query(&query)?)?;
                    let version = obj_uint(&node, 10)?;
                    self.changes.insert(id, version);
                }
            }
        }
        // A whole cut names change versions only of nodes in the state before or after it: one left out (C5) is
        // in neither, and a reader refuses a version for it.
        let rows_of = |v: &Value| -> std::collections::BTreeSet<Id> {
            match v {
                Value::Map(m) => match m.get(&2) {
                    Some(Value::Array(rows)) => rows
                        .iter()
                        .filter_map(|r| match r {
                            Value::Array(p) => {
                                p.first().and_then(|i| replica::effects::read_id(i).ok())
                            }
                            _ => None,
                        })
                        .collect(),
                    _ => Default::default(),
                },
                _ => Default::default(),
            }
        };
        let shown_ids = after.as_ref().map(|a| {
            let mut ids = rows_of(a);
            ids.extend(rows_of(self.player.state()));
            ids
        });
        // A cut by rows names versions only of nodes in the published state or made with a row in its delta, as a
        // whole cut names them only of nodes in the state before or after it: one it made and took out again, or one
        // left out (C5) that a remove took out, is in neither.
        let made_rows: std::collections::BTreeSet<Id> = match &delta {
            Some(Value::Map(d)) => match d.get(&2) {
                Some(Value::Array(rows)) => rows
                    .iter()
                    .filter_map(|r| match r {
                        Value::Array(p) if p.len() == 2 => replica::effects::read_id(&p[0]).ok(),
                        _ => None,
                    })
                    .collect(),
                _ => Default::default(),
            },
            _ => Default::default(),
        };
        let mut changed = Vec::new();
        for (i, v) in &self.changes {
            if shown_ids.as_ref().is_some_and(|s| !s.contains(i))
                || after.is_none() && !made_rows.contains(i) && !self.player.holds(*i)?
            {
                continue;
            }
            changed.push((*i, *v));
        }
        // A whole cut's rows that differ from the published state: its context's delta, and what the words index
        // is brought up to date from (#4192).
        let whole_delta = match &after {
            Some(after) => Some(replica::stream::public::context_delta(
                self.player.state(),
                after,
            )?),
            None => None,
        };
        lap.mark(2);
        // The part's words first, read from the deltas the context then takes, never copied (#5282).
        let (text, held) =
            self.words_after(after.as_ref(), delta.as_ref(), whole_delta.as_ref())?;
        lap.mark(5);
        let cut_delta = match (after.is_some(), whole_delta, delta) {
            (true, whole, _) => whole.expect("a whole cut has its delta"),
            (false, _, Some(delta)) => delta,
            (false, _, None) => unreachable!("a cut is worked out whole or by rows"),
        };
        // The digests are already worked out: the player's state's, and the cut's above (#4192). Hashing either
        // state again was a sixth of the writer's core at 500 agents.
        let (baseline_hash, baseline_format) = self.baseline_id();
        // #8380: a node row changed only in some rows of one field (a land edit's terrain tiles) goes as those rows.
        let cut_delta = replica::stream::public::compacted(self.player.state(), cut_delta)?;
        let context = replica::stream::public::context_of(
            &baseline_hash,
            baseline_format,
            self.player.digest(),
            &after_digest,
            cut_delta,
            self.cursor,
            &self.duplicates,
            &changed,
        )?;
        lap.mark(2);
        let mut value = object_map(&sp.to_bytes()?)?;
        value.insert(10, Value::Bytes(context));
        let bytes = wire(Value::Map(value))?;
        // Validate exactly as the native/WASM reader before storing or publishing bytes.
        let number = self.player.next();
        let chunk = wire(Value::Map(BTreeMap::from([
            (1, Value::Uint(self.chunk_start)),
            (
                2,
                Value::Array(
                    self.chunks
                        .iter()
                        .map(|b| Value::Bytes(b.clone()))
                        .collect(),
                ),
            ),
        ])))?;
        lap.mark(3);
        let hash = |b: &[u8]| replica::ids::sha256(b).to_vec();
        let manifest = wire(Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.seed.clone())),
            (2, Value::Bytes(self.head.clone().unwrap_or_default())),
            (3, Value::Bytes(hash(&chunk))),
            (4, Value::Uint(number)),
            (5, Value::Bytes(hash(&bytes))),
            (6, Value::Bytes(hash(&text))),
            (7, Value::Uint(self.cursor)),
        ])))?;
        // A part's files are written, then synced together, one wait, then named (#2803 follow-up): its recovery
        // objects (named by their hashes, to the spool, R15; a store's are put as before), the chain's head, the part
        // and text files, and the pointer. Each is synced before its name (B1-7) and named after every file it
        // names: the objects before the head, the head before the part's files (a killed publication replays the
        // same committed bytes, never a new cut at an orphan file's address), the files before the pointer. Before,
        // each of those four steps waited on its own syncs, and on a disk shared with other writers the stream fell
        // minutes behind the world. With the part writer's thread ([`PublicWriter::write_beside`]) all of that is its
        // work, in this order, while this thread cuts the next part.
        let mut files = PartFiles::default();
        self.put_all_into(&[&chunk, &bytes, &text, &manifest], &mut files)?;
        lap.mark(4);
        self.player.play(&bytes)?;
        // From here a refused write leaves the published state ahead of the disk: final for this writer.
        self.broken = true;
        lap.mark(6);
        self.commit_into(&manifest, &mut files)?;
        lap.mark(7);
        let (part_file, text_file) = (
            self.generation_dir().join(number.to_string()),
            self.generation_dir().join(format!("{number}.text")),
        );
        // A removal while the part was cut (W7, #2826): the local file is written without its rows, derived from the
        // store as rule 10 says; the recovery object keeps the bytes as cut, never served.
        let list = self.text.as_ref().map(|store| store.redactions());
        let derived = match &list {
            Some(list) => purge_text(&text, list)?,
            None => None,
        };
        files.files.push((part_file, bytes));
        let with_text = derived.is_none();
        if with_text {
            files.files.push((text_file.clone(), text.clone()));
        }
        self.last_to = Some(sp.to);
        // The pointer goes with them unless the part starts a generation (its pointer names the new baseline, written
        // after it) or a removal's text is derived (written on its own below, before the pointer).
        let generation_full =
            self.generation_parts > 0 && self.player.next() >= self.generation_parts;
        let with_pointer = !generation_full && with_text;
        if with_pointer {
            let (pointer, at) = self.pointer_bytes(None)?;
            files.pointer = Some((self.dir.join(POINTER), pointer, at));
        }
        files.text = Some(PartText {
            path: text_file,
            words: text,
            derived,
            list,
        });
        files.durable = self.cursor;
        self.send(Op::Part(Box::new(files)))?;
        // #7986: what the part's text gave a reader, held from now on (a cut that failed before here wrote none)
        self.held = Some(held);
        self.held_at = self.cut_at;
        lap.mark(8);
        if let Some(began) = began {
            let wall = trace::now_ms();
            eprintln!(
                "stream-trace part {number} [{}, {}] ms, {} entries, {}: cut began {} ms after its end, handed to its writer in {} ms",
                sp.from.div_euclid(1000),
                sp.to.div_euclid(1000),
                sp.entries,
                if after.is_some() { "whole" } else { "by rows" },
                began - sp.to.div_euclid(1000),
                wall - began
            );
        }
        self.clear_pending();
        if self.rollover_due() {
            self.rollover()?;
        }
        // The cut has just published the source's public state: the next idle need not project it again to find the
        // world still (C4; at 500 agents that projection was most of the writer's core).
        if self.migration_cut.is_none() {
            self.still_at = Some((
                self.canonical.version(),
                self.player.version(),
                self.player.next(),
            ));
        }
        lap.mark(9);
        if !with_pointer {
            let (pointer, at) = self.pointer_bytes(None)?;
            self.send(Op::Pointer(self.dir.join(POINTER), pointer, at))?;
        }
        self.quiet_from = self.last_to;
        self.broken = false;
        lap.mark(10);
        // Old generations' deletes once the part is out: they never hold it back from the page.
        self.delete_some(DELETES_PER_PART);
        lap.mark(9);
        prof::count(0, 1, 0);
        Ok(())
    }
    /// The pointer written with no new part: at an open, a fresh generation, or a still world's quiet time.
    fn pointer(&self, quiet: Option<i64>) -> R<()> {
        let (bytes, mut shown) = self.pointer_bytes(quiet)?;
        shown.part_ended = None;
        self.send(Op::Pointer(self.dir.join(POINTER), bytes, shown))
    }
    /// The pointer's bytes now, and what it shows by its anchor, taking the newest part for a new one.
    fn pointer_bytes(&self, quiet: Option<i64>) -> R<(Vec<u8>, Shown)> {
        // The anchor pairs the world's time with the machine's wall clock, which viewers compare with their own: the
        // world's clock runs ahead of the machine's by a step (O10, `measures::CLOCK_AHEAD_MS`).
        let (wall, ahead) = self::io::wall();
        let real = wall.saturating_add(ahead.saturating_mul(1000));
        let world =
            mapped_now(self.canonical.tree().time(), self.clock_seed, real).or_else(|_| {
                if self.canonical.tree().time().is_empty() {
                    Ok(0)
                } else {
                    Err(fault("stream-clock", "no applicable mapping"))
                }
            })?;
        let pointer = Pointer {
            newest: self.player.next().checked_sub(1),
            period: stream::PERIOD_US,
            header: self.header.hash().to_bytes(),
            newest_to: self.last_to,
            anchor_world: world,
            anchor_wall_ms: u64::try_from(wall.div_euclid(1000))
                .map_err(|_| fault("stream-clock", "negative wall time"))?,
            quiet_until: quiet,
        };
        let mut value = object_map(&pointer.to_bytes()?)?;
        value.insert(8, Value::Bytes(self.baseline_id().0.to_vec()));
        if let Some((from, version, number, hash)) = &self.handoff {
            value.insert(
                9,
                Value::Array(vec![
                    Value::Uint(*version),
                    Value::Uint(*number),
                    Value::Bytes(hash.clone()),
                ]),
            );
            value.insert(10, Value::Bytes(from.clone()));
        } else if let Some((version, number, hash)) = &self.legacy {
            value.insert(
                9,
                Value::Array(vec![
                    Value::Uint(*version),
                    Value::Uint(*number),
                    Value::Bytes(hash.clone()),
                ]),
            );
        }
        // Asleep (#2731, rule 13): still until the next due change, `[]` when none is due.
        if let Some(due) = self.asleep {
            value.insert(11, Value::Array(due.map(int).into_iter().collect()));
        }
        let shown = Shown {
            wall_ms: self.last_to.max(quiet).map(|shown| {
                wall.div_euclid(1000)
                    .saturating_sub(world.saturating_sub(shown).div_euclid(1000))
            }),
            part_ended: self
                .last_to
                .map(|end| wall.saturating_sub(world.saturating_sub(end))),
        };
        Ok((wire(Value::Map(value))?, shown))
    }
    /// The wall time, ms, at which the newest world time this stream's pointer names fell; none before its first.
    pub fn shown_wall_ms(&self) -> Option<i64> {
        Some(
            self.shown_wall_ms
                .load(std::sync::atomic::Ordering::Relaxed),
        )
        .filter(|w| *w != i64::MIN)
    }
    /// Before the world exits to sleep (#2731, rule 13): what is open is written, and the pointer says the world is
    /// still up to now and until `next_due`, the world time of its next due change (none: nothing is due). Refused
    /// (`stream-sleep`) when the published state is not the world's, as then it is not still. Answered once that
    /// pointer is on the disk, the part writer's thread having written all before it.
    pub fn sleep(&mut self, real: i64, next_due: Option<Micros>) -> R<()> {
        self.flush()?;
        self.asleep = Some(next_due);
        let wrote = self.quiet_now(real);
        self.asleep = None;
        if wrote? {
            self.wait_written()
        } else {
            Err(fault("stream-sleep", "the public stream is not still"))
        }
    }
    pub fn idle(&mut self, real: i64) -> R<()> {
        self.quiet_now(real).map(|_| ())
    }
    /// #6893: every record before world time `to` has been pushed; idle cuts and quiet time stay at or before it.
    pub fn reached(&mut self, to: Micros) {
        self.reached = Some(self.reached.map_or(to, |r| r.max(to)));
    }
    /// #6893: after a start, before the world says how far it has handed: what the recovered stream holds (its newest
    /// part's end, else nothing). The log's catch-up records queued behind it may still belong to its open half
    /// second, so until [`PublicWriter::reached`] says more an idle cuts nothing and calls nothing still past it.
    pub fn reached_restored(&mut self) {
        self.reached(self.last_to.unwrap_or(Micros::MIN));
    }
    /// The started joint activities with two or more members in the public state (#6808), counted when
    /// [`ACTIVITIES_EVERY_US`] of world time has passed since the last count (the first, at once); none between, or
    /// before the world's clock is mapped. The rule is general: an activity node of any kind (its fields decode as
    /// `replica::activity::Node`) that is public, not kept out in a closed container, started, and whose members row
    /// holds two or more. Asked on the stream's thread, never the clock's; it reads the writer's own copy and refuses
    /// nothing, so it never stops the stream.
    pub fn activities(&mut self, real: i64) -> Option<u64> {
        let world = mapped_now(self.canonical.tree().time(), self.clock_seed, real).ok()?;
        if self
            .counted_at
            .is_some_and(|at| world < at.saturating_add(ACTIVITIES_EVERY_US))
        {
            return None;
        }
        self.counted_at = Some(world);
        Some(self.count_activities())
    }
    fn count_activities(&self) -> u64 {
        use replica::activity::{F_MEMBERS, F_STATE, Node, State};
        let tree = self.canonical.tree();
        let mut n = 0;
        let mut todo = vec![tree.root()];
        while let Some(h) = todo.pop() {
            let Some(node) = tree.node(h) else { continue };
            let f = node.fields();
            // The cheap test first: only a node whose state field says started and whose members row holds two.
            if f.get(&F_STATE) == Some(&Value::Uint(2))
                && matches!(f.get(&F_MEMBERS), Some(Value::Array(m)) if m.len() >= 2)
                && Node::from_fields(f).is_ok_and(|a| a.state == State::Started)
                && self.visible(tree, node.id())
            {
                n += 1;
            }
            todo.extend_from_slice(tree.children(h).unwrap_or_default());
        }
        n
    }
    /// [`PublicWriter::idle`]: whether it wrote the pointer quiet.
    fn quiet_now(&mut self, real: i64) -> R<bool> {
        self.whole_on_disk()?;
        if self.canonical.tree().time().is_empty() && self.clock_seed.is_none() {
            return Ok(false);
        }
        let world = mapped_now(self.canonical.tree().time(), self.clock_seed, real)?;
        // #6893: never past what the world has handed (a sleeping world has handed all: the stream drained it). Told how
        // far it has handed, that is the whole wait: no record before it is still to come, so a half second is cut as soon
        // as the world has handed past its end, not SETTLE_US of clock later (cut by its next record, a part waited ~10 ms;
        // by the clock, ~110 ms more, and that swing on a page's fixed poll put parts 750 ms apart). Not told yet (a
        // writer without a world thread), the clock less SETTLE_US as before.
        let settled = match (self.reached, self.asleep) {
            (Some(r), None) => world.min(r),
            _ => world.saturating_sub(SETTLE_US),
        };
        if self
            .window
            .is_some_and(|w| settled >= (w + 1) * stream::PERIOD_US)
        {
            self.flush()?;
        }
        if !self.records.is_empty() {
            return Ok(false);
        }
        // Every PUBLIC_QUIET_EVERY_US of world time (rule 11); a sleeping world's pointer is written when asked for.
        let quiet = settled;
        // #6893: a fresh start before the world's first word holds nothing to call still.
        if quiet == Micros::MIN {
            return Ok(false);
        }
        if self.asleep.is_none()
            && self
                .quiet_from
                .is_some_and(|q| quiet < q.saturating_add(PUBLIC_QUIET_EVERY_US))
        {
            return Ok(false);
        }
        // #8092: none while the part writer has a step waiting or at hand. Each is synced, and on a disk whose sync takes
        // longer than PUBLIC_QUIET_EVERY_US they queued faster than they were written, every one but the newest already
        // out of date, and the next part waited behind them all (6 still seconds, a part 14 s late). The first idle
        // after the writer is done makes one, up to then; a sleeping world's, its last, is always made.
        if self.asleep.is_none() && self.files.as_ref().is_some_and(FilesThread::busy) {
            return Ok(false);
        }
        let mut lap = prof::Lap::start();
        let at = (
            self.canonical.version(),
            self.player.version(),
            self.player.next(),
        );
        if self.still_at != Some(at) {
            #[cfg(test)]
            tests::IDLE_PROJECTIONS.set(tests::IDLE_PROJECTIONS.get() + 1);
            let current = self.shown(self.canonical.tree())?;
            if !same_but_version(self.player.state(), &current) {
                lap.mark(11);
                return Ok(false);
            }
            self.still_at = Some(at);
        }
        lap.mark(11);
        self.pointer(Some(quiet))?;
        self.quiet_from = Some(quiet);
        lap.mark(12);
        Ok(true)
    }
}
