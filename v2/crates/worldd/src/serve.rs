//! One process runs a real world (Engine v2 C1, #3365): `worldd seed` makes a world folder from a loader's facts
//! file, and `worldd serve` runs it behind the gateway, as `supervisor launch` starts it.
//!
//! **The world folder** (`seed` writes it; everything after is the world's own):
//!
//! - `world.json`: `{"format": "souls/world/1", "name", "souls": [[counter, x mm, z mm], ...], "souls_scope",
//!   "entry": [x mm, z mm]}`. The name is the world's instance name, `<lineage hex>-<zone scope hex>-<zone counter>`
//!   (`worldd@<name>`); the entry is where Souls' bodies are born (C3), `seed`'s `--at`, unless `"arrival": "<place>"`
//!   (`seed --arrival`, `worldd arrival`) names a place of the facts: then they are born round the middle of its
//!   outline, facing it (Eden: `place-region-campus-quad`, round the quad's fountain). With
//!   `"creator": "<32 hex>-<n>"` (`seed --creator`, G7b #3477) the world takes that creator's edit intents (G1b),
//!   checked against its own kinds. `world.kinds` keeps the unchanged pinned kinds text and explicit
//!   `# souls-boot-body <full place kind>` and `# souls-boot-activity <full place kind> <full activity pin>`
//!   lines for the creator's local checks of the existing boot registrations and admissions. A fork's is written at the
//!   fork from its template and kept by each start: a kind its header pins that a later build makes by another
//!   revision is served from its line there, never made again by that build's rules (#7715, [`fork_kinds`]).
//!   `activities.json`
//!   (written at each start, [`served_activities`]): the activities as this start serves them, which the gateway
//!   hands its clients with the entries.
//! - `facts.json`: the facts file N1's exporter wrote (`v2/tools/import-eden`, or X6's `v2/tools/import-world` for a
//!   live world). The world as built is read from it at each start: its rules and the walkers' town.
//! - `header`: the world's header (K16), as the seed built it: the one its log's parts name. Every start serves the
//!   world under it, never under one rebuilt from the build's code ([`own_header`], [`adopt`]). `header.kinds`: the
//!   owner of each kind it pins, `<full pin> <owner>` a line.
//! - `stock.json` and `library/<name>.json` (#4837, `seed --stock`): what the world's containers hold and the libraries
//!   their yields carry by reference (`worldd::stock`), read at each start: a take from a stocked shelf makes a book
//!   with its title and first page. A world with none takes as before.
//! - `entries/`: the Soul Actions entries (`souls-entry/1`), one file each, read into the checkers' rules by kind.
//!   An entry whose `roles` name two or more roles is also an activity kind (C30, [`activity_kinds`]).
//!   `moves.json`, when there, is each move's reach (`{<move>: {reach_mm}}`).
//! - `log`: K4's log. Its first record is the import's part, every node and link the loader committed, so the log
//!   holds the world from empty and a stream written from it draws the whole world. Once compacted (`compactor`,
//!   #3837), the bytes before `log.cut` are a hole and the log is read from the cut.
//! - `checkpoints/`: K5's, taken by K18c's rule; a start resumes from the newest that verifies.
//! - `facts.courses`: the facts as a start uses them (punts' moorings, rides' courses, entries' kinds), kept by the
//!   first start and keyed by the facts' and entries' SHA-256; a later start with the same reads it instead of cutting
//!   a town for them (S5, [`courses_cached`]). Deleting it only makes the next start slower.
//! - `tokens`: the gateway's tokens file, `<grant> <sha-256 hex>` per Soul, never a token. `souls.tokens` (mode 0600)
//!   holds the Souls' tokens themselves, for a local client; it is never copied off the machine.
//! - `log.text/`: K16's text store, every word said in the world (O20b, #3523).
//! - `views/`: V1's stream of the zone's root (full, everyone), written by its off-clock canonical public observer, and
//!   `views/world.json`, `{"stream": "views/<its folder>/", "history": "history/"}`, both relative to the world's
//!   folder, which the page reads for `?world=` and pairing for the Soul's `history` (R16b, #3480). With a store,
//!   only public archive bundles/indexes are mirrored into `history/`; private bases/source remain in the Store.
//!   `history/live` is mutable public navigation metadata binding the instance/lineage to that exact full public stream.
//! - `gateway.sock`: the gateway's local socket (I1's framing, `answers::serve`), unless `--socket` or
//!   `$WORLDD_SOCKET` names another (a placed world's: a socket's path is at most 108 bytes, and a world folder's
//!   name is 67). `health.json`: O4's.
//!
//! **A start** restores the newest checkpoint, reads the log from that checkpoint's place only (#2803), builds the
//! towns and the views' hub from the checkpoint and the records after it (#3837), gives those records back, then hands
//! the log to K18's loop (`answers::start`), which restores the same checkpoint and replays the same records. Readers
//! that start before the checkpoint (the public stream from its own cursor, the shipper and the archive from the cut)
//! read the log from the disk a batch at a time, so no start holds the whole log and its time does not grow with the
//! world's age. With a store, the shipper is still handed every record from the cut before the world listens, held
//! until its claim answers: what the compactor keeps (the oldest checkpoint, the slowest reader, 64 MiB). With no
//! checkpoint the log is read and replayed from record 0; a compacted log with none that verifies
//! is refused (`log-compacted-past-checkpoint`). It prints `worldd:
//! started at tick <n> state <hash>`: after a SIGKILL that hash is the last logged tick's (K18's A3), bodies included.
//! Each record the loop syncs comes back on [`answers::Config::synced`] and goes to the public observer, off the clock
//! thread. No body stands on a first start; after it, each body the log has stands where the log last had it.
//! `world.json`'s Souls are their tokens' grants (`souls.tokens`), born as any Soul is. No start waits for its public
//! stream (#8398): its first flush finishes after the world listens, its health `stream` `recovering` until it
//! serves: with no pointer yet on a fresh world or while a stalled store holds it, and while a long history is rebuilt
//! with a pointer that names the stream still being written.
//!
//! **Joins and leaves** (C3, #3367): no Soul stands in the world until it acts. A Soul's first intent, sent with
//! its token through the gateway, births its body by K10 (`answers::Join`): a `souls:body` node on the open ground by
//! the world's entry (`world.json`'s `entry`), linked to its Soul. `life:join` names it
//! (words 1 and 2: its name and description); `life:leave` retires it. A restart stands each body where the log last
//! had it, and its Soul finds it again by its link. A token the directory pairs later is added to `tokens` and the
//! gateway reads the file again: no restart. An owner's retire, or a name or description saved on the Soul's page,
//! reaches the world by the directory's Souls file (W11b, `worldd::directory`), `tokens.souls` beside `tokens` unless
//! `--directory <file>` names another: read at the start and whenever it changes, it retires the body or names it.
//!
//! **Seats** (C17, #3453). A start registers the seats the world's entries declare on its things for the gateway's sit,
//! lie and rise and a form's sit ([`places`]): every slot admitting a body that a thing's kind's entry declares is a
//! seat (a sofa's three, a bed's two; C19, #3457), its point carried up the tree onto the floor a body stands on.
//! It prints `places to sit or lie: <n> registered on <things> things; <all> body slots declared; <left> with no floor;
//! <bare> on things with no slots of their own; <beyond> past a thing's own slots; <moved> stand points moved to clear
//! ground`: every declared slot is registered or counted under one reason (#4092). A thing that borrows another kind's
//! entry sits at its own slots of those numbers, so the entry's seats its def has no slot for are not offered (a Mars
//! toilet whose def bakes no slots, a one-seat tier naming the two-seat `eden:bench`); each such thing is printed
//! before the line, `body slot not on the thing: <thing> slot <n> of <entry>; its own slots: <n>|none`. A stand point a body cannot stand on is moved to the nearest clear ground
//! within a form's reach (C15's rule), so a rise sets the body down where it can stand. So is one in a doorway's
//! clearance, where the spot tables never stop a walker (a bed beside its room's door): moved to the nearest place out
//! of it, no nearer the seat, so a walk to the seat ends within the sit's or the lie's reach.
//!
//! **Off the machine** (O3b, #3458), when `--store <store>`, `$WORLDD_STORE` or the directory's `$DIRECTORY_STORE_URL`
//! names a store (O3c, #3529: the offsite bucket, `s3:https://<host>/<bucket>[/<prefix>]` with its keys in `AWS_*`, or
//! O9's folder store, `folder:<path>` or a path; `supervisor::bucket`): the world is claimed under `--machine <name>` (`$WORLDD_MACHINE`, default
//! `local`), its build pinned on a first claim. Each record on the disk and each checkpoint is shipped by O3's
//! shipper under that claim. A restart claims again ([`shipping::take_over`], as the ops tool's restart): the claim
//! starts at the directory's mark plus one, and the shipper takes the log's records from there. A fork's archive
//! binds its captured private K5 base and all physical records, validated inputs included; its immutable ranges
//! continue across restart and Store-only restore. Legacy archives retain part-only numbering. The validated
//! header, immutable public bundles and mutable public indices are mirrored under the existing `history/` export.
//! Private base/source/head/ranges never enter that export; an immutable key may be reused only for identical bytes
//! ([`Again`]).
//!
//! **Activities** (C30, #3556): the engine's acts (C2) run with the conversation's kind (E26,
//! `replica/fixtures/activities/conversation.diag`) and an activity kind for each entry whose `roles` name two or
//! more roles, `<entry kind>_activity`; each is pinned in the header and the open ground takes it as a child, so an
//! offer or a proposal on the ground (where bodies are born) makes its node there. The entry's own thing takes it as a
//! child too (B10, #4239): one offered or proposed at the thing is the thing's, and each member holds its role's link
//! (the entry's link of the role's name) on the thing while it is a member (`sim::activity`). Its entry's slots that admit a
//! thing are its slots, numbered as the entry numbers them, so a carry's load rides its first (0.135 C4,
//! `content/kinds/construction/carry.json`). A start prints `activities: <plain names>`.
//! **Its creator** (G1e, #3532): with a store, the world's one creator is the one its record in the directory names
//! (the list's row for its lineage and zone, then that name's record, `directoryd::worlds::list::creator_of`), read
//! at the start and again every 30 s. Only that creator's edits are taken, each judged by G2's rule on the town before
//! it commits (`answers`'s edit checker); every other actor's, and every edit while the record names none, is refused
//! `edit.not-the-creator`. Without a store, only an explicit `world.json` creator may edit a standalone seeded world.
//!
//! Not here: a G9 fork as a seed (a fork's checkpoint has no facts file for the walkers' town).

// The process reads the wall clock once for the stream's anchor (V1 rule 5); the engine never does.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::io::Write as _;
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::sync::Arc;
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};

use archive::{Archiver, Base as ArchiveBase, Shared};
use directoryd::accounts::principal_text;
use directoryd::directory::Directory;
use directoryd::directory::store::{Object, Store, When};
use directoryd::worlds::list::creator_of as directory_creator_of;
use replica::activity::ActivityKind;
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::edit::World as Editing;
use replica::effects::{Effect, Header, Refusal, fixture_bytes};
use replica::encode::{Name, Value, decode, encode, from_hex, to_hex};
use replica::ids::{Id, Scope, sha256};
use replica::pose::{Frame, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::stream;
use replica::time::{Mapping, TimeEffect};
#[cfg(test)]
use replica::views::Redactions;
use replica::views::{Key, Level};
use replica::world_model::{Audience, parse_kinds, plain};
use sim::links::Doors;
use sim::log::{FileStore, Log};
use sim::recorder;
use sim::slots::PlaceAt;
use sim::walk::town::Town;
use supervisor::bucket::{Generation, Patient, Under, patiently};
use worldd::activity_kinds::{activity_kinds, served_activities};
use worldd::answers::{self, Config, Join};
use worldd::bodies::{Bodies, Placed};
use worldd::buildsafe::Creator;
use worldd::checkers::Rules;
use worldd::measures;
use worldd::shipping::{self, Item, Shipper, Wall};
use worldd::view_out;
use worldd::view_out::History as _;
#[cfg(test)]
use worldd::view_out::Writer;
#[cfg(test)]
use worldd::views::Tier;

type R<T> = Result<T, String>;

/// The log's epoch.
const EPOCH: u64 = 1;

/// When `serve` began (#3672): its start-up stages print their elapsed time from here. Unset outside `serve`, so
/// `seed` and template checks print nothing.
static STARTED: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
/// Whether the world has said `listening`: from then on a stage is said through [`worldd::said`], never waiting (#5634),
/// as the public stream's first flush is now (#8398) and a stdout nothing reads must not hold its thread.
static LISTENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// One start-up stage's elapsed-time stamp (#3672), only while `serve` starts; each is progress (#4013).
fn stamp(stage: &str) {
    if let Some(t) = STARTED.get() {
        let line = format!("start-up: {stage} at {} ms", t.elapsed().as_millis());
        if LISTENED.load(std::sync::atomic::Ordering::Acquire) {
            worldd::said::out(line);
        } else {
            println!("{line}");
        }
        #[cfg(any(feature = "heap-count", feature = "heap-profile"))]
        crate::heap::stage(stage);
        crate::progress();
    }
}
/// M2 (#5482): how long after a world first listens it gives its start-up memory back.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
const GIVE_BACK_AFTER: std::time::Duration = std::time::Duration::from_secs(30);

/// M2 (#5482): a world gives back, once, the memory its start-up freed. glibc keeps memory a thread frees in that
/// thread's arena; a world's start frees about half of what it allocated, and an idle world held it for ever (farm box,
/// Eden content: 517-526 MB in use, 1,044-1,227 MB held). One `malloc_trim(0)` on its own thread, a little after the
/// world serves, returns those free pages to the system. It changes no world state and never runs on the clock's
/// thread, but while it walks an arena the clock's allocations in that arena wait for it, once: 36-48 ms on an idle
/// Eden on the farm box, longer for a bigger heap, which the clock's catch-up pays back. It says what the world held
/// before and after. Linux with glibc only; elsewhere it does nothing.
fn give_back_start_up_memory() {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    if let Err(e) = std::thread::Builder::new()
        .name("give-back".into())
        .spawn(|| {
            fn anon_kb() -> u64 {
                std::fs::read_to_string("/proc/self/status")
                    .ok()
                    .and_then(|s| {
                        s.lines()
                            .find_map(|l| l.strip_prefix("RssAnon:"))
                            .and_then(|v| v.trim().trim_end_matches("kB").trim().parse().ok())
                    })
                    .unwrap_or(0)
            }
            std::thread::sleep(GIVE_BACK_AFTER);
            let before = anon_kb();
            let t = std::time::Instant::now();
            // SAFETY: malloc_trim takes glibc's own arena locks and only returns free pages; it reads no Rust state.
            unsafe { libc::malloc_trim(0) };
            // After listening, so said without waiting on a stdout nothing reads (#5634, #8398).
            worldd::said::out(format!(
                "memory: start-up memory given back: anonymous {} MB before, {} MB after, in {} ms",
                before / 1024,
                anon_kb() / 1024,
                t.elapsed().as_millis()
            ));
        })
    {
        eprintln!("memory: start-up memory not given back: no thread: {e}");
    }
}

/// O10 (#2806): the room a start needs on its world's disk beyond a checkpoint (the largest one's size): the files it
/// writes before it listens and the log's first ticks. `$WORLDD_START_ROOM_BYTES` can only raise it (a test's forced
/// low room); a smaller value is read as this.
const START_ROOM: u64 = 4 << 20;

/// A waiting start says its shortfall again each this many half-second waits (10 s).
const SAY_EVERY: u64 = 20;

/// O10 (#2806): a start waits until its world's disk has room. A full disk ended the running world once
/// (`disk-failed`, exit 87: nothing unwritten is acknowledged) and then every start, at its first write (exit 1), and
/// the unit restarted it into the same full disk: 200 restarts in 36 s at its first delay, then one each 29 s, so a
/// world came back up to 29 s after the disk cleared. Now the one start waits, says `disk.full` by name with the
/// shortfall (on stderr, and as a start-up stamp on stdout, so a harness that reads only stdout sees why it has not
/// listened), says the shortfall again on both each [`SAY_EVERY`] waits, tells its service manager it makes progress,
/// and goes on within half a second of the room coming back; the world's time owed meanwhile is paid at its first
/// ticks, exactly (K7's catch-up). It never starts without the room and never removes anything to make it. A disk
/// whose room cannot be read is not waited for.
fn room_to_start(dir: &Path) {
    let checkpoint = std::fs::read_dir(dir.join("checkpoints"))
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok()?.metadata().ok())
        .map(|m| m.len())
        .max()
        .unwrap_or(0);
    let start_room = std::env::var("WORLDD_START_ROOM_BYTES")
        .ok()
        .and_then(|v| v.trim().parse::<u64>().ok())
        .map_or(START_ROOM, |v| v.max(START_ROOM));
    let need = start_room.saturating_add(checkpoint);
    // Each wait is half a second (five progress notices 100 ms apart): the waited time is counted, never read off
    // a clock.
    let mut waits: u64 = 0;
    loop {
        let Ok(s) = rustix::fs::statvfs(dir) else {
            return;
        };
        let free = s.f_bavail.saturating_mul(s.f_frsize);
        let waited_s = waits / 2;
        if free >= need {
            if waits > 0 {
                let _ = writeln!(
                    std::io::stderr(),
                    "worldd: disk.full cleared: {free} bytes free after {waited_s} s, the start goes on"
                );
            }
            return;
        }
        let short = need - free;
        if waits == 0 {
            let _ = writeln!(
                std::io::stderr(),
                "worldd: disk.full: {free} bytes free under the world, {need} to start ({short} short); the start \
                 waits for room"
            );
            stamp("disk.full, waiting for room");
        } else if waits.is_multiple_of(SAY_EVERY) {
            let line = format!(
                "disk.full: still {free} bytes free, {need} to start ({short} short) after {waited_s} s; the start \
                 waits for room"
            );
            let _ = writeln!(std::io::stderr(), "worldd: {line}");
            stamp(&line);
        }
        for _ in 0..5 {
            crate::progress();
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
        waits += 1;
    }
}

/// How often the disk watch reads free space under the world.
const DISK_EVERY: std::time::Duration = std::time::Duration::from_secs(1);

/// `disk.low` (#2806 follow-up): the warning before `disk.full`. A thread of its own reads free space under the world
/// each [`DISK_EVERY`] (one `statvfs`, nothing else) against `$WORLDD_DISK_LOW_BYTES` and `$WORLDD_DISK_LOW_PCT`
/// (default 1 GiB and 5 %: under either is low), keeps it in `health.json` (`disk`), and says it once on entering
/// (`worldd: disk.low: …`) and once on leaving (`worldd: disk.low cleared: …`). Nothing is refused: acts and ticks
/// never read it. What is shed while low is the log's bytes a store already holds (the compactor, `sheds`); a world
/// with no store sheds nothing, and says so. A disk whose room cannot be read is said once and read again each second.
fn watch_disk(dir: PathBuf, sheds: bool) {
    let env = |k: &str, d: u64| {
        std::env::var(k)
            .ok()
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(d)
    };
    let low_bytes = env("WORLDD_DISK_LOW_BYTES", worldd::measures::DISK_LOW_BYTES);
    let low_pct = env("WORLDD_DISK_LOW_PCT", worldd::measures::DISK_LOW_PCT).min(100);
    let started = std::thread::Builder::new()
        .name("disk-watch".into())
        .spawn(move || {
            let mut unread = false;
            loop {
                let s = match rustix::fs::statvfs(&dir) {
                    Ok(s) => {
                        unread = false;
                        s
                    }
                    Err(e) => {
                        // Said once; the last reading stays in `health.json`, and the watch tries again.
                        if !unread {
                            let _ = writeln!(
                                std::io::stderr(),
                                "worldd: the disk watch cannot read the room under the world: {e}; it tries again"
                            );
                            unread = true;
                        }
                        std::thread::sleep(DISK_EVERY);
                        continue;
                    }
                };
                let free = s.f_bavail.saturating_mul(s.f_frsize);
                let total = s.f_blocks.saturating_mul(s.f_frsize);
                let (low, changed) =
                    worldd::measures::DISK.reading(free, total, low_bytes, low_pct);
                if changed {
                    let pct = u128::from(free) * 100 / u128::from(total.max(1));
                    let shed = if sheds {
                        "the log's bytes the store already holds are given back sooner"
                    } else {
                        "nothing is safe to shed here (no store holds this world's log); free space on the disk"
                    };
                    let line = if low {
                        format!(
                            "worldd: disk.low: {free} bytes free under the world ({pct} %), under {low_bytes} bytes \
                             or {low_pct} %; the world runs on; {shed}"
                        )
                    } else {
                        format!("worldd: disk.low cleared: {free} bytes free under the world ({pct} %)")
                    };
                    let _ = writeln!(std::io::stderr(), "{line}");
                }
                std::thread::sleep(DISK_EVERY);
            }
        });
    if let Err(e) = started {
        let _ = writeln!(
            std::io::stderr(),
            "worldd: the disk watch did not start: {e}"
        );
    }
}

/// K5's checkpoint interval: one each 8 MiB of log (the bench constant, as `worldd fork`).
const EVERY: u64 = 8 << 20;
/// R12: the waits after each refused recovery of the public stream, ms; the last repeats until it serves.
const STREAM_RETRY_MS: [u64; 7] = [1_000, 2_000, 4_000, 8_000, 16_000, 32_000, 60_000];

/// R17: a start's claim or archive open refused for a reason other than a store that does not answer (R18: or the
/// shipper's refused push while the world runs). The process
/// ends with it by name (`worldd serve: <refusal>`, exit 1) as a refused start did before; the unit restarts it.
fn refused_at_start(e: Refusal) -> ! {
    // R18: start-up errors are written so that a closed stderr cannot panic the thread that says them.
    let _ = writeln!(std::io::stderr(), "worldd serve: {}", refusal(e));
    std::process::exit(1)
}

/// R18: the shipping thread (the claim, then the forwarding of records) or the shipper's own thread panicked. Before
/// the claim the world would serve unclaimed and its archive wait for ever (`held`); after it nothing would ship, the
/// marks would freeze, the log would grow for ever and acts with stakes would wait for ever. The process ends by name,
/// `worldd serve: shipping-panicked: <message>`, exit 1, and the unit restarts it.
fn shipping_panicked(panic: &(dyn std::any::Any + Send)) -> ! {
    let said = panic
        .downcast_ref::<&str>()
        .map(|s| (*s).to_owned())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_default();
    let _ = writeln!(std::io::stderr(), "worldd serve: shipping-panicked: {said}");
    std::process::exit(1)
}

/// R17: waits until the world's claim is held (`claimed`, set by the shipping thread), so the archive publishes
/// nothing for a world whose claim the store has not yet given.
fn held(claimed: &std::sync::atomic::AtomicBool) {
    while !claimed.load(std::sync::atomic::Ordering::SeqCst) {
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// R17: one of the start's reads of the store, tried until the store answers. While it answers `store-unreachable`
/// (no answer in time, or a 5xx), `gauge` says `degraded` with the fault and the next try, after each of
/// [`STREAM_RETRY_MS`] (the last repeats), and the start's progress is said meanwhile: never an exit on a slow store,
/// so never a crash loop. Any other answer is `f`'s at once; `gauge` then says `current`, or `stopped` with the fault.
fn until_answered<T>(
    what: &str,
    gauge: &'static measures::Stream,
    mut f: impl FnMut() -> Result<T, Refusal>,
) -> Result<T, Refusal> {
    let mut tries = 0u64;
    // R18: every unanswered try the gauge is told of, the patient read's and this loop's, counted once.
    let unanswered = std::rc::Rc::new(std::cell::Cell::new(0u64));
    loop {
        // R18: `degraded` from a patient read's first unanswered try, so a long run of them (a rate-limited store)
        // names its fault in health.json, not only `recovering`.
        let counted = std::rc::Rc::clone(&unanswered);
        let tried = supervisor::bucket::waiting_says(
            move |e, wait| {
                counted.set(counted.get() + 1);
                gauge.degraded(&refusal(e.clone()), counted.get(), wait.as_millis() as u64);
            },
            &mut f,
        );
        match tried {
            Err(e) if e.name == "store-unreachable" => {
                tries += 1;
                // R18: a rate-limited store's `Retry-After`, when longer, bounded.
                let after = directoryd::directory::store::retry_after(&e)
                    .map_or(0, |d| d.as_millis() as u64);
                let wait =
                    STREAM_RETRY_MS[(tries as usize - 1).min(STREAM_RETRY_MS.len() - 1)].max(after);
                let fault = refusal(e);
                unanswered.set(unanswered.get() + 1);
                gauge.degraded(&fault, unanswered.get(), wait);
                let _ = writeln!(
                    std::io::stderr(),
                    "worldd: {what} waits for the store: {fault}; try {tries} unanswered, the next in {wait} ms"
                );
                for _ in 0..wait / 100 {
                    crate::progress();
                    std::thread::sleep(std::time::Duration::from_millis(100));
                }
            }
            Ok(v) => {
                gauge.current();
                if tries > 0 {
                    let _ = writeln!(
                        std::io::stderr(),
                        "worldd: {what}: the store answered after {tries} unanswered tries"
                    );
                }
                return Ok(v);
            }
            Err(e) => {
                gauge.stopped(&refusal(e.clone()));
                return Err(e);
            }
        }
    }
}
/// R15: how long a world going to sleep waits for its stream's backup, at most: under the sleep watch's 5 s wait for
/// the stream's answer (`sleep.rs` STREAM_WITHIN), with room for the sleeping pointer's own write.
const SLEEP_DRAIN: std::time::Duration = std::time::Duration::from_secs(3);
/// The stream writer's queue in the tier: deliveries it may fall behind by before it is handed a snapshot.
#[cfg(test)]
const BOUND: usize = 1 << 16;
/// Where the tz database is read (#8250): `$TZDIR`, else the system's.
fn tz_root() -> PathBuf {
    std::env::var_os("TZDIR").map_or_else(|| PathBuf::from("/usr/share/zoneinfo"), PathBuf::from)
}

/// Today's sky on the world's calendar (#8250), and whether it is only a stand-in (#8253). World time is the
/// machine's clock (µs from the Unix epoch, [`answers::now`]), so the civil origin is 0 and a day is 86,400 s; the
/// weather is seeded from the world's lineage. The offsets are those of the first of `zones` (in order: its row in
/// the directory, then `time_zone` in its `world.json`; each an IANA name, `None` when it names none, `Err` when it
/// could not be read) that the machine's tz database resolves. With none resolved they are New York's: the world's
/// own when nothing names a zone (Eden's, as always), a stand-in when a read failed or a named zone did not resolve
/// (said), which serves only a world node that holds no calendar yet, so a stored one is kept.
fn world_sky(
    lineage: Scope,
    zones: &[Result<Option<String>, String>],
) -> (sim::daylight::Config, bool) {
    use crate::time_zone::{NEW_YORK, UNTIL_YEAR, offsets, rule_of};
    let mut stand_in = false;
    let mut found = None;
    for zone in zones {
        let rule = match zone {
            Ok(None) => continue,
            Ok(Some(z)) => rule_of(&tz_root(), z).and_then(|r| offsets(&r, UNTIL_YEAR)),
            Err(e) => Err(e.clone()),
        };
        match rule {
            Ok(o) => {
                found = Some(o);
                break;
            }
            Err(e) => {
                eprintln!("worldd: the world's time zone: {e}");
                stand_in = true;
            }
        }
    }
    let stand_in = stand_in && found.is_none();
    if stand_in {
        eprintln!("worldd: New York's time stands in; a calendar the world holds is kept");
    }
    let offsets =
        found.unwrap_or_else(|| offsets(NEW_YORK, UNTIL_YEAR).expect("New York's rule is read"));
    let cal = replica::sky::Calendar {
        day_s: 86_400,
        origin: 0,
        offsets,
    };
    let mut seed = [0; 8];
    seed.copy_from_slice(&lineage.0[..8]);
    (
        sim::daylight::Config::today(cal, u64::from_le_bytes(seed)),
        stand_in,
    )
}

/// How often the world's record is read again for its creator (G1e).
const CREATOR_EVERY: std::time::Duration = std::time::Duration::from_secs(30);

/// Souls stand this far apart along x on a first start, mm.
const APART_MM: i64 = 2_000;

fn refusal(e: Refusal) -> String {
    format!("{}: {}", e.name, e.detail)
}

fn arg<'a>(args: &'a [String], name: &str) -> Option<&'a String> {
    args.iter()
        .position(|a| a == name)
        .and_then(|k| args.get(k + 1))
}

fn io(path: &Path) -> impl Fn(std::io::Error) -> String + '_ {
    move |e| format!("{}: {e}", path.display())
}

/// What a loader's facts file gives a world: its header, its import part and its ground. Its walkers' town is built
/// by `serve` from the world as its log leaves it, once (#3672).
pub(crate) struct Built {
    header: replica::effects::Header,
    /// The import encoded as the log's first part: only `seed` writes it (and tests read it), so a build `serve`
    /// starts from leaves it empty (M16, #5515): 16.8 MB of an Eden-content world, held for the world's life unread.
    part: Vec<u8>,
    ground: Id,
    root: Id,
    /// The world's rules (T2), for the engine's own acts (C2).
    rules: replica::tree::Rules,
    /// The kind lines and boot body admissions the creator's client keeps (G7b, #3477).
    kinds_text: String,
    /// A Soul's body kind, its full name (C3).
    body_kind: String,
    /// The importer’s existing immutable name dictionary, shared once with the off-clock sync worker.
    public_names: Arc<worldd::views::names::PublicNames>,
    /// The activity kinds the engine runs (C30): the conversation's, then the entries'.
    activities: Vec<ActivityKind>,
    /// The world's stock (#4837): its stocked containers and its libraries' words, from its folder's `stock.json`.
    stock: worldd::stock::World,
    /// The kinds this build pins that the world's header does not, as [`adopt`] left them unpaired (#4954).
    anew: Vec<String>,
    /// Whether each entry's kind can be carried (#5983), as the import read them: set beside every tree a start builds.
    carried: BTreeMap<String, bool>,
}

/// The conversation's kind (E26, #3329), as its fixture writes it.
fn conversation() -> R<ActivityKind> {
    let bytes = fixture_bytes(include_str!(
        "../../replica/fixtures/activities/conversation.diag"
    ))
    .map_err(refusal)?;
    let v = decode(&bytes).map_err(|e| format!("the conversation's kind: {e:?}"))?;
    ActivityKind::from_value(&v.value).map_err(refusal)
}

/// The give's kind (0.133 R4), as its fixture writes it: an offer that hands a held thing over when accepted.
fn give() -> R<ActivityKind> {
    let bytes = fixture_bytes(include_str!("../../replica/fixtures/activities/give.diag"))
        .map_err(refusal)?;
    let v = decode(&bytes).map_err(|e| format!("the give's kind: {e:?}"))?;
    ActivityKind::from_value(&v.value).map_err(refusal)
}

/// Seats a thing's entry declares that its own shape has none of (#4092): a thing that borrows another kind's entry (a
/// Mars tier names `eden:bench`, a toilet `eden:toilet`) sits at its own slots of those numbers (field 13, its def's
/// geometry), so an entry seat it has no slot for is not offered (`import_eden::body_slots`).
#[derive(Debug, PartialEq, Eq)]
struct NotOnThing {
    thing: Id,
    /// The entry the thing names.
    entry: String,
    /// The entry's slots the thing does not offer, by number.
    slots: Vec<u64>,
    /// The thing's own slots, by number: none when its def has no slots at all.
    own: Vec<u64>,
}

/// Every [`NotOnThing`] in `tree`, by thing: the body slots `import_eden::body_slots` counts as declared and leaves
/// out, so `serve`'s seats line accounts for every declared slot.
fn not_on_things(tree: &replica::tree::Tree, kinds: &[(String, Json)]) -> Vec<NotOnThing> {
    let (found, _) = import_eden::body_slots(tree, kinds);
    let offered: std::collections::BTreeSet<(Id, u64)> =
        found.iter().map(|s| (s.thing, s.slot)).collect();
    // Each entry's body slots by number, read once: the entry read as its own kind's, so nothing is borrowed.
    let mut declared: BTreeMap<String, Vec<u64>> = BTreeMap::new();
    let mut out = Vec::new();
    let mut next = vec![tree.root()];
    while let Some(h) = next.pop() {
        next.extend(tree.children(h).unwrap_or(&[]));
        let Some(n) = tree.node(h) else { continue };
        let entry = import_eden::entry_name(n.kind().as_str(), n.fields());
        // A thing of its entry's own kind borrows nothing: every slot its entry declares is offered.
        if entry == plain(n.kind().as_str()) {
            continue;
        }
        let all = declared.entry(entry.to_owned()).or_insert_with(|| {
            import_eden::body_slots_of(n.id(), entry, &BTreeMap::new(), kinds)
                .iter()
                .map(|s| s.slot)
                .collect()
        });
        let slots: Vec<u64> = all
            .iter()
            .copied()
            .filter(|s| !offered.contains(&(n.id(), *s)))
            .collect();
        if slots.is_empty() {
            continue;
        }
        let own = match n.fields().get(&import_eden::F_SLOTS) {
            Some(Value::Array(rows)) => rows
                .iter()
                .filter_map(|r| match r {
                    Value::Array(r) => match r.first() {
                        Some(Value::Uint(u)) => Some(*u),
                        _ => None,
                    },
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        };
        out.push(NotOnThing {
            thing: n.id(),
            entry: entry.to_owned(),
            slots,
            own,
        });
    }
    out.sort_by_key(|t| t.thing);
    out
}

/// The served activities' file in a world's folder, beside `world.kinds`: `gatewayd --entries` serves it with the
/// entries (`v2/crates/gatewayd/src/entries.rs`).
pub const ACTIVITIES_FILE: &str = "activities.json";

/// Where `worldd serve` keeps [`courses`]' answer for its facts and entries (S5): `<world>/facts.courses`.
static COURSES_CACHE: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();

/// The cache's format and the meaning of what it holds: bump it whenever [`courses`], the punts' moorings or the
/// rides' courses (`sim::courses`), or [`import_eden::kind_name`] change what they give, so a cache from before is
/// never read as now's. The build's own hash is in the key too ([`build_id`]), so a deploy of a new build computes them
/// again.
const COURSES_FORMAT: &str = "souls/facts-courses/3";

/// The facts with their punts' moorings, their rides' courses and the entries' own kinds (`worldd::courses`).
fn courses(facts: &str, entries: &[(String, Json)]) -> R<String> {
    worldd::courses::facts(facts, entries, stamp)
}

/// This build's id: the launcher's hash (`WORLDD_BUILD`), else the crate's version with this program's length and
/// modification time (S12), read from its metadata only, so `worldd seed` keeps [`courses`] under the key the
/// launched world reads and every start of the same binary agrees. Hashing the binary's bytes instead cost about 10 s
/// per start for a debug build.
fn build_id() -> String {
    static ID: std::sync::OnceLock<String> = std::sync::OnceLock::new();
    ID.get_or_init(|| {
        std::env::var("WORLDD_BUILD").unwrap_or_else(|_| {
            let version = env!("CARGO_PKG_VERSION");
            std::env::current_exe()
                .and_then(std::fs::metadata)
                .map(|m| {
                    let at = m
                        .modified()
                        .ok()
                        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
                        .map_or(0, |d| d.as_nanos());
                    format!("{version}-{}-{at}", m.len())
                })
                .unwrap_or_else(|_| version.to_owned())
        })
    })
    .clone()
}

/// The cache key of `facts` and `entries` for this build.
fn courses_key(facts: &str, entries: &[(String, Json)]) -> String {
    let build = build_id();
    let mut key = format!(
        "{COURSES_FORMAT}.{build}.{}",
        to_hex(&sha256(facts.as_bytes()))
    );
    for (k, e) in entries {
        key.push('.');
        key.push_str(&to_hex(&sha256(format!("{k}\0{}", e.to_json()).as_bytes())));
    }
    to_hex(&sha256(key.as_bytes()))
}

/// [`courses`] once per facts, entries and build (S5, 0.133): its answer is a function of them alone, so `worldd serve`
/// keeps it in `cache` (`<key> <SHA-256 of the text>`, then the text), and a start with the same reads it back. A
/// cache that is missing, of other facts, entries or build, or torn (its text not its hash) is computed again, and
/// rewritten synced (`view_out::write_whole`). Returns the text and whether it came from the cache.
fn courses_cached(
    cache: Option<&Path>,
    facts: &str,
    entries: &[(String, Json)],
) -> R<(String, bool)> {
    let Some(path) = cache else {
        return Ok((courses(facts, entries)?, false));
    };
    let key = courses_key(facts, entries);
    if let Ok(text) = std::fs::read_to_string(path)
        && let Some((head, out)) = text.split_once('\n')
        && let Some((k, hash)) = head.split_once(' ')
        && k == key
        && hash == to_hex(&sha256(out.as_bytes()))
    {
        return Ok((out.to_owned(), true));
    }
    let out = courses(facts, entries)?;
    let kept = format!("{key} {}\n{out}", to_hex(&sha256(out.as_bytes())));
    // Best effort: a world that cannot keep it computes it at its next start too.
    if let Err(e) = view_out::write_whole(path, kept.as_bytes()) {
        eprintln!("worldd: the facts' courses are not kept: {}", refusal(e));
    }
    Ok((out, false))
}

fn build(facts: &str, entries: &[(String, Json)]) -> R<Built> {
    build_stocked(facts, entries, None, true)
}

/// [`build`] with the world's stock (#4837, `worldd::stock`): its containers' piles worked out from the facts, and
/// each placed copy of a yielded kind given its row's fields in the import. `part`: the import encoded as
/// [`Built::part`] (`seed`'s first record), or left empty (`serve`, which never reads it).
fn build_stocked(
    facts: &str,
    entries: &[(String, Json)],
    stock: Option<&worldd::stock::Data>,
    part: bool,
) -> R<Built> {
    build_from(
        COURSES_CACHE.get().map(PathBuf::as_path),
        facts,
        entries,
        stock,
        part,
    )
}

/// [`build`] with its facts' courses kept in `cache` (S5).
pub(crate) fn build_with(
    cache: Option<&Path>,
    facts: &str,
    entries: &[(String, Json)],
) -> R<Built> {
    build_from(cache, facts, entries, None, true)
}

fn build_from(
    cache: Option<&Path>,
    facts: &str,
    entries: &[(String, Json)],
    stock: Option<&worldd::stock::Data>,
    part: bool,
) -> R<Built> {
    let (prepared, kept) = courses_cached(cache, facts, entries)?;
    stamp("facts: courses");
    // A kind whose entry joins parts (a rack bay, a beam, a frame stand) takes its slots from its entry (0.135).
    let texts: Vec<(String, String)> = entries
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    // A kept text that does not load is never the start's end: it is computed again.
    let mut im = match import_eden::load_with(&prepared, &texts) {
        Err(e) if kept => {
            eprintln!("worldd: the kept facts' courses do not load ({e}); computing them again");
            import_eden::load_with(&courses(facts, entries)?, &texts)?
        }
        im => im?,
    };
    stamp("facts");
    let stock = match stock {
        Some(data) => {
            let w =
                worldd::stock::World::of(data, &json::parse(facts)?, &im.nodes, &im.tree, entries)?;
            // A placed copy of a yielded kind carries its row from the world's start, and a stocked copy starts with
            // its row's count (#6369): both in its import's create.
            for e in &mut im.effects {
                if let replica::effects::Body::Changes(cs) = &mut e.body {
                    for c in cs {
                        if let replica::effects::Change::Create { node, fields, .. } = &mut c.change
                        {
                            if let Some(f) = w.placed.get(node) {
                                fields.extend(f.clone());
                            }
                            if let Some((field, count)) = w.counts.get(node) {
                                fields.insert(*field, count.clone());
                            }
                        }
                    }
                }
            }
            for note in &w.notes {
                println!("stock: left out: {note}");
            }
            stamp("stock");
            w
        }
        None => worldd::stock::World::default(),
    };
    for (k, id) in (0..).map_while(|k| Some((k, *im.nodes.get(&format!("e_punt{k}"))?))) {
        println!(
            "punt: rowing-punt-{} is {}",
            k + 1,
            replica::world_model::show(id)
        );
    }
    let mut activities = vec![conversation()?, give()?];
    activities.extend(activity_kinds(entries)?);
    stamp("activities");
    // R1's replica starts a zone's root as the header's `souls:place` kind (as stream-check's Eden): one here,
    // admitting what the loader's world admits, so the log replays onto an empty replica.
    let root_kind = format!(
        "{{1: \"souls:place\", 2: \"place\", 11: [\"{}\"]}}",
        import_eden::GROUND
    );
    im.rules
        .kinds
        .extend(parse_kinds(&root_kind).map_err(|e| format!("the root's kind: {e:?}"))?);
    // Register and export the same generated body definition; pinned imported definitions keep their bytes.
    let body_kind_text = "{1: \"souls:body\", 2: \"family\", 6: {1: [\"thing\"], 2: [\"thing\"]}}";
    let body = parse_kinds(body_kind_text).map_err(|e| format!("the body's kind: {e:?}"))?;
    let body_kind = body.keys().next().cloned().ok_or("the body's kind")?;
    im.rules.kinds.extend(body);
    let mut boot_body = Vec::new();
    for (name, kind) in im.rules.kinds.iter_mut() {
        if plain(name) == import_eden::GROUND {
            kind.children.insert("body".into());
            boot_body.push(name.clone());
        }
    }
    // Each activity a kind of its own, taken by the ground and by its entry's own thing (B10), as a creator's later
    // definition's is (#7309).
    worldd::activity_kinds::admit(
        &mut im.rules.kinds,
        None,
        entries,
        &activities,
        import_eden::GROUND,
    );
    let mut kinds_text = String::new();
    for line in im
        .kind_lines
        .iter()
        .map(String::as_str)
        .chain([root_kind.as_str(), body_kind_text])
    {
        kinds_text.push_str(line);
        kinds_text.push('\n');
    }
    for name in boot_body {
        kinds_text.push_str(&format!("# souls-boot-body {name}\n"));
        for a in &activities {
            kinds_text.push_str(&format!(
                "# souls-boot-activity {name} {}\n",
                a.name.as_str()
            ));
        }
    }
    let (root, ground) = match (im.nodes.get("world"), im.nodes.get("ground")) {
        (Some(r), Some(g)) => (*r, *g),
        _ => return Err("the facts have no world or no ground".into()),
    };
    let header = import_eden::header(root, &im.rules)?;
    let part = match part {
        true => encode(&Value::Map(
            [
                (1, Value::Bytes(header.hash().to_bytes())),
                (
                    2,
                    Value::Array(im.effects.iter().map(Effect::to_value).collect()),
                ),
            ]
            .into(),
        ))
        .map_err(|e| e.to_string())?,
        false => Vec::new(),
    };
    let carried = im.tree.carried_kinds().clone();
    let rules = im.rules;
    Ok(Built {
        header,
        part,
        ground,
        root,
        rules,
        kinds_text,
        body_kind,
        public_names: Arc::new(im.texts),
        activities,
        stock,
        anew: Vec::new(),
        carried,
    })
}

/// The owner of each kind a header pins, `<full pin> <owner>` a line (K16): kept beside the world's header as
/// `header.kinds`, so a later build pairs a kind it changed with the world's revision only when both are owned alike.
fn owners_text(built: &Built) -> String {
    built
        .header
        .kinds
        .iter()
        .filter_map(|k| {
            Some(format!(
                "{} {}\n",
                k.as_str(),
                built.rules.kinds.get(k.as_str())?.owner
            ))
        })
        .collect()
}

/// [`owners_text`] read back. A missing or unreadable file gives none, and then no kind is paired.
pub(crate) fn owners(dir: &Path) -> BTreeMap<String, String> {
    std::fs::read_to_string(dir.join("header.kinds"))
        .unwrap_or_default()
        .lines()
        .filter_map(|l| l.split_once(' '))
        .map(|(k, o)| (k.to_owned(), o.to_owned()))
        .collect()
}

/// Keeps `built`'s header as the world's own (K16): `header.kinds`, then `header`, each written whole.
fn keep_header(dir: &Path, built: &Built) -> R<()> {
    view_out::write_whole(&dir.join("header.kinds"), owners_text(built).as_bytes())
        .map_err(refusal)?;
    view_out::write_whole(&dir.join("header"), built.header.stored()).map_err(refusal)
}

/// The world's own header (K16, 0.133): the one its log's parts name, kept in `<dir>/header` since the seed wrote it.
/// A build never rebuilds it, so a change to how code or entries become kinds no longer refuses an existing world
/// (`header-mismatch`, twice on Eden on 23 Nov). A world seeded before K16 keeps no header file: this build's is its
/// own only if its log names it, and is then kept (`header-missing` otherwise). What is still checked, and why:
///
/// - its hash is the one the log's parts name (`header-mismatch`; each part names its header, and replay refuses a
///   part naming another), from the newest part (the import's on a fresh world; a tick's is small, the import's may be
///   megabytes). A log compacted to a checkpoint with nothing written since holds no part: then this is not checked;
/// - its schema is one this build applies ([`Header::read`]'s `schema-unknown`): the effects are read by it;
/// - its lineage and zone are the world's, as the facts' root and `world.json`'s name give them
///   (`world-identity-mismatch`): not another world's.
///
/// Its kinds may differ from this build's: [`adopt`] reconciles them, with the owners `header.kinds` keeps.
fn own_header(
    dir: &Path,
    built: &Built,
    records: &[Vec<u8>],
) -> R<(Header, BTreeMap<String, String>)> {
    let named = match records.iter().rev().find(|b| !recorder::is_input(b)) {
        Some(bytes) => Some(replica::effects::Part::read(bytes).map_err(refusal)?.header),
        None => None,
    };
    let path = dir.join("header");
    let header = match std::fs::read(&path) {
        Ok(bytes) => Header::read(&bytes).map_err(refusal)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            if named.as_ref() != Some(&built.header.hash().to_bytes()) {
                return Err(format!(
                    "header-missing: the log names header {}, the world keeps none, and this build's is {}: \
                     reseed the world",
                    named.as_deref().map_or("none".into(), to_hex),
                    to_hex(&built.header.hash().to_bytes())
                ));
            }
            keep_header(dir, built)?;
            println!("header: kept this build's, the one the log names");
            built.header.clone()
        }
        Err(e) => return Err(io(&path)(e)),
    };
    if let Some(named) = named
        && header.hash().to_bytes() != named
    {
        return Err(format!(
            "header-mismatch: {} is header {}, the log names {}",
            path.display(),
            to_hex(&header.hash().to_bytes()),
            to_hex(&named)
        ));
    }
    if header.zone != built.root || header.lineage != built.header.lineage {
        return Err("world-identity-mismatch: the header is another world's".into());
    }
    Ok((header, owners(dir)))
}

/// Serves the built world under its own `header` (K16). A kind this build pins by another revision than the header
/// (its definition changed in code or in an entry) is paired with the header's by plain name, when each side has
/// exactly one unmatched revision of that name and `owners` (the world's `header.kinds`) gives the world's revision
/// this build's owner: its rules are this build's definition under the header's pin, and the activity and body kinds
/// the engine makes and `world.kinds`' boot activity lines name the header's pin. `world.kinds`' kind lines and boot
/// targets keep this build's defined pins, so the creator's client still loads it. Any other unmatched revision is not
/// guessed: one only this build pins cannot be made in this world until it is reseeded (`kind-not-in-header`, per
/// act); one only the header pins has no rules (`kind-unknown`, per act). When the header is this build's, nothing
/// changes. Prints what differs, each paired pin in full, and returns the world's pins with no definition here (the
/// entries upgrade refuses a change that leaves one, `entries_upgrade`).
pub(crate) fn adopt(
    built: &mut Built,
    header: Header,
    owners: &BTreeMap<String, String>,
) -> Vec<String> {
    if header.stored() == built.header.stored() {
        return Vec::new();
    }
    let unmatched = |of: &Header, by: &Header| -> BTreeMap<String, Vec<String>> {
        let mut m: BTreeMap<String, Vec<String>> = BTreeMap::new();
        for k in of.kinds.iter().filter(|k| !by.kinds.contains(k)) {
            m.entry(plain(k.as_str()).to_owned())
                .or_default()
                .push(k.as_str().to_owned());
        }
        m
    };
    let (mut world, mut build) = (
        unmatched(&header, &built.header),
        unmatched(&built.header, &header),
    );
    // This build's pin -> the world's, for each plain name with one unmatched revision on each side, owned alike.
    let mut renames = BTreeMap::new();
    for (name, ours) in &build {
        if let (Some(theirs), [ours]) = (world.get(name), ours.as_slice())
            && let [theirs] = theirs.as_slice()
            && let Some(kind) = built.rules.kinds.get(ours).cloned()
            && owners.get(theirs) == Some(&kind.owner)
        {
            built.rules.kinds.insert(theirs.clone(), kind);
            renames.insert(ours.clone(), theirs.clone());
        }
    }
    for (ours, theirs) in &renames {
        build.remove(plain(ours));
        world.remove(plain(theirs));
    }
    renamed(built, &renames);
    let list =
        |m: &BTreeMap<String, Vec<String>>| m.values().flatten().cloned().collect::<Vec<_>>();
    let (anew, unknown) = (list(&build), list(&world));
    built.anew.clone_from(&anew);
    let taken: Vec<String> = renames
        .iter()
        .map(|(ours, theirs)| format!("{theirs} as {ours}"))
        .collect();
    println!(
        "header: the world's own {}, not this build's {}; {} kinds taken at the world's revision [{}]; {} this build \
         pins that the world cannot make until it is reseeded [{}]; {} of the world's with no definition here [{}]",
        to_hex(&header.hash().to_bytes()),
        to_hex(&built.header.hash().to_bytes()),
        taken.len(),
        taken.join(", "),
        anew.len(),
        anew.join(", "),
        unknown.len(),
        unknown.join(", ")
    );
    built.header = header;
    unknown
}

/// The activity and body kinds the engine makes, and `world.kinds`' boot activity lines, by the world's pin of each
/// kind `renames` takes at the world's revision (this build's pin to the world's).
fn renamed(built: &mut Built, renames: &BTreeMap<String, String>) {
    if renames.is_empty() {
        return;
    }
    for a in &mut built.activities {
        if let Some(k) = renames.get(a.name.as_str()).and_then(|k| Name::new(k)) {
            a.name = k;
        }
    }
    if let Some(k) = renames.get(&built.body_kind) {
        built.body_kind = k.clone();
    }
    built.kinds_text = built
        .kinds_text
        .lines()
        .map(|l| {
            match l
                .strip_prefix("# souls-boot-activity ")
                .and_then(|p| p.split_once(' '))
            {
                Some((target, a)) => format!(
                    "# souls-boot-activity {target} {}\n",
                    renames.get(a).map_or(a, String::as_str)
                ),
                None => format!("{l}\n"),
            }
        })
        .collect();
    // #7412: a thing's kind taken at the world's revision is listed by both pins, so a creator's copy, which keys the
    // text's kind lines by this build's pins, checks a place in a thing that holds the world's pin as the world does
    // (`replica::world_model::take_revisions`). Activities have their boot lines above.
    for (ours, theirs) in renames {
        if built
            .rules
            .kinds
            .get(theirs)
            .is_some_and(|k| k.owner != "activity")
        {
            built
                .kinds_text
                .push_str(&format!("# souls-kind-taken {theirs} {ours}\n"));
        }
    }
}

/// The kinds the release added to a running world (#4954): those of its entries (an entry's kind, or its activity's,
/// `<kind>_activity`) that this build pins and the world's header does not, by any revision ([`Built::anew`]), because
/// the release's entries upgrade added the entry after the world was seeded (`entries_upgrade`). A new revision of a
/// kind the header pins is not one: [`adopt`] pairs it or leaves it unpaired on purpose (another owner, or none kept),
/// and it stays unmade here (`kind-not-in-header`, per act). The header is fixed for the world's life, so an added kind
/// is pinned the way a creator's is (#3697): by a definition in the world's history, a `souls:kind` node at the zone's
/// root naming the pin, which the engine writes at this start's first tick (`answers::Config::define`) and every copy
/// then applies things and activities of. Its rules are the entry's, which the world's entries keep.
///
/// `tree` is the world as its log leaves it. A kind it defines already (an earlier start wrote it) is not written
/// again. One whose entry the release changed since (a pin of the same plain name an earlier start defined, with no
/// other pinned here) is taken at the world's revision, as [`adopt`] takes a header's: its rules are this build's
/// definition under the world's pin, and its activity is made by that pin, so a member of one open across the restart
/// keeps its rules. A creator's definition is never taken so, nor written over: an added kind whose entry's plain name
/// (`namespace:name`) a creator's definition holds is not defined, and the start says so (`kinds.added-clash`, #6802).
/// Returns the pins to define, in pin order.
pub(crate) fn added_kinds(
    built: &mut Built,
    tree: &replica::tree::Tree,
    entries: &[(String, Json)],
) -> answers::Definitions {
    use replica::kinds::defined;
    let entry_of = |pin: &str| {
        let p = plain(pin);
        entries
            .iter()
            .find(|(k, _)| k == p || p.strip_suffix("_activity") == Some(k.as_str()))
            .map(|(k, _)| k.as_str())
    };
    // Each definition's name, and whether a start wrote it (a creator's reads as a creator's record).
    let defined: Vec<(String, bool)> = defined::nodes(tree)
        .into_iter()
        .map(|(_, n, bytes)| {
            let started = defined::stored(&n, &bytes).is_none();
            (n, started)
        })
        .collect();
    let mut renames = BTreeMap::new();
    let mut out = Vec::new();
    for ours in std::mem::take(&mut built.anew) {
        let in_header = built
            .header
            .kinds
            .iter()
            .any(|k| plain(k.as_str()) == plain(&ours));
        let Some(kind) = entry_of(&ours).filter(|_| !in_header) else {
            built.anew.push(ours);
            continue;
        };
        if defined.iter().any(|(d, _)| *d == ours) {
            continue;
        }
        // A creator's kind of the same plain name is the world's (#6802): the release's is not defined beside it, and
        // stays unmade here (`kind-not-in-header`, per act).
        if defined
            .iter()
            .any(|(d, started)| !*started && plain(d) == kind)
        {
            println!(
                "kinds.added-clash: {}: the world's creator defined it",
                plain(&ours)
            );
            built.anew.push(ours);
            continue;
        }
        let theirs: Vec<&String> = defined
            .iter()
            .filter(|(d, started)| {
                *started && plain(d) == plain(&ours) && !built.rules.kinds.contains_key(d.as_str())
            })
            .map(|(d, _)| d)
            .collect();
        if let [theirs] = theirs.as_slice()
            && let Some(kind) = built.rules.kinds.get(&ours).cloned()
        {
            built.rules.kinds.insert((*theirs).clone(), kind);
            renames.insert(ours, (*theirs).clone());
            continue;
        }
        let Some(name) = Name::new(&ours) else {
            continue;
        };
        out.push(name);
    }
    renamed(built, &renames);
    let taken: Vec<String> = renames
        .iter()
        .map(|(ours, theirs)| format!("{theirs} as {ours}"))
        .collect();
    println!(
        "kinds added since the world's header: {} to define at the first tick [{}]; {} defined already, taken at the \
         world's revision [{}]",
        out.len(),
        out.iter().map(Name::as_str).collect::<Vec<_>>().join(", "),
        taken.len(),
        taken.join(", ")
    );
    out
}

/// Exact release-marker bindings (#7848), from the entries handed to this start's Rules. A marker with no
/// admitted revision, multiple revisions, or authored bytes never borrows a plain-name entry.
fn served_kind_bindings(
    built: &Built,
    definitions: Vec<(String, bool)>,
    fresh: &[Name],
    entries: &[(String, Json)],
) -> Json {
    let mut names = BTreeMap::<String, Vec<(String, bool)>>::new();
    for (full, empty) in definitions {
        names
            .entry(plain(&full).to_owned())
            .or_default()
            .push((full, empty));
    }
    for full in fresh {
        names
            .entry(plain(full.as_str()).to_owned())
            .or_default()
            .push((full.as_str().to_owned(), true));
    }
    let bindings = names
        .into_iter()
        .filter_map(|(name, revisions)| {
            let [(full, true)] = revisions.as_slice() else {
                return None;
            };
            if !built.rules.kinds.contains_key(full) || built.anew.contains(full) {
                return None;
            }
            let mut found = entries.iter().filter(|(k, _)| k == &name);
            let (_, entry) = found.next()?;
            if found.next().is_some() {
                return None;
            }
            Some((full.clone(), entry.clone()))
        })
        .collect();
    Json::Obj(vec![
        ("format".into(), Json::Str("souls-kind-bindings/1".into())),
        ("bindings".into(), Json::Obj(bindings)),
    ])
}

/// The resting geometry a world records at start-up for a thing that has none (`Engine::resting_geometry`, #7101),
/// projected into `live`, a map copy only: the writer records these same fields before any body is admitted, and the
/// canonical starting replica, the log mark and the checkpoint selection stay as they are.
fn project_resting(built: &Built, live: &mut Replica, entries: &[(String, Json)]) -> R<()> {
    let catalog =
        worldd::engine::Physical::current(&Arc::new(Json::Obj(entries.to_vec())), live.tree());
    let mut physical_rules = built.rules.clone();
    catalog
        .install(live.tree(), &mut physical_rules)
        .map_err(refusal)?;
    let engine = worldd::engine::Engine::new(
        built.header.clone(),
        physical_rules,
        Vec::new(),
        built.root.scope(),
    )
    .with_stated(
        &catalog.entries,
        worldd::engine::Stated::for_tree(&catalog.entries, live.tree()),
    );
    let mut geometry = engine.starting_geometry(live.tree(), 0).map_err(refusal)?;
    for (offset, effect) in geometry.iter_mut().enumerate() {
        effect.envelope.sequence = live.version() + offset as u64;
    }
    let projected = replica::effects::Part::of_effects(built.header.hash().to_bytes(), geometry)
        .map_err(refusal)?;
    live.apply(&projected).map_err(refusal)
}

/// The normal restart's movement geometry follows the same validated durable canonical parts as its writer.
/// The reader's initial replica, log mark, mapping and checkpoint selection remain unchanged.
/// `classes` are the body classes whose grounds are cut with them (S12).
fn recovered_towns(
    built: &Built,
    initial: &Replica,
    records: &[Vec<u8>],
    classes: &[replica::kinds::sizes::Size],
    entries: &[(String, Json)],
) -> R<(Town, Town)> {
    let mut live = initial.frozen();
    for bytes in records {
        crate::progress();
        if !recorder::is_input(bytes) {
            let part = replica::effects::Part::read(bytes).map_err(refusal)?;
            live.apply(&part).map_err(refusal)?;
        }
    }
    project_resting(built, &mut live, entries)?;
    let doors = Doors::new(
        built.header.clone(),
        built.rules.clone(),
        live.tree().next(),
    );
    stamp("log applied");
    let towns = Town::with_planner_classes_on(
        live.tree().frozen(),
        built.ground,
        doors,
        sim::ground::START_THREADS,
        classes.iter().copied(),
    )
    .map_err(|e| format!("the recovered town: {e}"))?;
    stamp("town and planner");
    Ok(towns)
}

/// Public, data-only serving support. Only the seed's facts, flattened public entries and optional moves are
/// named; authority, creator metadata, logs and state are deliberately outside this manifest.
fn public_boot(dir: &Path, header: &replica::effects::Header) -> R<Vec<u8>> {
    boot_of(dir, &header.kinds, &entry_files(dir)?)
}

/// The files of `<dir>/entries` a manifest names: every one, each a regular JSON file, by name in order.
fn entry_files(dir: &Path) -> R<Vec<String>> {
    let mut names = Vec::new();
    if dir.join("entries").is_dir() {
        for e in std::fs::read_dir(dir.join("entries")).map_err(io(dir))? {
            let path = e.map_err(io(dir))?.path();
            let metadata = std::fs::symlink_metadata(&path).map_err(io(&path))?;
            if !metadata.is_file() || path.extension().is_none_or(|e| e != "json") {
                return Err("template-support-invalid: entries are regular JSON files".into());
            }
            let name = path
                .file_name()
                .and_then(|s| s.to_str())
                .ok_or("template-support-invalid")?;
            names.push(name.to_owned());
        }
    }
    names.sort();
    Ok(names)
}

/// [`public_boot`]'s manifest with `kinds` pinned and the entries' files `files` named, each hashed as it is now.
fn boot_of(dir: &Path, kinds: &[Name], names: &[String]) -> R<Vec<u8>> {
    let hash = |p: &Path| -> R<Value> {
        Ok(Value::Bytes(
            sha256(&std::fs::read(p).map_err(io(p))?).to_vec(),
        ))
    };
    let mut files = Vec::new();
    for name in names {
        files.push(Value::Array(vec![
            Value::Bytes(name.as_bytes().to_vec()),
            hash(&dir.join("entries").join(name))?,
        ]));
    }
    let mut values = BTreeMap::from([
        (1, Value::Bytes(b"souls/public-boot/1".to_vec())),
        (2, hash(&dir.join("facts.json"))?),
        (
            3,
            Value::Array(kinds.iter().cloned().map(Value::Text).collect()),
        ),
        (4, Value::Array(files)),
    ]);
    if dir.join("moves.json").exists() {
        values.insert(5, hash(&dir.join("moves.json"))?);
    }
    if dir.join("entry.json").exists() {
        values.insert(6, hash(&dir.join("entry.json"))?);
    }
    let bodies = dir.join("bodies.json");
    match std::fs::symlink_metadata(&bodies) {
        Ok(metadata) => {
            if !metadata.is_file() {
                return Err("template-bodies-invalid: catalogue is a regular file".into());
            }
            let bytes = std::fs::read(&bodies).map_err(io(&bodies))?;
            skills::wear::Catalogue::read(
                std::str::from_utf8(&bytes).map_err(|_| "template-bodies-invalid")?,
            )
            .map_err(|_| "template-bodies-invalid")?;
            values.insert(7, Value::Bytes(sha256(&bytes).to_vec()));
        }
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
        Err(error) => return Err(error.to_string()),
    }
    encode(&Value::Map(values)).map_err(|e| e.to_string())
}

/// The entries' files a manifest ([`boot_of`]) names, in its order.
fn boot_files(boot: &[u8]) -> Option<Vec<String>> {
    let Value::Map(m) = decode(boot).ok()?.value else {
        return None;
    };
    let Value::Array(files) = m.get(&4)? else {
        return None;
    };
    files
        .iter()
        .map(|f| match f {
            Value::Array(pair) => match pair.first()? {
                Value::Bytes(name) => String::from_utf8(name.clone()).ok(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// A fork's kinds as its start serves them (#7715): each kind its header pins that this build makes by another
/// revision (how code makes a kind from an unchanged entry changed since) is served from the fork's kept kinds text,
/// [`KEPT_KINDS`] as the fork wrote it and each start since kept it ([`kept_revisions`]), never made again by this
/// build's rules; then [`fork_support`] refuses by name a pin neither this build makes nor the fork keeps.
fn fork_kinds(dir: &Path, header: &Header, built: &mut Built) -> R<()> {
    let kept = std::fs::read_to_string(dir.join(KEPT_KINDS)).unwrap_or_default();
    let taken = kept_revisions(&kept, header, built);
    if !taken.is_empty() {
        let shown: Vec<&str> = taken.iter().map(Name::as_str).collect();
        println!(
            "kinds: {} pinned revisions served as the fork keeps them [{}]",
            taken.len(),
            shown.join(", ")
        );
    }
    let makes: Vec<Name> = built.header.kinds.iter().cloned().chain(taken).collect();
    fork_support(dir, header, &makes)
}

/// A world's kinds text (`world.kinds`): a fork's, written at the fork from its template and at each start, keeps the
/// line of each kind its header pins by that revision ([`kept_revisions`]).
const KEPT_KINDS: &str = "world.kinds";

/// The pins of `header` this build does not make that `kept` (a kinds text, one kind a line, each named on its own as
/// the import names it; a name may have two revisions) holds, by the same revision: each is served from its kept line,
/// its rules read from it (with what this build adds to a line of that name: the activities on it, a body on the
/// ground) and its line put in `built`'s kinds text in place of this build's other revision of it, so the next start
/// keeps it too and a creator's copy checks it as the world does. Returns the pins taken; a pin `kept` does not hold
/// is left to [`fork_support`]'s refusal.
fn kept_revisions(kept: &str, header: &Header, built: &mut Built) -> Vec<Name> {
    let missing: Vec<&Name> = header
        .kinds
        .iter()
        .filter(|k| !built.header.kinds.contains(k))
        .collect();
    if missing.is_empty() {
        return Vec::new();
    }
    let lines = |text: &str| -> BTreeMap<String, (String, replica::world_model::Kind)> {
        text.lines()
            .filter_map(|l| {
                let (name, kind) = parse_kinds(l).ok()?.into_iter().next()?;
                Some((name, (l.to_owned(), kind)))
            })
            .collect()
    };
    let (kept, today) = (lines(kept), lines(&built.kinds_text));
    let mut taken = Vec::new();
    let mut added = String::new();
    for pin in missing {
        let Some((line, kind)) = kept.get(pin.as_str()) else {
            continue;
        };
        let mut kind = kind.clone();
        for (made, (_, read)) in today
            .iter()
            .filter(|(k, _)| plain(k) == plain(pin.as_str()))
        {
            if let Some(now) = built.rules.kinds.get(made) {
                kind.children
                    .extend(now.children.difference(&read.children).cloned());
            }
        }
        built.rules.kinds.insert(pin.as_str().to_owned(), kind);
        added.push_str(line);
        added.push('\n');
        taken.push(pin.clone());
    }
    let replaced = |l: &str| {
        parse_kinds(l)
            .ok()
            .and_then(|k| k.into_keys().next())
            .is_some_and(|name| {
                !header.kinds.iter().any(|k| k.as_str() == name)
                    && taken.iter().any(|t| plain(t.as_str()) == plain(&name))
            })
    };
    let mut text: String = built
        .kinds_text
        .lines()
        .filter(|l| !replaced(l))
        .map(|l| format!("{l}\n"))
        .collect();
    text.push_str(&added);
    built.kinds_text = text;
    taken
}

/// A fork's support as its start reads it (#6802). Its `boot` is written once, at the fork, and never again, and so is
/// its header; the release's move may add entries beside the ones `boot` names (`entries_upgrade`), never change one.
/// The start checks:
///
/// - every entry file `boot` names is in `entries/` with the hash `boot` gives, and the facts, moves, entry point and
///   body catalogue hash as `boot` gives, under the world's own header's kinds (which `boot` pins too);
/// - each kind the world's header pins is, by its exact pin, among the kinds this build makes (`built`: from its code,
///   the facts and `entries/`);
/// - every other file in `entries/` is a `souls-entry/1` entry of a kind the header pins by no revision, nor its
///   activity (`<kind>_activity`): a kind added since, which this start defines in the world's history
///   ([`adopt`] leaves it new, [`added_kinds`] defines it).
///
/// Anything else is refused `served-fork-support-mismatch`, with what differs: a pinned entry changed or gone, the
/// header or `boot` changed, an extra file that is not an added kind's entry.
fn fork_support(dir: &Path, header: &Header, built: &[Name]) -> R<()> {
    let refused = |why: String| format!("served-fork-support-mismatch: {why}");
    let boot = std::fs::read(dir.join("boot")).map_err(io(dir))?;
    let named = boot_files(&boot).ok_or_else(|| refused("boot does not read".into()))?;
    match boot_of(dir, &header.kinds, &named) {
        Ok(b) if b == boot => {}
        Ok(_) => {
            return Err(refused(
                "boot, the world's header or a file boot names differs".into(),
            ));
        }
        Err(e) => return Err(refused(format!("a file boot names: {e}"))),
    }
    if let Some(k) = header.kinds.iter().find(|k| !built.contains(k)) {
        return Err(refused(format!(
            "the world's header pins {}, which this build does not make nor the fork's {KEPT_KINDS} keep",
            k.as_str()
        )));
    }
    let pinned = |kind: &str| {
        header.kinds.iter().any(|k| {
            let p = plain(k.as_str());
            p == kind || p.strip_suffix("_activity") == Some(kind)
        })
    };
    if dir.join("entries").is_dir() {
        for e in std::fs::read_dir(dir.join("entries")).map_err(io(dir))? {
            let path = e.map_err(io(dir))?.path();
            let name = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or_default()
                .to_owned();
            if named.contains(&name) {
                continue;
            }
            let entry = std::fs::symlink_metadata(&path)
                .ok()
                .filter(|m| m.is_file() && path.extension().is_some_and(|x| x == "json"))
                .and_then(|_| std::fs::read_to_string(&path).ok())
                .and_then(|t| json::parse(&t).ok())
                .filter(|v| v.get("format").and_then(Json::str) == Some("souls-entry/1"));
            match entry
                .as_ref()
                .and_then(|v| v.get("kind"))
                .and_then(Json::str)
            {
                None => return Err(refused(format!("entries/{name} is not an entry"))),
                Some(kind) if pinned(kind) => {
                    return Err(refused(format!(
                        "entries/{name}: the world's header pins {kind} already"
                    )));
                }
                Some(_) => {}
            }
        }
    }
    Ok(())
}

/// Checks a trusted public template's support against this build, including its authoritative sealed header. Returns
/// its pins and this build's kinds text, which makes each by that pin: the fork keeps it ([`KEPT_KINDS`], #7715).
pub(crate) fn template_pins(dir: &Path) -> R<(Vec<Name>, String)> {
    let facts = std::fs::read_to_string(dir.join("facts.json")).map_err(io(dir))?;
    let mut kinds = Vec::new();
    if dir.join("entries").is_dir() {
        entries(&dir.join("entries"), &mut kinds)?;
    }
    let built = build(&facts, &kinds)?;
    let manifest = std::fs::read(dir.join("boot")).map_err(io(dir))?;
    if manifest != public_boot(dir, &built.header)? {
        return Err(
            "template-support-mismatch: public support fingerprints or runtime pins differ".into(),
        );
    }
    let parent =
        replica::effects::Header::read(&std::fs::read(dir.join("header")).map_err(io(dir))?)
            .map_err(refusal)?;
    if parent.zone != built.header.zone || parent.kinds != built.header.kinds {
        return Err(
            "template-pins-mismatch: public boot pins differ from the sealed template".into(),
        );
    }
    Ok((parent.kinds, built.kinds_text))
}

/// A world creator's principal as `world.json` and `seed --creator` write it, `<32 hex>-<counter>` (its grant is
/// `creator-<32 hex>-<counter>`, G7b).
fn creator_of(text: &str) -> R<Id> {
    text.split_once('-')
        .and_then(|(scope, n)| {
            Id::new(
                Scope(from_hex(scope).ok()?.try_into().ok()?),
                n.parse().ok()?,
            )
        })
        .ok_or_else(|| format!("a creator is <32 hex>-<counter>, not {text}"))
}

/// The world's instance name: `<lineage hex>-<zone scope hex>-<zone counter>`, the zone being the root.
fn instance(root: Id) -> String {
    let scope = to_hex(&root.scope().0);
    format!("{scope}-{scope}-{}", root.counter())
}

/// Every `souls-entry/1` file under `dir`, by kind.
pub(crate) fn entries(dir: &Path, out: &mut Vec<(String, Json)>) -> R<()> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(io(dir))?
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            entries(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "json") {
            let text = std::fs::read_to_string(&p).map_err(io(&p))?;
            let Ok(v) = json::parse(&text) else { continue };
            if v.get("format").and_then(Json::str) != Some("souls-entry/1") {
                continue;
            }
            if let Some(kind) = v.get("kind").and_then(Json::str) {
                out.push((kind.to_owned(), v.clone()));
            }
        }
    }
    Ok(())
}

/// The code hatches' modules a world ships (#3713): every `.wasm` file in `dir`, in name order, each checked as
/// `replica::hatch` loads a module (refused by name, so a bad module stops the boot, not an act).
fn hatches(dir: &Path) -> R<Vec<Vec<u8>>> {
    let mut out = Vec::new();
    if !dir.is_dir() {
        return Ok(out);
    }
    let mut paths = Vec::new();
    wasm_files(dir, &mut paths)?;
    for p in paths {
        let bytes = std::fs::read(&p).map_err(io(&p))?;
        let mut named = vec![replica::ids::SHA2_256, 32];
        named.extend(sha256(&bytes));
        replica::hatch::Loaded::load(&bytes, &named)
            .map_err(|r| format!("{}: {}: {}", p.display(), r.name, r.detail))?;
        out.push(bytes);
    }
    println!("hatches: {} modules", out.len());
    Ok(out)
}

/// Every `.wasm` file under `dir`, sorted.
pub(crate) fn wasm_files(dir: &Path, out: &mut Vec<PathBuf>) -> R<()> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(io(dir))?
        .filter_map(|e| Some(e.ok()?.path()))
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            wasm_files(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "wasm") {
            out.push(p);
        }
    }
    Ok(())
}

fn humanoid() -> R<Family> {
    let n = |s: &str| Name::new(s).ok_or_else(|| format!("a name: {s}"));
    let leg = |s: &str| -> R<Resource> {
        Ok(Resource {
            name: n(s)?,
            class: Class::Locomotion,
            slot: None,
        })
    };
    // Two hands, each holding in its slot of the body (B4): a form's press, take or put claims one (C2).
    let hand = |s: &str, slot: u64| -> R<Resource> {
        Ok(Resource {
            name: n(s)?,
            class: Class::Manipulator,
            slot: Some(slot),
        })
    };
    Ok(Family {
        name: n("souls:humanoid")?,
        resources: vec![
            leg("souls:leg-left")?,
            leg("souls:leg-right")?,
            hand("souls:hand-left", 1)?,
            hand("souls:hand-right", 2)?,
            // The eyes and the voice B2's humanoid has (a look claims the gaze, a cheer the voice: C23).
            Resource {
                name: n("souls:eyes")?,
                class: Class::Gaze,
                slot: None,
            },
            Resource {
                name: n("souls:voice")?,
                class: Class::Voice,
                slot: None,
            },
        ],
    })
}

/// `worldd seed --facts <facts.json> --dir <new folder> [--entries <dir>] [--souls <n>] [--at <x m>,<z m>]`: a world
/// folder from a loader's facts file, with `n` Souls (default 1) on the open ground from (x, z) (default 0,0).
/// `--arrival <place>` names the place of the facts (by name or id) joining Souls arrive at ([`arrival`]).
pub fn seed(args: &[String]) -> i32 {
    match seed_in(args) {
        Ok(name) => {
            println!("seeded {name}");
            0
        }
        Err(e) => {
            eprintln!("worldd seed: {e}");
            1
        }
    }
}

fn seed_in(args: &[String]) -> R<String> {
    let (Some(facts), Some(dir)) = (arg(args, "--facts"), arg(args, "--dir")) else {
        return Err("usage: worldd seed --facts <facts.json> --dir <new folder> [--entries <dir>] [--souls <n>] \
                    [--at <x m>,<z m>] [--arrival <place>] [--creator <32 hex>-<n>] [--stock <stock.json>]"
            .into());
    };
    let dir = PathBuf::from(dir);
    if dir.join("log").exists() {
        return Err(format!("world-exists: {} has a log", dir.display()));
    }
    let souls: u64 = arg(args, "--souls").map_or(Ok(1), |n| n.parse().map_err(|_| "--souls"))?;
    let catalogue_text = arg(args, "--bodies")
        .map(|p| std::fs::read_to_string(p).map_err(io(Path::new(p))))
        .transpose()?;
    let catalogue = catalogue_text
        .as_ref()
        .map(|text| skills::wear::Catalogue::read(text))
        .transpose()?
        .unwrap_or_default();
    let body = arg(args, "--body")
        .map(|name| {
            catalogue
                .find(name)
                .map(|p| format!(r#", "{}""#, skills::wear::hex(&p.hash)))
                .ok_or("body-unknown")
        })
        .transpose()?
        .unwrap_or_default();
    let (x, z) = match arg(args, "--at") {
        Some(at) => at
            .split_once(',')
            .and_then(|(x, z)| Some((x.trim().parse::<f64>().ok()?, z.trim().parse::<f64>().ok()?)))
            .ok_or("--at <x m>,<z m>")?,
        None => (0.0, 0.0),
    };
    let text = std::fs::read_to_string(facts).map_err(io(Path::new(facts)))?;
    let mut found = Vec::new();
    if let Some(e) = arg(args, "--entries") {
        entries(Path::new(e), &mut found)?;
    }
    // C13's stand-point repair first: the header is built from the entries the folder keeps, the ones `serve` builds
    // its rules from at each start. Built before the repair, an activity's stands (G3) differed from its rules (0.132.1).
    if arg(args, "--entries").is_some() {
        for line in import_eden::clear_stand_points(&import_eden::load(&text)?, &mut found) {
            println!("stand point: {line}");
        }
    }
    // The world's stock and its libraries (#4837), kept in its folder: every start reads them.
    let stock = arg(args, "--stock")
        .map(|p| worldd::stock::Data::load(Path::new(p)))
        .transpose()?;
    let built = build_stocked(&text, &found, stock.as_ref(), true)?;
    // The place Souls arrive at (`--arrival`), checked against the facts now: a seed never names one they lack.
    let arrival_field = match arg(args, "--arrival") {
        Some(place) => {
            arrival_of(&json::parse(&text)?, place)?;
            format!(", \"arrival\": {}", Json::Str(place.clone()).to_json())
        }
        None => String::new(),
    };
    std::fs::create_dir_all(dir.join("entries")).map_err(io(&dir))?;
    std::fs::write(dir.join("facts.json"), &text).map_err(io(&dir))?;
    if let Some(stock) = &stock {
        stock.keep(&dir)?;
        println!(
            "stock: {} containers stocked, {} placed copies carry a row",
            built.stock.stocks.len(),
            built.stock.placed.len()
        );
    }
    if let Some(text) = catalogue_text {
        std::fs::write(dir.join("bodies.json"), text).map_err(io(&dir))?;
    }
    if arg(args, "--entries").is_some() {
        for (kind, v) in &found {
            let p = dir
                .join("entries")
                .join(format!("{}.json", kind.replace(':', ".")));
            std::fs::write(&p, v.to_json()).map_err(io(&p))?;
        }
        println!("entries: {}", found.len());
        // The code hatches' modules shipped beside the entries (#3713), each kept under the hash it is named by.
        let mut modules = Vec::new();
        if let Some(e) = arg(args, "--entries") {
            wasm_files(Path::new(e), &mut modules)?;
        }
        if !modules.is_empty() {
            std::fs::create_dir_all(dir.join("hatches")).map_err(io(&dir))?;
        }
        for m in &modules {
            let bytes = std::fs::read(m).map_err(io(m))?;
            let p = dir
                .join("hatches")
                .join(format!("1220{}.wasm", to_hex(&sha256(&bytes))));
            std::fs::write(&p, &bytes).map_err(io(&p))?;
        }
        println!("hatches: {}", modules.len());
        // The facts' courses kept for this build (S12), from the entries as `serve` reads them back: its first start
        // reads them instead of cutting the punts' town again.
        let mut kept = Vec::new();
        entries(&dir.join("entries"), &mut kept)?;
        courses_cached(Some(&dir.join("facts.courses")), &text, &kept)?;
    }
    // The Souls: ids of a scope of their own (not the tree's minter's), a token each.
    let name = instance(built.root);
    let mut scope = [0u8; 16];
    scope.copy_from_slice(&sha256(format!("souls/worldd-seed/souls/{name}").as_bytes())[..16]);
    let (mut rows, mut hashes, mut secrets) = (Vec::new(), String::new(), String::new());
    let mut urandom = std::fs::File::open("/dev/urandom").map_err(|e| e.to_string())?;
    for k in 0..souls {
        let counter = k + 1;
        let (xm, zm) = (
            (x * 1000.0) as i64 + k as i64 * APART_MM,
            (z * 1000.0) as i64,
        );
        rows.push(format!("[{counter}, {xm}, {zm}{body}]"));
        let mut secret = [0u8; 32];
        std::io::Read::read_exact(&mut urandom, &mut secret).map_err(|e| e.to_string())?;
        let grant = format!("soul-{}-{counter}", to_hex(&scope));
        let token = format!("{grant}.{}", to_hex(&secret));
        hashes.push_str(&format!("{grant} {}\n", to_hex(&sha256(token.as_bytes()))));
        secrets.push_str(&token);
        secrets.push('\n');
    }
    std::fs::write(dir.join("tokens"), hashes).map_err(io(&dir))?;
    let secret_path = dir.join("souls.tokens");
    std::fs::write(&secret_path, secrets).map_err(io(&secret_path))?;
    std::fs::set_permissions(&secret_path, std::fs::Permissions::from_mode(0o600))
        .map_err(io(&secret_path))?;
    // The log, its first record the import's part: the world from empty.
    let (mut log, _) =
        Log::open(FileStore::open(&dir.join("log")).map_err(refusal)?, EPOCH).map_err(refusal)?;
    let n = log.append(built.part.clone()).map_err(refusal)?;
    log.wait_durable(n + 1).map_err(refusal)?;
    drop(log.close());
    // Its header, the one the part names (K16): every start serves the world under it.
    keep_header(&dir, &built)?;
    // The world's one creator (G7b), if named: `serve` takes its edits.
    let creator = match arg(args, "--creator") {
        Some(c) => format!(", \"creator\": \"{c}\"", c = creator_of(c).map(|_| c)?),
        None => String::new(),
    };
    let meta = format!(
        "{{\"format\": \"souls/world/1\", \"name\": \"{name}\", \"souls_scope\": \"{}\", \"souls\": [{}], \
         \"entry\": [{}, {}]{creator}{arrival_field}}}\n",
        to_hex(&scope),
        rows.join(", "),
        (x * 1000.0) as i64,
        (z * 1000.0) as i64
    );
    std::fs::write(dir.join("world.json"), meta).map_err(io(&dir))?;
    if souls == 0 {
        std::fs::write(
            dir.join("entry.json"),
            format!("[{}, {}]", (x * 1000.0) as i64, (z * 1000.0) as i64),
        )
        .map_err(io(&dir))?;
        std::fs::write(dir.join("boot"), public_boot(&dir, &built.header)?).map_err(io(&dir))?;
    }
    Ok(name)
}

/// The point Souls arrive at in a world whose `world.json` names an `arrival` place (a place of its facts, by its
/// `name` or its `id`): the middle of that place's outline (or line), mm. None when the world names none, and the
/// world's `entry` stands. A named place the facts do not hold is refused by name (`seed` and `worldd arrival` refuse
/// it; a start says so and births at the entry).
fn arrival(meta: &Json, facts: &str) -> R<Option<(i64, i64)>> {
    let Some(name) = meta.get("arrival") else {
        return Ok(None);
    };
    let name = name.str().ok_or("world.json: arrival is a place's name")?;
    arrival_of(&json::parse(facts)?, name).map(Some)
}

/// The middle of the outline (or line) of the place `name` (its `name` or `id`) in `facts`, mm.
fn arrival_of(facts: &Json, name: &str) -> R<(i64, i64)> {
    let place = facts
        .get("places")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .find(|p| {
            p.get("name").and_then(Json::str) == Some(name)
                || p.get("id").and_then(Json::str) == Some(name)
        })
        .ok_or_else(|| format!("arrival-unknown: the facts name no place {name:?}"))?;
    let points: Vec<(i64, i64)> = place
        .get("polygon")
        .or_else(|| place.get("line"))
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .filter_map(|p| match p.arr()? {
            [Json::Int(x), Json::Int(z), ..] => {
                Some((i64::try_from(*x).ok()?, i64::try_from(*z).ok()?))
            }
            _ => None,
        })
        .collect();
    let (Some(x0), Some(x1), Some(z0), Some(z1)) = (
        points.iter().map(|p| p.0).min(),
        points.iter().map(|p| p.0).max(),
        points.iter().map(|p| p.1).min(),
        points.iter().map(|p| p.1).max(),
    ) else {
        return Err(format!("arrival-unknown: place {name:?} has no outline"));
    };
    Ok(((x0 + x1) / 2, (z0 + z1) / 2))
}

/// `worldd arrival --dir <world folder> --place <place>`: the world's Souls arrive at `<place>` (a place of its facts, by
/// name or id) from its next start: `world.json`'s `arrival` set, the place checked against its facts first. Prints
/// the point, metres. `--clear` removes it, and Souls arrive at the world's `entry` again.
pub fn set_arrival(args: &[String]) -> i32 {
    match set_arrival_in(args) {
        Ok(line) => {
            println!("{line}");
            0
        }
        Err(e) => {
            eprintln!("worldd arrival: {e}");
            1
        }
    }
}

/// What `worldd arrival` says of the creator's own arrival (#5006): this file's is overridden while the creator names one.
const CREATOR_FIRST: &str = "; while the world's creator names a place (`souls-god arrival`), Souls arrive there \
                             instead, and the world's start says so";

fn set_arrival_in(args: &[String]) -> R<String> {
    let usage = "usage: worldd arrival --dir <world folder> (--place <place> | --clear)";
    let dir = PathBuf::from(arg(args, "--dir").ok_or(usage)?);
    let place = arg(args, "--place").cloned();
    let clear = args.iter().any(|a| a == "--clear");
    if place.is_some() == clear {
        return Err(usage.into());
    }
    let meta_path = dir.join("world.json");
    let parsed = json::parse(&std::fs::read_to_string(&meta_path).map_err(io(&meta_path))?)?;
    let Json::Obj(mut meta) = parsed else {
        return Err("world.json is not souls/world/1".into());
    };
    if !meta
        .iter()
        .any(|(k, v)| k == "format" && v.str() == Some("souls/world/1"))
    {
        return Err("world.json is not souls/world/1".into());
    }
    meta.retain(|(k, _)| k != "arrival");
    let line = match place {
        Some(place) => {
            let facts = dir.join("facts.json");
            let (x, z) = arrival_of(
                &json::parse(&std::fs::read_to_string(&facts).map_err(io(&facts))?)?,
                &place,
            )?;
            let line = format!(
                "arrival: {place} at {:.3},{:.3} m, from the next start{CREATOR_FIRST}",
                x as f64 / 1000.0,
                z as f64 / 1000.0
            );
            meta.push(("arrival".into(), Json::Str(place)));
            line
        }
        None => format!(
            "arrival: cleared; Souls arrive at the entry from the next start{CREATOR_FIRST}"
        ),
    };
    view_out::write_whole(
        &meta_path,
        format!("{}\n", Json::Obj(meta).to_json()).as_bytes(),
    )
    .map_err(refusal)?;
    Ok(line)
}

/// The Souls `world.json` names: (body, x mm, z mm).
fn souls(meta: &Json) -> R<Vec<(Id, i64, i64)>> {
    let scope: [u8; 16] = meta
        .get("souls_scope")
        .and_then(Json::str)
        .and_then(|h| from_hex(h).ok()?.try_into().ok())
        .ok_or("world.json: souls_scope")?;
    let int = |v: &Json| match v {
        Json::Int(n) => i64::try_from(*n).ok(),
        _ => None,
    };
    meta.get("souls")
        .and_then(Json::arr)
        .unwrap_or(&[])
        .iter()
        .map(|row| {
            let r = row.arr().unwrap_or(&[]);
            match (
                r.first().and_then(int),
                r.get(1).and_then(int),
                r.get(2).and_then(int),
            ) {
                (Some(c), Some(x), Some(z)) => Ok((
                    Id::new(Scope(scope), c as u64).ok_or("world.json: a soul's counter")?,
                    x,
                    z,
                )),
                _ => Err("world.json: a soul is [counter, x mm, z mm]".to_owned()),
            }
        })
        .collect()
}

/// Original B15 birth choice reader: only admitted exact hashes enter the canonical body.
fn born(
    meta: &Json,
    catalogue: &skills::wear::Catalogue,
) -> R<std::collections::BTreeMap<Id, [u8; 32]>> {
    let ids = souls(meta)?;
    let rows = meta.get("souls").and_then(Json::arr).unwrap_or(&[]);
    let mut out = std::collections::BTreeMap::new();
    for ((id, _, _), row) in ids.iter().zip(rows) {
        if let Some(value) = row.arr().and_then(|r| r.get(3)) {
            let preset = value
                .str()
                .and_then(|s| catalogue.find(s))
                .ok_or("body-unknown")?;
            out.insert(*id, preset.hash);
        }
    }
    Ok(out)
}

/// Fixed private migration support. It can choose only an already admitted birth, never mutate a live body. A row
/// with no body may carry `look`, a humanoid look's params as JSON text (#3998's, at most `skills::wear::LOOK_MOST`
/// bytes, one object): the body is born wearing it, as if its Soul's first act had been `life:look` (old Eden's
/// residents, each made in today's editor).
fn imported_births(
    dir: &Path,
    header: &replica::effects::Header,
    catalogue: &skills::wear::Catalogue,
    born: &mut BTreeMap<Id, [u8; 32]>,
    looks: &mut BTreeMap<Id, Vec<u8>>,
) -> R<()> {
    let path = dir.join("births.json");
    let metadata = match std::fs::symlink_metadata(&path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        Err(_) => return Err("body-births-unavailable".into()),
    };
    let bad = "body-births-invalid";
    if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
        return Err(bad.into());
    }
    let bytes = std::fs::read(&path).map_err(|_| bad)?;
    let value = json::parse(std::str::from_utf8(&bytes).map_err(|_| bad)?)?;
    let fields = value.obj().ok_or(bad)?;
    if fields.len() != 6
        || fields.iter().any(|(k, _)| {
            ![
                "format",
                "world",
                "lineage",
                "zone",
                "catalogueHash",
                "births",
            ]
            .contains(&k.as_str())
        })
    {
        return Err(bad.into());
    }
    if value.get("format").and_then(Json::str) != Some("souls-births/1")
        || value
            .get("world")
            .and_then(Json::str)
            .is_none_or(str::is_empty)
        || value.get("lineage").and_then(Json::str) != Some(to_hex(&header.lineage.0).as_str())
        || value.get("zone").and_then(Json::str)
            != Some(directoryd::accounts::principal_text(header.zone).as_str())
    {
        return Err("body-births-world".into());
    }
    let source = dir.join("bodies.json");
    let metadata = std::fs::symlink_metadata(&source).map_err(|_| bad)?;
    if !metadata.is_file() || metadata.len() > 4 * 1024 * 1024 {
        return Err(bad.into());
    }
    let source = std::fs::read(&source).map_err(|_| bad)?;
    if value.get("catalogueHash").and_then(Json::str) != Some(to_hex(&sha256(&source)).as_str()) {
        return Err("body-births-catalogue".into());
    }
    let rows = value.get("births").and_then(Json::arr).ok_or(bad)?;
    if rows.len() > 65_536 {
        return Err(bad.into());
    }
    let mut seen = BTreeMap::new();
    let mut new_looks = BTreeMap::new();
    for row in rows {
        let fields = row.obj().ok_or(bad)?;
        if !(3..=4).contains(&fields.len())
            || fields
                .iter()
                .any(|(k, _)| !["soul", "entry", "asked", "body", "look"].contains(&k.as_str()))
        {
            return Err(bad.into());
        }
        let soul = row
            .get("soul")
            .and_then(Json::str)
            .and_then(directoryd::accounts::principal_from_text)
            .ok_or(bad)?;
        if row.get("entry").and_then(Json::str) != value.get("zone").and_then(Json::str)
            || row.get("asked") != Some(&Json::Int(0))
        {
            return Err(bad.into());
        }
        let choice = match row.get("body") {
            None => None,
            Some(Json::Str(text)) => Some(
                catalogue
                    .find(text)
                    .filter(|p| skills::wear::hex(&p.hash) == *text)
                    .ok_or("body-births-unknown")?
                    .hash,
            ),
            Some(_) => return Err("body-births-unknown".into()),
        };
        let look = match row.get("look") {
            None => None,
            Some(Json::Str(text))
                if choice.is_none()
                    && text.len() <= skills::wear::LOOK_MOST
                    && json::parse(text).is_ok_and(|v| v.obj().is_some()) =>
            {
                Some(text.as_bytes().to_vec())
            }
            Some(_) => return Err("body-births-look".into()),
        };
        if let Some(look) = look {
            new_looks.insert(soul, look);
        }
        if seen.insert(soul, choice).is_some() {
            return Err("body-births-duplicate".into());
        }
        if let Some(held) = born.get(&soul)
            && Some(*held) != choice
        {
            return Err("body-births-contradictory".into());
        }
    }
    for (soul, hash) in seen {
        if let Some(hash) = hash {
            born.insert(soul, hash);
        }
    }
    looks.extend(new_looks);
    Ok(())
}

/// The world's bodies: none on a first start (each Soul's is born when it first acts, C3); on a restart, each body
/// where the log last had it. The planner keeps its own town and all declared seats are registered. `entry` is where
/// the world's Souls are born on its ground: a restart's last resort for a body it cannot place on its own ground.
#[allow(clippy::too_many_arguments)]
fn bodies(
    town: Town,
    planner: Town,
    ground: Id,
    entry: Vec3,
    placed: &Placed,
    places: Vec<PlaceAt>,
    runs: Vec<(Id, sim::courses::rides::SeatRun)>,
    builds: &std::collections::BTreeMap<Id, replica::kinds::sizes::Build>,
) -> Result<Bodies, Refusal> {
    let family = humanoid().map_err(|e| Refusal {
        name: "family",
        detail: e,
    })?;
    // Each recorded body is placed on its own, so one never stops the others starting (a local failure never stops
    // unrelated actors), and always at a point it may stand on: where the log had it; off its floor, by the restart
    // rule (`Bodies::add_body_at_built`, E11d); a body that cannot be placed on its own ground at all (its floor or seat
    // gone) at the world's entry (`Bodies::add_body_at_entry`), named. Only a body with no recorded build is left out.
    let mut at = Vec::new();
    let mut lost = Vec::new();
    for (id, (pose, _)) in placed {
        match recorded_body(&town, &places, *id, pose, builds) {
            Ok(one) => at.push(one),
            Err(r) => {
                eprintln!(
                    "worldd: {} cannot be placed where the log had it: {}",
                    replica::world_model::show(*id),
                    refusal(r)
                );
                lost.push((*id, *pose));
            }
        }
    }
    // The things on a course (today's punts, #3603): their seats are boarded and left only at their home stop.
    let mut moving = Vec::new();
    if let Some(gh) = town.tree.handle(ground) {
        for &c in town.tree.children(gh).unwrap_or(&[]) {
            if let Some(n) = town.tree.node(c)
                && let Some(course) = n
                    .fields()
                    .get(&replica::schedule::F_COURSE)
                    .and_then(replica::schedule::course::Course::read)
            {
                moving.push((n.id(), course));
            }
        }
    }
    let owns: Vec<(Id, sim::slots::Footprint)> = places
        .iter()
        .map(|p| (p.thing, p.floor))
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .map(|(thing, floor)| (thing, worldd::places::footprint(&town.tree, thing, floor)))
        .collect();
    let mut b = Bodies::with_planner(town, planner, 50_000)?;
    for s in places {
        b.add_place(s)?;
    }
    for (thing, own) in owns {
        b.slots.footprint(thing, own);
    }
    for (thing, course) in moving {
        let home = course.stations.first().map_or(Vec3::ZERO, |s| s.at);
        b.slots.moving(thing, &course, home)?;
    }
    // The seats that move with their cabins (N14): boarded and left only where they stand at a stop.
    for (thing, r) in runs {
        b.slots.trip_ends(thing, r.ends.clone());
        if let Err(e) = b.slots.run(thing, r.slot, &r.course, r.stops, &r.own) {
            eprintln!("worldd: a ride's slot run did not load: {}", refusal(e));
        }
    }

    for (a, build) in at {
        let id = a.id;
        if let Err(r) = b.add_body_at_built(family.clone(), a, placed, build) {
            eprintln!(
                "worldd: {} cannot be added where the log had it: {}",
                replica::world_model::show(id),
                refusal(r)
            );
            if let Some((pose, _)) = placed.get(&id) {
                lost.push((id, *pose));
            }
        }
    }
    for (id, pose) in lost {
        let placed_at = match builds.get(&id) {
            Some(&build) => b.add_body_at_entry(family.clone(), id, build, entry, &pose),
            None => Err(Refusal {
                name: "body-unknown",
                detail: "recorded build missing".into(),
            }),
        };
        match placed_at {
            Ok(()) => eprintln!(
                "worldd: {} placed at the world's entry (resume-entry)",
                replica::world_model::show(id)
            ),
            Err(r) => eprintln!(
                "worldd: {} was not placed again, left out: {}",
                replica::world_model::show(id),
                refusal(r)
            ),
        }
    }
    Ok(b)
}

/// One recorded body placed again for [`bodies`]: on its recorded ground, or by its seat's stand point when it sat,
/// with its build. A body killed off its floor (mid-climb out of a seat, E11d) is placed where it was
/// (`sim::slots::placed_off`); `Bodies::add_body_at_built` resumes it.
fn recorded_body(
    town: &Town,
    places: &[PlaceAt],
    id: Id,
    pose: &replica::pose::Pose,
    builds: &std::collections::BTreeMap<Id, replica::kinds::sizes::Build>,
) -> Result<(sim::mover::Body, replica::kinds::sizes::Build), Refusal> {
    let build = builds.get(&id).copied().ok_or_else(|| Refusal {
        name: "body-unknown",
        detail: "recorded build missing".into(),
    })?;
    let (node, point, facing) = match pose.support {
        replica::pose::Support::Surface { surface, .. } => {
            (surface, pose.position, pose.orientation)
        }
        replica::pose::Support::Slot => {
            let site = places
                .iter()
                .find(|p| {
                    p.thing == pose.frame.node && pose.frame.slot.is_none_or(|s| s == p.place.slot)
                })
                .ok_or_else(|| Refusal {
                    name: "place-unknown",
                    detail: "recorded support unavailable".into(),
                })?;
            (site.floor, site.stand()?, site.facing)
        }
        replica::pose::Support::Volume { .. }
        | replica::pose::Support::Track
        | replica::pose::Support::None => {
            return Err(Refusal {
                name: "recorded-body-support",
                detail: "unsupported native body support".into(),
            });
        }
    };
    let surfaces = town.surfaces_for(build.size).ok_or_else(|| Refusal {
        name: "body-class-unprepared",
        detail: "recorded body".into(),
    })?;
    let surface = surfaces.get(&node).ok_or_else(|| Refusal {
        name: "no-surface",
        detail: "recorded ground".into(),
    })?;
    let frame = Frame { node, slot: None };
    // A body that sat stands at its seat's stand point until its seat is held again, or for good when the seat is gone
    // or taken: at a point it may stand on.
    let moved = if pose.support == replica::pose::Support::Slot {
        worldd::bodies::legal_near(town, surface, id, frame, point, facing, build)?
    } else {
        sim::slots::placed_off(surface, id, frame, point, facing, build)?
    };
    Ok((moved, build))
}

/// The world's store; its reads at the start are made [`patiently`] (#1960), and its own objects are under the store
/// generation its folder names (#4954, [`placed`]).
type Bucket = Shared<Patient<Generation<supervisor::bucket::Bucket>>>;

/// The world by its name, and the store generation its folder names (`generation`, #4954): a rebuilt world's own
/// objects are under `g/<label>/` in the store, so it starts on an empty place and nothing of the old world's moves. A
/// `generation` file that cannot be read refuses the start: a world never ships to a place it did not name.
fn placed(name: &str, dir: &Path) -> R<(supervisor::World, Option<String>)> {
    Ok((
        supervisor::World::parse(name)?,
        supervisor::generation(dir)?,
    ))
}

/// Public navigation only: the same restored header/root as the live writer, beside the history export.
fn public_history_live(dir: &Path, name: &str, header: &Header, key: &Key) -> R<()> {
    if name.is_empty()
        || name == "."
        || name == ".."
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        || key.node != header.zone
        || key.level != Level::Full
        || key.audience != Audience::Everyone
    {
        return Err("history-live-invalid".into());
    }
    let history = dir.join("history");
    match std::fs::symlink_metadata(&history) {
        Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
        Ok(_) => return Err("history-live-export".into()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&history).map_err(|_| "history-live-export")?;
        }
        Err(_) => return Err("history-live-export".into()),
    }
    for path in [history.join("live"), history.join("live.tmp")] {
        match std::fs::symlink_metadata(path) {
            Ok(m) if m.is_file() && !m.file_type().is_symlink() => {}
            Ok(_) => return Err("history-live-export".into()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => return Err("history-live-export".into()),
        }
    }
    let bytes = format!(
        "{{\"format\":\"souls/history-live/1\",\"world\":\"{name}\",\"lineage\":\"{}\",\"stream\":\"../views/{}/\"}}\n",
        to_hex(&header.lineage.0),
        stream::dir(header, key)
    );
    view_out::write_whole(&history.join("live"), bytes.as_bytes())
        .map_err(|_| "history-live-export".to_owned())
}

/// How often a running world's open event index is written, at most (R16b): a question sees acts this old.
const VIEWS_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// Exact public keys only: private archive/source/checkpoint objects never enter the export tree.
fn history_public_key(key: &str) -> bool {
    let number = |s: &str| {
        !s.is_empty()
            && s.strip_prefix('-')
                .unwrap_or(s)
                .bytes()
                .all(|c| c.is_ascii_digit())
            && s.parse::<i64>().is_ok()
    };
    let hash = |s: &str| {
        s.len() == 64
            && s.bytes()
                .all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase())
    };
    let p: Vec<_> = key.split('/').collect();
    match p.as_slice() {
        ["header"] => true,
        ["bundles", day, "index"] => number(day),
        ["bundles", day, name] => {
            number(day)
                && (number(name)
                    || name
                        .rsplit_once('-')
                        .is_some_and(|(start, digest)| number(start) && hash(digest)))
        }
        ["history", "everyone", "events", day] => number(day),
        ["history", "everyone", "events", day, hour] => {
            number(day) && hour.parse::<u8>().is_ok_and(|h| h < 24)
        }
        ["history", "everyone", "counts", "day" | "year", value] => number(value),
        _ => false,
    }
}
fn history_mutable_key(key: &str) -> bool {
    history_public_key(key)
        && key != "header"
        && (!key.starts_with("bundles/")
            || key.ends_with("/index")
            || key
                .rsplit('/')
                .next()
                .is_some_and(|n| n.parse::<i64>().is_ok()))
}
/// The first word of [`Pending`]'s first line while the file lists every key whose public copy may differ from the
/// store's; the line goes on with the starts since the last whole copy and that copy's time (Unix seconds). A file
/// without it, or none, is no such list: the next start copies every public key, as every start did before #5485.
const PENDING_FORMAT: &str = "souls/history-pending/2";
/// How many bytes [`Pending`]'s file grows by its appends before it is written again with only what is still pending:
/// about 250 keys, so a start reads at most that many placed keys again (a few views' writes a minute; one more whole
/// write of a small file each few minutes).
const PENDING_MOST: u64 = 16 << 10;
/// Every this many starts, and once the last whole copy is [`PENDING_AGE_S`] old, a start copies every public key
/// again: it heals what no list can show (an export file changed by hand, an older worldd killed between a store write
/// and its copy) at a sixteenth of the old cost.
const PENDING_STARTS: u64 = 16;
const PENDING_AGE_S: u64 = 7 * 24 * 3600;

/// Wall time in Unix seconds, for [`Pending`]'s age only (operations: never on a tick).
#[allow(clippy::disallowed_methods)]
fn unix_s() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The public keys whose copy in the export directory may differ from the store's (#5485), in a file beside it
/// (`history.pending`). A key is added, and synced, before its store write, and stays while its copy is not placed. A
/// start reads the file before it writes anything, then copies from the store only the keys it lists and the ones
/// missing from the export directory ([`Again::restore_public`]), not the whole public history: a world killed (or a
/// machine cut off) between a store write and its copy has that key listed, and so has one whose copy failed. A file
/// that is not a complete list (none yet, or a write of it that failed) has the start copy every key, and so has every
/// [`PENDING_STARTS`]th start and one a week after the last whole copy; the list is complete again from that start on.
/// One archiver thread writes it at a time ([`Again`]): a key's line, store write and copy never interleave with
/// another's.
struct Pending {
    path: PathBuf,
    state: std::sync::Mutex<PendingState>,
}
struct PendingState {
    /// Starts since the last whole copy, this one counted, and that copy's time (Unix seconds): the first line's.
    starts: u64,
    since: u64,
    /// The thread that writes the list (debug builds check that it is one).
    #[cfg(debug_assertions)]
    writer: Option<std::thread::ThreadId>,
    /// The keys the last run left pending, kept until this start has copied them; `None` when its file was not a
    /// complete list.
    before: Option<std::collections::BTreeSet<String>>,
    /// Whether this start's copy has run: from then on the file is a complete list.
    restored: bool,
    /// The keys whose copy is not placed in this run: from the line written before the store write until the newest
    /// copy is placed, and kept when the store write or copy failed.
    failed: std::collections::BTreeSet<String>,
    /// Bytes appended since the file was last written whole.
    appended: u64,
    /// An append or a whole write failed: the file is not a complete list until it is next written whole.
    lost: bool,
    /// #8031: each pending key's newest write, numbered from `writes`; a copy takes its key off the list only when it
    /// is that write's (a copy of older bytes placed while newer ones are being stored leaves it on).
    newest: std::collections::BTreeMap<String, u64>,
    writes: u64,
}
impl Pending {
    fn open(path: PathBuf) -> Pending {
        Self::opened(path, unix_s())
    }
    /// [`Pending::open`] at Unix second `now`.
    fn opened(path: PathBuf, now: u64) -> Pending {
        let listed = std::fs::read_to_string(&path).ok().and_then(|text| {
            let mut lines = text.lines();
            let mut first = lines.next()?.split(' ');
            if first.next() != Some(PENDING_FORMAT) {
                return None;
            }
            let starts = first.next()?.parse::<u64>().ok()?;
            let since = first.next()?.parse::<u64>().ok()?;
            let keys = lines.filter(|l| !l.is_empty()).map(str::to_owned).collect();
            Some((starts + 1, since, keys))
        });
        // A list that is not complete, or one due a whole copy, copies every key; the count starts again after it.
        let (starts, since, before) = match listed {
            Some((starts, since, keys))
                if starts < PENDING_STARTS && now.saturating_sub(since) < PENDING_AGE_S =>
            {
                (starts, since, Some(keys))
            }
            _ => (0, now, None),
        };
        Pending {
            path,
            state: std::sync::Mutex::new(PendingState {
                starts,
                since,
                #[cfg(debug_assertions)]
                writer: None,
                before,
                restored: false,
                failed: std::collections::BTreeSet::new(),
                appended: 0,
                lost: false,
                newest: std::collections::BTreeMap::new(),
                writes: 0,
            }),
        }
    }
    fn lock(&self) -> std::sync::MutexGuard<'_, PendingState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// What is pending, the last run's and this one's failures, or `None` when every key is to be copied.
    fn before(&self) -> Option<std::collections::BTreeSet<String>> {
        let s = self.lock();
        let last = if s.restored {
            Some(std::collections::BTreeSet::new())
        } else {
            s.before.clone()
        };
        last.map(|mut keys| {
            keys.extend(s.failed.iter().cloned());
            keys
        })
    }
    /// Before the store write of public `key`: its line appended and synced, so no power cut leaves the store holding
    /// bytes the list does not name.
    fn begin(&self, key: &str) -> u64 {
        let mut s = self.lock();
        #[cfg(debug_assertions)]
        {
            let here = std::thread::current().id();
            debug_assert_eq!(
                *s.writer.get_or_insert(here),
                here,
                "one archiver thread writes history.pending"
            );
        }
        // Pending in memory too until its newest copy is placed (#8031): a whole write of the file by another key's
        // `placed`, on the copier's thread, keeps this key's line while its store write and copy are under way.
        s.failed.insert(key.to_owned());
        s.writes += 1;
        let write = s.writes;
        s.newest.insert(key.to_owned(), write);
        let line = format!("{key}\n");
        let appended = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut f| {
                f.write_all(line.as_bytes())?;
                f.sync_data()
            });
        match appended {
            Ok(()) => s.appended += line.len() as u64,
            // Kept in memory and the file written whole with it, before its store write.
            Err(_) => self.rewrite(&mut s),
        }
        write
    }
    /// The number of `key`'s newest write in this run ([`Pending::begin`]), 0 if none is pending.
    fn newest(&self, key: &str) -> u64 {
        self.lock().newest.get(key).copied().unwrap_or(0)
    }
    /// `key`'s store write or copy failed: it stays pending.
    fn failed(&self, key: &str) {
        self.lock().failed.insert(key.to_owned());
    }
    /// `key`'s copy of its write `write` is placed: off the list unless a newer write of it has begun. Every other key
    /// between its line and its copy is in `failed`, so the file may be written whole here. A key with no write in
    /// flight is taken off whatever `write` its copy names (#8488): a start's copy hands the write number it read, and
    /// the copier may have placed that write meanwhile and forgotten it; the store's bytes are then the ones placed.
    fn placed(&self, key: &str, write: u64) {
        let mut s = self.lock();
        if s.newest.get(key).is_none_or(|&newest| newest == write) {
            s.failed.remove(key);
            s.newest.remove(key);
        }
        if s.lost || s.appended > PENDING_MOST {
            self.rewrite(&mut s);
        }
    }
    /// The start's copy is done: what the last run left is placed.
    fn restored(&self) {
        let mut s = self.lock();
        s.restored = true;
        s.before = None;
        self.rewrite(&mut s);
    }
    /// The file written whole with what is still pending (every such key is in memory too), its first line only once
    /// it is a complete list. A whole write that fails takes the file away (best effort): an append after that starts
    /// a file with no first line, so no list that misses a key is ever taken as complete.
    fn rewrite(&self, s: &mut PendingState) {
        let mut text = String::new();
        if s.restored || s.before.is_some() {
            text.push_str(&format!("{PENDING_FORMAT} {} {}\n", s.starts, s.since));
        }
        for key in s.before.iter().flatten().chain(&s.failed) {
            text.push_str(key);
            text.push('\n');
        }
        match view_out::write_whole(&self.path, text.as_bytes()) {
            Ok(()) => (s.appended, s.lost) = (0, false),
            Err(_) => {
                let _ = std::fs::remove_file(&self.path);
                s.lost = true;
            }
        }
    }
}

/// The archiver's store: each public key's write mirrored into the export directory. Its clones share one [`Pending`]
/// list, which one archiver thread writes at a time (the archive's open, then its loop, on the thread [`archiving`]
/// starts): a key's line and its store write never interleave with another key's. Debug builds check it. A served
/// world's copies are placed on their own thread ([`Again::copying`]); a key stays listed until its newest copy is.
#[derive(Clone)]
struct Again {
    store: Under<Bucket>,
    public: PathBuf,
    header: Vec<u8>,
    /// The keys a start copies again ([`Pending`]), in `<public>.pending`.
    pending: Arc<Pending>,
    /// The thread that places the copies, once [`Again::copying`]; else each is placed in its write.
    copier: Option<Arc<Copier>>,
}
impl Again {
    fn new(store: Under<Bucket>, public: PathBuf, header: Vec<u8>) -> Again {
        let mut name = public.file_name().unwrap_or_default().to_owned();
        name.push(".pending");
        let pending = Arc::new(Pending::open(public.with_file_name(name)));
        Again {
            store,
            public,
            header,
            pending,
            copier: None,
        }
    }
    /// #8031: the public copies placed on a thread of their own ([`Copier`]), so the archiver's next store write never
    /// waits for the last one's copy (one concern, one thread: `docs/architecture/scaling.md`). Under a busy disk a
    /// copy's sync took up to 35 s, and the page's event index fell a minute behind the store's. A thread that cannot
    /// be started leaves each copy placed in its write, as before.
    fn copying(mut self) -> Again {
        let copier = Arc::new(Copier::default());
        let (placer, c) = (self.clone(), Arc::clone(&copier));
        let started = std::thread::Builder::new()
            .name("history-copies".into())
            .spawn(move || placer.copies(&c));
        if started.is_ok() {
            self.copier = Some(copier);
        }
        self
    }
    /// The copier's thread: each waiting key's newest bytes placed, oldest key first, for as long as the world runs.
    fn copies(&self, c: &Copier) {
        let mut w = c.lock();
        loop {
            let Some(key) = w.order.pop_front() else {
                w = c.ready.wait(w).unwrap_or_else(|e| e.into_inner());
                continue;
            };
            let Some((write, bytes)) = w.bytes.remove(&key) else {
                continue;
            };
            w.held -= bytes.len() as u64;
            measures::HISTORY_COPIES.waiting(w.order.len() as u64, w.held);
            drop(w);
            let placed = self.place(&key, &bytes);
            w = c.lock();
            self.settled(&key, write, placed);
        }
    }
    /// The public copy of `key`: its bytes checked ([`Again::check`]), then placed ([`Again::place`]), either refusal
    /// returned (the tests' strict form of [`Again::mirrored`]).
    #[cfg(test)]
    fn mirror(&self, key: &str, bytes: &[u8]) -> Result<(), Refusal> {
        if !history_public_key(key) {
            return Ok(());
        }
        self.check(key, bytes)?;
        self.place(key, bytes)
    }
    /// A public key's bytes are what they say they are. A refusal here is a corrupt archive, and ends the start.
    fn check(&self, key: &str, bytes: &[u8]) -> Result<(), Refusal> {
        let fail = |detail: &str| Refusal {
            name: "history-export",
            detail: detail.into(),
        };
        let parts: Vec<_> = key.split('/').collect();
        match parts.as_slice() {
            ["header"] => {
                Header::read(bytes)?;
                if bytes != self.header {
                    return Err(fail("header differs"));
                }
            }
            ["bundles", day, "index"] => {
                let index = replica::history::DayIndex::read(bytes)?;
                if day.parse::<i64>() != Ok(index.day)
                    || index.bundles.iter().any(|(_, key, _)| {
                        !history_public_key(key)
                            || !key.starts_with("bundles/")
                            || key.ends_with("/index")
                    })
                {
                    return Err(fail("invalid public index"));
                }
            }
            ["bundles", day, name] => {
                let body = archive::bundle_body(bytes)?;
                let bundle = replica::history::Bundle::read(&body)?;
                if bundle.header != Header::read(&self.header)?.hash().to_bytes()
                    || day.parse::<i64>() != Ok(replica::history::day_of(bundle.start))
                {
                    return Err(fail("bundle day differs"));
                }
                if let Some((_, digest)) = name.rsplit_once('-')
                    && digest.len() == 64
                    && to_hex(&bundle.hash()) != digest
                {
                    return Err(fail("bundle hash differs"));
                }
            }
            ["history", "everyone", "events", ..] => {
                replica::history::events::EventIndex::read(bytes)?;
            }
            ["history", "everyone", "counts", ..] => {
                replica::history::events::Counts::read(bytes)?;
            }
            _ => return Err(fail("public key refused")),
        }
        Ok(())
    }
    /// Where the public copy of `key` sits in the export directory: at its key, except a day's event index once an
    /// hour of that day has an object of its own (V4, an hour of [`replica::history::events::SPLIT`] events or more).
    /// The day's key then names the directory of its hours, so its index sits in it as [`EVENTS_DAY_FILE`] (no hour's
    /// name), and the viewers' origin serves it at the day's URL (`v2/tools/origin/origin.mjs`).
    fn public_path(&self, key: &str) -> PathBuf {
        let path = self.public.join(key);
        if is_events_day(key) && std::fs::symlink_metadata(&path).is_ok_and(|m| m.is_dir()) {
            path.join(EVENTS_DAY_FILE)
        } else {
            path
        }
    }
    /// Writes the checked `bytes` of `key` into the export directory: no symlink followed, an immutable copy never
    /// changed. A refusal here is the mirror's alone; the store holds the key.
    fn place(&self, key: &str, bytes: &[u8]) -> Result<(), Refusal> {
        let fail = |detail: &str| Refusal {
            name: "history-export",
            detail: detail.into(),
        };
        let parts: Vec<_> = key.split('/').collect();
        let mut path = self.public.clone();
        // The export directory itself, then each directory of the key.
        for at in 0..parts.len() {
            if at > 0 {
                path.push(parts[at - 1]);
            }
            match std::fs::symlink_metadata(&path) {
                Ok(m) if m.is_dir() && !m.file_type().is_symlink() => {}
                // The first hour of a day split off after the day's index was placed: the index moves into the day's
                // directory, beside its hours.
                Ok(m)
                    if at > 0
                        && m.is_file()
                        && !m.file_type().is_symlink()
                        && is_events_day(&parts[..at].join("/")) =>
                {
                    let aside = path.with_extension("tmp");
                    std::fs::rename(&path, &aside)
                        .and_then(|()| std::fs::create_dir(&path))
                        .and_then(|()| std::fs::rename(&aside, path.join(EVENTS_DAY_FILE)))
                        .map_err(|_| fail("cannot move the day index beside its hours"))?;
                }
                Ok(_) => return Err(fail("directory symlink or type mismatch")),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => std::fs::create_dir(&path)
                    .map_err(|_| fail("cannot create export directory"))?,
                Err(_) => return Err(fail("cannot inspect export directory")),
            }
        }
        let path = self.public_path(key);
        if let Ok(metadata) = std::fs::symlink_metadata(&path) {
            if metadata.file_type().is_symlink() || !metadata.is_file() {
                return Err(fail("file symlink or type mismatch"));
            }
            if !history_mutable_key(key) {
                return if std::fs::read(&path)
                    .map_err(|_| fail("cannot inspect immutable export"))?
                    == bytes
                {
                    Ok(())
                } else {
                    Err(fail("immutable public bytes differ"))
                };
            }
        }
        view_out::write_whole(&path, bytes)
    }
    /// The store's public keys copied into the export directory at the start (#5485): the keys the last run left
    /// pending ([`Pending`]) and those the directory lacks, each read and checked; every key when the last run's list
    /// is not complete. A key already in the directory and not pending is not read: the start reads and writes what
    /// the last run left undone, not the whole public history. Called on the archiver's thread only: its read of the
    /// pending list, then its hand of each key on, is safe only where no other thread writes that list.
    fn restore_public(&self) -> Result<(), Refusal> {
        let before = self.pending.before();
        for key in self.store.list("")? {
            if !history_public_key(&key) {
                continue;
            }
            if let Some(pending) = &before
                && !pending.contains(&key)
                && std::fs::symlink_metadata(self.public_path(&key)).is_ok_and(|m| m.is_file())
            {
                continue;
            }
            let object = self.store.get(&key)?.ok_or_else(|| Refusal {
                name: "history-export",
                detail: "public object disappeared".into(),
            })?;
            self.mirrored(&key, &object.bytes, self.pending.newest(&key))?;
        }
        self.pending.restored();
        Ok(())
    }
    /// [`Again::mirror`], whose placing ends nothing: the store holds the key, a public copy that cannot be placed is
    /// skipped, counted in `health.json` (`history_export`) and logged once per key. A local failure never stops the
    /// world. Bytes that fail their check are refused as before: a corrupt archive stops at the start.
    fn mirrored(&self, key: &str, bytes: &[u8], write: u64) -> Result<(), Refusal> {
        if !history_public_key(key) {
            return Ok(());
        }
        if let Err(e) = self.check(key, bytes) {
            self.pending.failed(key);
            return Err(e);
        }
        if let Some(c) = &self.copier {
            c.hand(key, write, bytes, &self.pending);
            return Ok(());
        }
        let placed = self.place(key, bytes);
        self.settled(key, write, placed);
        Ok(())
    }
    /// `key`'s copy placed, or skipped: it stays pending, counted in `health.json` and logged once.
    fn settled(&self, key: &str, write: u64, placed: Result<(), Refusal>) {
        if placed.is_ok() {
            self.pending.placed(key, write);
        } else {
            self.pending.failed(key);
        }
        if let Err(e) = placed {
            let fault = refusal(e);
            if measures::HISTORY_EXPORT.fault(key, &fault) {
                let _ = writeln!(
                    std::io::stderr(),
                    "worldd: the public history skips {key}, the world goes on: {fault}"
                );
            }
        }
    }
}

/// #8031: the public copies waiting for their thread ([`Again::copying`]): each key once, with its newest bytes, in
/// the order the keys were first handed; `history_copies` in `health.json` says how many and how long.
#[derive(Default)]
struct Copier {
    waiting: std::sync::Mutex<Copies>,
    ready: std::sync::Condvar,
}
#[derive(Default)]
struct Copies {
    order: std::collections::VecDeque<String>,
    bytes: std::collections::BTreeMap<String, (u64, Vec<u8>)>,
    held: u64,
}
impl Copier {
    fn lock(&self) -> std::sync::MutexGuard<'_, Copies> {
        self.waiting.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// `key`'s copy of `bytes`, its write `write` ([`Pending::begin`]), handed to the thread; the key stays pending
    /// until the copy of its newest write is placed ([`Pending::placed`]).
    fn hand(&self, key: &str, write: u64, bytes: &[u8], pending: &Pending) {
        let mut w = self.lock();
        pending.failed(key);
        w.held += bytes.len() as u64;
        match w.bytes.insert(key.to_owned(), (write, bytes.to_vec())) {
            Some((_, old)) => w.held -= old.len() as u64,
            None => w.order.push_back(key.to_owned()),
        }
        measures::HISTORY_COPIES.waiting(w.order.len() as u64, w.held);
        self.ready.notify_one();
    }
}

/// A day's event index in the export directory, once that day's key is the directory of its split hours.
const EVENTS_DAY_FILE: &str = "day";

/// Whether `key` is a day's object of the public event index (`history/everyone/events/<day>`).
fn is_events_day(key: &str) -> bool {
    key.strip_prefix("history/everyone/events/")
        .is_some_and(|day| !day.contains('/') && history_public_key(key))
}
std::thread_local! {
    /// The waits between a running archiver's tries of a call the store does not answer ([`persistently`]).
    static PERSIST: std::cell::Cell<Option<&'static [u64]>> = const { std::cell::Cell::new(None) };
}

/// Runs `f` with this thread's [`Again`] calls tried until the store answers them, after each of `waits` ms (the last
/// repeats): a running archiver's write is never given up on, so the archiver never stops on a store out of reach,
/// and the parts that come meanwhile wait in its queue, in order. The archive's open is not run so: it is tried whole
/// ([`until_answered`]).
fn persistently<T>(waits: &'static [u64], f: impl FnOnce() -> T) -> T {
    let before = PERSIST.with(|p| p.replace(Some(waits)));
    let out = f();
    PERSIST.with(|p| p.set(before));
    out
}

impl Again {
    /// `call`, tried again while it answers `store-unreachable` when this thread runs [`persistently`] (else once):
    /// `archive` in `health.json` says `behind` with the fault and the next try meanwhile, and `current` once answered.
    fn answered<T>(&self, mut call: impl FnMut() -> Result<T, Refusal>) -> Result<T, Refusal> {
        let Some(waits) = PERSIST.with(std::cell::Cell::get) else {
            return call();
        };
        let mut tries = 0u64;
        loop {
            match call() {
                Err(e) if e.name == "store-unreachable" && !waits.is_empty() => {
                    tries += 1;
                    // A rate-limited store's `Retry-After`, when longer, bounded (R18).
                    let after = directoryd::directory::store::retry_after(&e)
                        .map_or(0, |d| d.as_millis() as u64);
                    let wait = waits[(tries as usize - 1).min(waits.len() - 1)].max(after);
                    let fault = refusal(e);
                    measures::ARCHIVE.behind(&fault, tries, wait);
                    let _ = writeln!(
                        std::io::stderr(),
                        "worldd: the archive is behind, the world goes on: {fault}; try {tries} unanswered, the next in {wait} ms"
                    );
                    std::thread::sleep(std::time::Duration::from_millis(wait));
                }
                answer => {
                    if tries > 0 && answer.is_ok() {
                        measures::ARCHIVE.current();
                        let _ = writeln!(
                            std::io::stderr(),
                            "worldd: the archive caught up: the store answered after {tries} unanswered tries"
                        );
                    }
                    return answer;
                }
            }
        }
    }
}

impl Store for Again {
    fn get(&self, key: &str) -> Result<Option<Object>, Refusal> {
        self.answered(|| self.store.get(key))
    }
    fn list(&self, prefix: &str) -> Result<Vec<String>, Refusal> {
        self.answered(|| self.store.list(prefix))
    }
    fn put(&self, key: &str, bytes: &[u8], when: When) -> Result<String, Refusal> {
        // Listed as pending before the store holds it, until its copy is placed (#5485).
        let write = if history_public_key(key) {
            self.pending.begin(key)
        } else {
            0
        };
        // A try the store did not answer may have been done: a later try refused on its condition is then read back,
        // and these bytes there are this write's.
        let mut unanswered = false;
        let result = self
            .answered(|| {
                let tried = match self.store.put(key, bytes, when) {
                    Err(e)
                        if e.name == "precondition-failed"
                            && (when == When::Absent || unanswered) =>
                    {
                        match self.store.get(key)? {
                            Some(old) if old.bytes == bytes => Ok(old.etag),
                            Some(old) if when == When::Absent && history_mutable_key(key) => {
                                self.store.put(key, bytes, When::Is(&old.etag))
                            }
                            _ => Err(e),
                        }
                    }
                    other => other,
                };
                if tried.as_ref().is_err_and(|e| e.name == "store-unreachable") {
                    unanswered = true;
                }
                tried
            })
            .inspect_err(|_| {
                if history_public_key(key) {
                    self.pending.failed(key);
                }
            })?;
        #[cfg(test)]
        if KILLED_AFTER_STORE.get() {
            return Err(Refusal {
                name: "killed",
                detail: "staged kill after the store write (test)".into(),
            });
        }
        self.mirrored(key, bytes, write)?;
        Ok(result)
    }
}

#[cfg(test)]
thread_local! {
    /// Staged kill: [`Again::put`] ends right after its store write, before its copy, as a process killed there would
    /// (tests only; the test then drops its `Again`, and what it held in memory with it).
    static KILLED_AFTER_STORE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Where each record on the disk goes off the machine: the shipper, and the archiver (parts only, numbered among
/// the parts).
/// The most bytes of parts that wait in the archiver's channel. Past it the parts stay in the log on the disk, which the
/// compactor keeps until they are archived, and the archiver reads them from there once it has taken those queued: a
/// store out of reach for hours costs this much memory at most, never the log's rate times the outage.
const ARCHIVE_WINDOW: u64 = 64 << 20;

/// The most bytes of records that wait in the public stream's channel (#2803). Past it the records stay in the log on
/// the disk, where each already is before it is handed on and which the compactor keeps until the stream has published
/// them, and the stream reads them from there once it has taken those queued ([`stream_from_log`]). A stream that
/// falls behind the world (a slow disk under its syncs, a recovery that takes minutes) costs this much memory at
/// most, never the log's rate times how far it is behind: at 1,000 agents that was 32 MB a minute for the hour of the
/// soak. Nothing is dropped: the stream is handed every record, in order, from one place or the other.
const STREAM_WINDOW: u64 = 64 << 20;

/// What a reader that follows the log is handed in memory and what is left for it in the log, shared by the hander
/// and the reader: [`Off`] and the archiver, the `synced` thread and the public stream.
struct Handover {
    window: u64,
    /// Where its counts are said (`health.json`).
    gauge: &'static measures::Backlog,
    state: std::sync::Mutex<Handing>,
}

#[derive(Default)]
struct Handing {
    /// Records in the channel, and their bytes: counted before each send, under the lock, so never off by a race.
    queued: u64,
    queued_bytes: u64,
    /// While records are not sent: the first record left in the log, and the reader's number for it.
    left: Option<(u64, u64)>,
    /// The record after the last one handed or left, and the archive's number after it.
    end: u64,
    next: u64,
    /// #6893: the world time every record before which has been handed (or left), when the hander knows it.
    to: Option<replica::time::Micros>,
}

impl Handover {
    /// The archiver's.
    fn new(window: u64) -> Arc<Handover> {
        Handover::gauged(window, &measures::ARCHIVE_QUEUE)
    }

    /// One whose counts are said by `gauge`.
    fn gauged(window: u64, gauge: &'static measures::Backlog) -> Arc<Handover> {
        Arc::new(Handover {
            window,
            gauge,
            state: std::sync::Mutex::default(),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Handing> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn gauge(&self, h: &Handing) {
        let in_log = h.left.map_or(0, |(from, _)| h.end.saturating_sub(from));
        self.gauge.set(h.queued, h.queued_bytes, in_log);
    }

    /// Record `record`, the reader's `number` for it: sent on `tx`, unless the channel holds the window already or
    /// records are left in the log, when it is left there too. Bytes handed owned are sent as they are, not copied.
    fn hand<B: AsRef<[u8]> + Into<Vec<u8>>>(
        &self,
        tx: &Sender<(u64, Vec<u8>)>,
        record: u64,
        number: u64,
        bytes: B,
    ) {
        let mut h = self.lock();
        let len = bytes.as_ref().len() as u64;
        if h.left.is_none() && h.queued > 0 && h.queued_bytes + len > self.window {
            h.left = Some((record, number));
        }
        if h.left.is_none() {
            h.queued += 1;
            h.queued_bytes += len;
            if tx.send((number, bytes.into())).is_err() {
                h.queued -= 1;
                h.queued_bytes -= len;
            }
        }
        (h.end, h.next) = (record + 1, number + 1);
        self.gauge(&h);
    }

    /// #6893: every record before world time `to` has been handed (or left in the log).
    fn handed_to(&self, to: replica::time::Micros) {
        let mut h = self.lock();
        h.to = Some(h.to.map_or(to, |t| t.max(to)));
    }

    /// #6893: how far the world got, once the reader has taken every record handed: none while one is in the channel
    /// or left in the log, or when the hander never said.
    fn taken_to(&self) -> Option<replica::time::Micros> {
        let h = self.lock();
        h.to.filter(|_| h.queued == 0 && h.left.is_none())
    }

    /// The reader took a record of `len` bytes from the channel.
    fn took(&self, len: usize) {
        let mut h = self.lock();
        h.queued = h.queued.saturating_sub(1);
        h.queued_bytes = h.queued_bytes.saturating_sub(len as u64);
        self.gauge(&h);
    }

    /// What is left in the log for the reader, once it has taken everything sent: its first record and number, and
    /// the record after the last. None while a record sent is not yet taken, since those come before what was left: a
    /// reader that found its channel empty a moment before a record was sent and the next was left would otherwise
    /// read the later one first.
    fn left(&self) -> Option<(u64, u64, u64)> {
        let h = self.lock();
        h.left
            .filter(|_| h.queued == 0)
            .map(|(from, number)| (from, number, h.end))
    }

    /// The reader read the log up to `reached` (its next number `number`): the rest is left, or, once it reached
    /// the last record taken, records are sent again from the next. A number that is not the one handed to is refused
    /// (`archive-handover`); the public stream's number is its record, so it never is.
    fn read_to(&self, reached: u64, number: u64) -> Result<(), Refusal> {
        let mut h = self.lock();
        if reached >= h.end {
            if number != h.next {
                return Err(Refusal {
                    name: "archive-handover",
                    detail: format!(
                        "read from the log to {number}, the world handed to {}",
                        h.next
                    ),
                });
            }
            h.left = None;
        } else {
            h.left = Some((reached, number));
        }
        self.gauge(&h);
        Ok(())
    }
}

/// A record of the log and its number.
type Numbered = (u64, Vec<u8>);

/// The world's log read forward from the disk a batch at a time, for the records left there ([`Handover`]). Its place
/// is kept between batches; a read with no place, or with one the log has since been compacted past, starts at the
/// log's cut, or its first record. Offsets and record numbers never change when the log is compacted
/// (`sim::log::compact`), and the compactor keeps every record the archive has not closed and the public stream has
/// not published, so what they read is there.
struct LogReader {
    path: PathBuf,
    at: Option<sim::log::At>,
}

/// What takes a record and its number: the public stream's writer.
type Push<'a> = dyn FnMut(u64, &[u8]) -> Result<(), Refusal> + 'a;

/// One batch of the records left in the log for the public stream ([`Handover`], [`STREAM_WINDOW`]), handed to `push`
/// in order; whether any were left. The stream calls it when its channel is empty. A batch that reads nothing and
/// does not move on, with records still left, is refused by name (`log-read`): every record left is on the disk.
fn stream_from_log(
    handover: &Handover,
    log: &mut LogReader,
    push: &mut Push<'_>,
) -> Result<bool, Refusal> {
    let Some((from, _, end)) = handover.left() else {
        return Ok(false);
    };
    let was = log.at;
    let (records, reached) = log.batch(from, end)?;
    if records.is_empty() && log.at == was {
        return Err(Refusal {
            name: "log-read",
            detail: format!(
                "{}: the log ends at record {reached}, before record {end}",
                log.path.display()
            ),
        });
    }
    for (record, bytes) in &records {
        push(*record, bytes)?;
    }
    let reached = reached.max(from);
    handover.read_to(reached, reached)?;
    Ok(true)
}

/// The world's log on the disk as a [`view_out::History`] (#2803): the records from the first one kept (the log's
/// cut, or 0) up to `end`, those there when the world started, read a batch at a time ([`LogReader`]), from the
/// checkpoint's place the start read from when the reader starts at or after it. Nothing holds the whole log.
#[derive(Clone, Debug)]
struct OnDisk {
    path: PathBuf,
    first: u64,
    end: u64,
    at: Option<sim::log::At>,
    /// Where the records there at the start end, when the log has any: the records the world appends follow it, so a
    /// reader of those ([`stream_from_log`]) starts here and never reads what is before.
    tail: Option<sim::log::At>,
}

impl view_out::History for OnDisk {
    fn first(&self) -> u64 {
        self.first
    }

    fn each_from(
        &self,
        from: u64,
        each: &mut dyn FnMut(u64, &[u8]) -> Result<bool, Refusal>,
    ) -> Result<(), Refusal> {
        let mut reader = LogReader {
            path: self.path.clone(),
            at: self.at.filter(|a| a.record <= from),
        };
        let mut n = from.max(self.first);
        while n < self.end {
            let was = reader.at;
            let (records, reached) = reader.batch(n, self.end)?;
            for (record, bytes) in records {
                if !each(record, &bytes)? {
                    return Ok(());
                }
            }
            n = n.max(reached);
            if n < self.end && reader.at == was {
                return Err(Refusal {
                    name: "log-read",
                    detail: format!(
                        "{}: the log ends at record {reached}, before record {}",
                        self.path.display(),
                        self.end
                    ),
                });
            }
        }
        Ok(())
    }
}

impl LogReader {
    /// The bytes one batch reads; a record longer than that is read whole.
    const BATCH: usize = 8 << 20;

    /// The records from `from` (at most up to `end`) in the next batch, each with its number, and the record after the
    /// last one read.
    fn batch(&mut self, from: u64, end: u64) -> Result<(Vec<Numbered>, u64), Refusal> {
        use sim::log::{At, HEAD_LEN, HEADER_LEN, MAX_RECORD};
        use std::io::{Read, Seek, SeekFrom};
        let fault = |detail: String| Refusal {
            name: "log-read",
            detail,
        };
        let io = |e: std::io::Error| fault(format!("{}: {e}", self.path.display()));
        let mut file = std::fs::File::open(&self.path).map_err(io)?;
        let mut header = [0u8; HEADER_LEN];
        file.read_exact(&mut header).map_err(io)?;
        // The cut is read after the file is opened: a compaction writes its cut file before it puts the compacted log
        // in place, so the cut read here is never older than the file's hole. A place kept from an earlier batch that
        // the log has since been compacted past lies in that hole (zeros): the cut is read from instead.
        let cut = sim::log::compact::read_cut(&self.path)?.map(|c| c.at);
        let at = match self.at {
            Some(at) if at.record <= from && cut.is_none_or(|c| c.record <= at.record) => at,
            _ => cut.unwrap_or(At {
                record: 0,
                offset: HEADER_LEN as u64,
                crc: sim::log::Header::new(u64::from_le_bytes(
                    header[16..24].try_into().expect("8 bytes"),
                ))
                .salt,
            }),
        };
        if at.record > from {
            return Err(fault(format!(
                "record {from} is before the log's cut at {}",
                at.record
            )));
        }
        let mut chunk = Self::BATCH;
        loop {
            file.seek(SeekFrom::Start(at.offset)).map_err(io)?;
            let mut tail = Vec::new();
            (&mut file)
                .take(chunk as u64)
                .read_to_end(&mut tail)
                .map_err(io)?;
            // Only whole records go to the check (#2803). A chunk that ends inside a record (a long one, or one the
            // writer is still appending) would be judged a torn tail, and the search for a valid record after one
            // checks every byte to the chunk's end: an import record longer than a chunk held a fresh world's public
            // stream for 20 minutes. The rest is the next batch's; a first record longer than the chunk is read whole.
            let mut whole = 0usize;
            while let Some(head) = tail.get(whole..whole + HEAD_LEN) {
                let len = u32::from_le_bytes(head[..4].try_into().expect("4 bytes")) as usize;
                match whole.checked_add(HEAD_LEN + len) {
                    Some(e) if len <= MAX_RECORD && e <= tail.len() => whole = e,
                    _ => break,
                }
            }
            if whole == 0
                && let Some(head) = tail.get(..HEAD_LEN)
            {
                let len = u32::from_le_bytes(head[..4].try_into().expect("4 bytes")) as usize;
                if len <= MAX_RECORD && HEAD_LEN + len > chunk && tail.len() == chunk {
                    chunk = HEAD_LEN + len;
                    continue;
                }
            }
            let recover = |bytes: &[u8]| {
                sim::log::recover_from(&header, bytes, at)?.ok_or_else(|| {
                    fault(format!("the log does not continue at record {}", at.record))
                })
            };
            let mut found = recover(&tail[..if whole > 0 { whole } else { tail.len() }])?;
            // A first record that does not check is judged on every byte read, as before: damage is refused by name
            // (`log-corrupt`) when a valid record follows it, never read as the log's end. A clean log never comes here.
            if found.records.is_empty() && whole > 0 {
                found = recover(&tail)?;
            }
            if found.records.is_empty() {
                if tail.len() < chunk || chunk > MAX_RECORD {
                    self.at = Some(at);
                    return Ok((Vec::new(), at.record));
                }
                chunk *= 2;
                continue;
            }
            let (mut out, mut next, mut offset) = (Vec::new(), at, 0usize);
            for (k, bytes) in found.records.into_iter().enumerate() {
                let record = at.record + k as u64;
                if record >= end {
                    break;
                }
                let crc =
                    u32::from_le_bytes(tail[offset + 8..offset + 12].try_into().expect("4 bytes"));
                offset += HEAD_LEN + bytes.len();
                next = At {
                    record: record + 1,
                    offset: at.offset + offset as u64,
                    crc,
                };
                if record >= from {
                    out.push((record, bytes));
                }
            }
            self.at = Some(next);
            return Ok((out, next.record));
        }
    }
}

struct Off {
    ship: Sender<Item>,
    archive: Option<Sender<(u64, Vec<u8>)>>,
    handover: Arc<Handover>,
    parts: u64,
    based: bool,
    archive_base: u64,
    /// The log compactor's floors from here (#3837): the shipper's marks, and how far the archive has closed.
    mark: shipping::Mark,
    floor: Option<crate::compactor::Archive>,
}

impl Off {
    /// A part for an archive that numbers parts (not a fork's): numbered, and its record kept for the compactor.
    fn part(&mut self, record: u64, bytes: &[u8]) {
        if let Some(a) = &self.archive {
            if let Some(crate::compactor::Archive::Parts(p)) = &self.floor {
                p.sent(record, self.parts);
            }
            self.handover.hand(a, record, self.parts, bytes);
            self.parts += 1;
        }
    }
}

impl Off {
    fn take(&mut self, record: u64, bytes: &[u8], input: bool) {
        let acts = if input {
            0
        } else {
            replica::effects::Part::read(bytes).map_or(0, |p| p.effects.len() as u64)
        };
        let _ = self.ship.send(Item {
            record,
            bytes: bytes.to_vec(),
            acts,
            stakes: false,
        });
        if let Some(a) = &self.archive {
            if self.based {
                if record >= self.archive_base {
                    self.handover.hand(a, record, record, bytes);
                }
            } else if !input {
                self.part(record, bytes);
            }
        }
    }
}

/// Reports a helper thread that stopped; the world goes on.
fn report<T: Send + 'static>(what: &'static str, h: std::thread::JoinHandle<Result<T, Refusal>>) {
    std::thread::spawn(move || match h.join() {
        Ok(Err(e)) => eprintln!("worldd: {what} stopped, the world goes on: {}", refusal(e)),
        Err(_) => eprintln!("worldd: {what} panicked, the world goes on"),
        Ok(Ok(_)) => {}
    });
}

/// V3's archiver on a thread of its own: each part as it comes, and the day's bundle index written again each time a
/// bundle closes, so a running world's bundles are found before its day ends. The open day's event index and counts
/// (V4) are written as they stand at most each [`VIEWS_EVERY`] while new parts come, so R16's `history` reads a
/// running world's day (R16b, #3480). `open` runs first, on the same thread: a fork's archive re-derives its public
/// history from its base, which takes a full-Eden world tens of seconds, and the world serves meanwhile; parts wait
/// in `feed` in order (#3746): at most [`ARCHIVE_WINDOW`] of them in memory, the rest read from the log ([`Handover`]). An open the store does not answer is tried again until it does (R17, `archive` in
/// `health.json`); once open, each call the store does not answer is tried again after each of `waits` ms until it
/// does ([`persistently`]), so a store out of reach never stops the archiver (`archive` says `behind` meanwhile).
fn archiving(
    mut open: impl FnMut() -> Result<Archiver<Again>, Refusal> + Send + 'static,
    mut feed: Feed,
    text: Arc<sim::text::Store>,
    closed: impl Fn(u64) + Send + 'static,
    waits: &'static [u64],
) -> std::thread::JoinHandle<Result<(), Refusal>> {
    measures::ARCHIVE.recovering();
    // #5731: at a stop (SIGTERM, SIGINT) the archiver is asked first, before the stream's drain, and publishes its open
    // window as it stands beside that drain; after the drain the stop waits for it in what time the stop has left, never
    // more than [`LAST_WINDOW_WITHIN`]. A store that does not answer loses the last seconds, and the line says so.
    let last = Arc::new(LastWindow::default());
    // The order matters: this ask is set on the serve thread before the world listens, so before the stream's hook (set
    // on its own thread once it serves); asked after the drain instead, the archiver would have no time left.
    {
        let last = Arc::clone(&last);
        crate::stopped::on_stop(move |_| {
            last.asked.store(true, std::sync::atomic::Ordering::Release)
        });
    }
    {
        let last = Arc::clone(&last);
        crate::stopped::on_stop_after(move |by| {
            let until = by.min(std::time::Instant::now() + LAST_WINDOW_WITHIN);
            while !last.done.load(std::sync::atomic::Ordering::Acquire)
                && std::time::Instant::now() < until
            {
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            eprintln!(
                "worldd: the history's last window {} before the stop",
                if last.done.load(std::sync::atomic::Ordering::Acquire) {
                    "is written"
                } else {
                    "is not written"
                }
            );
        });
    }
    std::thread::spawn(move || {
        // The open is the world's start too: its reads are patient (#1960), and tried again until answered (R17).
        let a = until_answered("the archive", &measures::ARCHIVE, || patiently(&mut open))?;
        // Once open, each of its calls is tried until the store answers it: the archiver never stops on a store out
        // of reach, and parts wait in `rx` meanwhile, in order. Any other refusal still ends it, named in health.json.
        persistently(waits, || archive_parts(a, &mut feed, &text, &closed, &last))
            .inspect_err(|e| measures::ARCHIVE.stopped(&refusal(e.clone())))
    })
}

/// The longest a stop waits for the archiver's last window after the stream's drain (#5731).
const LAST_WINDOW_WITHIN: std::time::Duration = std::time::Duration::from_secs(2);

/// A stop's ask of the archiver (#5731): `asked` once the stop has come, `done` once its open window as it stood then is
/// written.
#[derive(Default)]
struct LastWindow {
    asked: std::sync::atomic::AtomicBool,
    done: std::sync::atomic::AtomicBool,
}

/// The archiver's loop once open ([`archiving`]).
fn archive_parts(
    mut a: Archiver<Again>,
    feed: &mut Feed,
    text: &sim::text::Store,
    closed: &impl Fn(u64),
    last: &LastWindow,
) -> Result<(), Refusal> {
    // A log cut past part 0 feeds parts from the cut's note (#6761): the public history is first brought there from
    // the archive's closed objects, each store call tried until answered, as the parts after it are.
    if !a.is_based() && feed.cut > 0 {
        a.resume_public(feed.cut)?;
        a.shelf.flush()?;
        // Written so that a closed stdout cannot panic the archiver's thread (R18).
        let _ = writeln!(
            std::io::stdout(),
            "archive: the public history resumes at part {}, from the archive's closed objects",
            feed.cut
        );
    }
    // How far its closed objects reach, for the log's compactor (#3837).
    let publish = |a: &Archiver<Again>| closed(a.durable_cursor());
    publish(&a);
    let mut indexed = a.shelf.writes.bundles;
    let (mut fresh, mut viewed) = (false, std::time::Instant::now());
    // Whether the last batch read from the log moved on: the next is read at once.
    let mut reading = false;
    loop {
        // A stop (#5731): what waits in the channel and the log is taken, the open window published as it stands
        // (not closed: a start after the stop goes on in it), and no part is taken after; the process ends by the
        // signal. Looked at each pass, at least every `POLL * 20`.
        if last.asked.load(std::sync::atomic::Ordering::Acquire) {
            while let Ok((n, bytes)) = feed.rx.try_recv() {
                feed.handover.took(bytes.len());
                if a.is_based() {
                    a.refresh_redactions(text.redactions())?;
                }
                a.push(n, bytes)?;
            }
            while from_log(&mut a, feed, text)? {}
            if a.is_based() {
                a.refresh_redactions(text.redactions())?;
            }
            a.publish_open()?;
            a.shelf.flush()?;
            publish(&a);
            last.done.store(true, std::sync::atomic::Ordering::Release);
            loop {
                std::thread::park();
            }
        }
        if a.is_based() && a.refresh_redactions(text.redactions())? {
            fresh = true;
        }
        let wait = if reading {
            std::time::Duration::ZERO
        } else {
            shipping::POLL * 20
        };
        match feed.rx.recv_timeout(wait) {
            Ok((n, bytes)) => {
                feed.handover.took(bytes.len());
                if a.is_based() {
                    a.refresh_redactions(text.redactions())?;
                }
                a.push(n, bytes)?;
                fresh = true;
            }
            // The channel is empty: what was sent before parts were left in the log is taken, so they come next.
            Err(RecvTimeoutError::Timeout) => {
                reading = from_log(&mut a, feed, text)?;
                fresh |= reading;
            }
            Err(RecvTimeoutError::Disconnected) => {
                while from_log(&mut a, feed, text)? {}
                if a.is_based() {
                    a.refresh_redactions(text.redactions())?;
                }
                return a.flush();
            }
        }
        if a.shelf.writes.bundles != indexed {
            a.shelf.flush()?;
            indexed = a.shelf.writes.bundles;
        }
        publish(&a);
        if fresh && viewed.elapsed() >= VIEWS_EVERY {
            a.publish_open()?;
            (fresh, viewed) = (false, std::time::Instant::now());
        }
    }
}

/// Where the archiver's parts come from: the channel, and the log for those left there ([`Handover`]). A fork's
/// archive (`based`) is handed records from `base` on, inputs too, by record; any other is handed parts (records that
/// are not inputs), numbered among the parts.
struct Feed {
    rx: Receiver<(u64, Vec<u8>)>,
    handover: Arc<Handover>,
    log: LogReader,
    based: bool,
    base: u64,
    /// A placed world's first part in its log: the cut's note, 0 for a log never cut (#6761).
    cut: u64,
}

/// One batch of the parts left in the log, pushed in order; whether the read moved on.
fn from_log(
    a: &mut Archiver<Again>,
    feed: &mut Feed,
    text: &sim::text::Store,
) -> Result<bool, Refusal> {
    let Some((from, number, end)) = feed.handover.left() else {
        return Ok(false);
    };
    let before = feed.log.at.map(|at| at.record);
    let (records, reached) = feed.log.batch(from, end)?;
    let mut next = number;
    for (record, bytes) in records {
        if feed.based {
            if record < feed.base {
                continue;
            }
            a.refresh_redactions(text.redactions())?;
            a.push(record, bytes)?;
            next = record + 1;
        } else if !recorder::is_input(&bytes) {
            a.push(next, bytes)?;
            next += 1;
        }
    }
    feed.handover.read_to(reached.max(from), next)?;
    Ok(feed.log.at.map(|at| at.record) != before)
}

fn archive_bridge(
    store: &Bucket,
    archive: &mut Archiver<Again>,
    header: &Header,
    target: u64,
) -> Result<(), Refusal> {
    if archive.source_cursor() >= target {
        return Ok(());
    }
    let missing = || Refusal {
        name: "archive-source-missing",
        detail: "canonical source range is incomplete".into(),
    };
    let key = replica::directory::WorldRecord::key(&header.lineage.0, header.zone);
    let object = store.get(&key)?.ok_or_else(missing)?;
    let authority = replica::directory::WorldRecord::read(&object.bytes)?;
    let keys = store.list(&format!("part/{}/", key.trim_start_matches("world/")))?;
    while archive.source_cursor() < target {
        let cursor = archive.source_cursor();
        let mut found = None;
        for key in &keys {
            let object = store.get(key)?.ok_or_else(missing)?;
            let piece = shipping::Piece::read(&object.bytes)?;
            let Some(mut end) = piece.first.checked_add(piece.records.len() as u64) else {
                return Err(missing());
            };
            if piece.first <= cursor
                && cursor < end
                && let Some((_, actual, _)) = shipping::piece_at(store, &authority, piece.first)?
            {
                if piece != actual {
                    continue;
                }
                let mut superseded = false;
                for takeover in authority.takeovers.iter().filter(|t| t.from > piece.first) {
                    let key = replica::durability::part_key(
                        &authority.lineage,
                        authority.zone,
                        takeover,
                        takeover.from,
                    );
                    if store.get(&key)?.is_some() {
                        if takeover.from <= cursor {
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
        let (piece, end) = found.ok_or_else(missing)?;
        if piece.header != header.stored() {
            return Err(Refusal {
                name: "archive-source-mismatch",
                detail: "canonical source header differs".into(),
            });
        }
        let start = usize::try_from(cursor - piece.first).map_err(|_| missing())?;
        for raw in &piece.records[start..] {
            if archive.source_cursor() >= end.min(target) {
                break;
            }
            archive.push(archive.source_cursor(), raw.clone())?;
        }
    }
    Ok(())
}

/// Existing immutable archive state wins; a first fork publication captures its original sealed source before
/// answers can start checkpoint pruning. Open-file identity checks refuse a symlink/replacement before reading it.
fn fork_archive_base<S: Store>(
    store: &S,
    prefix: &str,
    dir: &Path,
    header: &Header,
    newest: &[u8],
    log: &OnDisk,
) -> Result<ArchiveBase, Refusal> {
    let scoped = Under {
        store,
        prefix: prefix.to_owned(),
    };
    if scoped.get("archive/head")?.is_some() {
        let base = archive::fetch(&scoped, "")?.base.ok_or_else(|| Refusal {
            name: "archive-unbased-head",
            detail: "fork requires its durable based archive".into(),
        })?;
        if base.header != header.stored() {
            return Err(Refusal {
                name: "archive-base-mismatch",
                detail: "stored fork header differs".into(),
            });
        }
        return Ok(base);
    }
    use std::io::Read;
    use std::os::unix::fs::MetadataExt;
    let path = dir.join("checkpoints/ckpt-00000000000000000000");
    let io = |e: std::io::Error| Refusal {
        name: if e.kind() == std::io::ErrorKind::NotFound {
            "archive-source-missing"
        } else {
            "archive-source-io"
        },
        detail: format!("original fork checkpoint: {:?}", e.kind()),
    };
    let before = std::fs::symlink_metadata(&path).map_err(io)?;
    if !before.is_file() || before.file_type().is_symlink() {
        return Err(Refusal {
            name: "archive-source-invalid",
            detail: "original fork checkpoint must be regular".into(),
        });
    }
    let mut file = std::fs::File::open(&path).map_err(io)?;
    let opened = file.metadata().map_err(io)?;
    let after = std::fs::symlink_metadata(&path).map_err(io)?;
    if !opened.is_file()
        || !after.is_file()
        || after.file_type().is_symlink()
        || (before.dev(), before.ino()) != (opened.dev(), opened.ino())
        || (before.dev(), before.ino()) != (after.dev(), after.ino())
    {
        return Err(Refusal {
            name: "archive-source-changed",
            detail: "original fork checkpoint changed before capture".into(),
        });
    }
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).map_err(io)?;
    // A fork's first publication only: its whole log from record 0, read from the disk (#2803). A log kept from a
    // later record is refused by the base, as it was when the start held the log.
    let found = if log.first == 0 {
        sim::log::recover(&std::fs::read(&log.path).map_err(|e| Refusal {
            name: "archive-source-io",
            detail: format!("the fork's log: {:?}", e.kind()),
        })?)?
    } else {
        sim::log::Recovered {
            header: None,
            first: log.first,
            start: 0,
            records: Vec::new(),
            end: 0,
            last_crc: 0,
            torn: None,
        }
    };
    ArchiveBase::initial_fork(header.stored(), &bytes, newest, &found)
}

/// Already captured recovery source and the same authoritative text Store, kept together at startup.
struct SourceContext<'a> {
    /// The log on the disk, from its first kept record (#2803).
    log: &'a OnDisk,
    /// The archive's first part number after the log's cut (the cut file's note; 0 for a log never compacted).
    parts_from: u64,
    checkpoint: Option<&'a [u8]>,
    text: Arc<sim::text::Store>,
    /// The kinds whose contents the public history's event index says nothing of (#8801).
    closed: replica::history::events::ClosedKinds,
}

/// Claims the world in the store `spec` names ([`supervisor::bucket::Bucket`]) and starts its shipper and archiver,
/// handed the log's records read at the start (numbered from `first`) from the claim's start on.
fn off_machine(
    spec: &str,
    machine: &str,
    built: &Built,
    name: &str,
    dir: &Path,
    source: SourceContext<'_>,
) -> R<Off> {
    let SourceContext {
        log,
        parts_from,
        checkpoint,
        text,
        closed: closed_kinds,
    } = source;
    let (first, end) = (log.first, log.end);
    let (world, generation) = placed(name, dir)?;
    let store: Bucket = Shared(Arc::new(Patient::new(Generation::new(
        supervisor::bucket::Bucket::from_spec(spec)
            .map_err(refusal)?
            .for_world(),
        world,
        generation.as_deref(),
    ))));
    println!(
        "store: {}{}",
        store.0.store.store.what(),
        generation
            .as_deref()
            .map_or_else(String::new, |g| format!(", its own objects under g/{g}/"))
    );
    let prefix = format!("h/{name}/{}/", to_hex(&built.header.lineage.0));
    // A fork's archive base decides how its records go to the archive, so it is read before the world listens: tried
    // until the store answers, never an exit on a slow one (R17). An unforked world reads nothing here.
    let fork_base = checkpoint
        .map(|newest| {
            until_answered("the fork's archive base", &measures::ARCHIVE, || {
                fork_archive_base(&store, &prefix, dir, &built.header, newest, log)
            })
        })
        .transpose()
        .map_err(refusal)?;
    let machine = Name::new(machine).ok_or_else(|| format!("--machine {machine}: not a name"))?;
    let (lineage, zone) = (built.header.lineage.0, built.header.zone);
    // R17: the claim and the shipper's open read the store, so they are made on the shipper's own thread, tried until
    // the store answers, while the world listens and serves. Records wait in `ship` meanwhile, every one from the
    // log's first; the shipper passes over those its claim already holds. Until it opens, its marks hold the whole
    // log from the compactor.
    let (ship, items) = channel::<Item>();
    let mark = shipping::Mark::default();
    let shared = mark.clone();
    let (claim_store, header, checkpoints) = (
        store.clone(),
        built.header.stored().to_vec(),
        dir.join("checkpoints"),
    );
    let claim = move || -> Result<Shipper<Bucket, Wall>, Refusal> {
        let mut d = Directory::new(claim_store.clone(), machine.clone());
        match d.world(&lineage, zone) {
            Err(e) if e.name == "record-missing" => {
                // The build pinned on a first claim: the launcher's hash (`$WORLDD_BUILD`), as a SHA-256 multihash.
                let pin = std::env::var("WORLDD_BUILD").unwrap_or_else(|_| "unpinned".to_owned());
                let mut build = vec![0x12, 0x20];
                build.extend_from_slice(&sha256(pin.as_bytes()));
                d.set_build(&lineage, zone, &build)?;
            }
            Err(e) => return Err(e),
            Ok(_) => {}
        }
        let claim = shipping::take_over(&mut d, &lineage, zone, first..end)?;
        let from = claim.takeover.from;
        let _ = writeln!(
            std::io::stdout(),
            "shipping: epoch {} from record {from} of {end}",
            claim.takeover.epoch
        );
        Ok(
            Shipper::open(d, claim, lineage, zone, &header, from, Wall::start())?
                .checkpoints(&checkpoints, shipping::CHECKPOINT_GAP_US)
                .sharing(&shared),
        )
    };
    measures::SHIPPING.recovering();
    // Set once the claim is held; the archive writes nothing before it.
    let claimed = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let claiming = Arc::clone(&claimed);
    let opening = std::thread::Builder::new()
        .name("shipping".into())
        .spawn(move || -> Result<(), Refusal> {
            // R18: a test's forced panic on this thread, before the claim (`tests/serve.rs`); a debug build's only.
            #[cfg(debug_assertions)]
            if std::env::var_os("WORLDD_TEST_PANIC_SHIPPING").is_some() {
                panic!("WORLDD_TEST_PANIC_SHIPPING");
            }
            // Only a store that does not answer is waited for. Any other refusal (`restart-gap`, another machine's
            // claim, a record that does not decode) ends the process by name, as before R17: serving on with no claim
            // would number new records over ones already off the machine.
            let shipper = until_answered("shipping", &measures::SHIPPING, || patiently(&claim))
                .unwrap_or_else(|e| refused_at_start(e));
            // The claim is held: the archive may write.
            claiming.store(true, std::sync::atomic::Ordering::SeqCst);
            let (to, _, h) = shipper.spawn();
            // R18: the shipper stopping while the world runs (a panic, or a refused push such as `ship-gap`) would
            // freeze its marks, so it ends the process by name. Only its last flush, once the records' sender is
            // dropped as the world ends, is said and passed over.
            let ending = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let ended = Arc::clone(&ending);
            std::thread::spawn(move || match h.join() {
                Err(panic) => shipping_panicked(panic.as_ref()),
                Ok(Err(e)) if !ended.load(std::sync::atomic::Ordering::SeqCst) => {
                    refused_at_start(e)
                }
                Ok(Err(e)) => {
                    let _ = writeln!(
                        std::io::stderr(),
                        "worldd: the shipper's last flush: {}",
                        refusal(e)
                    );
                }
                Ok(Ok(_)) => {}
            });
            let mut lost = false;
            for item in items {
                if to.send(item).is_err() {
                    lost = true;
                    break;
                }
            }
            if !lost {
                ending.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            drop(to);
            Ok(())
        })
        .map_err(|e| e.to_string())?;
    // R18: a panic on the shipping thread ends the process by name; its refusals already do (`refused_at_start`).
    std::thread::spawn(move || {
        if let Err(panic) = opening.join() {
            shipping_panicked(panic.as_ref());
        }
    });
    let mut based = false;
    let mut archive_base = 0;
    let again = Again::new(
        Under {
            store: store.clone(),
            prefix,
        },
        dir.join("history"),
        built.header.stored().to_vec(),
    )
    .copying();
    let mut archive_floor = None;
    let handover = Handover::new(ARCHIVE_WINDOW);
    let feed = |rx, based, base, cut| Feed {
        rx,
        handover: Arc::clone(&handover),
        log: LogReader {
            path: dir.join("log"),
            at: None,
        },
        based,
        base,
        cut,
    };
    let archive = if let Some(base) = fork_base {
        // The opened archive's base is this one: `fork_archive_base` read the stored head's base, as the open does.
        based = true;
        archive_base = base.record;
        let (store, header, words) = (store.clone(), built.header.clone(), Arc::clone(&text));
        let claimed = Arc::clone(&claimed);
        let open = move || {
            held(&claimed);
            let mut a = Archiver::open_based_with_redactions(
                again.clone(),
                "",
                &base,
                words.redactions(),
                closed_kinds.clone(),
            )?;
            archive_bridge(&store, &mut a, &header, first)?;
            if a.source_base() != base.record {
                return Err(Refusal {
                    name: "archive-base-mismatch",
                    detail: "opened archive base differs".into(),
                });
            }
            again.put("header", header.stored(), When::Absent)?;
            again.restore_public()?;
            Ok(a)
        };
        let (tx, rx) = channel();
        let closed = Arc::new(std::sync::atomic::AtomicU64::new(archive_base));
        archive_floor = Some(crate::compactor::Archive::Records(Arc::clone(&closed)));
        let publish = move |n| closed.store(n, std::sync::atomic::Ordering::Relaxed);
        report(
            "the archiver",
            archiving(
                open,
                feed(rx, true, archive_base, 0),
                Arc::clone(&text),
                publish,
                &STREAM_RETRY_MS,
            ),
        );
        Some(tx)
    } else if let Some(kind) = built
        .header
        .kinds
        .iter()
        .find(|k| k.as_str().starts_with("souls:place@"))
        .cloned()
    {
        // R17: its open reads the store (the header, the bundle index, the public history), so it runs on the
        // archiver's thread as a fork's does; parts wait in `rx` meanwhile, in order.
        // It writes nothing before the world's claim is held. As with the claim, only a store that does not answer
        // is waited for; any other refusal ends the process by name, as before R17.
        let (header, claimed) = (built.header.clone(), Arc::clone(&claimed));
        let open = move || {
            held(&claimed);
            let opened = (|| -> Result<Archiver<Again>, Refusal> {
                again.put("header", header.stored(), When::Absent)?;
                let a = Archiver::open(again.clone(), "", &header, zone, kind.clone())?
                    .keeping(closed_kinds.clone());
                again.restore_public()?;
                Ok(a)
            })();
            match opened {
                Err(e) if e.name != "store-unreachable" => refused_at_start(e),
                opened => opened,
            }
        };
        let (tx, rx) = channel();
        let parts = Arc::new(crate::compactor::Parts::new(parts_from));
        let reach = Arc::clone(&parts);
        let publish = move |n| reach.durable.store(n, std::sync::atomic::Ordering::Relaxed);
        archive_floor = Some(crate::compactor::Archive::Parts(parts));
        report(
            "the archiver",
            archiving(
                open,
                feed(rx, false, 0, parts_from),
                Arc::clone(&text),
                publish,
                &STREAM_RETRY_MS,
            ),
        );
        Some(tx)
    } else {
        None
    };
    let mut off = Off {
        ship,
        archive,
        handover,
        parts: parts_from,
        based,
        archive_base,
        mark,
        floor: archive_floor,
    };
    // Every record to both: the shipper passes over those under its claim's start, which it learns on its own thread.
    log.each_from(first, &mut |record, bytes| {
        off.take(record, bytes, recorder::is_input(bytes));
        Ok(true)
    })
    .map_err(refusal)?;
    Ok(off)
}

/// The world's time zone as its row in the directory `spec` names it (#8253, `directoryd::worlds::list::time_zone_of`),
/// read once at the start (as the creator's first read is, R17): `None` when the row names none; `Err` when the store
/// does not answer, and [`world_sky`] then keeps the calendar the world holds.
fn directory_time_zone(spec: &str, lineage: [u8; 16], zone: Id) -> R<Option<String>> {
    let store = Patient::new(supervisor::bucket::Bucket::from_spec(spec).map_err(refusal)?);
    let z = directoryd::worlds::list::time_zone_of(&store, &lineage, zone)
        .map_err(|e| format!("not read from the directory: {}", refusal(e)))?;
    println!(
        "time zone: {}",
        z.as_deref().unwrap_or("none in the directory")
    );
    Ok(z)
}

/// The world's one creator, read from its record in the directory `spec` names (G1e, #3532) at the start, and again
/// each [`CREATOR_EVERY`] on a thread of its own: a change replaces it (there is never more than one), and a failed
/// read keeps the last.
fn creator(spec: &str, built: &Built) -> R<Arc<Creator>> {
    let store = Patient::new(supervisor::bucket::Bucket::from_spec(spec).map_err(refusal)?);
    let (lineage, zone) = (built.header.lineage.0, built.header.zone);
    let read = Arc::new(move || directory_creator_of(&store, &lineage, zone));
    let admission = Arc::clone(&read);
    // R17: one try at the start: the list and the name record, two reads of up to the client's 5 s each, so about 10 s
    // at most before listening. A store that does not answer starts the world with no creator known (edits fail
    // closed), `degraded` in health.json, and the creator's thread tries again until the store answers.
    let (first, waiting) = match read() {
        Ok(c) => {
            measures::CREATOR.current();
            (c, false)
        }
        Err(e) if e.name == "store-unreachable" => {
            let fault = refusal(e);
            measures::CREATOR.degraded(&fault, 1, STREAM_RETRY_MS[0]);
            eprintln!(
                "worldd: the creator's record waits for the store: {fault}; the world starts without it"
            );
            (None, true)
        }
        Err(e) => return Err(refusal(e)),
    };
    let creator = Arc::new(Creator::with_reader(
        (!waiting).then_some(first),
        Arc::new(move || admission().ok().flatten()),
    ));
    let say = |c: Option<Id>| c.map_or_else(|| "none".to_owned(), principal_text);
    println!("creator: {}", say(first));
    let watched = Arc::clone(&creator);
    std::thread::Builder::new()
        .name("creator".into())
        .spawn(move || {
            if waiting
                && let Ok(c) = until_answered("the creator's record", &measures::CREATOR, || {
                    patiently(|| read())
                })
                && watched.set(c)
            {
                println!("creator: {}", say(c));
            }
            loop {
                std::thread::sleep(CREATOR_EVERY);
                match read() {
                    Ok(c) if watched.set(c) => println!("creator: {}", say(c)),
                    Ok(_) => {}
                    Err(e) => eprintln!("worldd: the creator's record: {}", refusal(e)),
                }
            }
        })
        .map_err(|e| e.to_string())?;
    Ok(creator)
}

/// `worldd serve --dir <world folder> [--socket <path>] [--checkpoint-every <bytes>] [--compact-after <bytes>]
/// [--store <store>] [--machine <name>] [--rate <num>/<den>]`: runs the world until killed. A checkpoint is taken each
/// `--checkpoint-every` bytes of log (default 8 MiB); the log is compacted once every reader has passed at least
/// `--compact-after` bytes of it (default 64 MiB, `compactor`). The clock's rate is world µs per real µs (default 1/1); a start whose rate differs from the
/// last logged applies a new mapping, and the mapping in force is on the zone root for every copy (E7b, #3516). With
/// `--sleep <alarm daemon's socket> [--world-name <name>]` (O2, the launcher's), a still world with nothing due for a
/// minute goes to sleep and exits 75 (`sleep.rs`); its name is its folder's unless given.
pub fn run(args: &[String]) -> i32 {
    crate::stopped::install(); // D6: a SIGTERM or SIGINT leaves one line naming it
    match serve(args) {
        Ok(()) => 0,
        Err(e) => {
            let _ = writeln!(std::io::stderr(), "worldd serve: {e}");
            1
        }
    }
}

fn serve(args: &[String]) -> R<()> {
    let _ = STARTED.set(std::time::Instant::now());
    stamp("launch");
    // A test's long load (#4013's A2): `$WORLDD_HOLD_LOAD_S` seconds of progress first. Only in a build with the
    // `hold-load` feature (v2/tools/ops/x5-start-progress.sh); a release build has no hold.
    #[cfg(feature = "hold-load")]
    for _ in 0..std::env::var("WORLDD_HOLD_LOAD_S").map_or(0, |s| s.parse::<u64>().unwrap_or(0)) {
        std::thread::sleep(std::time::Duration::from_secs(1));
        stamp("held");
    }
    let dir = PathBuf::from(arg(args, "--dir").ok_or(
        "usage: worldd serve --dir <world folder> [--socket <path>] [--checkpoint-every <bytes>] \
         [--compact-after <bytes>] [--store <store>] [--machine <name>] [--directory <file>] [--rate <num>/<den>] \
         [--sleep <alarm socket> [--world-name <name>]]",
    )?);
    room_to_start(&dir);
    let socket = arg(args, "--socket")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("WORLDD_SOCKET").map(PathBuf::from))
        .unwrap_or_else(|| dir.join("gateway.sock"));
    let meta_path = dir.join("world.json");
    let meta = json::parse(&std::fs::read_to_string(&meta_path).map_err(io(&meta_path))?)?;
    if meta.get("format").and_then(Json::str) != Some("souls/world/1") {
        return Err("world.json is not souls/world/1".into());
    }
    let souls = souls(&meta)?;
    let catalogue = match std::fs::read_to_string(dir.join("bodies.json")) {
        Ok(text) => skills::wear::Catalogue::read(&text)?,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => skills::wear::Catalogue::default(),
        Err(e) => return Err(format!("body-catalogue: {e}")),
    };
    let mut born = born(&meta, &catalogue)?;
    // The body classes its catalogue admits, their grounds cut with the towns (S12).
    let classes: Vec<_> = catalogue.classes().collect();
    let facts = dir.join("facts.json");
    let mut kinds = Vec::new();
    if dir.join("entries").is_dir() {
        entries(&dir.join("entries"), &mut kinds)?;
    }
    stamp("entries");
    let _ = COURSES_CACHE.set(dir.join("facts.courses"));
    // S5: a world's newest checkpoint is read while its facts are built, once (#5513): the engine takes what is read,
    // and the towns and the stream a frozen copy of its tree, which shares the nodes' fields with it.
    let restoring = {
        let d = dir.join("checkpoints");
        std::thread::spawn(move || match d.is_dir() {
            true => answers::restore(&d),
            false => Ok(None),
        })
    };
    // The world's stock (#4837): one that does not read is said, and the world serves with none.
    let stock = worldd::stock::Data::read(&dir).unwrap_or_else(|e| {
        eprintln!("worldd: stock not read ({e}); a take carries nothing");
        None
    });
    let mut built = build_stocked(
        &std::fs::read_to_string(&facts).map_err(io(&facts))?,
        &kinds,
        stock.as_ref(),
        false,
    )?;
    if stock.is_some() {
        println!(
            "stock: {} containers stocked, {} library words",
            built.stock.stocks.len(),
            built.stock.words.len()
        );
    }
    // A Soul's body runs its family's forms (E21, #2791): a wave or a bow on its own body.
    replica::kinds::entry::family_forms(&mut kinds, plain(&built.body_kind));
    let stored_header = if meta.get("fork") == Some(&Json::Bool(true)) {
        let header =
            replica::effects::Header::read(&std::fs::read(dir.join("header")).map_err(io(&dir))?)
                .map_err(refusal)?;
        if header.zone != built.root {
            return Err("served-fork-support-mismatch: the header is another world's".into());
        }
        fork_kinds(&dir, &header, &mut built)?;
        // Every kind the header pins is this build's by its exact pin, or kept by the fork's own kinds text (#7715),
        // so what `adopt` leaves new are the kinds the release's move added since the fork (#6802), which
        // `added_kinds` defines at the first tick.
        let _ = adopt(&mut built, header.clone(), &owners(&dir));
        Some(header)
    } else {
        None
    };
    let name = stored_header.as_ref().map_or_else(
        || instance(built.root),
        |h| {
            format!(
                "{}-{}-{}",
                to_hex(&h.lineage.0),
                to_hex(&h.zone.scope().0),
                h.zone.counter()
            )
        },
    );
    if meta.get("name").and_then(Json::str) != Some(name.as_str()) {
        return Err("world-identity-mismatch".into());
    }
    let moves = match std::fs::read_to_string(dir.join("moves.json")) {
        Ok(t) => json::parse(&t)?,
        Err(_) => Json::Obj(Vec::new()),
    };
    println!(
        "world {name}: {} entries, {} souls",
        kinds.len(),
        souls.len()
    );
    let names: Vec<&str> = built
        .activities
        .iter()
        .map(|a| plain(a.name.as_str()))
        .collect();
    println!("activities: {}", names.join(", "));
    // The newest checkpoint first, so the log is read from its place (K4b): only the records after it are read and
    // held, so a restart's read follows the log since the last checkpoint, never the world's age (#2803). A fork's
    // checkpoint is its authoritative base; any other world's is the one the engine resumes from.
    let engine_restored = restoring
        .join()
        .map_err(|_| "checkpoint-restore-panicked")?
        .map_err(refusal)?;
    let copy = |r: &sim::checkpoint::Restored| sim::checkpoint::Restored {
        tree: r.tree.frozen(),
        root: r.root.clone(),
        rejected: Vec::new(),
        blobs: Default::default(),
    };
    let (fork_restored, newest) = match &stored_header {
        Some(_) => (
            Some(
                engine_restored
                    .as_ref()
                    .map(copy)
                    .ok_or("served-fork-checkpoint-missing")?,
            ),
            None,
        ),
        None => (None, engine_restored.as_ref().map(copy)),
    };
    let place = fork_restored
        .as_ref()
        .or(newest.as_ref())
        .and_then(|r| r.root.log);
    let log_path = dir.join("log");
    let (log, found) = Log::open_at(FileStore::open(&log_path).map_err(refusal)?, EPOCH, place)
        .map_err(refusal)?;
    let store = log.close();
    // The log on the disk, for the readers that start before the checkpoint (the public stream, the shipper, the
    // archive): they read it a batch at a time, so nothing holds the whole log (#2803).
    let disk = OnDisk {
        path: log_path.clone(),
        first: sim::log::compact::read_cut(&log_path)
            .map_err(refusal)?
            .map_or(0, |c| c.at.record),
        end: found.first + found.records.len() as u64,
        at: place.filter(|a| a.record == found.first && a.offset == found.start as u64),
        // As the log's writer takes its first durable place from what it recovers (`Log::open_at`).
        tail: found.header.map(|_| sim::log::At {
            record: found.first + found.records.len() as u64,
            offset: found.end as u64,
            crc: found.last_crc,
        }),
    };
    // A start from the checkpoint's place does not read the log's cut: that it continues the chain is checked here,
    // one batch from it, so a bad cut is still refused at the start (`log-read`), not later by a reader that needs it.
    if let Some(cut) = sim::log::compact::read_cut(&log_path).map_err(refusal)?
        && cut.at.record < found.first
    {
        let (_, reached) = LogReader {
            path: log_path.clone(),
            at: Some(cut.at),
        }
        .batch(cut.at.record, cut.at.record + 1)
        .map_err(refusal)?;
        // Records follow the cut, so none read there means the cut's record does not check.
        if reached <= cut.at.record {
            return Err(format!(
                "log-cut-bad: the log's record {} at its cut does not check",
                cut.at.record
            ));
        }
    }
    stamp("log read from the checkpoint");
    // K16: a world is served under its own header, the one its log names, never one rebuilt from this build's code.
    // A fork's is its `header`, checked above against this build's kinds.
    if stored_header.is_none() {
        // Read from a checkpoint with no part after it (an idle world), the header is checked against the newest
        // part in the log before it, read from the disk a batch at a time: the log kept from its cut, which the
        // compactor bounds, as a start from the cut read it.
        let mut earlier = Vec::new();
        if found.records.iter().all(|b| recorder::is_input(b)) && found.first > disk.first {
            disk.each_from(disk.first, &mut |_, bytes| {
                if !recorder::is_input(bytes) {
                    earlier = vec![bytes.to_vec()];
                }
                Ok(true)
            })
            .map_err(refusal)?;
        }
        let named = if earlier.is_empty() {
            &found.records
        } else {
            &earlier
        };
        let (header, owners) = own_header(&dir, &built, named)?;
        let _ = adopt(&mut built, header, &owners);
    }
    // A fork's checkpoint is its authoritative base. Seed all readers with that base, then replay only later
    // records; imported facts contribute registered geometry/definitions, never replacement world state.
    let started = if let Some(header) = stored_header {
        let restored = fork_restored.ok_or("served-fork-checkpoint-missing")?;
        if restored.root.version.lineage != header.lineage
            || restored.root.version.zone != header.zone
        {
            return Err("served-fork-checkpoint-mismatch".into());
        }
        stamp("checkpoint restore");
        let record = restored.root.record;
        let checkpoint = view_out::capture_checkpoint(
            &dir.join("checkpoints").join(format!("ckpt-{record:020}")),
            &restored.root,
        )
        .map_err(refusal)?;
        let mut initial = Replica::restored(
            header.clone(),
            restored.tree,
            restored.root.version.sequence,
        );
        initial
            .tree_for_seal()
            .set_carried_kinds(built.carried.clone());
        let mut live = initial.frozen();
        let needs_mapping = !initial
            .tree()
            .time()
            .iter()
            .any(|t| matches!(t, TimeEffect::Mapping(_)));
        let mut observer = None;
        let observed_real = answers::now();
        for (offset, bytes) in found.after(record).iter().enumerate() {
            crate::progress();
            if !recorder::is_input(bytes) {
                let part = replica::effects::Part::read(bytes).map_err(refusal)?;
                live.apply(&part).map_err(refusal)?;
                // Only a fully validated durable part may provide an observer before the checkpoint's first clock.
                if needs_mapping && observer.is_none() {
                    observer = first_stream_mapping(
                        &part,
                        &header,
                        record.max(found.first) + offset as u64,
                        observed_real,
                    );
                }
            }
        }
        stamp("log applied");
        built.header = header.clone();
        project_resting(&built, &mut live, &kinds)?;
        let doors = Doors::new(header, built.rules.clone(), live.tree().next());
        let towns = Town::with_planner_classes_on(
            live.tree().frozen(),
            built.ground,
            doors,
            sim::ground::START_THREADS,
            classes.iter().copied(),
        )
        .map_err(|e| format!("the fork's town: {e}"))?;
        stamp("town and planner");
        let resumed = initial.frozen();
        (
            initial,
            Some((resumed, record)),
            observer,
            Some(checkpoint),
            towns,
        )
    } else {
        let mut initial = Replica::start(built.header.stored()).map_err(refusal)?;
        initial
            .tree_for_seal()
            .set_carried_kinds(built.carried.clone());
        // The newest checkpoint that verifies (K5) is where the engine resumes (`answers::start`), so the towns and
        // the views' hub start from it too, with only the log after it applied: a restart's work follows the log
        // since the last checkpoint, never the world's age (#3837). Without one, the log from record 0.
        match newest {
            Some(r) => {
                if r.root.version.lineage != built.header.lineage
                    || r.root.version.zone != built.header.zone
                {
                    return Err("checkpoint-world-mismatch".into());
                }
                if found.first > r.root.record {
                    return Err(format!(
                        "log-compacted-past-checkpoint: the log is kept from record {}, the checkpoint is at {}",
                        found.first, r.root.record
                    ));
                }
                stamp("checkpoint restore");
                let record = r.root.record;
                let mut at =
                    Replica::restored(initial.header().clone(), r.tree, r.root.version.sequence);
                at.tree_for_seal().set_carried_kinds(built.carried.clone());
                let towns = recovered_towns(&built, &at, found.after(record), &classes, &kinds)?;
                (initial, Some((at, record)), None, None, towns)
            }
            None if found.first > 0 => {
                return Err(format!(
                    "log-compacted-past-checkpoint: the log is kept from record {} and no checkpoint verifies",
                    found.first
                ));
            }
            None => {
                let towns = recovered_towns(&built, &initial, &found.records, &classes, &kinds)?;
                (initial, None, None, None, towns)
            }
        }
    };
    // `resumed` is the engine's starting point (a checkpoint's tree and record) when it differs from the stream's.
    let (initial, resumed, stream_mapping, checkpoint, (mut town, mut planner)) = started;
    // New Soul Actions (#4954): the kinds the release's entries upgrade added since the header, defined in the world's
    // history at the first tick; before the activities are served and the rules handed to the engine. The town and the
    // planner commit the edits that change the ground (BUILDSAFE) under their doors' rules, made before: each takes the
    // rules as they are now, a changed added kind at the world's revision included.
    let mut define = added_kinds(&mut built, &town.tree, &kinds);
    let kind_bindings = served_kind_bindings(
        &built,
        replica::kinds::defined::nodes(&town.tree)
            .into_iter()
            .map(|(_, full, bytes)| (full, bytes.is_empty()))
            .collect(),
        &define,
        &kinds,
    );
    // #7309: the activities a creator defined in the world, made as the entries' are, by the same reading; each pinned
    // by a definition of its own at the first tick when the world has none yet (a restart finds the one written then).
    // #7320: every revision's activity is known (one started under an older revision runs on after a restart); the
    // newest is the one served.
    let defined = worldd::activity_kinds::definitions(&town.tree);
    let made =
        worldd::activity_kinds::of_definitions(&worldd::activity_kinds::revisions(&town.tree));
    let older: Vec<Name> = {
        let newest = worldd::activity_kinds::of_definitions(&defined);
        made.iter()
            .filter(|a| !newest.iter().any(|n| n.name == a.name))
            .map(|a| a.name.clone())
            .collect()
    };
    worldd::activity_kinds::admit(
        &mut built.rules.kinds,
        Some(&town.tree),
        &defined,
        &made,
        import_eden::GROUND,
    );
    for a in &made {
        if !built.header.kinds.contains(&a.name)
            && !replica::kinds::defined::defines(&town.tree, &a.name)
        {
            define.push(a.name.clone());
        }
    }
    if !made.is_empty() {
        println!(
            "activities defined in the world: {}",
            made.iter()
                .map(|a| plain(a.name.as_str()))
                .collect::<Vec<_>>()
                .join(", ")
        );
    }
    built.activities.extend(made);
    town.doors.rules.clone_from(&built.rules);
    planner.doors.rules.clone_from(&built.rules);
    let base_record = resumed.as_ref().map_or(0, |(_, r)| *r);
    // The body classes' grounds were cut with the towns (S12), each once, the planner given a copy.
    stamp("body classes");
    // The world's entry (C3): `world.json`'s `entry`, else the first place it lists for a Soul. The ground that holds
    // it is the main ground: a stand point or a restart is never put in ground no walk from there reaches.
    let int = |v: &Json| match v {
        Json::Int(n) => i64::try_from(*n).ok(),
        _ => None,
    };
    let entry = match meta.get("entry").and_then(Json::arr) {
        Some([x, z]) => int(x).zip(int(z)),
        _ => None,
    }
    .or_else(|| souls.first().map(|(_, x, z)| (*x, *z)))
    .map_or(Vec3::ZERO, |(x, z)| Vec3::new(x * 1000, 0, z * 1000));
    town.set_entry(entry);
    // Births by the world's arrival place (`world.json`'s `arrival`, the middle of a place its facts name), else the
    // entry. A named place the facts no longer hold never keeps the world from starting: its Souls arrive at the
    // entry, and the start says why.
    let arrived = match meta.get("arrival") {
        None => None,
        Some(_) => std::fs::read_to_string(&facts)
            .map_err(|e| e.to_string())
            .and_then(|text| arrival(&meta, &text))
            .unwrap_or_else(|e| {
                eprintln!("worldd: arrival-refused: {e}; Souls arrive at the entry");
                None
            }),
    };
    if let Some((x, z)) = arrived {
        println!(
            "worldd: Souls arrive at {} ({:.3},{:.3} m)",
            meta.get("arrival").and_then(Json::str).unwrap_or(""),
            x as f64 / 1000.0,
            z as f64 / 1000.0
        );
    }
    // The creator's own arrival place (#5006) comes first: an operator's `worldd arrival` is told it is overridden.
    if let Some((_, at)) = replica::arrival::point(&town.tree) {
        println!(
            "worldd: the world's creator names where Souls arrive ({:.3},{:.3} m): it overrides world.json's {} while \
             it names one",
            at.x as f64 / 1e6,
            at.z as f64 / 1e6,
            if arrived.is_some() {
                "arrival"
            } else {
                "entry"
            }
        );
    }
    let birth = arrived.map_or(entry, |(x, z)| Vec3::new(x * 1000, 0, z * 1000));
    match town.main_ground() {
        Some((held, dry)) => println!(
            "main ground: the entry's part holds {held} of {dry} dry pieces; the rest is sealed off from it"
        ),
        None => println!("main ground: no dry ground at the entry; no ground is sealed"),
    }
    stamp("main ground");
    let (places, things, all, left, moved) = worldd::places::register(&mut town, &kinds);
    stamp("places registered");
    // #7365: the forms whose walk point no body reaches, worked out once, published beside the entries and read by
    // the acts.
    // #7671: which body classes each place to sit or lie takes, published beside the entries so an agent knows before it walks.
    let place_classes = worldd::place_classes::PlaceClasses::of(&mut town, &kinds, &places);
    stamp("place classes judged");
    let mut no_reach = worldd::no_reach::NoReach::of(&mut town, &kinds);
    // #7681: a thing none of whose places any class can take: its sitting forms, by the place-classes fact.
    no_reach.places_none_take(&town.tree, &kinds, &places, &place_classes);
    let (unreached, no_place, sealed) = no_reach.counts();
    println!(
        "walk points no body reaches: {unreached} forms of things ({no_place} {}, {sealed} {})",
        worldd::no_reach::NO_PLACE,
        worldd::no_reach::NOT_REACHED
    );
    stamp("walk points judged");
    let (not_all, by_class) = place_classes.counts();
    println!(
        "places to sit or lie some body class cannot take: {not_all} ({})",
        by_class
            .iter()
            .map(|(size, n)| format!("{} {n}", size.name()))
            .collect::<Vec<_>>()
            .join(", ")
    );
    let holds = worldd::places::holds(&town, &kinds);
    let runs = worldd::places::runs(&town, &kinds, &places);
    let mut trips = worldd::places::ride_trips(&town, &kinds, &places);
    // A ride that flies a loop from its stop and has no course in the tree (a world seeded before its rides flew: Eden's
    // launch balloon on soul.game) is given its course at the first tick, and its trips end at home as a seeded one's.
    let given = worldd::places::rides_given(&town, &kinds);
    for (thing, _) in &given {
        let node = town.tree.handle(*thing).and_then(|h| town.tree.node(h));
        let ends = node
            .and_then(|n| {
                let name = import_eden::entry_name(n.kind().as_str(), n.fields());
                kinds.iter().find(|(k, _)| k == name)
            })
            .map(|(_, e)| sim::courses::rides::trip_ends(e))
            .unwrap_or_default();
        if !ends.is_empty() && places.iter().any(|p| p.thing == *thing) {
            trips.push((*thing, ends));
        }
        println!(
            "ride given its course at the first tick: {}",
            replica::world_model::show(*thing)
        );
    }
    stamp("places to sit placed");
    for (thing, r) in &runs {
        // As a balloon's loop is printed (`worldd::courses`): where a client's own timetable can be checked.
        println!(
            "ride slot: {} slot {}, lap {} us from {} us, {} stops to get on and off at",
            replica::world_model::show(*thing),
            r.slot,
            r.course.load().map_or(0, |t| t.period),
            r.course.t0,
            r.stops.len()
        );
    }
    let closed_kinds = worldd::closed::Closed::of(&kinds);
    // The declared seats a thing's own shape has none of (#4092), each named, so the line accounts for every one.
    let not_on = not_on_things(&town.tree, &kinds);
    let count = |bare: bool| -> usize {
        not_on
            .iter()
            .filter(|t| t.own.is_empty() == bare)
            .map(|t| t.slots.len())
            .sum()
    };
    let (bare, beyond) = (count(true), count(false));
    for t in &not_on {
        let nums = |v: &[u64]| v.iter().map(u64::to_string).collect::<Vec<_>>().join(", ");
        println!(
            "body slot not on the thing: {} slot {} of {}; its own slots: {}",
            replica::world_model::show(t.thing),
            nums(&t.slots),
            t.entry,
            if t.own.is_empty() {
                "none".to_owned()
            } else {
                nums(&t.own)
            }
        );
    }
    println!(
        "places to sit or lie: {} registered on {} things; {all} body slots declared; {left} with no floor; {bare} on \
         things with no slots of their own; {beyond} past a thing's own slots; {moved} stand points moved to clear ground",
        places.len(),
        things
    );
    // The activities as served (after `adopt`, so by the header's pins), read before the entries become the rules.
    let served_from = kinds.clone();
    // The entries that name the places' slots in the place-classes fact, kept for the edits that judge it again.
    let slot_names = kinds.clone();
    let served_kinds: Vec<_> = built
        .activities
        .iter()
        .filter(|a| !older.contains(&a.name))
        .cloned()
        .collect();
    let served = served_activities(
        &[kinds.as_slice(), defined.as_slice()].concat(),
        &served_kinds,
        &worldd::moves::library().map_err(refusal)?,
    );
    // The world's one parsed kind library (M13, #5512): the checkers, the forms, the engine and the edit checker each
    // keep this copy, never their own.
    let rules = Rules {
        kinds: Arc::new(Json::Obj(kinds)),
        moves,
    };
    // The joined-part rule the world checks every write on (B18, B20 #3356), read from its entries.
    let joined = sim::structure::Structure::from_entries(&rules.kinds);
    let (bays, standing, bearing) = joined.kinds();
    println!(
        "joined parts: bays [{}], standing [{}], bearing [{}]",
        bays.join(", "),
        standing.join(", "),
        bearing.join(", ")
    );
    let bucket = arg(args, "--store")
        .cloned()
        .or_else(|| std::env::var("WORLDD_STORE").ok())
        .or_else(|| std::env::var(directoryd::directory::s3::URL_ENV).ok())
        .filter(|s| !s.trim().is_empty());
    let creator = match &bucket {
        Some(spec) => Some(creator(spec, &built)?),
        None => None,
    };
    // #8253: the world's time zone as its row in the directory names it (the site's registry gives it), else its
    // world.json's; New York with neither.
    let zones = [
        bucket.as_deref().map_or(Ok(None), |spec| {
            directory_time_zone(spec, built.header.lineage.0, built.header.zone)
        }),
        Ok(meta.get("time_zone").and_then(Json::str).map(str::to_owned)),
    ];
    // K16's text store on the disk, `<dir>/log.text` beside the log as `gateway-link` keeps it (O20b, #3523): a
    // world's words outlive a restart, and O20's shipper has them to ship.
    let text = sim::text::Store::open_dir(
        &dir.join("log.text"),
        replica::ids::Minter::new(worldd::words::scope(built.header.lineage)),
    )
    .map_err(|e| format!("the text store: {}", refusal(e)))?;
    let text = Arc::new(text);
    // A removal of a person's words asked while the world runs, taken on a thread of its own (W7, `worldd::removal`).
    worldd::removal::watch(dir.clone(), Arc::clone(&text)).map_err(|e| e.to_string())?;
    let mut off = match &bucket {
        Some(spec) => {
            let machine = arg(args, "--machine")
                .cloned()
                .or_else(|| std::env::var("WORLDD_MACHINE").ok())
                .unwrap_or_else(|| "local".to_owned());
            let parts_from = sim::log::compact::read_cut(&log_path)
                .map_err(refusal)?
                .map_or(0, |c| c.note);
            // R17: no read of the store here ends the world. The claim, the shipper and the archive open on their own
            // threads, tried until the store answers (`shipping` and `archive` in health.json); only a fork's archive
            // base is read before listening, tried the same way.
            Some(off_machine(
                spec,
                &machine,
                &built,
                &name,
                &dir,
                SourceContext {
                    log: &disk,
                    parts_from,
                    checkpoint: checkpoint.as_deref(),
                    text: Arc::clone(&text),
                    closed: closed_kinds.names(),
                },
            )?)
        }
        None => None,
    };
    let off_floors = off.as_ref().map(|o| (o.mark.clone(), o.floor.clone()));
    let (tx, synced) = channel();
    // #6893: how far the world got, records or none, passed on with the records (Handover::handed_to).
    let synced_to = Arc::new(std::sync::atomic::AtomicI64::new(i64::MIN));
    let mut looks = BTreeMap::new();
    imported_births(&dir, initial.header(), &catalogue, &mut born, &mut looks)?;
    let mut cfg = Config::new(built.header.lineage, EPOCH);
    // #6999: a served test's clock. `WORLDD_TEST_CLOCK=1` runs the world in lockstep, its ticks run only when the test
    // asks on `<socket>.clock` (`test_clock_listen`), so each act lands on a named tick and a run repeats. Only the served
    // tests set it; a world served without it runs on the machine's clock.
    let test_clock = std::env::var_os("WORLDD_TEST_CLOCK").is_some_and(|v| v == "1");
    cfg.lockstep = test_clock;
    if test_clock {
        eprintln!("worldd: on a test clock (WORLDD_TEST_CLOCK=1): ticks run only when a test asks");
    }
    // #5378: how long a Soul's client is away before it leaves its activities, ms (a test shortens it; 1 s at least).
    if let Some(ms) = std::env::var("WORLDD_GONE_AFTER_MS")
        .ok()
        .and_then(|s| s.parse::<i64>().ok())
        .filter(|ms| *ms >= 1_000)
    {
        cfg.gone_after = ms * 1000;
    }
    cfg.public_names = Arc::clone(&built.public_names);
    cfg.stocks = Arc::clone(&built.stock.stocks);
    cfg.library_words = Arc::clone(&built.stock.words);
    cfg.closed = closed_kinds.clone();
    let every = arg(args, "--checkpoint-every").map_or(Ok(EVERY), |n| {
        n.parse::<u64>().map_err(|_| "--checkpoint-every <bytes>")
    })?;
    cfg.checkpoints = Some((dir.join("checkpoints"), every));
    cfg.restoring = Some(engine_restored);
    let compact_after = arg(args, "--compact-after")
        .map_or(Ok(crate::compactor::MIN_DEAD), |n| {
            n.parse::<u64>().map_err(|_| "--compact-after <bytes>")
        })?;
    cfg.health = Some(dir.join("health.json"));
    cfg.rate = Some(match arg(args, "--rate") {
        Some(r) => r
            .split_once('/')
            .and_then(|(n, d)| Some((n.trim().parse().ok()?, d.trim().parse().ok()?)))
            .ok_or("--rate <num>/<den>")?,
        None => (1, 1),
    });
    cfg.text = Some(Arc::clone(&text));
    let cfg_text = Some(Arc::clone(&text));
    // Gateway subscriptions have their own off-clock tier, apart from the filesystem stream below. Restore its
    // body, ownership and activity membership indexes before the answers thread can hand it any live part.
    let mut hub = worldd::views::subscription::Hub::with_words(text);
    hub.closed(&closed_kinds);
    hub.roles(
        built
            .activities
            .iter()
            .flat_map(|k| &k.roles)
            .filter_map(|r| r.link.as_ref()),
    );
    hub.seed(resumed.as_ref().map_or(initial.tree(), |(at, _)| at.tree()));
    let feed = worldd::views::served::start_with(hub).map_err(refusal)?;
    for bytes in found.after(base_record) {
        crate::progress();
        if !recorder::is_input(bytes) {
            feed.record(bytes.clone());
        }
    }
    // Every record read at the start is applied: they are given back now, never held for the world's life (#2803).
    drop(found);
    cfg.served = Some(feed.clone());
    worldd::views::served::listen(feed, &socket.with_extension("views")).map_err(refusal)?;
    // O20's shipper for the world's own stores (its words, uploads and removal list, its tokens, the gateway's uploads
    // and its store generation label: #6752), keyed by its lineage as O12's restore reads them back (O20b, #3523);
    // with no bucket set it says so once and ships nothing.
    let lineage = to_hex(&built.header.lineage.0);
    let stores = directoryd::backup::world_stores(&lineage).map_err(refusal)?;
    let strip = format!("worlds/{lineage}/");
    let backup = directoryd::backup::run("worldd", dir.clone(), stores, Default::default(), &strip)
        .map_err(|e| format!("refusing to start: {}", refusal(e)))?;
    println!("{backup}");
    cfg.synced = Some(tx);
    cfg.synced_to = Some(Arc::clone(&synced_to));
    // A failed log or text store ends the process by name; the unit restarts the world from its log (#4134).
    cfg.halted = Some(answers::exit_on_halt());
    // E6's day, night and weather on the world's calendar in its own zone, written at the first tick of a world whose
    // node holds none (C5) or holds another real-time calendar (#8250, `sim::daylight::settle`).
    let (sky, stand_in) = world_sky(built.header.lineage, &zones);
    (cfg.sky, cfg.sky_stand_in) = (Some(sky), stand_in);
    cfg.hatches = hatches(&dir.join("hatches"))?;
    // The engine's own acts (C2) and the activities they run (C30).
    cfg.engine = Some((built.rules.clone(), built.activities.clone()));
    cfg.define = define;
    // With a directory, its authoritative creator (including none) is always used; static metadata is only the
    // standalone seeded-world fallback. A lookup refused above ended the start; one the store did not answer (R17)
    // left no creator known until it does, so edits fail closed meanwhile.
    if let Some(c) = creator {
        cfg.edits = Some(Editing {
            // Not read: the checker takes the creator from `cfg.creator`.
            creator: built.header.zone,
            kinds: built.rules.kinds.clone(),
        });
        cfg.creator = Some(c);
    } else if let Some(c) = meta.get("creator").and_then(Json::str) {
        cfg.edits = Some(Editing {
            creator: creator_of(c)?,
            kinds: built.rules.kinds.clone(),
        });
    }
    let kinds_path = dir.join("world.kinds");
    let kind_bindings = kind_bindings.to_json();
    // The generated text attests this complete record. Older worldd regenerates the text without this annotation,
    // so rollback cannot leave a newer gateway serving a stale binding file. Mixed writes are withheld.
    built.kinds_text.push_str(&format!(
        "# souls-kind-bindings {}\n",
        to_hex(&sha256(kind_bindings.as_bytes()))
    ));
    view_out::write_whole(&dir.join("kind-bindings.json"), kind_bindings.as_bytes())
        .map_err(refusal)?;
    // Whole or not at all: a fork's kept lines are its only copy of a pinned revision a later build makes otherwise.
    view_out::write_whole(&kinds_path, built.kinds_text.as_bytes()).map_err(refusal)?;
    // The activities as this start serves them, which the gateway hands out with the entries (`activities.json`).
    // Whole or not at all: the gateway may read it at any moment.
    let served_path = dir.join(ACTIVITIES_FILE);
    let tmp = served_path.with_extension("json.tmp");
    std::fs::write(&tmp, served.to_json()).map_err(io(&tmp))?;
    std::fs::rename(&tmp, &served_path).map_err(io(&served_path))?;
    cfg.served_activities = Some((served_path, served_from));
    // The forms whose walk point no body reaches (#7365), which the gateway hands out after the entries too.
    let no_reach_path = dir.join(worldd::no_reach::FILE);
    let tmp = no_reach_path.with_extension("json.tmp");
    std::fs::write(&tmp, no_reach.to_json().to_json()).map_err(io(&tmp))?;
    std::fs::rename(&tmp, &no_reach_path).map_err(io(&no_reach_path))?;
    cfg.no_reach = Arc::new(no_reach);
    // Which body classes each place to sit or lie takes (#7671), which the gateway hands out after the entries too.
    // Kept by the world, which judges the places a god's edit touches again and writes it again (#7688).
    let place_classes = worldd::place_classes::Served {
        fact: place_classes,
        path: dir.join(worldd::place_classes::FILE),
        kinds: slot_names,
        dirty: false,
    };
    place_classes.write().map_err(io(&place_classes.path))?;
    cfg.place_classes = Some(place_classes);

    let ground = built.ground;
    cfg.join = Some(Join {
        entry: (ground, birth),
        family: humanoid()?,
        kind: Name::new(&built.body_kind).ok_or("the body's kind")?,
        per_tick: 8,
    });
    // Every reach a birth or a creator's arrival is judged by starts from the town's own entry (#5006).
    cfg.main_entry = town.entry();
    cfg.wear = Some(answers::Wearing {
        catalogue,
        born,
        looks,
    });
    // #8513: a walk never goes to, measures to or turns to a thing in a closed container.
    let walk_closed = Arc::new(closed_kinds.clone());
    cfg.built_bodies = Some(Box::new(move |placed: &Placed, builds| {
        let b = bodies(
            town,
            planner,
            ground,
            entry,
            placed,
            places.clone(),
            runs.clone(),
            builds,
        )
        .map(|mut b| {
            // A balloon's trip ends when it is home again: what its start form set goes back.
            for (thing, ends) in &trips {
                b.slots.trip_ends(*thing, ends.clone());
            }
            for (thing, course) in &given {
                b.slots.give_course(*thing, course.clone());
            }
            // Each place a line of holds leads to is climbed to (#7373).
            for (thing, slot, line, grips) in &holds {
                b.slots.set_holds(*thing, *slot, line.clone());
                b.slots.set_grips(*thing, *slot, grips.clone());
            }
            b.closed = Arc::clone(&walk_closed);
            b
        });
        stamp("places to sit registered");
        b
    }));
    // Capture and validate the public source before answers starts its K5 writer: normal pruning may remove an
    // eligible older checkpoint. The engine still starts from its newest restored state and unchanged clock.
    let views = dir.join("views");
    let key = Key {
        node: built.header.zone,
        level: Level::Full,
        audience: Audience::Everyone,
    };
    let stream_spec = bucket
        .as_deref()
        .map(str::to_owned)
        .unwrap_or_else(|| format!("folder:{}", dir.join(".stream-recovery-store").display()));
    // The world's own objects under the store generation its folder names (#4954), as the shipper's.
    let (stream_world, generation) = placed(&name, &dir)?;
    let stream_store = Patient::new(Generation::new(
        supervisor::bucket::Bucket::from_spec(&stream_spec)
            .map_err(refusal)?
            .for_world(),
        stream_world,
        generation.as_deref(),
    ));
    // R15: the stream's backup to the store, on its own thread with its own client.
    let backup_store = Generation::new(
        supervisor::bucket::Bucket::from_spec(&stream_spec)
            .map_err(refusal)?
            .for_world(),
        stream_world,
        generation.as_deref(),
    );
    // ... and its clean-up of old generations, on another thread with another client (#4954): a slow delete holds
    // back no put. It deletes under the same generation the backup puts under.
    let cleanup_store = Generation::new(
        supervisor::bucket::Bucket::from_spec(&stream_spec)
            .map_err(refusal)?
            .for_world(),
        stream_world,
        generation.as_deref(),
    );
    // ... and the store's identity, kept with the head its backup last confirmed there: a digest of its address (and
    // its generation's place), so a store moved to another bucket or place is learned again rather than fenced on.
    let backup_identity = replica::encode::to_hex(&replica::ids::sha256(
        generation
            .as_deref()
            .map_or_else(|| stream_spec.clone(), |g| format!("{stream_spec} g/{g}/"))
            .as_bytes(),
    ));
    if let Some(seed) = stream_mapping {
        println!(
            "stream: initial mapping from durable record {} effect {}",
            seed.record, seed.sequence
        );
    }
    let mut public_start = view_out::PublicStart {
        root: &views,
        header: &built.header,
        key,
        initial: initial.frozen(),
        // A normal world's stream keeps its own source, the world as built and the log from its own cursor; only a
        // fork's starts from the fork's checkpoint.
        record: if checkpoint.is_some() { base_record } else { 0 },
        checkpoint,
        text: cfg_text,
        names: Some(Arc::clone(&built.public_names)),
        clock_seed: stream_mapping.map(|s| s.mapping),
        history: Some(&disk),
    };
    public_start
        .earlier_legacy_checkpoint(&dir.join("checkpoints"))
        .map_err(refusal)?;
    // The source is chosen; the public stream opens on its own thread below, from these parts.
    let view_out::PublicStart {
        key,
        initial: stream_initial,
        record: stream_record,
        checkpoint: stream_checkpoint,
        text: stream_text,
        names: stream_names,
        clock_seed: stream_clock,
        ..
    } = public_start;
    stamp("before replay");
    #[cfg(debug_assertions)]
    test_part_barrier(&mut cfg);
    #[cfg(debug_assertions)]
    test_seat_delay(&mut cfg);
    #[cfg(feature = "log-stall")]
    let store = crate::log_stall::Stalling::new(store);
    let world = answers::start(initial.frozen(), rules, store, cfg).map_err(refusal)?;
    // On a served test's clock the first tick runs now, as a world on the machine's clock runs it at once: the public
    // stream's first flush, which "listening" waits for, is its records (#6999).
    if test_clock {
        let (done, ran) = std::sync::mpsc::channel();
        let _ = world.events.send(answers::Event::RunTo { tick: 0, done });
        let _ = ran.recv();
    }
    stamp("replay");
    println!(
        "restart: checkpoint {:?}, {} records read, {} applied",
        world.restart.checkpoint, world.restart.read, world.restart.applied
    );
    // The log's compactor (#3837): the bytes every reader has passed go back to the disk.
    let stream_floor = Arc::new(std::sync::atomic::AtomicU64::new(0));
    let (shipped, archive_floor) = off_floors.map_or((None, None), |(m, a)| (Some(m), a));
    // #5487: the sleep watch reads how far shipping has come.
    let ship_mark = shipped.clone();
    watch_disk(dir.clone(), shipped.is_some());
    crate::compactor::spawn(
        log_path.clone(),
        world.durable.clone(),
        crate::compactor::Floors {
            checkpoints: dir.join("checkpoints"),
            stream: Arc::clone(&stream_floor),
            shipped,
            archive: archive_floor,
        },
        compact_after,
    );
    let mut door = world.door();
    let counted = Arc::new(std::sync::atomic::AtomicU64::new(0));
    if test_clock {
        door.counted = Some(Arc::clone(&counted));
    }
    // The directory's word on the Souls (W11b): its file read now, before any intent is served, and again on a change.
    let told = arg(args, "--directory")
        .map(PathBuf::from)
        .unwrap_or_else(|| worldd::directory::beside(&dir.join("tokens")));
    let (answers, answered) = std::sync::mpsc::channel::<Vec<u8>>();
    std::thread::spawn(move || {
        for frame in answered {
            eprintln!(
                "worldd: the directory's intent answered: {}",
                worldd::directory::show(&frame)
            );
        }
    });
    worldd::directory::watch(told, world.events.clone(), answers);
    // A served test's clock stops between its runs by design: no watchdog reads it as stalled (#6999).
    if !test_clock {
        crate::watchdog::watch(world.beat.clone(), world.real, crate::watchdog::LIMIT_MS);
    }
    let views_dir = views.clone();
    // "Listening" means the world takes connections: its engine has started and its clock runs. A connection needs
    // nothing of the public stream, so no start waits for it (#8398): its first flush, synced files on a disk that
    // may stall for seconds each, finishes on its own thread. Until then `health.json`'s `stream` says `recovering`,
    // and a fresh world has no pointer yet (views/world.json), as a restart rebuilding a long history already did.
    measures::STREAM.recovering();
    let stream_header = built.header.clone();
    let stream_history = disk.clone();
    // What a closed container holds stays out of the public stream too (#3948).
    let stream_closed = closed_kinds.clone();
    // The history page's Back to live (#3661): the public stream this world serves now, written before listening.
    public_history_live(
        &dir,
        meta.get("name")
            .and_then(Json::str)
            .ok_or("history-live-invalid")?,
        &built.header,
        &key,
    )?;
    let (stream_tx, stream_rx) = channel::<(u64, Vec<u8>)>();
    // At most [`STREAM_WINDOW`] of records wait in that channel; past it they stay in the log for the stream to read.
    let stream_hand = Handover::gauged(STREAM_WINDOW, &measures::STREAM_QUEUE);
    let stream_handed = Arc::clone(&stream_hand);
    let mut stream_log = LogReader {
        path: disk.path.clone(),
        at: disk.tail,
    };
    // O2 (0.133 S3b): the sleep watch asks the public stream to say the world is still until its next due change.
    let (sleep_tx, sleep_rx) = channel::<crate::sleep::Ask>();
    // #5487: the public stream's backup, once started, which the sleep watch waits on before an alarm.
    let backup_drain: Arc<std::sync::Mutex<Option<view_out::BackupDrain>>> = Arc::default();
    let backup_set = Arc::clone(&backup_drain);
    // Shipping/archive delivery remains independent of a stopped public observer.
    std::thread::Builder::new()
        .name("synced".into())
        .spawn(move || {
            let mut hand = |s: answers::Synced| {
                if let Some(o) = &mut off {
                    o.take(s.record, &s.bytes, s.input);
                }
                stream_handed.hand(&stream_tx, s.record, s.record, s.bytes);
            };
            loop {
                // #6893: read before the channel is emptied, so every record sent before the answers thread said so
                // is handed first; then the stream is told the world got there.
                let to = synced_to.load(std::sync::atomic::Ordering::Acquire);
                match synced.recv_timeout(std::time::Duration::from_millis(10)) {
                    Ok(s) => hand(s),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
                    Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                }
                while let Ok(s) = synced.try_recv() {
                    hand(s);
                }
                if to != i64::MIN {
                    stream_handed.handed_to(to);
                }
            }
        })
        .map_err(|e| e.to_string())?;
    // The public stream recovers its history on its own thread, as it already follows the world there: on a restarted
    // full-Eden fork that replay takes seconds, and the world serves meanwhile; records wait in `stream_rx` (#3746),
    // and past its window in the log.
    // The world's clock, not the machine's: a step of the machine's clock, or one a restart carried (O10), never makes
    // the stream cut a stretch early or hold one late.
    let world_clock = world.real;
    std::thread::Builder::new()
        .name("public-stream".into())
        .spawn(move || {
            view_out::io::count_here();
            let result = (|| -> Result<(), Refusal> {
                let recover = || -> Result<_, Refusal> {
                    let start = view_out::PublicStart {
                        root: &views_dir,
                        header: &stream_header,
                        key,
                        initial: stream_initial.frozen(),
                        record: stream_record,
                        checkpoint: stream_checkpoint.clone(),
                        text: stream_text.clone(),
                        names: stream_names.clone(),
                        clock_seed: stream_clock,
                        history: Some(&stream_history),
                    };
                    // Its recovery reads are the world's start: patient (#1960). Its recovery chain is written to the
                    // spool beside `views/` and backed up to the store behind the stream (R15).
                    let mut writer = patiently(|| {
                        view_out::PublicWriter::open_spooled(
                            start,
                            &stream_store,
                            stream_closed.clone(),
                            Some((
                                view_out::backup_beside(&views_dir),
                                backup_identity.clone(),
                            )),
                        )
                    })?;
                    // Both the pointer and placement bootstrap resolve the existing strict public history export.
                    let history = "history/";
                    let pointer = format!(
                        "{{\"stream\":\"views/{}/\",\"history\":\"{history}\"}}\n",
                        stream::dir(&stream_header, &key)
                    );
                    view_out::write_whole(&views_dir.join("world.json"), pointer.as_bytes())?;
                    // Physical cursor includes input records; public effect versions are independently validated by
                    // the observer.
                    writer.bridge_to(stream_history.first)?;
                    stream_history.each_from(writer.source_cursor(), &mut |record, bytes| {
                        if record >= writer.source_cursor() {
                            writer.push(record, bytes)?;
                        }
                        Ok(true)
                    })?;
                    writer.flush()?;
                    Ok(writer)
                };
                // R12: a refused recovery (the store out of reach or refusing, as a read past its cap did on 23 Nov)
                // never ends the world, which systemd would only start again into the same refusal. It stays up,
                // degraded: no public pointer, so no viewers; `health.json` names the fault; tried again with back-off
                // until the store answers. Records wait in `stream_rx` meanwhile, and past its window in the log.
                measures::STREAM.recovering();
                let mut tries = 0u64;
                let mut writer = loop {
                    match recover() {
                        Ok(w) => break w,
                        Err(e) => {
                            tries += 1;
                            let wait = STREAM_RETRY_MS[(tries as usize - 1).min(STREAM_RETRY_MS.len() - 1)];
                            let fault = refusal(e);
                            // Degraded before the pointer goes: the main thread's check of it reads both.
                            measures::STREAM.degraded(&fault, tries, wait);
                            let _ = std::fs::remove_file(views_dir.join("world.json"));
                            eprintln!(
                                "worldd: the public stream is degraded, no viewers: {fault}; try {tries} refused, the next in {wait} ms"
                            );
                            // The wait, answering each ask to sleep meanwhile: a degraded stream writes no sleeping
                            // pointer, so the world stays awake.
                            for _ in 0..wait / 100 {
                                if let Ok((_, answer)) =
                                    sleep_rx.recv_timeout(std::time::Duration::from_millis(100))
                                {
                                    let _ = answer.send(Err(format!("stream-degraded: {fault}")));
                                }
                            }
                        }
                    }
                };
                // An ask made during the last try is as old as that try, its asker likely gone: answered no, never
                // taken for a sleep the world would not make (the stream would stop with it).
                while let Ok((_, answer)) = sleep_rx.try_recv() {
                    let _ = answer.send(Err("stream-recovering: asked before it served".to_owned()));
                }
                // #6893: until the world says how far it handed (`taken_to`, once the catch-up queued meanwhile is
                // taken), an idle stays within what the recovered stream holds.
                writer.reached_restored();
                measures::STREAM.serving();
                if tries > 0 {
                    eprintln!("worldd: the public stream recovered after {tries} refused tries");
                }
                // R15: from here the store is the backup's: a stall or refusal delays only it, never a part.
                measures::BACKUP.backup(&view_out::BackupState::Current);
                writer.back_up(
                    backup_store,
                    cleanup_store,
                    Box::new(|state| measures::BACKUP.backup(&state)),
                )?;
                *backup_set.lock().unwrap_or_else(|p| p.into_inner()) = writer.drainer();
                // From here each part's files are written, synced and named on a thread beside this one, in the order
                // cut, while this one cuts the next (2 Dec: at 1,000 agents this thread was busy 98 % of its time, most
                // of it waiting on those syncs, and viewers fell minutes behind). Its queue: `stream_files`.
                writer.write_beside()?;
                // ... and a stop (SIGTERM, SIGINT) gives it up to 8 s to hold the spool's head first, inside the
                // unit's 10 s stop timeout; best effort.
                // A stopping world cuts nothing new: the stream thread is asked to stop cutting first, the part writer
                // finishes what was cut, and the drain backs up what is spooled.
                let stopping = Arc::new((
                    std::sync::atomic::AtomicBool::new(false),
                    std::sync::atomic::AtomicBool::new(false),
                ));
                if let Some(d) = writer.drainer() {
                    let stopping = Arc::clone(&stopping);
                    crate::stopped::on_stop(move |_| {
                        use std::sync::atomic::Ordering;
                        stopping.0.store(true, Ordering::Release);
                        let parked = std::time::Instant::now() + std::time::Duration::from_secs(1);
                        while !stopping.1.load(Ordering::Acquire) && std::time::Instant::now() < parked {
                            std::thread::sleep(std::time::Duration::from_millis(5));
                        }
                        let held = d.drain(std::time::Duration::from_secs(8));
                        eprintln!(
                            "worldd: the public stream's backup {} before the stop",
                            if held { "is current" } else { "is still behind" }
                        );
                    });
                }
                let published = |w: &view_out::PublicWriter<_>| {
                    stream_floor.store(w.durable_cursor(), std::sync::atomic::Ordering::Relaxed);
                    if let Some(at) = w.shown_wall_ms() {
                        measures::STREAM_SHOWN_WALL_MS.store(at, std::sync::atomic::Ordering::Relaxed);
                    }
                };
                published(&writer);
                stamp("public stream");
                // Whether the last batch read from the log left more there: the next is read at once.
                let mut reading = false;
                loop {
                    // Stopping (SIGTERM, SIGINT): nothing more is cut or published; the process ends from the stop.
                    if stopping.0.load(std::sync::atomic::Ordering::Acquire) {
                        // What was cut is written first, so the drain backs it up (best effort: the stop waits 1 s).
                        let _ = writer.wait_written();
                        stopping.1.store(true, std::sync::atomic::Ordering::Release);
                        loop {
                            std::thread::park();
                        }
                    }
                    let wait = std::time::Duration::from_millis(if reading { 0 } else { 20 });
                    match stream_rx.recv_timeout(wait) {
                        Ok((record, bytes)) => {
                            stream_hand.took(bytes.len());
                            if record >= writer.source_cursor() {
                                writer.push(record, &bytes)?;
                            }
                            // What is already waiting first: a writer behind would cut a part a record (#3799).
                            while let Ok((record, bytes)) = stream_rx.try_recv() {
                                stream_hand.took(bytes.len());
                                if record >= writer.source_cursor() {
                                    writer.push(record, &bytes)?;
                                }
                            }
                        }
                        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                            // What was left in the log first; what it has is flushed whether or not that read.
                            let left = (|| -> Result<(), Refusal> {
                                while stream_from_log(&stream_hand, &mut stream_log, &mut |record, bytes| {
                                    if record >= writer.source_cursor() {
                                        writer.push(record, bytes)?;
                                    }
                                    Ok(())
                                })? {}
                                Ok(())
                            })();
                            writer.flush()?;
                            writer.wait_written()?;
                            return left;
                        }
                        // The channel is empty: what was sent before records were left in the log is taken, so
                        // those come next, a batch at a time (#2803).
                        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                            reading = stream_from_log(&stream_hand, &mut stream_log, &mut |record, bytes| {
                                if record >= writer.source_cursor() {
                                    writer.push(record, bytes)?;
                                }
                                Ok(())
                            })?;
                        }
                    }
                    // Going to sleep (S4w, #2731): what is waiting first, then the pointer still until `due`; once
                    // written, the world exits and this thread with it. Refused (`stream-sleep`): it stays awake.
                    if let Ok((due, answer)) = sleep_rx.try_recv() {
                        // Each record handed is in the channel or left in the log: the channel is emptied, a batch of
                        // the log is read, and so on until neither holds one.
                        loop {
                            while let Ok((record, bytes)) = stream_rx.try_recv() {
                                stream_hand.took(bytes.len());
                                if record >= writer.source_cursor() {
                                    writer.push(record, &bytes)?;
                                }
                            }
                            if !stream_from_log(&stream_hand, &mut stream_log, &mut |record, bytes| {
                                if record >= writer.source_cursor() {
                                    writer.push(record, bytes)?;
                                }
                                Ok(())
                            })? {
                                break;
                            }
                        }
                        let slept = writer.sleep(world_clock.now_us(), due).map_err(refusal);
                        let done = slept.is_ok();
                        // R15: before the world exits to sleep, its backup is given a little time to hold the spool's
                        // head, so a move finds the store current; best effort, and well inside the sleep watch's own
                        // wait for this answer (`sleep.rs` STREAM_WITHIN, 5 s).
                        if done && let Some(d) = writer.drainer() {
                            d.drain(SLEEP_DRAIN);
                        }
                        // The sleep is taken only when the watch hears it; one that gave up waiting stays awake, and so
                        // does the stream: its next idle writes the pointer without the sleep.
                        let heard = answer.send(slept).is_ok();
                        published(&writer);
                        if done && heard {
                            return Ok(());
                        }
                    }
                    // #6893: how far the world got, once every record it handed is taken; idle stays within it.
                    if let Some(to) = stream_hand.taken_to() {
                        writer.reached(to);
                    }
                    writer.idle(world_clock.now_us())?;
                    published(&writer);
                    // #6808: the world list's `activities`, from this thread's copy every 10 s of world time.
                    if let Some(n) = writer.activities(world_clock.now_us()) {
                        measures::ACTIVITIES.set(Some(n));
                    }
                }
            })();
            if let Err(e) = result {
                let fault = refusal(e);
                measures::STREAM.stopped(&fault);
                // Nothing counts the activities any more: unknown, not the last count.
                measures::ACTIVITIES.set(None);
                eprintln!("worldd: the public stream stopped, the world goes on: {fault}");
            }
        })
        .map_err(|e| e.to_string())?;
    // The clock runs: its first tick is done, after it reports the state this start resumes from (`worldd: started at
    // tick`). Without this a start could say listening before the clock had started.
    while world.beat.read().0 < 0 {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    let _ = std::fs::remove_file(&socket);
    let listener = UnixListener::bind(&socket).map_err(io(&socket))?;
    if test_clock {
        test_clock_listen(
            &socket.with_extension("clock"),
            world.events.clone(),
            counted,
        )?;
    }
    stamp("listening");
    println!("listening {}", socket.display());
    LISTENED.store(true, std::sync::atomic::Ordering::Release);
    crate::ready();
    give_back_start_up_memory();
    // A backlog of ticks that waited for the disk gives its memory back once answered (`answers::GiveBack`).
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    let _ = answers::TRIM.set(|| {
        // SAFETY: malloc_trim takes glibc's own arena locks and only returns free pages; it reads no Rust state.
        unsafe { libc::malloc_trim(0) };
    });
    // O2 (0.133 S3b): asleep when still and nothing is due for a minute (`sleep.rs`).
    if let Some(alarms) = arg(args, "--sleep") {
        let name = arg(args, "--world-name").cloned().unwrap_or_else(|| {
            dir.file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned())
        });
        crate::sleep::watch(
            name,
            PathBuf::from(alarms),
            Arc::clone(&world.quiet),
            world.durable.clone(),
            world.real,
            sleep_tx,
            STARTED.get().map_or(0, |t| {
                i64::try_from(t.elapsed().as_micros()).unwrap_or(i64::MAX)
            }),
            ship_mark,
            backup_drain,
        );
    }
    for stream in listener.incoming().flatten() {
        let door = door.clone();
        std::thread::spawn(move || answers::serve(door, stream));
    }
    Ok(())
}

/// #8305: a debug build's slow edit checker, as the part barrier below is a debug build's: each seating's check (a
/// raise's or a set-in's end) returns `$WORLDD_TEST_SEAT_DELAY_MS` of real time later, so a test can show a world that
/// ticks faster than its checker answers. Unset (or beside the part barrier, which has the one hook), nothing is
/// installed; a release build has no such code.
#[cfg(debug_assertions)]
fn test_seat_delay(cfg: &mut Config) {
    if std::env::var_os("WORLDD_TEST_PART_BARRIER").is_some() {
        return;
    }
    let Some(ms) = std::env::var("WORLDD_TEST_SEAT_DELAY_MS")
        .ok()
        .and_then(|s| s.parse::<u64>().ok())
    else {
        return;
    };
    cfg.test_part_checked(move |ready, _| {
        if ready.step == worldd::assembly::Step::Seated {
            std::thread::sleep(std::time::Duration::from_millis(ms));
        }
    });
}

/// A debug build's deliberate crash cut, as the clock-step and shipping-panic test injections are.
/// The isolated test parent writes the exact [activity, intent, actor] request, observes successful
/// native preparation, then kills this process. There is deliberately no timeout that commits it.
#[cfg(debug_assertions)]
fn test_part_barrier(cfg: &mut Config) {
    let Some(dir) = std::env::var_os("WORLDD_TEST_PART_BARRIER").map(PathBuf::from) else {
        return;
    };
    cfg.test_part_checked(move |ready, maps_prepared| {
        if ready.step != worldd::assembly::Step::GenericLanding || !maps_prepared {
            return;
        }
        let Some((intent, actor)) = ready.by else {
            return;
        };
        let expected = Value::Array(vec![
            ready.activity.to_value(),
            intent.to_value(),
            actor.to_value(),
        ]);
        let bytes = loop {
            match std::fs::read(dir.join("request")) {
                Ok(bytes) => break bytes,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                Err(e) => panic!("part barrier request: {e}"),
            }
        };
        if decode(&bytes).expect("part barrier request encoding").value != expected {
            return;
        }
        let acknowledgment = encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Text(Name::new("GenericLanding").expect("fixed test step")),
            ),
            (2, expected),
            (3, Value::Uint(1)), // successful PreparedMaps, before Event::Part
        ])))
        .expect("part barrier ack encoding");
        let mut ack = std::fs::File::create(dir.join("prepared.tmp")).expect("part barrier ack");
        ack.write_all(&acknowledgment)
            .expect("part barrier ack bytes");
        ack.sync_all().expect("part barrier ack durable");
        std::fs::rename(dir.join("prepared.tmp"), dir.join("prepared"))
            .expect("part barrier ack published");
        loop {
            std::thread::park();
        }
    });
}

/// How long a served test's clock waits for the intents a run names before it runs without them (#6999).
const TEST_CLOCK_WAIT: std::time::Duration = std::time::Duration::from_secs(5);

/// #6999: a served test's clock, on its own socket beside the gateway's (only with `WORLDD_TEST_CLOCK=1`). Each request
/// is 16 bytes, big-endian: the tick to run to (`i64`) and how many intents the world must have been handed first
/// (`u64`, every intent the test sent, so none lands a tick late). The world runs every tick up to it, in lockstep,
/// then answers: the tick it stands at (`i64`), the state hash there (32 bytes), the intents it has been handed (`u64`),
/// and each answer frame sent since the last request (`u32` count, then each as a `u32` length and its bytes). The
/// test's waits are these runs, so a run of the test repeats tick for tick. An intent the gateway answers itself (a
/// refusal of its own) or holds back never reaches the world: the world waits [`TEST_CLOCK_WAIT`] for it, says so and
/// runs on.
fn test_clock_listen(
    path: &Path,
    events: std::sync::mpsc::Sender<answers::Event>,
    counted: Arc<std::sync::atomic::AtomicU64>,
) -> Result<(), String> {
    use std::io::Read as _;
    let _ = std::fs::remove_file(path);
    let listener = UnixListener::bind(path).map_err(io(path))?;
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            loop {
                let mut ask = [0u8; 16];
                if stream.read_exact(&mut ask).is_err() {
                    break;
                }
                let tick = i64::from_be_bytes(ask[..8].try_into().unwrap_or([0; 8]));
                let after = u64::from_be_bytes(ask[8..].try_into().unwrap_or([0; 8]));
                // An intent the gateway answers itself or holds back never reaches the world: after `WAIT` the run
                // goes on, said here, and the reply's count lets the test take it as the new start.
                let asked = std::time::Instant::now();
                while counted.load(std::sync::atomic::Ordering::Acquire) < after {
                    if asked.elapsed() > TEST_CLOCK_WAIT {
                        eprintln!(
                            "test clock: {} of {after} intents reached the world in {} s; the run goes on",
                            counted.load(std::sync::atomic::Ordering::Acquire),
                            TEST_CLOCK_WAIT.as_secs()
                        );
                        break;
                    }
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                let (done, ran) = std::sync::mpsc::channel();
                if events.send(answers::Event::RunTo { tick, done }).is_err() {
                    return;
                }
                let Ok(ran) = ran.recv() else { return };
                let mut out = ran.tick.to_be_bytes().to_vec();
                out.extend(ran.state);
                out.extend(
                    counted
                        .load(std::sync::atomic::Ordering::Acquire)
                        .to_be_bytes(),
                );
                out.extend((ran.answered.len() as u32).to_be_bytes());
                for f in &ran.answered {
                    out.extend((f.len() as u32).to_be_bytes());
                    out.extend(f);
                }
                if stream.write_all(&out).is_err() {
                    break;
                }
            }
        }
    });
    Ok(())
}

#[cfg(test)]
fn stream_writer(
    views: &Path,
    header: &Header,
    key: &Key,
    initial: &replica::effects::State,
    restored: bool,
    real: i64,
    mapping: Option<StreamMapping>,
) -> Result<Writer, String> {
    let anchor = (real, (real / 1000) as u64);
    if restored {
        match mapping {
            Some(seed) => {
                Writer::resume_with_mapping(views, header, key, anchor, initial, seed.mapping)
            }
            None => Writer::resume(views, header, key, anchor, initial),
        }
        .map_err(refusal)
    } else {
        Writer::create(views, header, key, anchor).map_err(refusal)
    }
}

#[derive(Clone, Copy)]
struct StreamMapping {
    mapping: Mapping,
    record: u64,
    sequence: u64,
}

/// Called only after the existing live-copy replay has validated this whole canonical part.
fn first_stream_mapping(
    part: &replica::effects::Part,
    header: &Header,
    record: u64,
    real: i64,
) -> Option<StreamMapping> {
    for effect in &part.effects {
        if effect.envelope.node == header.zone
            && effect.envelope.audience == Audience::Everyone
            && let replica::effects::Body::Time(time) = &effect.body
        {
            for t in time {
                if let TimeEffect::Mapping(mapping) = t
                    && mapping.real_us <= real
                {
                    return Some(StreamMapping {
                        mapping: *mapping,
                        record,
                        sequence: effect.envelope.sequence,
                    });
                }
            }
        }
    }
    None
}

#[cfg(test)]
fn replay_stream(tier: &Tier, found: &sim::log::Recovered, base_record: u64) {
    for (k, bytes) in found.records.iter().enumerate() {
        let record = found.first + k as u64;
        if record >= base_record && !recorder::is_input(bytes) {
            tier.offer(record, bytes.clone());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// #4092: every body slot the entries declare is registered or counted under one reason. A one-seat tier naming
    /// the two-seat bench entry offers its slot 1, not 2; a toilet whose def has no slots offers none of its entry's; a
    /// pew with both slots offers both. Each kind is named unlike its entry (`core:toilet` would be `eden:toilet`'s own).
    #[test]
    fn every_declared_seat_is_offered_or_named_with_its_reason() {
        let thing = |id: &str, r: &str, entry: &str, slots: &str| {
            format!(
                r#"{{"id": "{id}", "def": "{r}", "ref": "{r}", "parent": null, "pose": [0, 0, 0, 0],
                "world": [0, 0, 0, 0], "scale_ppm": 1000000, "entry": "{entry}", "slots": [{slots}]}}"#
            )
        };
        let slot = |n: u8, x: i32| {
            format!(r#"{{"n": {n}, "id": "s{n}", "kind": "sit", "at": [{x}, 450, 0], "yaw": 0}}"#)
        };
        let facts = format!(
            r#"{{"format": "souls/import-eden/1",
            "kinds": [{{"ref": "core-tier@2", "hash": "aa", "name": "core:mars_tier", "form": "point"}},
                      {{"ref": "core-toilet@1", "hash": "bb", "name": "core:mars_toilet", "form": "point"}},
                      {{"ref": "core-pew@1", "hash": "cc", "name": "core:mars_pew", "form": "point"}}],
            "things": [{}, {}, {}],
            "doors": [], "places": [], "bake": {{}}, "byRef": {{}}}}"#,
            thing("e_tier", "core-tier@2", "eden:bench", &slot(1, 0)),
            thing("e_toilet", "core-toilet@1", "eden:toilet", ""),
            thing(
                "e_pew",
                "core-pew@1",
                "eden:bench",
                &format!("{}, {}", slot(1, -300), slot(2, 300))
            ),
        );
        let im = import_eden::load(&facts).expect("loads");
        let entry = |text: &str| json::parse(text).expect("an entry");
        let kinds = vec![
            (
                "eden:bench".to_owned(),
                entry(
                    r#"{"kind": "eden:bench", "slots": {
                    "left": {"admits": "body", "posture": "sit", "at_mm": [-300, 450, 0], "stand": "fl"},
                    "right": {"admits": "body", "posture": "sit", "at_mm": [300, 450, 0], "stand": "fr"}},
                  "points": {"fl": {"role": "stand", "at_mm": [-300, 0, 600]},
                             "fr": {"role": "stand", "at_mm": [300, 0, 600]}}}"#,
                ),
            ),
            (
                "eden:toilet".to_owned(),
                entry(
                    r#"{"kind": "eden:toilet", "slots": {
                    "s": {"admits": "body", "posture": "sit", "at_mm": [0, 420, 0], "stand": "f"}},
                  "points": {"f": {"role": "stand", "at_mm": [0, 0, 600]}}}"#,
                ),
            ),
        ];
        let (found, all) = import_eden::body_slots(&im.tree, &kinds);
        let mut offered: Vec<_> = found.iter().map(|s| (s.thing, s.slot)).collect();
        offered.sort();
        let (tier, toilet, pew) = (im.nodes["e_tier"], im.nodes["e_toilet"], im.nodes["e_pew"]);
        let mut want = vec![(tier, 1u64), (pew, 1), (pew, 2)];
        want.sort();
        assert_eq!(offered, want);
        let mut not_on = not_on_things(&im.tree, &kinds);
        not_on.sort_by_key(|t| t.thing != tier);
        assert_eq!(
            not_on,
            vec![
                NotOnThing {
                    thing: tier,
                    entry: "eden:bench".into(),
                    slots: vec![2],
                    own: vec![1],
                },
                NotOnThing {
                    thing: toilet,
                    entry: "eden:toilet".into(),
                    slots: vec![1],
                    own: vec![],
                },
            ]
        );
        // Every declared slot is offered or named: 5 declared, 3 offered, 2 named.
        let named: usize = not_on.iter().map(|t| t.slots.len()).sum();
        assert_eq!((all, found.len() + named), (5, 5));
    }

    /// #6481: the two shaped entries read their shapes, and a proposal lasts what the kind says (`roles.lasts_s`), else
    /// three minutes for a kind with a shape; a `lasts_s` that is not a whole number of seconds above zero is refused.
    #[test]
    fn i6481_a_kind_says_how_long_its_proposal_lasts() {
        let read = |t: &str| json::parse(t).unwrap();
        let ring = read(include_str!(
            "../../../../content/kinds/story_circle/oral_story_circle.json"
        ));
        let rows = read(include_str!(
            "../../../../content/kinds/calisthenics/group_jumping_jacks.json"
        ));
        let kinds = activity_kinds(&[
            ("eden:a".to_owned(), ring.clone()),
            ("eden:b".to_owned(), rows),
        ])
        .unwrap();
        for k in &kinds {
            assert!(
                k.roles.iter().any(|r| r.shape.is_some()),
                "{}",
                k.name.as_str()
            );
            assert_eq!(k.proposal_lasts, 180_000_000);
        }
        let with = |v: &str| {
            let mut e = ring.clone();
            if let Json::Obj(top) = &mut e
                && let Some((_, Json::Obj(roles))) = top.iter_mut().find(|(k, _)| k == "roles")
            {
                roles.push(("lasts_s".to_owned(), json::parse(v).unwrap()));
            }
            activity_kinds(&[("eden:a".to_owned(), e)])
        };
        assert_eq!(with("90").unwrap()[0].proposal_lasts, 90_000_000);
        assert!(with("0").is_err());
        assert!(with("\"long\"").is_err());
    }

    /// 0.134 T1, T2 and T3: each `content/kinds/together` entry is an activity kind of two roles, each aiming the entry's move at
    /// the other, and the world serves each by its name (`activities.json`), so a client offers it with no pin of its own.
    #[test]
    fn t1_together_entries_are_the_activity_kinds_the_client_offers() {
        let read = |t: &str| json::parse(t).unwrap();
        let entries = vec![
            (
                "eden:dance_together".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/dance_together.json"
                )),
            ),
            (
                "eden:handshake".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/handshake.json"
                )),
            ),
            (
                "eden:high_five".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/high_five.json"
                )),
            ),
            (
                "eden:hug".to_owned(),
                read(include_str!("../../../../content/kinds/together/hug.json")),
            ),
            (
                "eden:hold_hands".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/hold_hands.json"
                )),
            ),
            (
                "eden:follow".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/follow.json"
                )),
            ),
        ];
        let kinds = activity_kinds(&entries).unwrap();
        for (k, mv) in kinds
            .iter()
            .zip(["dance", "", "handshake", "high_five", "hold_hand", "hug"])
        {
            println!("{}", k.name.as_str());
            assert_eq!(k.roles.len(), 2);
            // 0.135 G2: following names no move; its first role follows.
            if mv.is_empty() {
                assert!(k.roles.iter().all(|r| r.mv.is_none()));
                assert_eq!(k.follows.as_ref().map(Name::as_str), Some("eden:one"));
                continue;
            }
            assert_eq!(k.follows, None);
            // 0.135 G3: hold hands' two stand shoulder to shoulder, facing one way. #7534: the dance's others stand in a
            // ring sized by who joined, 1 m apart, facing its middle, in place of a list of eight.
            if mv == "hold_hand" {
                let s: Vec<(Vec3, i64)> = k.roles.iter().flat_map(|r| r.stands.clone()).collect();
                assert_eq!(
                    s,
                    vec![
                        (Vec3::new(-290_000, 0, 0), 0),
                        (Vec3::new(290_000, 0, 0), 0)
                    ]
                );
            }
            if mv == "dance" {
                assert_eq!(k.roles.iter().map(|r| r.stands.len()).sum::<usize>(), 0);
                let ring = k.roles[1]
                    .shape
                    .as_ref()
                    .expect("the dance's others in a shape");
                assert!(
                    matches!(ring.shape, replica::arrange::Shape::Ring)
                        && ring.apart == Some(1_000_000)
                        && matches!(ring.facing, replica::arrange::Facing::Centre),
                    "a ring 1 m apart facing its middle: {ring:?}"
                );
            }
            // 0.134 T3: the dance takes up to its links' 31 (#7534), on the beat; each touch is a pair.
            let dance = mv == "dance";
            assert_eq!(
                (k.most, k.beat),
                if dance { (31, true) } else { (2, false) }
            );
            for r in &k.roles {
                assert_eq!(
                    r.mv.as_ref().map(Name::as_str),
                    Some(format!("souls:{mv}").as_str())
                );
            }
        }
        // 0.135 G3: and 0.135 E1's two, whose pins hold their stands too.
        let more = [
            (
                "eden:fist_bump".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/fist_bump.json"
                )),
            ),
            (
                "eden:harvest_together".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/together/harvest_together.json"
                )),
            ),
        ];
        // The client offers them by the names the world serves (`activities.json`), never its own copy of a pin.
        let all: Vec<_> = entries.iter().chain(&more).cloned().collect();
        let kinds: Vec<_> = kinds
            .into_iter()
            .chain(activity_kinds(&more).unwrap())
            .collect();
        let served = served_activities(&all, &kinds, &worldd::moves::library().unwrap());
        assert_eq!(
            served.get("format").and_then(Json::str),
            Some("souls-activities/1")
        );
        let list = served.get("activities").and_then(Json::arr).unwrap();
        assert_eq!(list.len(), kinds.len());
        for (a, k) in list.iter().zip(&kinds) {
            assert_eq!(a.get("name").and_then(Json::str), Some(k.name.as_str()));
        }
        let one = |kind: &str| {
            list.iter()
                .find(|a| a.get("kind").and_then(Json::str) == Some(kind))
                .unwrap()
        };
        let hug = one("eden:hug");
        assert_eq!(hug.get("word").and_then(Json::str), Some("hug"));
        assert_eq!(
            hug.get("card").and_then(Json::str),
            Some("A hug for two: offer it, and it starts when the other accepts.")
        );
        assert_eq!(hug.get("offerer").and_then(Json::str), Some("eden:one"));
        assert_eq!(hug.get("asks"), Some(&Json::Int(1)));
        assert!(
            hug.get("near_m").is_some() && hug.get("at").is_none(),
            "a hug is anywhere, within its reach"
        );
        // #7534: its others stand in a ring sized by who joined, up to its link's 30.
        assert_eq!(one("eden:dance_together").get("asks"), Some(&Json::Int(30)));
        assert!(
            one("eden:dance_together").get("near_m").is_none(),
            "a dance checks no distance"
        );
        assert!(
            one("eden:follow").get("near_m").is_none(),
            "following checks no distance"
        );
        assert_eq!(
            one("eden:harvest_together").get("at").and_then(Json::str),
            Some("eden:harvest_together"),
            "a harvest is played at its basket"
        );
    }

    /// #6373: what a role needs, whether it turns and who may offer are read from the entry, never from its shape. The
    /// carry offers in its front, needs none at its side and turns nobody; the hall panel (three roles, 125 members, as
    /// the carry's shape was) is not offered, its first role taking four places; frisbee's three one each take is.
    #[test]
    fn roles_least_turns_and_offerer_come_from_the_entry() {
        let read = |t: &str| json::parse(t).unwrap();
        let entries = [
            (
                "mars:carry".to_owned(),
                read(include_str!(
                    "../../../../content/kinds/construction/carry.json"
                )),
            ),
            (
                "eden:hall_panel".to_owned(),
                read(include_str!("../../../../content/kinds/hall/panel.json")),
            ),
            (
                "eden:frisbee".to_owned(),
                read(include_str!("../../../../content/kinds/play/frisbee.json")),
            ),
        ];
        let kinds = activity_kinds(&entries).unwrap();
        let of = |k: &str| {
            kinds
                .iter()
                .find(|a| a.name.as_str().starts_with(&format!("{k}_activity@")))
                .unwrap()
        };
        let facts = |k: &ActivityKind| -> Vec<(String, usize, usize, bool)> {
            k.roles
                .iter()
                .map(|r| (r.name.as_str().to_owned(), k.places(r), r.least, r.turns))
                .collect()
        };
        let row = |n: &str, p, l, t| (n.to_owned(), p, l, t);
        let carry = of("mars:carry");
        assert_eq!(
            facts(carry),
            [
                row("mars:front", 1, 1, false),
                row("mars:back", 1, 1, false),
                row("mars:side", 4, 0, false)
            ]
        );
        let offerer = |k: &ActivityKind| k.offerer().map(|r| r.name.as_str().to_owned());
        assert_eq!(offerer(carry).as_deref(), Some("mars:front"));
        let panel = of("eden:hall_panel");
        assert_eq!(
            facts(panel),
            [
                row("eden:speaker", 4, 1, true),
                row("eden:listener", 120, 0, true),
                row("eden:moderator", 1, 1, true)
            ]
        );
        assert_eq!((panel.most, offerer(panel)), (125, None));
        let frisbee = of("eden:frisbee");
        assert_eq!(offerer(frisbee).as_deref(), Some("eden:end_a"));
        assert_eq!(
            frisbee.roles.iter().map(|r| r.least).collect::<Vec<_>>(),
            [1, 1, 0]
        );
        // The served facts say the same: the panel has no offerer.
        let served = served_activities(&entries, &kinds, &worldd::moves::library().unwrap());
        let list = served.get("activities").and_then(Json::arr).unwrap();
        let said = |k: &str| {
            list.iter()
                .find(|a| a.get("kind").and_then(Json::str) == Some(k))
                .and_then(|a| a.get("offerer"))
                .and_then(Json::str)
                .map(str::to_owned)
        };
        assert_eq!(said("mars:carry").as_deref(), Some("mars:front"));
        assert_eq!(said("eden:hall_panel"), None);
        assert_eq!(said("eden:frisbee").as_deref(), Some("eden:end_a"));
    }

    #[test]
    fn v9b_public_history_live_binds_restored_header_and_refuses_unsafe_exports() {
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local")
            .join(format!("v9b-history-live-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut header = archive::script::world(0, 0, None).header;
        let key = Key {
            node: header.zone,
            level: Level::Full,
            audience: Audience::Everyone,
        };
        public_history_live(&dir, "original-instance", &header, &key).unwrap();
        let read = || std::fs::read_to_string(dir.join("history/live")).unwrap();
        let first = read();
        let locator = json::parse(&first).unwrap();
        assert_eq!(
            locator.get("world").and_then(Json::str),
            Some("original-instance")
        );
        assert_eq!(
            locator.get("lineage").and_then(Json::str),
            Some(to_hex(&header.lineage.0).as_str())
        );
        let expected = format!("../views/{}/", stream::dir(&header, &key));
        assert_eq!(
            locator.get("stream").and_then(Json::str),
            Some(expected.as_str())
        );
        assert!(expected.ends_with("/1/everyone/"));
        public_history_live(&dir, "original-instance", &header, &key).unwrap();
        assert_eq!(
            read(),
            first,
            "same restored identity has stable navigation bytes"
        );
        header.epoch += 1;
        header = Header::read(&encode(&header.to_value()).unwrap()).unwrap();
        public_history_live(&dir, "restored-instance", &header, &key).unwrap();
        let restored = read();
        assert!(restored.contains(&stream::dir(&header, &key)));
        assert!(!restored.contains("original-instance"));
        assert!(public_history_live(&dir, "../foreign", &header, &key).is_err());
        let private = Key {
            audience: Audience::Of(header.zone),
            ..key
        };
        assert!(public_history_live(&dir, "restored-instance", &header, &private).is_err());
        assert_eq!(read(), restored);
        std::fs::remove_file(dir.join("history/live")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside"), dir.join("history/live")).unwrap();
        assert!(public_history_live(&dir, "restored-instance", &header, &key).is_err());
        assert!(!dir.join("outside").exists());
        std::fs::remove_file(dir.join("history/live")).unwrap();
        std::fs::remove_dir(dir.join("history")).unwrap();
        std::fs::create_dir(dir.join("outside")).unwrap();
        std::os::unix::fs::symlink(dir.join("outside"), dir.join("history")).unwrap();
        assert!(public_history_live(&dir, "restored-instance", &header, &key).is_err());
        assert!(!dir.join("outside/live").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn public_boot_carries_only_a_valid_regular_catalogue() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local")
            .join(format!("b15-public-boot-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("facts.json"), b"{}").unwrap();
        let header = archive::script::world(0, 0, None).header;
        let legacy = public_boot(&dir, &header).unwrap();
        let Value::Map(old) = replica::encode::decode(&legacy).unwrap().value else {
            panic!("map");
        };
        assert!(!old.contains_key(&7));
        let catalogue = br#"{"format":"souls/bodies/1","bodies":[{"preset":"large","hash":"0000000000000000000000000000000000000000000000000000000000000000","size":"large","height":1800,"hover":0}]}"#;
        std::fs::write(dir.join("bodies.json"), catalogue).unwrap();
        let Value::Map(new) = replica::encode::decode(&public_boot(&dir, &header).unwrap())
            .unwrap()
            .value
        else {
            panic!("map");
        };
        assert_eq!(new.get(&7), Some(&Value::Bytes(sha256(catalogue).to_vec())));
        for (key, value) in old {
            assert_eq!(new.get(&key), Some(&value));
        }
        std::fs::write(dir.join("bodies.json"), b"{}").unwrap();
        assert!(public_boot(&dir, &header).is_err());
        std::fs::remove_file(dir.join("bodies.json")).unwrap();
        assert_eq!(public_boot(&dir, &header).unwrap(), legacy);
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink("facts.json", dir.join("bodies.json")).unwrap();
            assert!(public_boot(&dir, &header).is_err());
        }
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn imported_birth_choices_are_private_bound_and_atomic() {
        let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local")
            .join(format!("b15-import-births-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let header = archive::script::world(0, 0, None).header;
        let hash = "11".repeat(32);
        let text = format!(
            r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"chosen","hash":"{hash}","size":"standard","height":1750}}]}}"#
        );
        std::fs::write(dir.join("bodies.json"), &text).unwrap();
        let catalogue = skills::wear::Catalogue::read(&text).unwrap();
        let soul = Id::new(Scope([0x4b; 16]), 0).unwrap();
        let soul_text = directoryd::accounts::principal_text(soul);
        let zone = directoryd::accounts::principal_text(header.zone);
        let row = format!(r#"{{"soul":"{soul_text}","entry":"{zone}","asked":0,"body":"{hash}"}}"#);
        let make = |lineage: &str, zone: &str, digest: &str, rows: &str| {
            format!(
                r#"{{"format":"souls-births/1","world":"old-garden","lineage":"{lineage}","zone":"{zone}","catalogueHash":"{digest}","births":[{rows}]}}"#
            )
        };
        let lineage = to_hex(&header.lineage.0);
        let digest = to_hex(&sha256(text.as_bytes()));
        let valid = make(&lineage, &zone, &digest, &row);
        let mut born = BTreeMap::new();
        let mut looks = BTreeMap::new();
        imported_births(&dir, &header, &catalogue, &mut born, &mut looks).unwrap();
        assert!(
            born.is_empty(),
            "absent private file leaves defaults unchanged"
        );
        std::fs::write(dir.join("births.json"), &valid).unwrap();
        imported_births(&dir, &header, &catalogue, &mut born, &mut looks).unwrap();
        assert_eq!(born.get(&soul), Some(&[0x11; 32]));
        assert!(looks.is_empty(), "a row with a body carries no look");
        for invalid in [
            make(&"00".repeat(16), &zone, &digest, &row),
            make(&lineage, "invalid", &digest, &row),
            make(&lineage, &zone, &"00".repeat(32), &row),
            make(&lineage, &zone, &digest, &format!("{row},{row}")),
            make(
                &lineage,
                &zone,
                &digest,
                &row.replace(&hash, &"22".repeat(32)),
            ),
        ] {
            std::fs::write(dir.join("births.json"), invalid).unwrap();
            let before = born.clone();
            assert!(imported_births(&dir, &header, &catalogue, &mut born, &mut looks).is_err());
            assert_eq!(born, before, "no partial installation on refusal");
        }
        // Old Eden's residents: a row with no body may carry a look, and its body is born wearing it.
        let other = Id::new(Scope([0x4c; 16]), 0).unwrap();
        let other_text = directoryd::accounts::principal_text(other);
        let look = r#"{"hair":"bob","height":1.7}"#;
        let quoted = |t: &str| Json::Str(t.into()).to_json();
        let looked = |l: &str| {
            format!(
                r#"{{"soul":"{other_text}","entry":"{zone}","asked":0,"look":{}}}"#,
                quoted(l)
            )
        };
        let both = format!("{row},{}", looked(look));
        std::fs::write(
            dir.join("births.json"),
            make(&lineage, &zone, &digest, &both),
        )
        .unwrap();
        imported_births(&dir, &header, &catalogue, &mut born, &mut looks).unwrap();
        assert_eq!(looks.get(&other).map(Vec::as_slice), Some(look.as_bytes()));
        assert!(!born.contains_key(&other));
        let long = format!(r#"{{"hair":"{}"}}"#, "x".repeat(skills::wear::LOOK_MOST));
        for invalid in [
            row.replace(
                r#""asked":0"#,
                &format!(r#""asked":0,"look":{}"#, quoted(look)),
            ),
            looked("[1]"),
            looked(&long),
        ] {
            let mut fresh = BTreeMap::new();
            std::fs::write(
                dir.join("births.json"),
                make(&lineage, &zone, &digest, &invalid),
            )
            .unwrap();
            assert!(
                imported_births(&dir, &header, &catalogue, &mut BTreeMap::new(), &mut fresh)
                    .is_err(),
                "{invalid}"
            );
            assert!(fresh.is_empty(), "no partial installation on refusal");
        }
        std::fs::write(dir.join("births.json"), valid).unwrap();
        let mut explicit = BTreeMap::from([(soul, [0x22; 32])]);
        assert!(
            imported_births(&dir, &header, &catalogue, &mut explicit, &mut looks)
                .unwrap_err()
                .contains("contradictory")
        );
        assert_eq!(explicit[&soul], [0x22; 32]);
        std::fs::write(dir.join("facts.json"), b"{}").unwrap();
        let boot = public_boot(&dir, &header).unwrap();
        std::fs::remove_file(dir.join("births.json")).unwrap();
        assert_eq!(
            public_boot(&dir, &header).unwrap(),
            boot,
            "private choices never enter public boot"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn body_classes_restart_on_the_edited_canonical_geometry() {
        use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Rest};
        use replica::kinds::sizes::Size;
        let facts = testworld::generate(1, 0).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let building = imported.nodes["building"];
        let floor = imported.nodes["building/floor-1"];
        let built = build(&facts.text, &[]).unwrap();
        let initial = Replica::start(built.header.stored()).unwrap();
        let (before, _) = recovered_towns(
            &built,
            &initial,
            std::slice::from_ref(&built.part),
            &[],
            &[],
        )
        .unwrap();
        assert!(before.surfaces.contains_key(&floor));
        let mut live = initial.frozen();
        live.apply(&replica::effects::Part::read(&built.part).unwrap())
            .unwrap();
        let sequence = live.version();
        let edited = sim::commit::write(
            &mut live,
            &[Effect {
                envelope: Envelope {
                    sequence,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: building,
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Remove { node: building },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }],
        )
        .unwrap();
        let records = vec![built.part.clone(), edited.stored().to_vec()];
        let (mut town, mut planner) =
            recovered_towns(&built, &initial, &records, &[], &[]).unwrap();
        for one in [&mut town, &mut planner] {
            one.prepare_classes([Size::Large]).unwrap();
            assert_eq!(one.tree.to_state(), live.tree().to_state());
            assert!(
                !one.surfaces_for(Size::Standard)
                    .unwrap()
                    .contains_key(&floor)
            );
            assert!(!one.surfaces_for(Size::Large).unwrap().contains_key(&floor));
        }
        let mut invalid = records;
        invalid.push(vec![0xff]);
        assert!(recovered_towns(&built, &initial, &invalid, &[], &[]).is_err());
    }

    /// #8253: a world whose row in the directory names America/Los_Angeles (as the site's launcher gives it) starts
    /// on Los Angeles's offsets: Mars College 2027's case, UTC−8 on 14 Dec 2026 and UTC−7 on 1 Jul. A zone that cannot
    /// be resolved (the directory unreachable, a name the tz database lacks) only stands in: the calendar the world
    /// holds is kept. With no zone named anywhere it keeps New York's.
    #[test]
    fn n8253_a_world_registered_in_los_angeles_starts_on_its_offsets_and_an_unresolved_zone_keeps_its_calendar()
     {
        use directoryd::directory::folder::Folder;
        use directoryd::directory::store::{Store, When};
        use replica::sky::{DAY_US, days_from_civil};
        if !tz_root().join("America/Los_Angeles").is_file() {
            eprintln!("no tz database here: skipped");
            return;
        }
        let dir = std::env::temp_dir().join(format!("n8253-zone-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (lineage, zone) = ([0x27; 16], Id::new(Scope([0x27; 16]), 1).unwrap());
        let row = |tz: Option<&str>| {
            let tz = tz.map_or_else(String::new, |z| format!(r#", "time_zone": "{z}""#));
            format!(
                r#"{{"worlds": [{{"name": "mars-college-2027", "lineage": "{}", "zone": "{}"{tz}}}]}}"#,
                to_hex(&lineage),
                principal_text(zone)
            )
            .into_bytes()
        };
        let store = Folder::new(dir.join("store"));
        let spec = format!("folder:{}", dir.join("store").display());
        let at = |cal: &sim::daylight::Config, y, m, d| {
            let t = days_from_civil(y, m, d) * DAY_US;
            cal.cal
                .offsets
                .iter()
                .take_while(|o| o.0 <= t)
                .last()
                .unwrap()
                .1
                / 3_600_000_000
        };
        let etag = store
            .put(
                directoryd::worlds::list::KEY,
                &row(Some("America/Los_Angeles")),
                When::Absent,
            )
            .unwrap();
        let tz = directory_time_zone(&spec, lineage, zone);
        assert_eq!(tz, Ok(Some("America/Los_Angeles".to_owned())));
        let (la, stand_in) = world_sky(Scope(lineage), &[tz, Ok(None)]);
        assert_eq!((at(&la, 2026, 12, 14), at(&la, 2026, 7, 1)), (-8, -7));
        assert!(!stand_in);

        // The calendar the world then holds is kept when the next start's zone cannot be resolved: the directory does
        // not answer (its store's folder is a file), or the row names a zone the tz database does not hold. Only a
        // zone that resolves replaces it, the world.json's after an unresolved row.
        let held = sim::daylight::Config {
            seed: 8253,
            ..la.clone()
        };
        let unreachable = format!(
            "folder:{}",
            dir.join("store")
                .join(directoryd::worlds::list::KEY)
                .display()
        );
        let failed = directory_time_zone(&unreachable, lineage, zone);
        assert!(failed.is_err(), "{failed:?}");
        for zones in [
            [failed, Ok(None)],
            [Ok(Some("Mars/Olympus_Mons".to_owned())), Ok(None)],
        ] {
            let (sky, stand_in) = world_sky(Scope(lineage), &zones);
            assert!(stand_in, "{zones:?}");
            assert_eq!(at(&sky, 2026, 12, 14), -5, "New York stands in");
            assert_eq!(
                sim::daylight::settle(Some(held.clone()), Some(sky), !stand_in),
                Some((held.clone(), false)),
                "{zones:?}: the held calendar is unchanged"
            );
        }
        let (lisbon, stand_in) = world_sky(
            Scope(lineage),
            &[
                Ok(Some("Mars/Olympus_Mons".to_owned())),
                Ok(Some("Europe/Lisbon".to_owned())),
            ],
        );
        assert!(!stand_in);
        assert_eq!(
            at(&lisbon, 2026, 12, 14),
            0,
            "the world.json's zone, resolved"
        );

        // A row that names no zone (nor its world.json): New York is the world's own.
        store
            .put(directoryd::worlds::list::KEY, &row(None), When::Is(&etag))
            .unwrap();
        let tz = directory_time_zone(&spec, lineage, zone);
        assert_eq!(tz, Ok(None));
        let (ny, stand_in) = world_sky(Scope(lineage), &[tz, Ok(None)]);
        assert_eq!((at(&ny, 2026, 12, 14), stand_in), (-5, false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn w3c_stored_fork_base_reopens_scoped_nonempty_archive_without_local_checkpoint() {
        use directoryd::directory::folder::Folder;
        use replica::ids::Version;
        use sim::checkpoint::{Blobs, Checkpoints};
        let dir = std::env::temp_dir().join(format!("w3c-scoped-base-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut world = archive::script::world(1, 1, None);
        let mut checkpoints =
            Checkpoints::open(&dir.join("checkpoint"), 1 << 20, Blobs::default()).unwrap();
        let version = Version {
            lineage: world.header.lineage,
            zone: world.header.zone,
            epoch: world.header.epoch,
            sequence: world.tree.next(),
        };
        checkpoints
            .take(&mut world.tree, version, 0, b"scoped archive fixture")
            .unwrap();
        checkpoints.wait().unwrap();
        let bytes = std::fs::read(dir.join("checkpoint/ckpt-00000000000000000000")).unwrap();
        let base = ArchiveBase::read(world.header.stored(), &bytes).unwrap();
        let raw = Folder::new(dir.join("store"));
        let prefix = "h/scoped-world/lineage/";
        let scoped = Under {
            store: &raw,
            prefix: prefix.to_owned(),
        };
        let mut writer = Archiver::open_based(&scoped, "", &base).unwrap();
        writer
            .push(0, archive::script::tick(&mut world, 0, 1, 0))
            .unwrap();
        writer.flush().unwrap();
        drop(writer);
        let head =
            archive::Head::read(&scoped.get("archive/head").unwrap().unwrap().bytes).unwrap();
        assert!(!head.newest.is_empty());
        assert!(scoped.get(&head.newest).unwrap().is_some());
        assert!(raw.get(&head.newest).unwrap().is_none());
        let missing = dir.join("no-local-checkpoint");
        assert!(!missing.exists());
        let log = OnDisk {
            path: missing.join("log"),
            first: 0,
            end: 0,
            at: None,
            tail: None,
        };
        let reopened = fork_archive_base(
            &raw,
            prefix,
            &missing,
            &world.header,
            b"not a replacement checkpoint",
            &log,
        )
        .unwrap();
        assert_eq!(
            reopened, base,
            "original durable base wins without local cp0"
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn w3c_off_keeps_physical_based_delivery_separate_from_legacy_counter() {
        let mut world = archive::script::world(1, 1, None);
        let part = archive::script::tick(&mut world, 0, 1, 0);
        let input = sim::recorder::record(0, &[sim::recorder::Input::Time { real: 1 }]).unwrap();
        sim::recorder::read(&input).unwrap();
        let (ship, shipped) = channel();
        let (archive, archived) = channel();
        let mut off = Off {
            ship,
            archive: Some(archive),
            handover: Handover::new(ARCHIVE_WINDOW),
            parts: 0,
            based: true,
            archive_base: 4,
            mark: shipping::Mark::default(),
            floor: None,
        };
        for (record, bytes, is_input) in [
            (0, &part, false),
            (1, &input, true),
            (4, &input, true),
            (5, &part, false),
        ] {
            off.take(record, bytes, is_input);
            let actual = shipped.try_recv().unwrap();
            assert_eq!(actual.record, record);
            assert_eq!(&actual.bytes, bytes);
        }
        assert_eq!(archived.try_recv().unwrap(), (4, input.clone()));
        assert_eq!(archived.try_recv().unwrap(), (5, part.clone()));
        assert!(archived.try_recv().is_err());
        assert_eq!(off.parts, 0);
        let (ship, shipped) = channel();
        let (archive, archived) = channel();
        let mut legacy = Off {
            ship,
            archive: Some(archive),
            handover: Handover::new(ARCHIVE_WINDOW),
            parts: 0,
            based: false,
            archive_base: 4,
            mark: shipping::Mark::default(),
            floor: None,
        };
        for (record, bytes, is_input) in
            [(10, &input, true), (11, &part, false), (12, &part, false)]
        {
            legacy.take(record, bytes, is_input);
            let actual = shipped.try_recv().unwrap();
            assert_eq!(actual.record, record);
            assert_eq!(&actual.bytes, bytes);
        }
        assert_eq!(archived.try_recv().unwrap(), (0, part.clone()));
        assert_eq!(archived.try_recv().unwrap(), (1, part));
        assert!(archived.try_recv().is_err());
        assert_eq!(legacy.parts, 2);
    }

    /// Eden, 24 Nov: one archive write the store never answered (`timeout: receive response` on the open day's
    /// counts) ended the archiver's thread, and the world ran on with no bundle or day index written for hours. On the
    /// S3 stand-in, while a world's parts come, writes refused (503) and writes done whose answers are lost: the
    /// archiver never stops, says it is behind in `health.json` meanwhile, and every object, bundle and day index
    /// lands with the bytes a store that always answered holds.
    #[test]
    fn an_archiver_keeps_going_through_a_store_that_does_not_answer_and_every_bundle_lands() {
        use archive::script;
        use directoryd::directory::stand_in::{Fail, KEY_ID, StandIn};
        use directoryd::directory::store::Memory;
        let dir = std::env::temp_dir().join(format!("archiver-persists-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // A world over four minutes, a tick a second: four bundles' windows, the last one open until the flush.
        let parts = std::rc::Rc::new(std::cell::RefCell::new(Vec::<Vec<u8>>::new()));
        let logged = std::rc::Rc::clone(&parts);
        let mut w = script::world(
            1,
            2,
            Some(Box::new(move |b: &[u8]| {
                logged.borrow_mut().push(b.to_vec())
            })),
        );
        for t in 0..240u64 {
            script::tick(&mut w, t * 20, 2, 30 * 20);
        }
        let parts = parts.borrow().clone();
        let root = w.tree.node(w.tree.root()).unwrap().id();
        let kind = w.tree.node(w.tree.root()).unwrap().kind().clone();
        // What a store that always answers holds.
        let memory = Memory::default();
        let mut reference = Archiver::open(&memory, "", &w.header, root, kind.clone()).unwrap();
        for (n, p) in parts.iter().enumerate() {
            reference.push(n as u64, p.clone()).unwrap();
        }
        reference.flush().unwrap();
        let expected: Vec<String> = memory.list("").unwrap();
        assert!(
            expected
                .iter()
                .filter(|k| k.starts_with("bundles/"))
                .count()
                >= 5,
            "four bundles and a day index: {expected:?}"
        );

        let s = StandIn::start(1000).unwrap();
        let keys = |k: &str| match k {
            "AWS_ACCESS_KEY_ID" => KEY_ID.to_owned(),
            "AWS_SECRET_ACCESS_KEY" => "stand-in-secret".to_owned(),
            _ => String::new(),
        };
        let bucket = supervisor::bucket::Bucket::parse(&format!("{}/w", s.url("souls")), keys)
            .unwrap()
            .for_world();
        let again = Again::new(
            Under {
                store: Shared(Arc::new(Patient::new(bucket.into()))),
                prefix: "h/w/".into(),
            },
            dir.join("history"),
            w.header.stored().to_vec(),
        );
        let (header, opening) = (w.header.clone(), again.clone());
        let open = move || Archiver::open(opening.clone(), "", &header, root, kind.clone());
        let text = Arc::new(
            sim::text::Store::open_dir(
                &dir.join("log.text"),
                replica::ids::Minter::new(Scope([7; 16])),
            )
            .unwrap(),
        );
        // The world's log on the disk, as the world writes it: the archiver reads from it what it is not handed.
        let (mut log, _) = Log::open(FileStore::open(&dir.join("log")).unwrap(), EPOCH).unwrap();
        for p in &parts {
            log.append(p.clone()).unwrap();
        }
        log.wait_durable(parts.len() as u64).unwrap();
        // A window of 16 KiB: the parts past it stay in the log while the store is out.
        let (tx, rx) = channel();
        let handover = Handover::new(16 << 10);
        let feed = Feed {
            rx,
            handover: Arc::clone(&handover),
            log: LogReader {
                path: dir.join("log"),
                at: None,
            },
            based: false,
            base: 0,
            cut: 0,
        };
        let (ship, _shipped) = channel();
        let mut off = Off {
            ship,
            archive: Some(tx),
            handover: Arc::clone(&handover),
            parts: 0,
            based: false,
            archive_base: 0,
            mark: shipping::Mark::default(),
            floor: None,
        };
        // Production's fault was on a write. The store refuses every write (503) while the world hands its parts over.
        s.refuse_writes(usize::MAX, 503, "");
        let h = archiving(open, feed, text, |_| {}, &[10, 20, 40]);
        let largest = parts.iter().map(Vec::len).max().unwrap() as u64;
        let (mut most, mut in_log) = (0, 0);
        for (n, p) in parts.iter().enumerate() {
            off.take(n as u64, p, false);
            let state = handover.lock();
            most = most.max(state.queued_bytes);
            in_log = in_log.max(state.left.map_or(0, |(from, _)| state.end - from));
        }
        println!("in memory at most {most} B; in the log at most {in_log} records");
        assert!(
            most <= (16 << 10) + largest,
            "memory stays in the window: {most}"
        );
        assert!(
            in_log > 100,
            "the parts past the window wait in the log: {in_log}"
        );
        // The archiver reads on from the log and meets the store out: it says so, and waits. (The deadline only stops a
        // hung test.)
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while !measures::ARCHIVE.is_behind() {
            assert!(
                std::time::Instant::now() < end,
                "the archiver meets the refusals"
            );
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        std::thread::sleep(std::time::Duration::from_millis(200));
        assert!(!h.is_finished(), "it keeps trying");
        // The store answers again, then loses the answers to writes it did, and the archiver catches up from the log.
        s.refuse_writes(0, 503, "");
        s.fail_writes(40, Fail::Lost);
        drop(off);
        h.join()
            .unwrap()
            .expect("the archiver never stops on a store that does not answer");
        let state = handover.lock();
        assert_eq!(
            (state.queued, state.queued_bytes, state.left),
            (0, 0, None),
            "nothing is counted as waiting once all is taken"
        );
        for key in &expected {
            let want = memory.get(key).unwrap().unwrap().bytes;
            let got = again.get(key).unwrap();
            assert_eq!(got.map(|o| o.bytes), Some(want), "{key} lands");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The parts left in the log are read from it a batch at a time, from its cut once it is compacted, with the bytes
    /// the world wrote; a record before the cut is refused by name, never read as something else.
    #[test]
    fn the_archivers_log_reader_reads_on_from_a_compacted_log() {
        let dir = std::env::temp_dir().join(format!("archiver-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log");
        let records: Vec<Vec<u8>> = (0..50u8).map(|i| vec![i; 1000 + i as usize]).collect();
        let (mut log, _) = Log::open(FileStore::open(&path).unwrap(), EPOCH).unwrap();
        for r in &records[..30] {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(30).unwrap();
        let mut reader = LogReader {
            path: path.clone(),
            at: None,
        };
        let (first, reached) = reader.batch(0, 10).unwrap();
        assert_eq!(reached, 10);
        assert_eq!(
            first,
            (0..10)
                .map(|n| (n, records[n as usize].clone()))
                .collect::<Vec<_>>()
        );
        // Compacted at record 10, then written on.
        let durable = log.durable_mark();
        let cut = sim::log::compact::Cut {
            at: reader.at.unwrap(),
            note: 0,
        };
        durable.compact(
            sim::log::compact::prepare(&path, cut, durable.at())
                .unwrap()
                .unwrap(),
        );
        for r in &records[30..] {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(50).unwrap();
        // The writer finishes the compaction just after its sync; the deadline only stops a hung test.
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match durable.compacted() {
                Some(done) => break assert!(done.is_ok(), "compacted: {done:?}"),
                None => {
                    assert!(std::time::Instant::now() < end, "the compaction finishes");
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
        let mut fresh = LogReader { path, at: None };
        let (rest, reached) = fresh.batch(10, 50).unwrap();
        assert_eq!(reached, 50);
        assert_eq!(
            rest,
            (10..50)
                .map(|n| (n, records[n as usize].clone()))
                .collect::<Vec<_>>()
        );
        // The first reader goes on from its own place, across the compaction.
        assert_eq!(reader.batch(10, 50).unwrap().0, rest);
        let mut early = LogReader {
            path: dir.join("log"),
            at: None,
        };
        assert_eq!(early.batch(5, 50).unwrap_err().name, "log-read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #2803: the log a start reads from its checkpoint's place gives the readers before it (the stream, the shipper)
    /// the same records from the disk, a batch at a time, from any record: from the place on without reading what is
    /// before it, from before it out of the log's first record, and no further than the records there at the start.
    #[test]
    fn the_log_on_the_disk_gives_every_reader_the_records_a_whole_read_held() {
        use worldd::view_out::History;
        let dir = std::env::temp_dir().join(format!("on-disk-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log");
        // Records over two batches, so a read crosses one; the first longer than a batch, as an import's is.
        let records: Vec<Vec<u8>> = (0..40u8)
            .map(|i| match i {
                0 => (0..LogReader::BATCH + 1000).map(|n| n as u8).collect(),
                _ => vec![i; (LogReader::BATCH / 16) + i as usize],
            })
            .collect();
        let (mut log, _) = Log::open(FileStore::open(&path).unwrap(), EPOCH).unwrap();
        for r in &records[..25] {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(25).unwrap();
        let place = log.durable_at();
        for r in &records[25..] {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(40).unwrap();
        let store = log.close();
        // A start from the place holds only the records after it.
        let (log, found) = Log::open_at(store, EPOCH, Some(place)).unwrap();
        drop(log.close());
        assert_eq!((found.first, found.records.len()), (25, 15));
        let disk = OnDisk {
            path: path.clone(),
            first: 0,
            end: 38,
            at: Some(place),
            tail: None,
        };
        let read = |from: u64| {
            let mut out = Vec::new();
            disk.each_from(from, &mut |n, b| {
                out.push((n, b.to_vec()));
                Ok(true)
            })
            .unwrap();
            out
        };
        let want = |from: u64| {
            (from..38)
                .map(|n| (n, records[n as usize].clone()))
                .collect::<Vec<_>>()
        };
        for from in [0, 3, 24, 25, 30, 37, 38] {
            assert_eq!(read(from), want(from), "from record {from}");
        }
        // A reader that has what it needs stops the read.
        let mut seen = 0;
        disk.each_from(10, &mut |_, _| {
            seen += 1;
            Ok(seen < 3)
        })
        .unwrap();
        assert_eq!(seen, 3);
        // A log shorter than the start said is refused by name, never read as fewer records.
        let short = OnDisk { end: 41, ..disk };
        let e = short.each_from(30, &mut |_, _| Ok(true)).unwrap_err();
        assert_eq!(e.name, "log-read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #2803 review: a record whose length or bytes were damaged is refused by name (`log-corrupt`), never read as the
    /// log's end, whether the damage is inside a batch or the first record of one.
    #[test]
    fn a_damaged_record_is_refused_not_read_as_the_logs_end() {
        use sim::log::{At, HEAD_LEN, HEADER_LEN};
        use worldd::view_out::History;
        let dir = std::env::temp_dir().join(format!("damaged-log-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log");
        let records: Vec<Vec<u8>> = (0..30u8).map(|i| vec![i; 1000 + i as usize]).collect();
        let (mut log, _) = Log::open(FileStore::open(&path).unwrap(), EPOCH).unwrap();
        for r in &records {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(30).unwrap();
        drop(log.close());
        // Record 12's place, and its length one byte longer than it is.
        let offset = HEADER_LEN
            + records[..12]
                .iter()
                .map(|r| HEAD_LEN + r.len())
                .sum::<usize>();
        let mut bytes = std::fs::read(&path).unwrap();
        let prev = u32::from_le_bytes(bytes[offset + 4..offset + 8].try_into().unwrap());
        let len = u32::from_le_bytes(bytes[offset..offset + 4].try_into().unwrap());
        bytes[offset..offset + 4].copy_from_slice(&(len + 1).to_le_bytes());
        std::fs::write(&path, &bytes).unwrap();
        let disk = OnDisk {
            path: path.clone(),
            first: 0,
            end: 30,
            at: None,
            tail: None,
        };
        let e = disk.each_from(0, &mut |_, _| Ok(true)).unwrap_err();
        assert_eq!(e.name, "log-corrupt", "{e}");
        // The damaged record first in a batch, as a reader that stopped before it reads on.
        let mut reader = LogReader {
            path: path.clone(),
            at: Some(At {
                record: 12,
                offset: offset as u64,
                crc: prev,
            }),
        };
        let e = reader.batch(12, 30).unwrap_err();
        assert_eq!(e.name, "log-corrupt", "{e}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The records of a test log: `n` of them, each of its own bytes and length.
    fn stream_records(n: u64) -> Vec<Vec<u8>> {
        (0..n)
            .map(|i| vec![(i % 251) as u8; 600 + (i % 7) as usize * 100])
            .collect()
    }

    /// What the public stream's loop does with its channel and the log (`serve`): everything in the channel, then one
    /// batch of what was left in the log. Each record must be the one after the last (as the stream's writer refuses
    /// any other, `stream-source-gap`) with the bytes the world wrote. Whether anything was read.
    fn stream_takes(
        rx: &Receiver<(u64, Vec<u8>)>,
        handover: &Handover,
        log: &mut LogReader,
        records: &[Vec<u8>],
        next: &mut u64,
    ) -> bool {
        let mut read = false;
        let mut push = |record: u64, bytes: &[u8]| {
            assert_eq!(record, *next, "each record follows the last");
            assert_eq!(bytes, records[record as usize], "record {record}'s bytes");
            *next += 1;
            Ok(())
        };
        while let Ok((record, bytes)) = rx.try_recv() {
            handover.took(bytes.len());
            push(record, &bytes).unwrap();
            read = true;
        }
        read | stream_from_log(handover, log, &mut push).unwrap()
    }

    /// #2803, the soak at 1,000 agents: a public stream slower than the world (its disk busy under its syncs) held
    /// every record it had not written yet in memory, 32 MB a minute for the hour. Its channel now holds its window at
    /// most; the records past it stay in the log, and the stream reads them from there, in order and none missed,
    /// then is handed records again. A second time behind, it reads on from the place it kept.
    #[test]
    fn a_public_stream_behind_reads_from_the_log_what_its_window_did_not_hold() {
        let dir = std::env::temp_dir().join(format!("stream-window-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log");
        let records = stream_records(907);
        let largest = records.iter().map(Vec::len).max().unwrap() as u64;
        let window = 16 << 10;
        let (mut log, _) = Log::open(FileStore::open(&path).unwrap(), EPOCH).unwrap();
        // Seven records are there at the start: the reader starts at the place they end, as `serve`'s does
        // (`OnDisk::tail`), and never reads them.
        for r in &records[..7] {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(7).unwrap();
        let handover = Handover::gauged(window, &measures::STREAM_QUEUE);
        let (tx, rx) = channel();
        let mut reader = LogReader {
            path: path.clone(),
            at: Some(log.durable_at()),
        };
        assert_eq!(reader.at.unwrap().record, 7);
        let mut next = 7u64;
        // The world writes on while the stream takes nothing, three times; between them the stream catches up.
        for stretch in [7..407u64, 407..417, 417..907] {
            let mut most = 0;
            for n in stretch.clone() {
                log.append(records[n as usize].clone()).unwrap();
                log.wait_durable(n + 1).unwrap();
                handover.hand(&tx, n, n, records[n as usize].clone());
                most = most.max(handover.lock().queued_bytes);
            }
            assert!(
                most <= window + largest,
                "memory stays in the window: {most}"
            );
            let h = handover.lock();
            let in_log = h.left.map_or(0, |(from, _)| h.end - from);
            drop(h);
            if stretch.end - stretch.start > 100 {
                assert!(
                    in_log > 300,
                    "the records past the window wait in the log: {in_log}"
                );
            } else {
                assert_eq!(in_log, 0, "a stream that keeps up is handed every record");
            }
            while stream_takes(&rx, &handover, &mut reader, &records, &mut next) {}
            assert_eq!(next, stretch.end, "every record so far, in order");
            let h = handover.lock();
            assert_eq!(
                (h.queued, h.queued_bytes, h.left),
                (0, 0, None),
                "nothing waits once all is taken"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The same with the world and the stream each on its own thread, the stream slower by spells: whichever way the
    /// two interleave, the stream takes every record once, in order.
    #[test]
    fn a_public_stream_takes_every_record_in_order_however_the_two_threads_interleave() {
        let dir = std::env::temp_dir().join(format!("stream-threads-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log");
        let records = Arc::new(stream_records(3000));
        let (mut log, _) = Log::open(FileStore::open(&path).unwrap(), EPOCH).unwrap();
        let handover = Handover::gauged(8 << 10, &measures::STREAM_QUEUE);
        let (tx, rx) = channel();
        let (handed, written) = (Arc::clone(&handover), Arc::clone(&records));
        let world = std::thread::spawn(move || {
            for (n, r) in written.iter().enumerate() {
                let n = n as u64;
                log.append(r.clone()).unwrap();
                // Several records a sync, as a tick's batch is.
                if n % 3 == 2 || n + 1 == written.len() as u64 {
                    log.wait_durable(n + 1).unwrap();
                    for k in n - n % 3..=n {
                        handed.hand(&tx, k, k, written[k as usize].clone());
                    }
                }
            }
        });
        let mut reader = LogReader { path, at: None };
        let mut next = 0u64;
        let end = std::time::Instant::now() + std::time::Duration::from_secs(60);
        // The stream starts late: the window is full and records are left in the log before it takes its first.
        while handover.lock().left.is_none() {
            assert!(std::time::Instant::now() < end, "the window fills");
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        while next < records.len() as u64 {
            assert!(
                std::time::Instant::now() < end,
                "the stream reaches the end: {next}"
            );
            let before = next;
            if !stream_takes(&rx, &handover, &mut reader, &records, &mut next) {
                std::thread::sleep(std::time::Duration::from_millis(1));
            }
            // Slower by spells: a pause every few hundred records lets the window fill again.
            if next / 400 != before / 400 {
                std::thread::sleep(std::time::Duration::from_millis(15));
            }
        }
        world.join().unwrap();
        assert!(!stream_takes(
            &rx,
            &handover,
            &mut reader,
            &records,
            &mut next
        ));
        let h = handover.lock();
        assert_eq!((h.queued, h.queued_bytes, h.left), (0, 0, None));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #6893: the stream is told how far the world got only once it has taken every record handed: never while one is
    /// in the channel or left in the log, and never before the hander says.
    #[test]
    fn taken_to_waits_for_every_record_handed() {
        let handover = Handover::gauged(4, &measures::STREAM_QUEUE);
        let (tx, rx) = channel();
        assert_eq!(handover.taken_to(), None, "the hander has said nothing");
        handover.hand(&tx, 7, 7, b"one".to_vec());
        handover.handed_to(1_000);
        assert_eq!(handover.taken_to(), None, "a record is in the channel");
        let (_, bytes) = rx.try_recv().unwrap();
        handover.took(bytes.len());
        assert_eq!(handover.taken_to(), Some(1_000));
        handover.hand(&tx, 8, 8, b"two".to_vec());
        handover.hand(&tx, 9, 9, b"three".to_vec());
        handover.handed_to(2_000);
        assert_eq!(
            handover.lock().left,
            Some((9, 9)),
            "the second is left in the log"
        );
        let (_, bytes) = rx.try_recv().unwrap();
        handover.took(bytes.len());
        assert_eq!(handover.taken_to(), None, "one is still left in the log");
        handover.read_to(10, 10).unwrap();
        assert_eq!(handover.taken_to(), Some(2_000), "all taken");
        handover.handed_to(1_500);
        assert_eq!(handover.taken_to(), Some(2_000), "never back");
    }

    /// A record sent and not yet taken comes before the records left in the log: nothing is read from the log until
    /// the channel's are taken, even when the reader found its channel empty a moment before.
    #[test]
    fn nothing_is_read_from_the_log_while_a_record_sent_is_not_taken() {
        let handover = Handover::gauged(4, &measures::STREAM_QUEUE);
        let (tx, rx) = channel();
        handover.hand(&tx, 7, 7, b"one".to_vec());
        handover.hand(&tx, 8, 8, b"two".to_vec());
        assert_eq!(
            handover.lock().left,
            Some((8, 8)),
            "the second is left in the log"
        );
        assert_eq!(handover.left(), None, "the first is not taken yet");
        let (record, bytes) = rx.try_recv().unwrap();
        handover.took(bytes.len());
        assert_eq!((record, bytes.as_slice()), (7, &b"one"[..]));
        assert_eq!(handover.left(), Some((8, 8, 9)));
    }

    /// A reader's kept place that the log has since been compacted past is in the compacted log's hole: the next batch
    /// reads from the cut, not from zeros (the archiver or the stream behind again after hours of keeping up).
    #[test]
    fn a_log_reader_whose_place_was_compacted_past_reads_from_the_cut() {
        let dir = std::env::temp_dir().join(format!("reader-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("log");
        let records = stream_records(60);
        let (mut log, _) = Log::open(FileStore::open(&path).unwrap(), EPOCH).unwrap();
        for r in &records {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(60).unwrap();
        // The reader's place is record 5; the log is then compacted at record 20.
        let mut reader = LogReader {
            path: path.clone(),
            at: None,
        };
        assert_eq!(reader.batch(0, 5).unwrap().1, 5);
        let mut to_cut = LogReader {
            path: path.clone(),
            at: None,
        };
        assert_eq!(to_cut.batch(0, 20).unwrap().1, 20);
        let durable = log.durable_mark();
        let cut = sim::log::compact::Cut {
            at: to_cut.at.unwrap(),
            note: 0,
        };
        durable.compact(
            sim::log::compact::prepare(&path, cut, durable.at())
                .unwrap()
                .unwrap(),
        );
        // The writer finishes the compaction after its next sync; the deadline only stops a hung test.
        log.append(vec![9; 100]).unwrap();
        log.wait_durable(61).unwrap();
        let end = std::time::Instant::now() + std::time::Duration::from_secs(10);
        loop {
            match durable.compacted() {
                Some(done) => break assert!(done.is_ok(), "compacted: {done:?}"),
                None => {
                    assert!(std::time::Instant::now() < end, "the compaction finishes");
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
            }
        }
        let (rest, reached) = reader.batch(25, 60).unwrap();
        assert_eq!(reached, 60);
        assert_eq!(
            rest,
            (25..60)
                .map(|n| (n, records[n as usize].clone()))
                .collect::<Vec<_>>()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A part handed to an archiver that is gone is not counted as waiting.
    #[test]
    fn a_part_the_channel_refuses_is_not_counted_as_queued() {
        let handover = Handover::new(1 << 20);
        let (tx, rx) = channel();
        handover.hand(&tx, 0, 0, b"one");
        drop(rx);
        handover.hand(&tx, 1, 1, b"two");
        let h = handover.lock();
        assert_eq!((h.queued, h.queued_bytes, h.end, h.next), (1, 3, 2, 2));
    }

    /// Eden, 25 Nov: a day's event index was a file in the public mirror, and an hour of that day split off (V4, 1,000
    /// events or more) wanted the same path as a directory, which ended the process. Both are exported now: the day's
    /// index moves into the day's directory as `day` (the origin serves it at the day's URL), in either order. A copy
    /// that cannot be placed is skipped, counted and logged once; bytes that fail their check still stop the start.
    #[test]
    fn a_day_index_and_its_split_hour_never_end_the_world() {
        use directoryd::directory::store::Store;
        use replica::history::events::{Counts, EventIndex, Span, events_key};
        let header =
            Header::read(&fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("split-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bucket = Shared(Arc::new(Patient::new(
            supervisor::bucket::Bucket::parse(
                &format!("folder:{}", dir.join("store").display()),
                |_| String::new(),
            )
            .unwrap()
            .into(),
        )));
        let public = dir.join("public");
        let adapter = Again::new(
            Under {
                store: bucket.clone(),
                prefix: "w/".into(),
            },
            public.clone(),
            header.stored().to_vec(),
        );
        let (day, hour) = (20781, 5);
        let day_bytes = EventIndex {
            day,
            hour: None,
            split: vec![hour],
            rows: Vec::new(),
        }
        .to_bytes()
        .unwrap();
        let hour_bytes = EventIndex {
            day,
            hour: Some(hour),
            split: Vec::new(),
            rows: Vec::new(),
        }
        .to_bytes()
        .unwrap();
        let (day_key, hour_key) = (events_key(day, None), events_key(day, Some(hour)));
        // Eden's mirror: the day's index placed as a file before its hour split off (the folder store here cannot hold
        // both keys either, so that state is set by hand; the bucket behind a world is an object store).
        std::fs::create_dir_all(public.join(&day_key).parent().unwrap()).unwrap();
        std::fs::write(public.join(&day_key), &day_bytes).unwrap();
        adapter.put(&hour_key, &hour_bytes, When::Absent).unwrap();
        assert_eq!(std::fs::read(public.join(&hour_key)).unwrap(), hour_bytes);
        assert_eq!(
            std::fs::read(public.join(&day_key).join("day")).unwrap(),
            day_bytes
        );
        assert!(!public.join(&day_key).with_extension("tmp").exists());
        // Later writes of the day's index land beside its hours.
        let later = EventIndex {
            day,
            hour: None,
            split: vec![hour, hour + 1],
            rows: Vec::new(),
        }
        .to_bytes()
        .unwrap();
        adapter.mirror(&day_key, &later).unwrap();
        assert_eq!(
            std::fs::read(public.join(&day_key).join("day")).unwrap(),
            later
        );
        // The other order: an hour first, then its day's index.
        let day2 = day + 1;
        let hour2 = EventIndex {
            day: day2,
            hour: Some(hour),
            split: Vec::new(),
            rows: Vec::new(),
        }
        .to_bytes()
        .unwrap();
        let day2_bytes = EventIndex {
            day: day2,
            hour: None,
            split: vec![hour],
            rows: Vec::new(),
        }
        .to_bytes()
        .unwrap();
        adapter
            .mirror(&events_key(day2, Some(hour)), &hour2)
            .unwrap();
        adapter
            .mirror(&events_key(day2, None), &day2_bytes)
            .unwrap();
        assert_eq!(
            std::fs::read(public.join(events_key(day2, None)).join("day")).unwrap(),
            day2_bytes
        );
        assert_eq!(
            std::fs::read(public.join(events_key(day2, Some(hour)))).unwrap(),
            hour2
        );
        // A copy that cannot be placed (here a file where a directory goes) is skipped: the write answers, and the
        // key is counted, held, and so logged once.
        let counts_key = "history/everyone/counts/day/00020781";
        std::fs::write(public.join("history/everyone/counts"), b"in the way").unwrap();
        let before = measures::HISTORY_EXPORT.count();
        let counts = Counts::new(Span::Day(day)).to_bytes().unwrap();
        adapter.put(counts_key, &counts, When::Absent).unwrap();
        assert!(measures::HISTORY_EXPORT.count() > before);
        assert!(!measures::HISTORY_EXPORT.fault(counts_key, "again"));
        adapter.restore_public().unwrap();
        // Bytes that fail their check are refused, in the running archiver and at a start: a corrupt archive stops.
        let corrupt = events_key(day + 2, None);
        let refused = adapter
            .put(&corrupt, b"not an index", When::Absent)
            .unwrap_err();
        assert_ne!(refused.name, "history-export");
        assert!(!public.join(&corrupt).exists());
        assert_eq!(adapter.restore_public().unwrap_err(), refused);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #8031: a key whose line is written stays listed until the copy of its newest write is placed: through a whole
    /// write of the list by another key's copy (on the copier's thread) while its store write is under way, and
    /// through the placing of its older bytes while a newer write of it is. A start after either still copies it.
    #[test]
    fn a_key_being_written_stays_listed_until_its_newest_copy_is_placed() {
        let dir = std::env::temp_dir().join(format!("pending-in-flight-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("history.pending");
        let listed = || Pending::open(path.clone()).before().unwrap();
        let p = Pending::open(path.clone());
        p.restored();
        // `k`'s line is written and its store write is under way; `j`'s copy is placed, and writes the list whole.
        let (j, k) = (p.begin("j"), p.begin("k"));
        p.lock().appended = PENDING_MOST + 1;
        p.placed("j", j);
        assert!(listed().contains("k"), "k stays listed: {:?}", listed());
        assert!(!listed().contains("j"));
        // A newer write of `k` begins; the copy of its older bytes is placed, and writes the list whole.
        let newer = p.begin("k");
        p.lock().appended = PENDING_MOST + 1;
        p.placed("k", k);
        assert!(listed().contains("k"), "k stays listed: {:?}", listed());
        // Its newest copy is placed: it is pending no more.
        p.lock().appended = PENDING_MOST + 1;
        p.placed("k", newer);
        assert!(listed().is_empty(), "{:?}", listed());
        // #8488: a start's copy of `k` handed with the write number it read, after the copier placed that write: it
        // is taken off the list too.
        p.failed("k");
        p.lock().appended = PENDING_MOST + 1;
        p.placed("k", newer);
        assert!(listed().is_empty(), "{:?}", listed());
        assert_eq!(p.before(), Some(Default::default()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #8031: a served world's public copies are placed on a thread of their own: each key's newest bytes, the key
    /// listed as pending until they are placed, and the archiver's store writes never waiting for a copy.
    #[test]
    fn a_served_worlds_copies_are_placed_on_their_own_thread() {
        use replica::history::events::{EventIndex, events_key};
        let header =
            Header::read(&fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("copies-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bucket = Shared(Arc::new(Patient::new(
            supervisor::bucket::Bucket::parse(
                &format!("folder:{}", dir.join("store").display()),
                |_| String::new(),
            )
            .unwrap()
            .into(),
        )));
        let under = Under {
            store: bucket,
            prefix: "w/".into(),
        };
        let public = dir.join("history");
        let again = Again::new(under, public.clone(), header.stored().to_vec()).copying();
        assert!(again.copier.is_some(), "the copier's thread runs");
        again.put("header", header.stored(), When::Absent).unwrap();
        again.restore_public().unwrap();
        let key = events_key(20781, None);
        let index = |split: Vec<i64>| {
            EventIndex {
                day: 20781,
                hour: None,
                split,
                rows: Vec::new(),
            }
            .to_bytes()
            .unwrap()
        };
        for split in [vec![], vec![1], vec![1, 2]] {
            again.put(&key, &index(split), When::Absent).unwrap();
        }
        // The thread places the newest bytes, and the key is then pending no more.
        let newest = index(vec![1, 2]);
        let end = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while (std::fs::read(public.join(&key)).ok().as_deref() != Some(&newest[..])
            || again.pending.before() != Some(Default::default()))
            && std::time::Instant::now() < end
        {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert_eq!(std::fs::read(public.join(&key)).unwrap(), newest);
        assert_eq!(again.pending.before(), Some(Default::default()));
        assert_eq!(
            std::fs::read(public.join("header")).unwrap(),
            header.stored()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #5485: a start copies from the store only what the last run left pending and what the export directory lacks,
    /// and its directory is then what a start that copies every key makes of the same store: after a kill between a
    /// store write and its copy too. A key neither pending nor missing is not read.
    #[test]
    fn a_start_copies_only_what_the_last_run_left_pending() {
        use directoryd::directory::store::Store;
        use replica::history::events::{EventIndex, events_key};
        let header =
            Header::read(&fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("pending-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let bucket = Shared(Arc::new(Patient::new(
            supervisor::bucket::Bucket::parse(
                &format!("folder:{}", dir.join("store").display()),
                |_| String::new(),
            )
            .unwrap()
            .into(),
        )));
        let under = || Under {
            store: bucket.clone(),
            prefix: "w/".into(),
        };
        let (public, pending) = (dir.join("history"), dir.join("history.pending"));
        let again = || Again::new(under(), public.clone(), header.stored().to_vec());
        // A write straight to the store, past any run's mirror.
        let overwrite = |key: &str, bytes: &[u8]| {
            let old = under().get(key).unwrap().unwrap();
            under().put(key, bytes, When::Is(&old.etag)).unwrap();
        };
        let index = |day: i64, split: Vec<i64>| {
            EventIndex {
                day,
                hour: None,
                split,
                rows: Vec::new(),
            }
            .to_bytes()
            .unwrap()
        };
        let keys: Vec<String> = (0..4).map(|d| events_key(20781 + d, None)).collect();
        // A run: each key written through the archiver's store, then its first start's copy, which copies all
        // (no list yet) and leaves a complete, empty one.
        let run = again();
        run.put("header", header.stored(), When::Absent).unwrap();
        for (d, key) in keys.iter().enumerate() {
            run.put(key, &index(20781 + d as i64, Vec::new()), When::Absent)
                .unwrap();
        }
        run.restore_public().unwrap();
        // The list's lines: its first line's word and count, then its keys.
        let listed = || {
            let text = std::fs::read_to_string(&pending).unwrap();
            let mut lines = text.lines().map(str::to_owned);
            let first: Vec<String> = lines
                .next()
                .unwrap()
                .split(' ')
                .map(str::to_owned)
                .collect();
            assert_eq!(first[0], PENDING_FORMAT);
            (first[1].parse::<u64>().unwrap(), lines.collect::<Vec<_>>())
        };
        assert_eq!(listed(), (0, Vec::new()));
        // The next run is killed right after a store write, before its copy (a staged kill in `Again::put`): the key
        // is listed, the copy never made, and all the run held in memory goes with it.
        let killed = again();
        KILLED_AFTER_STORE.set(true);
        let refused = killed
            .put(&keys[0], &index(20781, vec![1]), When::Absent)
            .unwrap_err();
        KILLED_AFTER_STORE.set(false);
        assert_eq!(refused.name, "killed");
        assert_eq!(
            under().get(&keys[0]).unwrap().unwrap().bytes,
            index(20781, vec![1])
        );
        assert_eq!(
            std::fs::read(public.join(&keys[0])).unwrap(),
            index(20781, Vec::new())
        );
        // Beside it, a key whose copy went missing, and one changed in the store with no run's write (no world does
        // that: it shows that a key neither pending nor missing is not read).
        std::fs::remove_file(public.join(&keys[1])).unwrap();
        overwrite(&keys[2], &index(20783, vec![2]));
        drop(killed);
        let start = again();
        start.restore_public().unwrap();
        assert_eq!(
            std::fs::read(public.join(&keys[0])).unwrap(),
            index(20781, vec![1])
        );
        assert_eq!(
            std::fs::read(public.join(&keys[1])).unwrap(),
            index(20782, Vec::new())
        );
        assert_eq!(
            std::fs::read(public.join(&keys[2])).unwrap(),
            index(20783, Vec::new()),
            "not pending and not missing: not read"
        );
        assert_eq!(listed(), (1, Vec::new()));
        // The same store copied whole into a fresh directory, as every start did before: the same bytes, the key
        // changed behind the runs' backs aside.
        let whole = dir.join("whole");
        Again::new(under(), whole.clone(), header.stored().to_vec())
            .restore_public()
            .unwrap();
        for key in ["header"]
            .into_iter()
            .chain(keys.iter().map(String::as_str))
        {
            let (ours, theirs) = (
                std::fs::read(public.join(key)).unwrap(),
                std::fs::read(whole.join(key)).unwrap(),
            );
            if key == keys[2] {
                assert_ne!(ours, theirs);
            } else {
                assert_eq!(ours, theirs, "{key}");
            }
        }
        // A list that is not complete (no first line: a file from before #5485, or one whose whole write failed)
        // copies every key.
        std::fs::write(&pending, format!("{}\n", keys[3])).unwrap();
        again().restore_public().unwrap();
        assert_eq!(
            std::fs::read(public.join(&keys[2])).unwrap(),
            index(20783, vec![2])
        );
        // Runs append, and a placed copy takes nothing out until the list is written whole again.
        let more = again();
        more.restore_public().unwrap();
        more.put(&keys[3], &index(20784, vec![3]), When::Absent)
            .unwrap();
        assert_eq!(listed(), (1, vec![keys[3].clone()]));
        // ... and past 16 KB of appends the list is written whole again, with only what is still pending.
        let mut longest = 0;
        for n in 0..600 {
            more.put(&keys[3], &index(20784, vec![n % 7]), When::Absent)
                .unwrap();
            longest = longest.max(std::fs::metadata(&pending).unwrap().len());
        }
        assert!(longest <= PENDING_MOST + 200, "{longest}");
        let (count, left) = listed();
        assert_eq!(count, 1);
        assert!(left.len() < 600 && left.iter().all(|k| *k == keys[3]));
        drop(more);
        // A list that cannot be written (here a directory in its place) is never taken as complete: the start after
        // copies every key, and the list is complete again once it can be written.
        std::fs::remove_file(&pending).unwrap();
        std::fs::create_dir(&pending).unwrap();
        let blocked = again();
        blocked.restore_public().unwrap();
        blocked
            .put(&keys[1], &index(20782, vec![5]), When::Absent)
            .unwrap();
        assert!(Pending::open(pending.clone()).lock().before.is_none());
        std::fs::remove_dir(&pending).unwrap();
        blocked
            .put(&keys[1], &index(20782, vec![6]), When::Absent)
            .unwrap();
        assert_eq!(listed(), (0, Vec::new()));
        drop(blocked);
        // Every 16th start, and a week after the last whole copy, copies every key; the count starts again after it.
        let now = unix_s();
        let at = |starts: u64, since: u64| {
            std::fs::write(&pending, format!("{PENDING_FORMAT} {starts} {since}\n")).unwrap();
            Pending::opened(pending.clone(), now)
                .lock()
                .before
                .is_some()
        };
        assert!(at(0, now) && at(PENDING_STARTS - 2, now));
        assert!(!at(PENDING_STARTS - 1, now));
        assert!(at(3, now - PENDING_AGE_S + 60));
        assert!(!at(3, now - PENDING_AGE_S));
        std::fs::write(
            &pending,
            format!("{PENDING_FORMAT} {} {now}\n", PENDING_STARTS - 1),
        )
        .unwrap();
        let due = again();
        due.restore_public().unwrap();
        assert_eq!(listed(), (0, Vec::new()));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn w3c_public_history_mirror_is_strict_immutable_and_symlink_safe() {
        use directoryd::directory::store::Store;
        use replica::history::{Bundle, DayIndex, WINDOW_LEAST};
        let header =
            Header::read(&fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap()).unwrap();
        let dir = std::env::temp_dir().join(format!("w3c-export-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bucket = Shared(Arc::new(Patient::new(
            supervisor::bucket::Bucket::parse(
                &format!("folder:{}", dir.join("store").display()),
                |_| String::new(),
            )
            .unwrap()
            .into(),
        )));
        let public = dir.join("public");
        let adapter = Again::new(
            Under {
                store: bucket.clone(),
                prefix: "archive-test/".into(),
            },
            public.clone(),
            header.stored().to_vec(),
        );
        adapter
            .put("header", header.stored(), When::Absent)
            .unwrap();
        adapter
            .put("archive/base/private", b"private-base", When::Absent)
            .unwrap();
        adapter
            .put("archive/obj/private", b"private-input", When::Absent)
            .unwrap();
        assert!(!public.join("archive").exists());
        assert!(
            adapter
                .put("archive/base/private", b"replacement", When::Absent)
                .is_err()
        );
        assert_eq!(
            adapter.get("archive/base/private").unwrap().unwrap().bytes,
            b"private-base"
        );
        let snapshot = Value::Map([(1, Value::Array(vec![])), (2, Value::Array(vec![]))].into());
        let bundle = Bundle::new(
            header.hash().to_bytes(),
            59_500_000,
            WINDOW_LEAST,
            snapshot,
            Value::Map(Default::default()),
        )
        .unwrap();
        let key = format!(
            "bundles/00000000/{:020}-{}",
            bundle.start,
            to_hex(&bundle.hash())
        );
        adapter
            .put(&key, &archive::bundle_stored(&bundle), When::Absent)
            .unwrap();
        let index = DayIndex {
            day: 0,
            bundles: vec![(bundle.start, key.clone(), bundle.hash())],
        };
        adapter
            .put(
                "bundles/00000000/index",
                &index.to_bytes().unwrap(),
                When::Absent,
            )
            .unwrap();
        assert_eq!(
            archive::bundle_body(&std::fs::read(public.join(&key)).unwrap()).unwrap(),
            bundle.bytes()
        );
        let first = std::fs::read(public.join(&key)).unwrap();
        assert!(adapter.put(&key, b"changed", When::Absent).is_err());
        assert_eq!(std::fs::read(public.join(&key)).unwrap(), first);
        std::fs::remove_dir_all(&public).unwrap();
        adapter.restore_public().unwrap();
        assert_eq!(
            std::fs::read(public.join("header")).unwrap(),
            header.stored()
        );
        assert_eq!(std::fs::read(public.join(&key)).unwrap(), first);
        assert!(!public.join("archive").exists());
        let escaped = dir.join("escape");
        std::fs::create_dir_all(&escaped).unwrap();
        std::fs::remove_file(public.join("header")).unwrap();
        std::os::unix::fs::symlink(escaped.join("header"), public.join("header")).unwrap();
        assert_eq!(
            adapter.mirror("header", header.stored()).unwrap_err().name,
            "history-export"
        );
        assert!(!escaped.join("header").exists());
        for key in [
            "archive/head",
            "archive/range/1",
            "../header",
            "bundles/0/../header",
            "tokens",
            "history/others/events/0",
            "history/everyone/events/0/24",
        ] {
            assert!(!history_public_key(key), "{key}");
        }
    }

    /// The actual served bootstrap and physical replay boundary, from a filtered fork's checkpoint after a join.
    #[test]
    fn w3d_served_fork_checkpoint_and_restart_feed_a_fresh_stream_reader() {
        use replica::effects::{
            Actor, Body, Cause, Change, ChangeRec, Envelope, FIXTURE_HEADER, Part, Rest, TimerRec,
        };
        use replica::ids::{Hash, Purpose, Version};
        use replica::pose::{Pose, Quat, Support};
        use replica::stream::Player;
        use replica::tree::Tree;
        use sim::checkpoint::fork::{Request, fork_with_kinds};
        use sim::checkpoint::{Blobs, Checkpoints, restore};
        use std::sync::atomic::Ordering;

        let header = Header::read(&fixture_bytes(FIXTURE_HEADER).unwrap()).unwrap();
        let root_kind = header
            .kinds
            .iter()
            .find(|k| k.as_str().starts_with("souls:place@"))
            .unwrap()
            .clone();
        let body_kind = header
            .kinds
            .iter()
            .find(|k| k.as_str().starts_with("souls:body@"))
            .unwrap()
            .clone();
        let mut parent = Tree::start(header.zone, root_kind);
        let id = |counter| Id::new(Scope([0x77; 16]), counter).unwrap();
        let pose = Pose {
            frame: Frame {
                node: header.zone,
                slot: None,
            },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: header.zone,
                height: 0,
            },
        };
        let effect = |sequence, at, node, body| {
            Effect {
                envelope: Envelope {
                    sequence,
                    at,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node,
                },
                body,
                events: None,
                rest: Rest::new(),
            }
            .to_value()
        };
        let changes = |items: Vec<Change>| {
            Body::Changes(
                items
                    .into_iter()
                    .map(|change| ChangeRec {
                        change,
                        rest: Rest::new(),
                    })
                    .collect(),
            )
        };
        let part = |h: &Header, records: Vec<Value>| {
            Part::read(
                &encode(&Value::Map(
                    [
                        (1, Value::Bytes(h.hash().to_bytes())),
                        (2, Value::Array(records)),
                    ]
                    .into(),
                ))
                .unwrap(),
            )
            .unwrap()
        };
        // Enough real state changes for the normal fork seed's existing sequence allocation.
        let originals: Vec<Value> = (0..6)
            .map(|s| {
                effect(
                    s,
                    0,
                    header.zone,
                    changes(vec![Change::Set {
                        node: header.zone,
                        field: 20,
                        to: Value::Uint(s),
                        by: None,
                    }]),
                )
            })
            .collect();
        let imported = part(&header, originals);
        parent.apply(&header, &imported).unwrap();
        let d = std::env::temp_dir().join(format!("w3d-served-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let mut checkpoints =
            Checkpoints::open(&d.join("parent"), 1 << 20, Blobs::default()).unwrap();
        let version = Version {
            lineage: header.lineage,
            zone: header.zone,
            epoch: header.epoch,
            sequence: parent.next(),
        };
        checkpoints
            .take(&mut parent, version, 1, b"parent seed")
            .unwrap();
        checkpoints.wait().unwrap();
        let real = 1_000_000_000_000;
        let mut forked = fork_with_kinds(
            &d.join("parent"),
            &d.join("fork"),
            Request {
                through: id(99),
                scope: Scope([0xf3; 16]),
                seed: vec![0xf3; 32],
                real_us: real,
                build: Hash::of(Purpose::Fixture, b"w3d served").to_bytes(),
                every: 1 << 20,
            },
            std::slice::from_ref(&body_kind),
        )
        .unwrap();
        // K6 seals its first checkpoint before recording the fork's initial mapping in physical record 0.
        // The observer can use that validated durable mapping, but the reader must receive it through replay.
        let first = restore(&d.join("fork/ckpt")).unwrap().unwrap();
        assert_eq!(first.root.record, 0);
        assert!(first.tree.time().is_empty());
        let first_sequence = first.tree.next();
        let first_state = first.tree.to_state();
        let mut validated = Replica::restored(forked.header.clone(), first.tree, first_sequence);
        let head = Part::read(&forked.head).unwrap();
        validated.apply(&head).unwrap();
        let observer = first_stream_mapping(&head, &forked.header, 0, real + 1_000_000).unwrap();
        assert_eq!((observer.record, observer.sequence), (0, first_sequence));
        assert_eq!(observer.mapping.world_us, 0);
        assert_eq!(observer.mapping.real_us, real);
        let first_found = sim::log::recover(&std::fs::read(d.join("fork/log")).unwrap()).unwrap();
        assert_eq!(first_found.records, vec![forked.head.clone()]);
        let key = Key {
            node: forked.header.zone,
            level: Level::Full,
            audience: Audience::Everyone,
        };
        let first_tier = Tier::start(
            forked.header.clone(),
            first_state.clone(),
            Redactions::default(),
            forked.log.durable_mark(),
        )
        .unwrap();
        let first_sub = first_tier.subscribe(vec![key], BOUND);
        let first_views = d.join("first-views");
        let first_writer = stream_writer(
            &first_views,
            &forked.header,
            &key,
            &first_state,
            true,
            real + 1_000_000,
            Some(observer),
        )
        .unwrap();
        let first_stop = Arc::new(AtomicBool::new(false));
        let first_following =
            view_out::follow(first_writer, first_sub, first_stop.clone(), move || {
                real + 1_000_000
            });
        replay_stream(&first_tier, &first_found, 0);
        let first_stats = first_tier.close();
        assert!(first_stats.fault.is_none(), "{:?}", first_stats.fault);
        first_stop.store(true, Ordering::Relaxed);
        let first_writer = first_following.join().unwrap().unwrap();
        assert_eq!(
            first_writer.written().parts,
            2,
            "checkpoint then the original mapping exactly once"
        );
        let first_pointer = stream::Pointer::read(
            &std::fs::read(first_writer.dir().join(stream::POINTER)).unwrap(),
        )
        .unwrap();
        assert_eq!(first_pointer.anchor_world, 1_000_000);
        let first_header = first_views.join(format!(
            "{}/{}-{}/{}/headers/{}",
            to_hex(&forked.header.lineage.0),
            to_hex(&forked.header.zone.scope().0),
            forked.header.zone.counter(),
            forked.header.epoch,
            to_hex(&first_pointer.header)
        ));
        let mut first_player = Player::start(&std::fs::read(first_header).unwrap()).unwrap();
        for number in 0..first_writer.written().parts {
            let played = first_player
                .play(&std::fs::read(first_writer.dir().join(number.to_string())).unwrap())
                .unwrap();
            if let Some(hash) = played.hash {
                assert!(hash);
            }
        }
        assert_eq!(
            first_player.replica().tree().to_state(),
            forked.tree.to_state()
        );
        assert_eq!(
            first_player.replica().tree().time(),
            &[TimeEffect::Mapping(observer.mapping)]
        );
        let body = id(1);
        let soul = id(2);
        let timer = Id::new(Scope([0xe6; 16]), 0).unwrap();
        let sequence = forked.tree.next();
        let joined = part(
            &forked.header,
            vec![
                effect(
                    sequence,
                    2_000_000,
                    header.zone,
                    changes(vec![
                        Change::Create {
                            node: body,
                            kind: body_kind,
                            pose,
                            audience: Audience::Everyone,
                            fields: Default::default(),
                        },
                        Change::Link {
                            link: id(3),
                            ty: Name::new("souls:body-of").unwrap(),
                            ends: [body, soul],
                            owner: replica::world_model::End::First,
                            audience: Audience::Everyone,
                        },
                    ]),
                ),
                effect(
                    sequence + 1,
                    2_000_000,
                    header.zone,
                    Body::Timers(vec![TimerRec::Set {
                        timer,
                        due: 6_000_000,
                        name: Name::new("souls:light").unwrap(),
                    }]),
                ),
            ],
        );
        forked.tree.apply(&forked.header, &joined).unwrap();
        let record = forked.log.append(joined.stored().to_vec()).unwrap();
        forked.log.wait_durable(record + 1).unwrap();
        let base = record + 1;
        let version = Version {
            lineage: forked.header.lineage,
            zone: forked.header.zone,
            epoch: forked.header.epoch,
            sequence: forked.tree.next(),
        };
        forked
            .checkpoints
            .take(&mut forked.tree, version, base, b"joined checkpoint")
            .unwrap();
        forked.checkpoints.wait().unwrap();
        let checkpoint = restore(&d.join("fork/ckpt")).unwrap().unwrap();
        assert_eq!(checkpoint.root.record, base);
        assert!(checkpoint.tree.timers().contains_key(&timer));
        let next = checkpoint.tree.next();
        let after = part(
            &forked.header,
            vec![effect(
                next,
                6_000_000,
                header.zone,
                Body::Timers(vec![
                    TimerRec::Clear { timer },
                    TimerRec::Set {
                        timer: id(4),
                        due: 9_000_000,
                        name: Name::new("souls:light").unwrap(),
                    },
                ]),
            )],
        );
        forked.tree.apply(&forked.header, &after).unwrap();
        forked.log.append(after.stored().to_vec()).unwrap();
        let storage = forked.log.close();
        let (log, found) = Log::open(storage, EPOCH).unwrap();
        assert_eq!(
            found.after(base).len(),
            1,
            "only one post-checkpoint durable record"
        );
        let initial = checkpoint.tree.to_state();
        let tier = Tier::start(
            forked.header.clone(),
            initial.clone(),
            Redactions::default(),
            log.durable_mark(),
        )
        .unwrap();
        let sub = tier.subscribe(vec![key], BOUND);
        let views = d.join("views");
        let writer = stream_writer(
            &views,
            &forked.header,
            &key,
            &initial,
            true,
            real + 7_000_000,
            None,
        )
        .unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let following = view_out::follow(writer, sub, stop.clone(), move || real + 7_000_000);
        replay_stream(&tier, &found, base);
        let stats = tier.close();
        assert!(stats.fault.is_none(), "{:?}", stats.fault);
        stop.store(true, Ordering::Relaxed);
        let writer = following.join().unwrap().unwrap();
        assert_eq!(
            writer.written().parts,
            2,
            "checkpoint seed then exactly one post-base record"
        );
        let pointer =
            stream::Pointer::read(&std::fs::read(writer.dir().join(stream::POINTER)).unwrap())
                .unwrap();
        assert_eq!(pointer.newest, Some(1));
        assert_eq!(pointer.anchor_world, 7_000_000);
        // The writer may add missing checkpoint kind pins using its existing seed contract; the pointer names it.
        let header_path = views.join(format!(
            "{}/{}-{}/{}/headers/{}",
            to_hex(&forked.header.lineage.0),
            to_hex(&forked.header.zone.scope().0),
            forked.header.zone.counter(),
            forked.header.epoch,
            to_hex(&pointer.header)
        ));
        let mut player = Player::start(&std::fs::read(header_path).unwrap()).unwrap();
        for number in 0..writer.written().parts {
            let played = player
                .play(&std::fs::read(writer.dir().join(number.to_string())).unwrap())
                .unwrap();
            if let Some(hash) = played.hash {
                assert!(hash);
            }
        }
        assert_eq!(player.replica().tree().to_state(), forked.tree.to_state());
        assert!(player.replica().tree().to_state().nodes.contains_key(&body));
        assert!(!player.replica().tree().timers().contains_key(&timer));
        // Ordinary non-checkpoint creation still starts empty and consumes its complete import once.
        let empty = Replica::start(header.stored()).unwrap();
        let mut seeded = stream_writer(
            &d.join("seeded"),
            &header,
            &Key {
                node: header.zone,
                ..key
            },
            &empty.tree().to_state(),
            false,
            real,
            None,
        )
        .unwrap();
        assert_eq!(seeded.written().parts, 0);
        seeded
            .frame(
                &encode(&Value::Map(
                    [(
                        8,
                        Value::Array(imported.effects.iter().map(Effect::to_value).collect()),
                    )]
                    .into(),
                ))
                .unwrap(),
            )
            .unwrap();
        seeded.flush().unwrap();
        let mut ordinary = Player::start(header.stored()).unwrap();
        ordinary
            .play(&std::fs::read(seeded.dir().join("0")).unwrap())
            .unwrap();
        assert_eq!(ordinary.replica().tree().to_state(), parent.to_state());
        drop(log.close());
        std::fs::remove_dir_all(d).unwrap();
    }

    /// #3672: the planner `Town::with_planner` clones answers every query as `Town::copy`'s second assembly does.
    #[test]
    fn planner_clone_answers_as_the_assembled_copy() {
        let facts = testworld::generate(1, 0).unwrap();
        let built = build(&facts.text, &[]).unwrap();
        let initial = Replica::start(built.header.stored()).unwrap();
        let (mut town, mut planner) = recovered_towns(
            &built,
            &initial,
            std::slice::from_ref(&built.part),
            &[],
            &[],
        )
        .unwrap();
        let mut copy = town.copy().unwrap();
        for t in [&mut town, &mut planner, &mut copy] {
            t.prepare_classes([replica::kinds::sizes::Size::Large])
                .unwrap();
        }
        assert_eq!(planner.tree.to_state(), copy.tree.to_state());
        let floors: Vec<Id> = copy.surfaces.keys().copied().collect();
        assert!(
            floors.len() > 1,
            "the test world has floors besides the ground"
        );
        assert_eq!(planner.surfaces.keys().copied().collect::<Vec<_>>(), floors);
        let ask = |t: &mut Town| {
            let view = t.view();
            let mut out = Vec::new();
            for &node in &floors {
                for x in (-30_000..=30_000).step_by(2_500) {
                    for z in (-30_000..=30_000).step_by(2_500) {
                        let at = Vec3::new(x, 0, z);
                        out.push(format!(
                            "{:?} {:?} {:?}",
                            view.on_floor(node, at),
                            view.stand_near(node, at, 1, None),
                            view.stand_near(node, at, skills::form_runner::REACH, None)
                        ));
                    }
                }
            }
            out
        };
        let (cloned, assembled) = (ask(&mut planner), ask(&mut copy));
        assert!(cloned.iter().any(|a| !a.contains("None None")));
        assert_eq!(cloned, assembled);
        assert_eq!(ask(&mut town), assembled);
    }

    /// S5: a kept courses text is the bytes [`courses`] computes; a torn cache, changed entries, or a kept text that
    /// does not load are computed again, never a start's end.
    #[test]
    fn s5_kept_courses_equal_the_computed_and_a_torn_stale_or_bad_cache_is_computed_again() {
        let facts = testworld::generate(1, 0).expect("test world").text;
        let entries = |extra: &str| {
            vec![(
                "testworld:planter".to_owned(),
                replica::rules::json::parse(&format!(r#"{{"kind":"testworld:planter"{extra}}}"#))
                    .expect("an entry"),
            )]
        };
        let (a, b) = (entries(""), entries(r#","note":"changed""#));
        let dir = std::env::temp_dir().join(format!("s5-courses-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("a folder");
        let path = dir.join("facts.courses");
        let fresh = courses(&facts, &a).expect("computed");
        assert_eq!(
            courses_cached(None, &facts, &a).expect("no cache"),
            (fresh.clone(), false)
        );
        assert_eq!(
            courses_cached(Some(&path), &facts, &a).expect("kept"),
            (fresh.clone(), false)
        );
        assert_eq!(
            courses_cached(Some(&path), &facts, &a).expect("a hit"),
            (fresh.clone(), true)
        );
        // Torn: cut short, as a crash mid-write without the sync would leave it.
        let whole = std::fs::read(&path).expect("the cache");
        std::fs::write(&path, &whole[..whole.len() / 2]).expect("torn");
        assert_eq!(
            courses_cached(Some(&path), &facts, &a).expect("torn"),
            (fresh.clone(), false)
        );
        // Other entries: computed for them, not the kept text.
        let other = courses(&facts, &b).expect("computed");
        assert_eq!(
            courses_cached(Some(&path), &facts, &b).expect("stale"),
            (other, false)
        );
        // A kept text that matches its key and hash but does not load: the start computes it again.
        let bad = "not facts";
        let key = courses_key(&facts, &a);
        std::fs::write(
            &path,
            format!("{key} {}\n{bad}", to_hex(&sha256(bad.as_bytes()))),
        )
        .expect("bad");
        assert_eq!(
            courses_cached(Some(&path), &facts, &a).expect("read"),
            (bad.to_owned(), true)
        );
        let built = build_with(Some(&path), &facts, &a).expect("built again");
        assert_eq!(
            built.header.hash(),
            build_with(None, &facts, &a).expect("built").header.hash()
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #1960: a creator places a thing of a kind the world has an entry for but no seeded thing of. Without the
    /// entry, the kind is not pinned and the place is refused `edit.kind-unknown`; with it, the place commits.
    #[test]
    fn a_creator_places_an_entry_kind_no_seeded_thing_uses() {
        use replica::edit::{Edit, Op, Ref, Spot, World, check};
        use replica::pose::{Quat, Support};
        let facts = testworld::generate(1, 0).expect("test world").text;
        let entry = || {
            vec![(
                "testworld:planter".to_owned(),
                replica::rules::json::parse(r#"{"kind":"testworld:planter"}"#).expect("an entry"),
            )]
        };
        let attempt = |entries: &[(String, Json)]| {
            let built = build(&facts, entries).expect("builds");
            let pinned = built
                .rules
                .kinds
                .keys()
                .find(|k| plain(k) == "testworld:planter")
                .cloned();
            let start = Replica::start(built.header.stored()).expect("a replica");
            let mut live = start.frozen();
            live.apply(&replica::effects::Part::read(&built.part).expect("the part"))
                .expect("applies");
            let creator = Id::new(Scope([0xc0; 16]), 1).expect("an id");
            let world = World {
                creator,
                kinds: built.rules.kinds.clone(),
            };
            let kind = Name::new(
                pinned
                    .as_deref()
                    .unwrap_or(&format!("testworld:planter@1220{}", "00".repeat(32))),
            )
            .expect("a name");
            let edit = Edit {
                intent: Id::new(Scope([0x11; 16]), 1).expect("an id"),
                actor: replica::effects::Actor::Creator(creator),
                planned: live.version(),
                ops: vec![Op::Place {
                    name: 0,
                    kind,
                    parent: Ref::Node(built.ground),
                    at: Spot {
                        slot: None,
                        position: Vec3::new(0, 0, 0),
                        orientation: Quat::IDENTITY,
                        support: Support::None,
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                }],
                claim: None,
            };
            (pinned.is_some(), check(edit, &live, &world).map(|_| ()))
        };
        let (pinned, without) = attempt(&[]);
        assert!(!pinned, "the seeded test world has no planter");
        assert_eq!(without.expect_err("refused").name, "edit.kind-unknown");
        let (pinned, with) = attempt(&entry());
        assert!(pinned, "the entry's kind is pinned");
        with.expect("the place commits");
        // The same entries give the same header: every start of the world agrees.
        assert_eq!(
            build(&facts, &entry()).unwrap().header.hash(),
            build(&facts, &entry()).unwrap().header.hash()
        );
    }

    #[test]
    fn creator_export_preserves_pins_and_names_the_boot_body_admission() {
        let facts = testworld::generate(1, 0).expect("test world").text;
        let imported = import_eden::load(&facts).expect("loads");
        let entries = vec![(
            "creator:table".to_owned(),
            replica::rules::json::parse(r#"{"roles":{"creator:a":{},"creator:b":{}}}"#)
                .expect("roles"),
        )];
        let built = build(&facts, &entries).expect("builds");
        assert_eq!(
            built.activities.len(),
            3,
            "conversation, give and entry runtime pins"
        );
        let prefix = imported.kind_lines.join("\n") + "\n";
        assert!(
            built.kinds_text.starts_with(&prefix),
            "imported kind bytes are unchanged"
        );
        let mut exported = std::collections::BTreeMap::new();
        for line in built.kinds_text.lines() {
            exported.extend(parse_kinds(line).expect("a kind or boot annotation"));
            if let Some(projection) = line.strip_prefix("# souls-boot-activity ") {
                let (target, activity) = projection.split_once(' ').expect("target and activity");
                assert_eq!(exported[target].owner, "place");
                exported.insert(
                    activity.to_owned(),
                    replica::world_model::Kind {
                        owner: "activity".into(),
                        children: Default::default(),
                        slots: Default::default(),
                        hands: None,
                        fields: Default::default(),
                    },
                );
            }
        }
        assert_eq!(
            exported.keys().collect::<Vec<_>>(),
            built.rules.kinds.keys().collect::<Vec<_>>(),
            "exported pins match the runtime, including generated body and runtime activities"
        );
        assert_eq!(exported[&built.body_kind].owner, "family");
        for a in &built.activities {
            assert_eq!(
                exported[a.name.as_str()],
                built.rules.kinds[a.name.as_str()]
            );
        }
        let extended: Vec<_> = built
            .kinds_text
            .lines()
            .filter_map(|l| l.strip_prefix("# souls-boot-body "))
            .collect();
        let ground: Vec<_> = built
            .rules
            .kinds
            .iter()
            .filter(|(n, _)| plain(n) == import_eden::GROUND)
            .collect();
        assert_eq!(extended.len(), ground.len());
        assert!(!extended.is_empty());
        for (name, runtime) in ground {
            assert!(runtime.children.contains("body"));
            let mut projected = exported[name].clone();
            projected.children.insert("body".into());
            for a in &built.activities {
                assert!(built.kinds_text.lines().any(
                    |line| line == format!("# souls-boot-activity {name} {}", a.name.as_str())
                ));
                projected.children.insert(plain(a.name.as_str()).to_owned());
            }
            assert_eq!(&projected, runtime, "exact boot admission and Kind parity");
            assert!(
                !exported[name].children.contains("body"),
                "the pinned definition itself was not rewritten"
            );
            assert!(
                extended.contains(&name.as_str()),
                "the exact runtime extension is explicit"
            );
        }
    }
}

#[cfg(test)]
mod conversation_tests {
    use super::*;

    #[test]
    fn served_body_can_claim_each_conversation_role() {
        let kind = conversation().unwrap();
        let body = replica::bodies::Body::new(humanoid().unwrap());
        for role in &kind.roles {
            let held = body.plan(1, &kind.shape(role)).unwrap();
            assert_eq!(held.holds, vec![Name::new("souls:voice").unwrap()]);
        }
    }
}

/// K16: the world's own header and its reconciliation with this build ([`own_header`], [`adopt`]).
#[cfg(test)]
mod header_tests {
    use super::*;

    fn built() -> Built {
        build(&testworld::generate(1, 0).unwrap().text, &[]).unwrap()
    }

    /// `h` with its record changed by `f`.
    fn header_with(h: &Header, f: impl FnOnce(&mut BTreeMap<u64, Value>)) -> Header {
        let Value::Map(mut m) = decode(h.stored()).unwrap().value else {
            panic!("a header is a map")
        };
        f(&mut m);
        Header::read(&encode(&Value::Map(m)).unwrap()).unwrap()
    }

    fn kinds_of(h: &Header, f: impl FnOnce(&mut Vec<String>)) -> Header {
        header_with(h, |m| {
            let mut k: Vec<String> = h.kinds.iter().map(|k| k.as_str().to_owned()).collect();
            f(&mut k);
            m.insert(
                6,
                Value::Array(
                    k.into_iter()
                        .map(|k| Value::Text(Name::new(&k).unwrap()))
                        .collect(),
                ),
            );
        })
    }

    /// A pin of `plain` at a made-up revision.
    fn pin(plain: &str, byte: u8) -> String {
        format!("{plain}@1220{}", to_hex(&[byte; 32]))
    }

    /// A part with no effects that names `h`.
    fn naming(h: &Header) -> Vec<u8> {
        encode(&Value::Map(
            [
                (1, Value::Bytes(h.hash().to_bytes())),
                (2, Value::Array(Vec::new())),
            ]
            .into(),
        ))
        .unwrap()
    }

    fn folder(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("k16-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn owners_of(pairs: &[(&str, &str)]) -> BTreeMap<String, String> {
        pairs
            .iter()
            .map(|(k, o)| ((*k).to_owned(), (*o).to_owned()))
            .collect()
    }

    /// `b` with two revisions of `eden:hall` pinned, as Eden's facts have (`core:hall` at 2 and 4).
    fn with_two_halls(mut b: Built) -> (Built, String, String) {
        let place = b
            .rules
            .kinds
            .values()
            .find(|k| k.owner == "place")
            .unwrap()
            .clone();
        let (h1, h2) = (pin("eden:hall", 1), pin("eden:hall", 2));
        let mut other = place.clone();
        other.children.insert("hall-two-only".into());
        b.rules.kinds.insert(h1.clone(), place);
        b.rules.kinds.insert(h2.clone(), other);
        b.header = kinds_of(&b.header, |k| k.extend([h1.clone(), h2.clone()]));
        (b, h1, h2)
    }

    #[test]
    fn the_header_the_log_names_is_the_worlds_and_a_world_with_none_keeps_this_builds() {
        let b = built();
        let d = folder("keep");
        let (h, owners) = own_header(&d, &b, std::slice::from_ref(&b.part)).unwrap();
        assert_eq!(h.stored(), b.header.stored());
        assert_eq!(std::fs::read(d.join("header")).unwrap(), b.header.stored());
        assert_eq!(owners, self::owners(&d));
        assert_eq!(
            owners.len(),
            b.header.kinds.len(),
            "every pinned kind's owner"
        );
        // The next start reads it.
        let (again, _) = own_header(&d, &b, std::slice::from_ref(&b.part)).unwrap();
        assert_eq!(again.stored(), b.header.stored());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_header_file_the_log_does_not_name_is_refused_header_mismatch() {
        let b = built();
        let d = folder("tampered");
        let other = kinds_of(&b.header, |k| {
            k.pop();
        });
        std::fs::write(d.join("header"), other.stored()).unwrap();
        let e = own_header(&d, &b, std::slice::from_ref(&b.part)).unwrap_err();
        assert!(e.starts_with("header-mismatch: "), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn another_worlds_header_is_refused_world_identity_mismatch() {
        let b = built();
        let d = folder("identity");
        let lineage = Scope([9; 16]);
        let other = header_with(&b.header, |m| {
            m.insert(3, Value::Bytes(lineage.0.to_vec()));
            m.insert(4, Id::new(lineage, 0).unwrap().to_value());
        });
        std::fs::write(d.join("header"), other.stored()).unwrap();
        let e = own_header(&d, &b, &[naming(&other)]).unwrap_err();
        assert!(e.starts_with("world-identity-mismatch: "), "{e}");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn no_header_file_and_a_log_naming_another_is_refused_header_missing() {
        let b = built();
        let d = folder("missing");
        let older = kinds_of(&b.header, |k| {
            k.pop();
        });
        let e = own_header(&d, &b, &[naming(&older)]).unwrap_err();
        assert!(e.starts_with("header-missing: "), "{e}");
        assert!(!d.join("header").exists(), "nothing is kept");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_log_compacted_with_no_part_since_keeps_its_header_file() {
        let b = built();
        let d = folder("compacted");
        let older = kinds_of(&b.header, |k| {
            k.pop();
        });
        // With no part, a missing file is not taken on trust.
        let e = own_header(&d, &b, &[]).unwrap_err();
        assert!(
            e.starts_with("header-missing: the log names header none"),
            "{e}"
        );
        std::fs::write(d.join("header"), older.stored()).unwrap();
        let (h, _) = own_header(&d, &b, &[]).unwrap();
        assert_eq!(h.stored(), older.stored());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn this_builds_header_changes_nothing() {
        let mut b = built();
        let (rules, text, header) = (
            b.rules.kinds.clone(),
            b.kinds_text.clone(),
            b.header.clone(),
        );
        adopt(&mut b, header.clone(), &BTreeMap::new());
        assert_eq!(b.rules.kinds, rules);
        assert_eq!(b.kinds_text, text);
        assert_eq!(b.header.stored(), header.stored());
    }

    #[test]
    fn one_of_two_revisions_changed_pairs_only_the_changed_one() {
        let (mut b, h1, h2) = with_two_halls(built());
        let h3 = pin("eden:hall", 3);
        let world = kinds_of(&b.header, |k| {
            k.retain(|k| *k != h2);
            k.push(h3.clone());
        });
        let (one, two) = (b.rules.kinds[&h1].clone(), b.rules.kinds[&h2].clone());
        adopt(&mut b, world.clone(), &owners_of(&[(&h3, "place")]));
        assert_eq!(b.rules.kinds[&h3], two, "the changed revision's rules");
        assert_eq!(b.rules.kinds[&h1], one, "the unchanged one keeps its own");
        assert_eq!(b.header.stored(), world.stored());
    }

    #[test]
    fn both_revisions_changed_are_not_guessed() {
        let (mut b, h1, h2) = with_two_halls(built());
        let (h3, h4) = (pin("eden:hall", 3), pin("eden:hall", 4));
        let world = kinds_of(&b.header, |k| {
            k.retain(|k| *k != h1 && *k != h2);
            k.extend([h3.clone(), h4.clone()]);
        });
        adopt(&mut b, world, &owners_of(&[(&h3, "place"), (&h4, "place")]));
        assert!(!b.rules.kinds.contains_key(&h3) && !b.rules.kinds.contains_key(&h4));
    }

    #[test]
    fn a_revision_owned_otherwise_is_not_paired() {
        let (mut b, _, h2) = with_two_halls(built());
        let h3 = pin("eden:hall", 3);
        let world = kinds_of(&b.header, |k| {
            k.retain(|k| *k != h2);
            k.push(h3.clone());
        });
        adopt(&mut b, world.clone(), &owners_of(&[(&h3, "thing")]));
        assert!(!b.rules.kinds.contains_key(&h3));
        // And with no owners kept, nothing is paired either.
        let (mut b, _, _) = with_two_halls(built());
        adopt(&mut b, world, &BTreeMap::new());
        assert!(!b.rules.kinds.contains_key(&h3));
    }

    /// #7412: a thing's kind a release brought up (production Eden's washing line, given a slot that hangs linen) is
    /// served at the header's pin, which every thing placed before holds; the kinds text's kind lines are this build's.
    /// A creator's copy keys those by this build's pins, so the world's pin is no kind of their reading (the copy's
    /// admission check then refuses `edit.kind-unknown`, as the showcase's linen was on 0.161). The text now lists the
    /// taken kind by both pins, and the copy's reading of it (`take_revisions`) knows the world's pin as this build's
    /// kind.
    #[test]
    fn a_thing_kind_taken_at_the_worlds_revision_is_known_to_a_creators_copy_by_its_pin() {
        let mut b = built();
        let ours = b
            .header
            .kinds
            .iter()
            .map(|k| k.as_str().to_owned())
            .find(|k| b.rules.kinds.get(k).is_some_and(|r| r.owner == "thing"))
            .expect("a thing kind");
        let theirs = pin(plain(&ours), 9);
        let world = kinds_of(&b.header, |k| {
            for n in k.iter_mut().filter(|n| **n == ours) {
                *n = theirs.clone();
            }
        });
        let mut copy = replica::world_model::parse_kinds(&b.kinds_text).unwrap();
        assert!(copy.contains_key(&ours) && !copy.contains_key(&theirs));
        adopt(&mut b, world, &owners_of(&[(&theirs, "thing")]));
        assert_eq!(
            b.rules.kinds[&theirs], b.rules.kinds[&ours],
            "served at the world's pin"
        );
        let line = format!("# souls-kind-taken {theirs} {ours}");
        assert!(b.kinds_text.lines().any(|l| l == line), "{line}");
        // The cause: the text's kind lines alone give the copy no kind of the world's pin.
        let lines = replica::world_model::parse_kinds(&b.kinds_text).unwrap();
        assert!(
            !lines.contains_key(&theirs),
            "the kind lines are this build's"
        );
        replica::world_model::take_revisions(&b.kinds_text, &mut copy).unwrap();
        assert_eq!(copy[&theirs], copy[&ours], "the copy knows the world's pin");
    }

    #[test]
    fn a_changed_activity_is_made_and_offered_by_the_worlds_pin() {
        let mut b = built();
        let ours = b.activities[0].name.as_str().to_owned();
        let theirs = pin(plain(&ours), 7);
        let world = kinds_of(&b.header, |k| {
            for n in k.iter_mut().filter(|n| **n == ours) {
                *n = theirs.clone();
            }
        });
        let text = b.kinds_text.clone();
        adopt(&mut b, world, &owners_of(&[(&theirs, "activity")]));
        assert_eq!(b.activities[0].name.as_str(), theirs);
        assert_eq!(b.rules.kinds[&theirs], b.rules.kinds[&ours]);
        assert!(
            b.kinds_text
                .lines()
                .any(|l| l.starts_with("# souls-boot-activity ") && l.ends_with(&theirs)),
            "the boot activity lines name the world's pin"
        );
        // Everything else, kind lines and boot targets included, is as this build wrote it.
        assert_eq!(b.kinds_text, text.replace(&ours, &theirs));
    }

    /// #4954: a kind the release added (the header pins no revision of it) is defined; a new revision of a kind the
    /// header pins, which `adopt` leaves unpaired (owned otherwise), is not, though an entry names it: defining it would
    /// write a second revision of the header's kind into the world's history for good.
    #[test]
    fn only_a_kind_the_header_pins_no_revision_of_is_defined_as_added() {
        let (mut b, _, h2) = with_two_halls(built());
        let wave = pin("eden:wave", 5);
        let place = b.rules.kinds[&h2].clone();
        b.rules.kinds.insert(wave.clone(), place);
        b.header = kinds_of(&b.header, |k| k.push(wave.clone()));
        let h3 = pin("eden:hall", 3);
        let world = kinds_of(&b.header, |k| {
            k.retain(|k| *k != h2 && *k != wave);
            k.push(h3.clone());
        });
        adopt(&mut b, world.clone(), &owners_of(&[(&h3, "thing")]));
        assert_eq!(b.anew, vec![h2.clone(), wave.clone()], "both unpaired");
        let copy = Replica::start(world.stored()).unwrap();
        let entry = |k: &str| {
            (
                k.to_owned(),
                json::parse(&format!("{{\"kind\": \"{k}\"}}")).unwrap(),
            )
        };
        let define = added_kinds(
            &mut b,
            copy.tree(),
            &[entry("eden:hall"), entry("eden:wave")],
        );
        let names: Vec<&str> = define.iter().map(Name::as_str).collect();
        assert_eq!(names, [wave.as_str()], "the added kind alone");
        assert_eq!(
            b.anew,
            vec![h2],
            "the header's kind's revision stays unmade"
        );
        assert!(!b.rules.kinds.contains_key(&h3));
    }

    #[test]
    fn release_bindings_keep_runtime_entries_at_exact_new_and_adopted_pins() {
        let mut b = built();
        let kind = b
            .rules
            .kinds
            .values()
            .find(|k| k.owner == "thing")
            .unwrap()
            .clone();
        let names = ["eden:party", "eden:indexing_head"];
        let entries: Vec<_> = names.iter().map(|name| ((*name).to_owned(), json::parse(&format!(
            r#"{{"format":"souls-entry/1","kind":"{name}","forms":{{"current_only":{{}}}}}}"#)).unwrap())).collect();
        let pins: Vec<_> = names.iter().map(|name| pin(name, 5)).collect();
        for full in &pins {
            b.rules.kinds.insert(full.clone(), kind.clone());
        }
        let fresh: Vec<_> = pins.iter().map(|p| Name::new(p).unwrap()).collect();
        let record = served_kind_bindings(&b, vec![], &fresh, &entries);
        for (full, (_, entry)) in pins.iter().zip(&entries) {
            assert_eq!(record.get("bindings").unwrap().get(full), Some(entry));
        }
        let old = pin(names[0], 7);
        b.rules.kinds.insert(old.clone(), kind);
        renamed(&mut b, &BTreeMap::from([(pins[0].clone(), old.clone())]));
        let adopted = served_kind_bindings(&b, vec![(old.clone(), true)], &[], &entries);
        assert_eq!(
            adopted.get("bindings").unwrap().get(&old),
            Some(&entries[0].1)
        );
        assert!(adopted.get("bindings").unwrap().get(&pins[0]).is_none());
        // Later edits of ordinary files cannot change the record's embedded rules.
        let mut changed = entries.clone();
        changed[0].1 = json::parse(r#"{"forms":{"wrong_only":{}}}"#).unwrap();
        assert_eq!(
            adopted.get("bindings").unwrap().get(&old),
            Some(&entries[0].1)
        );
        for definitions in [
            vec![(old.clone(), false)],
            vec![(old.clone(), true), (pins[0].clone(), true)],
        ] {
            assert!(
                served_kind_bindings(&b, definitions, &[], &entries)
                    .get("bindings")
                    .unwrap()
                    .obj()
                    .unwrap()
                    .is_empty()
            );
        }
        b.anew.push(old.clone());
        assert!(
            served_kind_bindings(&b, vec![(old, true)], &[], &entries)
                .get("bindings")
                .unwrap()
                .obj()
                .unwrap()
                .is_empty()
        );
    }

    /// A kind as two builds make it (#7715): this build's pin, the fork's, the fork's kept line and this build's line.
    type Revisions = (String, String, String, String);

    /// A fork made on a build that read two of its kinds otherwise than this build (#7715): a thing kind with slots
    /// given none (as before #7669 a kind whose facts gave it no slots took none of its entry's), and the ground with
    /// one more section. Its kept kinds text, the header pinning those revisions and `boot` as the fork wrote them.
    /// Returns the folder, the header, and for the thing and the ground: this build's pin, the fork's, the kept line
    /// and this build's line.
    fn forked_on_another_build(tag: &str) -> (PathBuf, Header, [Revisions; 2]) {
        let now = built();
        let one = |l: &str| parse_kinds(l).ok()?.into_iter().next();
        let thing = now
            .kinds_text
            .lines()
            .find(|l| {
                one(l).is_some_and(|(_, k)| k.owner == "thing" && !k.slots.is_empty())
                    && l.matches("6: {").count() == 1
            })
            .expect("a thing kind with slots");
        let at = thing.find("6: {").unwrap();
        let close = at + thing[at..].find('}').unwrap();
        let old_thing = format!("{}6: {{}}{}", &thing[..at], &thing[close + 1..]);
        let ground = now
            .kinds_text
            .lines()
            .find(|l| one(l).is_some_and(|(k, _)| plain(&k) == import_eden::GROUND))
            .expect("the ground");
        let old_ground = format!(
            "{}, 19: \"before\"}}",
            ground.trim_end().strip_suffix('}').unwrap()
        );
        let pairs = [(thing, old_thing), (ground, old_ground)].map(|(ours, theirs)| {
            let pin = |l: &str| one(l).unwrap().0;
            (pin(ours), pin(&theirs), theirs, ours.to_owned())
        });
        let kept: String = now
            .kinds_text
            .lines()
            .map(|l| {
                let kept = pairs.iter().find(|p| p.3 == l).map_or(l, |p| p.2.as_str());
                format!("{kept}\n")
            })
            .collect();
        let header = kinds_of(&now.header, |k| {
            for (ours, theirs, ..) in &pairs {
                assert_ne!(ours, theirs, "another revision");
                for p in k.iter_mut().filter(|p| *p == ours) {
                    p.clone_from(theirs);
                }
            }
        });
        let d = folder(tag);
        std::fs::write(d.join("facts.json"), b"{}").unwrap();
        std::fs::write(d.join("boot"), public_boot(&d, &header).unwrap()).unwrap();
        std::fs::write(d.join(KEPT_KINDS), &kept).unwrap();
        (d, header, pairs)
    }

    /// #7715: a fork made on a build that makes two kinds by one revision, started on a build that makes those
    /// unchanged entries' kinds by another, serves the fork's pins from its kept kinds text, never this build's rules:
    /// the start takes them (before, `served-fork-support-mismatch: the world's header pins …, which this build does
    /// not make`); the thing's rules are the kept line's, so placing a thing in a slot only this build's revision has
    /// is refused `child-not-admitted` (and admitted by this build's, the control); the ground keeps what this build
    /// adds to it beyond its line (a body, each activity); the kinds text it serves holds the kept lines in place of
    /// this build's; and the next start, reading that text, takes them again.
    #[test]
    fn a_fork_serves_a_pin_this_build_makes_otherwise_from_its_kept_line() {
        let (d, header, [thing, ground]) = forked_on_another_build("fork-kept");
        for start in ["the first start on this build", "the next start"] {
            let mut b = built();
            fork_kinds(&d, &header, &mut b).unwrap_or_else(|e| panic!("{start}: {e}"));
            let slot = *built().rules.kinds[&thing.0].slots.keys().next().unwrap();
            let mut b2 = b.rules.kinds.clone();
            b2.insert(thing.0.clone(), built().rules.kinds[&thing.0].clone());
            let admits = |kinds: &BTreeMap<String, replica::world_model::Kind>, kind: &str| {
                let k = &kinds[kind];
                k.slots.get(&slot).is_some_and(|a| a.contains("thing"))
            };
            assert!(
                !admits(&b.rules.kinds, &thing.1),
                "{start}: the kept thing has no slot {slot}"
            );
            assert!(
                admits(&b2, &thing.0),
                "{start}: this build's revision has it"
            );
            let refused = refusal_placing(&b.rules.kinds, &ground.1, &thing.1, slot, &thing.1);
            assert_eq!(refused.as_deref(), Some("child-not-admitted"), "{start}");
            let control = refusal_placing(&b2, &ground.1, &thing.0, slot, &thing.0);
            assert_eq!(control, None, "{start}: this build's revision admits it");
            let g = &b.rules.kinds[&ground.1];
            assert!(
                g.children.contains("body"),
                "{start}: the ground takes a body"
            );
            for a in &b.activities {
                assert!(
                    g.children.contains(plain(a.name.as_str())),
                    "{start}: the ground takes {}",
                    a.name.as_str()
                );
            }
            for (ours, _, kept, ours_line) in [&thing, &ground] {
                assert!(b.kinds_text.lines().any(|l| l == kept), "{start}: {ours}");
                assert!(
                    !b.kinds_text.lines().any(|l| l == ours_line),
                    "{start}: {ours}"
                );
            }
            let was = parse_kinds(&std::fs::read_to_string(d.join(KEPT_KINDS)).unwrap()).unwrap();
            assert!(
                parse_kinds(&b.kinds_text).unwrap().keys().eq(was.keys()),
                "{start}: the served text makes each kind by the kept revision"
            );
            // As the start writes it.
            std::fs::write(d.join(KEPT_KINDS), &b.kinds_text).unwrap();
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// The refusal's name, if any, of a world holding a root of kind `root`, a thing of kind `parent` under it, and a
    /// thing of kind `child` in its slot `slot`, loaded through the commit's checks with `kinds`.
    fn refusal_placing(
        kinds: &BTreeMap<String, replica::world_model::Kind>,
        root: &str,
        parent: &str,
        slot: u64,
        child: &str,
    ) -> Option<String> {
        let id = |k: u64| Id::new(Scope([0xaa; 16]), k).unwrap();
        let node =
            |n: u64, kind: &str, parent: Option<(u64, Option<u64>)>| replica::world_model::Node {
                id: id(n),
                kind: kind.to_owned(),
                parent: parent.map(|p| id(p.0)),
                slot: parent.and_then(|p| p.1),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            };
        let draft = replica::world_model::Draft {
            kinds: kinds.clone(),
            souls: Default::default(),
            audiences: Default::default(),
            nodes: vec![
                node(1, root, None),
                node(2, parent, Some((1, None))),
                node(3, child, Some((2, Some(slot)))),
            ],
            links: Vec::new(),
        };
        replica::tree::Tree::load(&draft)
            .err()
            .map(|r| r.name.to_owned())
    }

    /// #7715: a pin neither this build makes nor the fork's kinds text keeps is still refused by name.
    #[test]
    fn a_fork_pinning_a_revision_nothing_keeps_is_refused_by_name() {
        let (d, header, [thing, ground]) = forked_on_another_build("fork-unknown");
        let unknown = pin(plain(&thing.1), 7);
        // The ground as this build makes it: the unknown pin is the only one missing.
        let header = kinds_of(&header, |k| {
            for p in k.iter_mut() {
                if *p == thing.1 {
                    p.clone_from(&unknown);
                } else if *p == ground.1 {
                    p.clone_from(&ground.0);
                }
            }
        });
        std::fs::write(d.join("boot"), public_boot(&d, &header).unwrap()).unwrap();
        for kept in [true, false] {
            if !kept {
                std::fs::remove_file(d.join(KEPT_KINDS)).unwrap();
            }
            let e = fork_kinds(&d, &header, &mut built()).expect_err("an unknown pin");
            println!("{e}");
            assert!(
                e.starts_with(&format!(
                    "served-fork-support-mismatch: the world's header pins {unknown}, which this build does not make"
                )),
                "{e}"
            );
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    /// #7715 on a real world: a folder an earlier build seeded and served (its `header`, `facts.json`, `entries/` and
    /// `world.kinds` as that build wrote them, `SOULS_KEPT_WORLD`), read by this build: every pin of its header is made
    /// by this build or kept by its kinds text. Prints the pins this build makes otherwise and takes as kept.
    #[test]
    #[ignore = "needs a world folder an earlier build seeded and served (SOULS_KEPT_WORLD)"]
    fn a_world_folders_pins_are_made_or_kept_by_this_build() {
        let dir = PathBuf::from(std::env::var("SOULS_KEPT_WORLD").expect("SOULS_KEPT_WORLD"));
        let header = Header::read(&std::fs::read(dir.join("header")).unwrap()).unwrap();
        let facts = std::fs::read_to_string(dir.join("facts.json")).unwrap();
        let mut found = Vec::new();
        entries(&dir.join("entries"), &mut found).unwrap();
        let mut b = build(&facts, &found).unwrap();
        let kept = std::fs::read_to_string(dir.join(KEPT_KINDS)).unwrap();
        let taken = kept_revisions(&kept, &header, &mut b);
        let shown: Vec<&str> = taken.iter().map(Name::as_str).collect();
        println!(
            "{} pins this build makes otherwise, kept: {shown:?}",
            taken.len()
        );
        let unmade: Vec<&str> = header
            .kinds
            .iter()
            .filter(|k| !b.header.kinds.contains(k) && !taken.contains(k))
            .map(Name::as_str)
            .collect();
        assert!(unmade.is_empty(), "neither made nor kept: {unmade:?}");
    }

    /// #6802 (A4): a fork's start takes an entry its `boot` does not name only as an added kind's: one of a kind its
    /// header pins by no revision. Anything else of its support changed is refused `served-fork-support-mismatch`,
    /// each shown: a pinned entry's file changed or gone, `boot` or the header changed, a pin this build does not
    /// make, an extra file whose kind the header pins already, and one that is no entry.
    #[test]
    fn a_fork_takes_an_added_kinds_entry_and_refuses_any_other_change_to_its_support() {
        let header = built().header;
        let d = folder("fork-support");
        let entries = d.join("entries");
        std::fs::create_dir_all(&entries).unwrap();
        std::fs::write(d.join("facts.json"), b"{}").unwrap();
        let hall = entries.join("eden.hall.json");
        let pinned = r#"{"format": "souls-entry/1", "kind": "eden:hall"}"#;
        std::fs::write(&hall, pinned).unwrap();
        // As the fork copies it from the template: written once.
        std::fs::write(d.join("boot"), public_boot(&d, &header).unwrap()).unwrap();
        let boot = std::fs::read(d.join("boot")).unwrap();
        let refused = |h: &Header, built: &[Name], what: &str| {
            let e = fork_support(&d, h, built).expect_err(what);
            println!("{what}: {e}");
            assert!(
                e.starts_with("served-fork-support-mismatch: "),
                "{what}: {e}"
            );
        };
        fork_support(&d, &header, &header.kinds).expect("as forked");
        // The release's move adds an entry of a kind the header pins by no revision: taken, and so is a build that
        // makes it beside the header's kinds.
        std::fs::write(
            entries.join("trial.sign.json"),
            r#"{"format": "souls-entry/1", "kind": "trial:sign"}"#,
        )
        .unwrap();
        let mut more = header.kinds.clone();
        more.push(Name::new(&pin("trial:sign", 9)).unwrap());
        fork_support(&d, &header, &more).expect("an added kind's entry");
        std::fs::write(
            &hall,
            r#"{"format": "souls-entry/1", "kind": "eden:hall", "owner": "place"}"#,
        )
        .unwrap();
        refused(&header, &more, "a pinned entry's file changed");
        std::fs::remove_file(&hall).unwrap();
        refused(&header, &more, "a pinned entry's file removed");
        std::fs::write(&hall, pinned).unwrap();
        let other = kinds_of(&header, |k| {
            k.pop();
        });
        std::fs::write(
            d.join("boot"),
            boot_of(&d, &other.kinds, &boot_files(&boot).unwrap()).unwrap(),
        )
        .unwrap();
        refused(&header, &more, "boot changed");
        std::fs::write(d.join("boot"), &boot).unwrap();
        refused(&other, &more, "the header changed");
        refused(
            &header,
            &header.kinds[1..],
            "a pin of the header this build does not make",
        );
        let again = entries.join("again.json");
        std::fs::write(
            &again,
            format!(
                r#"{{"format": "souls-entry/1", "kind": "{}"}}"#,
                plain(header.kinds[0].as_str())
            ),
        )
        .unwrap();
        refused(
            &header,
            &more,
            "an extra file whose kind the header pins already",
        );
        std::fs::write(&again, "{}").unwrap();
        refused(&header, &more, "an extra file that is no entry");
        std::fs::remove_file(&again).unwrap();
        fork_support(&d, &header, &more).expect("as it was");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// #6802 (A5): a creator's definition of the same plain name as a kind the release added is the world's: the
    /// added kind is not defined beside it (the start says `kinds.added-clash`) and stays unmade here; another added
    /// kind is defined.
    #[test]
    fn a_creators_kind_of_an_added_kinds_name_is_kept_and_the_added_one_is_not_defined() {
        use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Envelope, Part, Rest};
        use replica::pose::{Pose, Quat, Support};
        let mut b = built();
        let world = b.header.clone();
        let place = b
            .rules
            .kinds
            .values()
            .find(|k| k.owner == "place")
            .unwrap()
            .clone();
        let (sign, wave) = (pin("trial:sign", 5), pin("trial:wave", 6));
        for p in [&sign, &wave] {
            b.rules.kinds.insert(p.clone(), place.clone());
        }
        b.header = kinds_of(&b.header, |k| k.extend([sign.clone(), wave.clone()]));
        adopt(&mut b, world.clone(), &BTreeMap::new());
        assert_eq!(b.anew, vec![sign.clone(), wave.clone()], "both added");
        // The creator's own `trial:sign`, as an edit commits it (`replica::edit`): a `souls:kind` node at the root.
        let creators = replica::kinds::defined::read(
            br#"{"format":"souls-entry/1","kind":"trial:sign","owner":"thing",
               "geometry":{"bounds_mm":[1000,1200,1000]},"text":{"name":"sign"}}"#,
            &|_| false,
        )
        .expect("a creator's record");
        let mut copy = Replica::start(world.stored()).unwrap();
        let root = world.zone;
        let create = Change::Create {
            node: Id::new(Scope([0x6c; 16]), 1).unwrap(),
            kind: Name::new(&replica::kinds::defined::kind().0).unwrap(),
            pose: Pose {
                frame: Frame {
                    node: root,
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([
                (
                    replica::kinds::defined::NAME,
                    Value::Text(Name::new(&creators.full).unwrap()),
                ),
                (
                    replica::kinds::defined::ENTRY,
                    Value::Bytes(creators.bytes.clone()),
                ),
            ]),
        };
        let effect = Effect {
            envelope: Envelope {
                sequence: copy.tree().next(),
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: root,
            },
            body: Body::Changes(vec![ChangeRec {
                change: create,
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let part = Part::read(
            &encode(&Value::Map(
                [
                    (1, Value::Bytes(world.hash().to_bytes())),
                    (2, Value::Array(vec![effect.to_value()])),
                ]
                .into(),
            ))
            .unwrap(),
        )
        .unwrap();
        copy.apply(&part).expect("the creator's definition");
        let entry = |k: &str| {
            (
                k.to_owned(),
                json::parse(&format!("{{\"kind\": \"{k}\"}}")).unwrap(),
            )
        };
        let define = added_kinds(
            &mut b,
            copy.tree(),
            &[entry("trial:sign"), entry("trial:wave")],
        );
        let names: Vec<&str> = define.iter().map(Name::as_str).collect();
        assert_eq!(names, [wave.as_str()], "the other added kind alone");
        assert_eq!(b.anew, vec![sign], "the release's trial:sign stays unmade");
        assert!(
            replica::kinds::defined::defines(copy.tree(), &Name::new(&creators.full).unwrap()),
            "the creator's is kept"
        );
    }
}

/// S10c: the edit checker's lazy body snapshot (S10) in lockstep, on a world with bodies: the checker waits for the
/// bodies at a job's tick however long the tick takes, so a run fed the same inputs writes the same log.
#[cfg(test)]
mod s10c_lockstep {
    use super::*;
    use replica::edit::wire::{VERB, parameters};
    use replica::edit::{Op, Ref, Spot};
    use replica::effects::{Actor, Body as EffectBody, Change, Part};
    use replica::ids::Version;
    use replica::intents::{Intent, Target};
    use replica::pose::{Quat, Support};

    /// The most world time a step waits for its answers, in ticks.
    const MOST_TICKS: i64 = 2_000;

    /// N2's test world with a rack bay at its build site (as `tests/edit_served.rs`'s yard world), the construction
    /// entries and the body's, a beam taken in a hand by a form. The facts, the entries and the bay's slots by name.
    fn yard() -> (String, Vec<(String, Json)>, BTreeMap<String, u64>) {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
        let mut paths: Vec<PathBuf> = std::fs::read_dir(root.join("construction"))
            .unwrap()
            .map(|f| f.unwrap().path())
            .collect();
        paths.sort();
        paths.push(root.join("body/humanoid.json"));
        let mut entries = Vec::new();
        let mut bay = None;
        for p in paths {
            let mut e = json::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
            if p.ends_with("rack_beam.json") {
                let form = json::parse(
                    r#"{"take": {"who": "anyone", "starts": "act", "needs": [{"need": "hand", "free": true}],
                        "steps": [{"step": "take"}],
                        "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}}"#,
                )
                .unwrap();
                if let Json::Obj(o) = &mut e {
                    o.push(("forms".into(), form));
                }
            }
            if p.ends_with("rack_bay.json") {
                bay = Some(e.to_json());
            }
            let kind = e.get("kind").and_then(Json::str).unwrap().to_owned();
            entries.push((kind, e));
        }
        let kind = replica::kinds::entry::entry_to_kind(&bay.unwrap()).unwrap();
        let mut kinds = replica::kinds::Kinds::default();
        kinds.load(&[("rack_bay", kind.as_str())]);
        let def = kinds
            .admits()
            .into_keys()
            .find_map(|k| {
                kinds
                    .get(&k)
                    .filter(|d| d.name.as_str().starts_with("mars:rack_bay@"))
            })
            .expect("the bay's kind");
        let slots: Vec<(u64, String, [i64; 3])> = def
            .slots
            .iter()
            .map(|(n, s)| {
                (
                    *n,
                    s.name.as_ref().unwrap().as_str().to_owned(),
                    s.at_mm.unwrap_or([0, 0, 0]),
                )
            })
            .collect();
        let numbers = slots.iter().map(|s| (s.1.clone(), s.0)).collect();
        let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
        let Json::Obj(top) = &mut f else {
            panic!("facts")
        };
        let num = |v: i64| Json::Int(i128::from(v));
        for (k, v) in top.iter_mut() {
            match (k.as_str(), v) {
                ("kinds", Json::Arr(a)) => a.push(
                    json::parse(&format!(
                        r#"{{"ref": "testworld-rack-bay@1", "hash": "{}", "name": "mars:rack_bay", "form": "point"}}"#,
                        to_hex(&sha256(b"souls/testworld/testworld-rack-bay@1"))
                    ))
                    .unwrap(),
                ),
                ("things", Json::Arr(a)) => {
                    let slots = slots
                        .iter()
                        .map(|(n, id, at)| {
                            Json::Obj(vec![
                                ("n".into(), num(*n as i64)),
                                ("id".into(), Json::s(id)),
                                ("kind".into(), Json::s("bay")),
                                ("at".into(), Json::Arr(at.iter().map(|&v| num(v)).collect())),
                                ("yaw".into(), num(0)),
                                ("capacity".into(), num(1)),
                            ])
                        })
                        .collect();
                    a.push(Json::Obj(vec![
                        ("id".into(), Json::s("site-bay")),
                        ("def".into(), Json::s("testworld-rack-bay@1")),
                        ("ref".into(), Json::s("testworld-rack-bay@1")),
                        ("parent".into(), Json::Null),
                        (
                            "pose".into(),
                            Json::Arr([65_000, 0, -24_000, 0].iter().map(|&v| num(v)).collect()),
                        ),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), Json::s("the site's rack bay")),
                        ("slots".into(), Json::Arr(slots)),
                    ]));
                }
                _ => {}
            }
        }
        (f.to_json(), entries, numbers)
    }

    fn int(v: i64) -> Value {
        u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
    }

    /// An act's final answer: its kind (1 a receipt, 2 a refusal), its reason (read in a failure's message) and its
    /// entries.
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Got {
        kind: u64,
        reason: String,
        entries: Vec<u64>,
    }

    fn read(frame: &[u8]) -> Got {
        let Value::Map(m) = decode(frame).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer: {m:?}")
        };
        Got {
            kind: match a.get(&3) {
                Some(Value::Uint(k)) => *k,
                _ => 0,
            },
            reason: match a.get(&4) {
                Some(Value::Text(t)) => t.as_str().to_owned(),
                _ => String::new(),
            },
            entries: match a.get(&5) {
                Some(Value::Array(e)) => e
                    .iter()
                    .filter_map(|v| match v {
                        Value::Uint(n) => Some(*n),
                        _ => None,
                    })
                    .collect(),
                _ => Vec::new(),
            },
        }
    }

    /// The yard world served in lockstep in this process, as `serve` builds it: the engine, a static creator's edits,
    /// births by the entry, and the bodies on the served town and planner.
    struct Lock {
        world: answers::World,
        store: sim::log::Mem,
        initial: Replica,
        built: Built,
        tick: i64,
        /// How many ticks after the last run an intent sent now is taken.
        ahead: i64,
        sequences: BTreeMap<Id, u64>,
    }

    impl Lock {
        fn start(facts: &str, entries: &[(String, Json)], creator: Id) -> Lock {
            Lock::start_with(facts, entries, creator, |_| {})
        }

        /// [`Lock::start`] with its config as `more` leaves it.
        fn start_with(
            facts: &str,
            entries: &[(String, Json)],
            creator: Id,
            more: impl FnOnce(&mut Config),
        ) -> Lock {
            let mut kinds = entries.to_vec();
            let built = build(facts, &kinds).unwrap();
            replica::kinds::entry::family_forms(&mut kinds, plain(&built.body_kind));
            let initial = Replica::start(built.header.stored()).unwrap();
            let (mut log, _) = Log::open(sim::log::Mem::with(Vec::new()), EPOCH).unwrap();
            let n = log.append(built.part.clone()).unwrap();
            log.wait_durable(n + 1).unwrap();
            let store = log.close();
            let (mut town, planner) = recovered_towns(
                &built,
                &initial,
                std::slice::from_ref(&built.part),
                &[],
                &kinds,
            )
            .unwrap();
            let (places, ..) = worldd::places::register(&mut town, &kinds);
            let runs = worldd::places::runs(&town, &kinds, &places);
            let rules = Rules {
                kinds: Arc::new(Json::Obj(kinds)),
                moves: Json::Obj(Vec::new()),
            };
            let mut cfg = Config::new(built.header.lineage, EPOCH);
            cfg.lockstep = true;
            cfg.measures = false;
            cfg.engine = Some((built.rules.clone(), built.activities.clone()));
            cfg.edits = Some(Editing {
                creator,
                kinds: built.rules.kinds.clone(),
            });
            let ground = built.ground;
            let entry = Vec3::new(36_000_000, 0, -20_000_000);
            cfg.join = Some(Join {
                entry: (ground, entry),
                family: humanoid().unwrap(),
                kind: Name::new(&built.body_kind).unwrap(),
                per_tick: 8,
            });
            cfg.built_bodies = Some(Box::new(move |placed: &Placed, builds| {
                bodies(town, planner, ground, entry, placed, places, runs, builds)
            }));
            more(&mut cfg);
            let world = answers::start(initial.frozen(), rules, store.clone(), cfg).unwrap();
            Lock {
                world,
                store,
                initial,
                built,
                tick: 0,
                ahead: 1,
                sequences: BTreeMap::new(),
            }
        }

        fn records(&self) -> Vec<Vec<u8>> {
            let log = self.store.0.lock().unwrap().bytes.clone();
            sim::log::recover(&log).unwrap().records
        }

        /// The world as its log has it now.
        fn replay(&self) -> Replica {
            let mut r = self.initial.frozen();
            for rec in self.records() {
                if !recorder::is_input(&rec) {
                    let p = Part::read(&rec).unwrap();
                    if !p.effects.is_empty() {
                        r.apply(&p).unwrap();
                    }
                }
            }
            r
        }

        /// `actor`'s intent (its id `who`), taken at the next tick; its answers on the receiver.
        fn send(
            &mut self,
            (actor, who): (Actor, Id),
            verb: &str,
            target: Option<Id>,
            parameters: BTreeMap<u64, Value>,
            planned: u64,
        ) -> Receiver<Vec<u8>> {
            let sequence = self.sequences.entry(who).or_insert(0);
            *sequence += 1;
            let lineage = self.built.header.lineage;
            let i = Intent {
                actor,
                verb: Name::new(verb).unwrap(),
                target: target.map(Target::Node),
                parameters,
                sequence: *sequence,
                basis: Version {
                    lineage,
                    zone: Id::new(lineage, 0).unwrap(),
                    epoch: EPOCH,
                    sequence: planned,
                }
                .to_value(),
                // Lockstep world time starts at 0: an expiry far ahead, the same in every run.
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            };
            let (reply, rx) = channel();
            self.world
                .events
                .send(answers::Event::ArrivalAt {
                    tick: self.tick + self.ahead,
                    bytes: encode(&i.to_value()).unwrap(),
                    reply,
                })
                .unwrap();
            rx
        }

        fn soul(
            &mut self,
            soul: Id,
            verb: &str,
            target: Option<Id>,
            p: BTreeMap<u64, Value>,
        ) -> Receiver<Vec<u8>> {
            self.send((Actor::Soul(soul), soul), verb, target, p, 0)
        }

        fn walk(&mut self, soul: Id, at: Vec3) -> Receiver<Vec<u8>> {
            let g = self.built.ground;
            self.soul(
                soul,
                "eden:walk",
                Some(g),
                BTreeMap::from([(1, Value::Array(vec![int(at.x), int(0), int(at.z)]))]),
            )
        }

        /// A loaded carrier's walk (#5373): it names its crew ([`worldd::engine::CREW_WALK`]) and leads the whole
        /// crew, the world keeping each other carrier in its place.
        fn crew_walk(&mut self, soul: Id, at: Vec3, crew: Id) -> Receiver<Vec<u8>> {
            let g = self.built.ground;
            self.soul(
                soul,
                "eden:walk",
                Some(g),
                BTreeMap::from([
                    (1, Value::Array(vec![int(at.x), int(0), int(at.z)])),
                    (worldd::engine::CREW_WALK, crew.to_value()),
                ]),
            )
        }

        /// Runs ticks until each of `rxs` has its final answer, in order.
        fn answers(&mut self, rxs: Vec<Receiver<Vec<u8>>>) -> Vec<Got> {
            let mut got: Vec<Option<Got>> = rxs.iter().map(|_| None).collect();
            let mut ran = 0;
            while got.iter().any(Option::is_none) {
                assert!(ran < MOST_TICKS, "no answer in {ran} ticks: {got:?}");
                self.tick += 10;
                ran += 10;
                let (done, rx) = channel();
                self.world
                    .events
                    .send(answers::Event::RunTo {
                        tick: self.tick,
                        done,
                    })
                    .unwrap();
                rx.recv().unwrap();
                for (rx, g) in rxs.iter().zip(got.iter_mut()) {
                    for frame in rx.try_iter() {
                        if answers::progress_of(&frame).is_none() {
                            *g = Some(read(&frame));
                        }
                    }
                }
            }
            got.into_iter().map(Option::unwrap).collect()
        }

        fn one(&mut self, rx: Receiver<Vec<u8>>) -> Got {
            self.answers(vec![rx]).pop().unwrap()
        }

        fn body_of(&self, soul: Id) -> Id {
            let r = self.replay();
            let t = r.tree();
            t.links_at(soul)
                .iter()
                .filter(|e| t.ty(e).as_str() == "souls:body-of")
                .find_map(|e| Some(t.link(e.link)?.1[0]))
                .expect("a body")
        }

        /// Where `id` is in the open ground's frame.
        fn at(&self, id: Id) -> Vec3 {
            let r = self.replay();
            let t = r.tree();
            sim::ground::scene::xform_to(
                t,
                t.handle(id).unwrap(),
                t.handle(self.built.ground).unwrap(),
            )
            .unwrap()
            .pos
        }

        /// The node of a kind starting `prefix` the entries numbered `entries` created.
        fn created(&self, entries: &[u64], prefix: &str) -> Id {
            for rec in self.records() {
                if recorder::is_input(&rec) {
                    continue;
                }
                for e in Part::read(&rec).unwrap().effects {
                    if !entries.contains(&e.envelope.sequence) {
                        continue;
                    }
                    if let EffectBody::Changes(cs) = e.body {
                        for c in cs {
                            if let Change::Create { node, kind, .. } = c.change
                                && kind.as_str().starts_with(prefix)
                            {
                                return node;
                            }
                        }
                    }
                }
            }
            panic!("no {prefix} created by {entries:?}")
        }

        fn bytes(self) -> Vec<u8> {
            let b = self.store.0.lock().unwrap().bytes.clone();
            self.world.stop();
            b
        }
    }

    /// The activity kind named `plain_name` as the world pins it, as an intent names it.
    fn built_activity(built: &Built, plain_name: &str) -> Value {
        let a = built
            .activities
            .iter()
            .find(|a| plain(a.name.as_str()) == plain_name)
            .unwrap_or_else(|| panic!("the world pins {plain_name}"));
        let hex = a.name.as_str().split_once('@').unwrap().1;
        Value::Array(vec![
            Value::Text(Name::new(plain_name).unwrap()),
            Value::Bytes(from_hex(hex).unwrap()),
        ])
    }

    /// One run: three Souls join; two take frame A off the yard's stand as a crew, carry it to the bay and seat it in
    /// `upright_a` (a crew's seating, checked with the bodies); the third takes a beam in its hand and sets it down (a
    /// set-down); the world's creator places an upright on the open ground (an edit). The log's bytes.
    fn run(facts: &str, entries: &[(String, Json)], slots: &BTreeMap<String, u64>) -> Vec<u8> {
        let creator = Id::new(Scope([0x5c; 16]), 1).unwrap();
        let mut w = Lock::start(facts, entries, creator);
        let im = import_eden::load(facts).unwrap();
        let (bay, fa, b3) = (
            im.nodes["site-bay"],
            im.nodes["yard-frame-1"],
            im.nodes["yard-beam-3"],
        );
        let g = w.built.ground;
        let souls: Vec<Id> = (1..=3)
            .map(|k| Id::new(Scope([0x5d; 16]), k).unwrap())
            .collect();
        let joins = souls
            .iter()
            .map(|s| w.soul(*s, answers::JOIN, None, BTreeMap::new()))
            .collect();
        for got in w.answers(joins) {
            assert_eq!(got.kind, 1, "joined: {got:?}");
        }
        let v3 = |x, z| Vec3::new(x, 0, z);
        // A standing frame's carriers stand beside its edges, 0.98 m either side of its middle along x, each within
        // reach of its hold (#5067; `frame_ends` in tests/edit_served.rs).
        let ends = |at: Vec3| (v3(at.x + 980_000, at.z), v3(at.x - 980_000, at.z));
        // The crew to frame A's ends, the third Soul beside beam 3.
        let at_a = w.at(fa);
        let (p, q) = ends(at_a);
        let beam = w.at(b3);
        let walks = vec![
            w.walk(souls[0], p),
            w.walk(souls[1], q),
            w.walk(souls[2], v3(beam.x + 700_000, beam.z)),
        ];
        for got in w.answers(walks) {
            assert_eq!(got.kind, 1, "walked: {got:?}");
        }
        let carry = built_activity(&w.built, "mars:carry_activity");
        let second = w.body_of(souls[1]);
        let rx = w.soul(
            souls[0],
            "activity:offer",
            Some(g),
            BTreeMap::from([
                (1, carry),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![second.to_value()])),
            ]),
        );
        let got = w.one(rx);
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let crew = w.created(&got.entries, "mars:carry_activity@");
        let rx = w.soul(souls[1], "activity:accept", Some(crew), BTreeMap::new());
        let got = w.one(rx);
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        let take = w.soul(
            souls[0],
            "part:take",
            Some(crew),
            BTreeMap::from([(1, fa.to_value())]),
        );
        let hand = w.soul(souls[2], "mars:take", Some(b3), BTreeMap::new());
        for got in w.answers(vec![take, hand]) {
            assert_eq!(got.kind, 1, "taken: {got:?}");
        }
        // The crew carries frame A 2 m south first, clear of the stand and of beam 3 (#5067: they stand beside its
        // edges, in file along x, so straight east from the stand the load meets it). Its front leads it (#5373: a
        // loaded carrier's walk names its crew, and the world keeps the back in its place).
        let (p, _) = ends(v3(at_a.x, at_a.z - 2_000_000));
        let walks = vec![w.crew_walk(souls[0], p, crew)];
        for got in w.answers(walks) {
            assert_eq!(got.kind, 1, "carried clear: {got:?}");
        }
        // The crew to the slot; the beam set down; the creator's upright on the open ground.
        let ua = {
            let r = w.replay();
            let t = r.tree();
            sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
                .unwrap()
                .into_iter()
                .find(|(n, _)| *n == slots["upright_a"])
                .unwrap()
                .1
        };
        let (p, _) = ends(ua);
        let upright = w
            .built
            .rules
            .kinds
            .keys()
            .find(|k| k.starts_with("mars:rack_upright@"))
            .unwrap()
            .clone();
        let place = |x: i64| Op::Place {
            name: 1,
            kind: Name::new(&upright).unwrap(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: v3(x, -30_000_000),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let planned = w.replay().version();
        // Body-reading jobs in consecutive ticks (the set-down, then two edits): each reads its own tick's bodies.
        let mut rxs = vec![
            w.crew_walk(souls[0], p, crew),
            w.soul(
                souls[2],
                "hands:set-down",
                Some(b3),
                BTreeMap::from([(1, Value::Text(Name::new("place:here").unwrap()))]),
            ),
        ];
        for (k, x) in [50_000_000, 54_000_000].into_iter().enumerate() {
            w.ahead = 2 + k as i64;
            rxs.push(w.send(
                (Actor::Creator(creator), creator),
                VERB,
                None,
                parameters(&[place(x)]),
                planned,
            ));
        }
        w.ahead = 1;
        let got = w.answers(rxs);
        println!("S10c: walks, set-down, edits: {got:?}");
        for g in &got {
            assert_eq!(g.kind, 1, "done: {g:?}");
        }
        let rx = w.soul(
            souls[0],
            "part:put",
            Some(crew),
            BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots["upright_a"]))]),
        );
        let got = w.one(rx);
        println!("S10c: seated: {got:?}");
        assert_eq!(got.kind, 1, "seated: {got:?}");
        w.bytes()
    }

    #[test]
    fn s10c_a_lockstep_edit_set_down_and_seating_with_bodies_log_the_same_bytes_twice() {
        let (facts, entries, slots) = yard();
        let a = run(&facts, &entries, &slots);
        let b = run(&facts, &entries, &slots);
        println!("S10c: logs of {} and {} bytes", a.len(), b.len());
        assert_eq!(sha256(&a), sha256(&b), "the same inputs write the same log");
    }

    /// The place classes file of one of #8788's worlds, by its creator.
    #[cfg(debug_assertions)]
    fn judged_file(creator: Id) -> std::path::PathBuf {
        let (pid, n) = (std::process::id(), creator.counter());
        std::env::temp_dir().join(format!("i8788-{pid}-{n}.json"))
    }

    /// #8788's world: the lockstep yard with the place classes served (a fact that judges no class: what is tested is
    /// when it is answered), `judged` called on the edit checker's thread before each answer.
    #[cfg(debug_assertions)]
    fn judging(creator: Id, judged: impl Fn() + Send + 'static) -> Lock {
        let (facts, entries, _) = yard();
        Lock::start_with(&facts, &entries, creator, |cfg| {
            cfg.place_classes = Some(worldd::place_classes::Served {
                fact: worldd::place_classes::PlaceClasses::default(),
                path: judged_file(creator),
                kinds: Vec::new(),
                dirty: false,
            });
            cfg.test_places_judged(judged);
        })
    }

    /// The creator's place of an upright on the yard's open ground, `x` µm along it.
    #[cfg(debug_assertions)]
    fn place_upright(w: &mut Lock, creator: Id, x: i64) -> Receiver<Vec<u8>> {
        let (g, planned) = (w.built.ground, w.replay().version());
        let kinds = &w.built.rules.kinds;
        let upright = kinds.keys().find(|k| k.starts_with("mars:rack_upright@"));
        let op = Op::Place {
            name: 1,
            kind: Name::new(upright.unwrap()).unwrap(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: Vec3::new(x, 0, -30_000_000),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let who = (Actor::Creator(creator), creator);
        w.send(who, VERB, None, parameters(&[op]), planned)
    }

    /// #8788: a lockstep clock waits for the place classes judged again after an edit, as for every job off it. The
    /// checker is held between judging and answering: the clock does not report its ticks run until it is let go.
    /// Before, the job was not counted: the ticks ran with the answer out, which was then taken at whatever tick the
    /// threads' speed gave, a different one in each run.
    #[test]
    #[cfg(debug_assertions)]
    fn i8788_a_lockstep_tick_waits_for_the_place_classes_judged_again() {
        let long = std::time::Duration::from_secs(120);
        let creator = Id::new(Scope([0x5c; 16]), 8788).unwrap();
        let (held, judged) = channel();
        let (go, release) = channel::<()>();
        let mut w = judging(creator, move || {
            let _ = held.send(());
            let _ = release.recv();
        });
        let edit = place_upright(&mut w, creator, 50_000_000);
        let (done, ran) = channel();
        w.tick += 20;
        let run = answers::Event::RunTo { tick: w.tick, done };
        w.world.events.send(run).unwrap();
        judged.recv_timeout(long).expect("the edit's places judged");
        let early = ran.recv_timeout(std::time::Duration::from_secs(1)).is_ok();
        // Let go, now and for good.
        drop(go);
        assert!(!early, "the ticks ran with the judging still out");
        ran.recv_timeout(long)
            .expect("the ticks run once it is back");
        assert_eq!(read(&edit.recv_timeout(long).unwrap()).kind, 1);
        w.bytes();
        let _ = std::fs::remove_file(judged_file(creator));
    }

    /// #8788: a checker's thread that panics with a job counted does not hold a lockstep clock for ever: what it had
    /// is written off, the ticks run, and the next edit is refused by name.
    #[test]
    #[cfg(debug_assertions)]
    fn i8788_a_checker_that_ends_with_a_job_holds_no_lockstep_tick() {
        let long = std::time::Duration::from_secs(120);
        let creator = Id::new(Scope([0x5c; 16]), 8789).unwrap();
        let mut w = judging(creator, || panic!("a test's panic in the edit checker"));
        let first = place_upright(&mut w, creator, 50_000_000);
        let run = |w: &mut Lock| {
            let (done, ran) = channel();
            w.tick += 20;
            let run = answers::Event::RunTo { tick: w.tick, done };
            w.world.events.send(run).unwrap();
            ran.recv_timeout(long).expect("the ticks run");
        };
        run(&mut w);
        assert_eq!(read(&first.recv_timeout(long).unwrap()).kind, 1);
        let next = place_upright(&mut w, creator, 54_000_000);
        run(&mut w);
        let got = read(&next.recv_timeout(long).unwrap());
        assert_eq!((got.kind, got.reason.as_str()), (2, "edit.no-checker"));
        w.bytes();
        let _ = std::fs::remove_file(judged_file(creator));
    }

    /// N2's test world built as `serve` builds it, with its building's floor and that floor's door end: the shape of
    /// the hello-hamlet world whose saved state bricked on restart (a body logged on the cottage's floor 0.77 m past
    /// the floor's door end, mid-crossing, so every restart refused every move).
    fn door_world() -> (Town, Town, Id, Vec<PlaceAt>, Id, Vec3, Id) {
        let facts = testworld::generate(1, 0).unwrap();
        let imported = import_eden::load(&facts.text).unwrap();
        let floor = imported.nodes["building/floor-1"];
        let built = build(&facts.text, &[]).unwrap();
        let initial = Replica::start(built.header.stored()).unwrap();
        let (mut town, planner) = recovered_towns(
            &built,
            &initial,
            std::slice::from_ref(&built.part),
            &[],
            &[],
        )
        .unwrap();
        let (places, ..) = worldd::places::register(&mut town, &[]);
        let (link, door) = town
            .buildings
            .iter()
            .flat_map(|b| b.links.iter())
            .find_map(|l| {
                let e = l.ends.iter().flatten().find(|e| e.floor == floor)?;
                Some((l.id, e.middle()))
            })
            .expect("the building's floor has a door");
        let ground = built.ground;
        (town, planner, floor, places, link, door, ground)
    }

    /// A point 765 mm past the floor's door end (the saved row's offset), straight out of the floor: of the four ways
    /// along the axes, the one farthest from any point the floor holds.
    fn past_door(town: &Town, floor: Id, door: Vec3) -> Vec3 {
        let surface = &town
            .surfaces_for(replica::kinds::sizes::Size::Standard)
            .unwrap()[&floor];
        let off = |p: &Vec3| {
            let (_, n) = sim::ground::exits::nearest(surface.pieces(), *p).unwrap();
            (i128::from(n.x - p.x)).pow(2) + (i128::from(n.z - p.z)).pow(2)
        };
        let p = [(765_000, 0), (-765_000, 0), (0, 765_000), (0, -765_000)]
            .into_iter()
            .map(|(dx, dz)| Vec3::new(door.x + dx, door.y, door.z + dz))
            .max_by_key(off)
            .unwrap();
        let here = Frame {
            node: floor,
            slot: None,
        };
        let probe = Id::new(Scope([7; 16]), 99).unwrap();
        assert!(
            surface
                .place(probe, here, p, replica::pose::Quat::IDENTITY)
                .is_err_and(|r| r.name == "off-surface"),
            "a point past the door end, off the floor"
        );
        p
    }

    fn standing(node: Id, at: Vec3) -> replica::pose::Pose {
        replica::pose::Pose {
            frame: Frame { node, slot: None },
            position: at,
            orientation: replica::pose::Quat::IDENTITY,
            support: replica::pose::Support::Surface {
                surface: node,
                height: 0,
            },
        }
    }

    /// The minimised fixture of the bricked world's saved state: two bodies logged standing, one on the floor past its
    /// door end (off its surface), one on the open ground, and a third with no recorded build. The restart starts the
    /// first two (the first resumed by E11d's rule, the second where it stood) and leaves the third out by name: one
    /// bad row never stops the others.
    #[test]
    fn a_body_logged_off_its_ground_is_restored_and_never_stops_the_others() {
        use replica::kinds::sizes::Build;
        let (town, planner, floor, places, _, door, ground) = door_world();
        let past = past_door(&town, floor, door);
        let off = Id::new(Scope([7; 16]), 1).unwrap();
        let fine = Id::new(Scope([7; 16]), 2).unwrap();
        let unknown = Id::new(Scope([7; 16]), 3).unwrap();
        let gone = Id::new(Scope([7; 16]), 4).unwrap();
        let on_ground = Vec3::new(-40_000_000, 0, 30_000_000);
        let no_floor = Id::new(Scope([7; 16]), 77).unwrap();
        let placed: Placed = BTreeMap::from([
            (off, (standing(floor, past), None)),
            (fine, (standing(ground, on_ground), None)),
            (unknown, (standing(ground, on_ground), None)),
            (gone, (standing(no_floor, past), None)),
        ]);
        let builds = BTreeMap::from([
            (off, Build::STANDARD),
            (fine, Build::STANDARD),
            (gone, Build::STANDARD),
        ]);
        let entry = Vec3::new(-38_000_000, 0, 30_000_000);
        let mut b = bodies(
            town,
            planner,
            ground,
            entry,
            &placed,
            places,
            Vec::new(),
            &builds,
        )
        .expect("the bodies start");
        // A body whose floor is gone stands at the world's entry, named, and an entry on it says so.
        let (enode, eat) = b.pose(gone).expect("a body whose floor is gone stands");
        assert_eq!(enode, ground, "on the ground");
        let ground_surface = &b
            .town
            .surfaces_for(replica::kinds::sizes::Size::Standard)
            .unwrap()[&ground];
        let probe = Id::new(Scope([7; 16]), 98).unwrap();
        assert!(
            ground_surface
                .place(
                    probe,
                    Frame {
                        node: ground,
                        slot: None
                    },
                    eat,
                    replica::pose::Quat::IDENTITY
                )
                .is_ok(),
            "at a point it may stand on: {eat:?}"
        );
        assert!(
            b.resumed.contains(&(gone, "resume-entry")),
            "{:?}",
            b.resumed
        );
        b.begin(0);
        b.step(50_000);
        let said: Vec<_> = b
            .wind_log
            .iter()
            .filter(|e| e.envelope.node == gone)
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == worldd::unstick::RESTARTED)
            .collect();
        assert_eq!(said.len(), 1, "one entry on the body: {said:?}");
        let (node, _) = b.pose(off).expect("the body logged off its floor started");
        assert_eq!(node, floor, "on its own floor's frame");
        // E11d's resume: carried on to the floor's nearest legal point (a way out through the door), never refused.
        assert!(
            b.runner.controller.carried(off) || b.resumed.iter().any(|(i, _)| *i == off),
            "resumed by rule: {:?}",
            b.resumed
        );
        let (gnode, gat) = b.pose(fine).expect("the other body started");
        assert_eq!((gnode, gat.x, gat.z), (ground, on_ground.x, on_ground.z));
        assert!(
            b.pose(unknown).is_none(),
            "a body that cannot be placed is left out"
        );
    }

    /// The write path: a body carried across a link is written while it is carried with the link and how far along it
    /// (FOR-FABLE 8), but its checkpoint keeps where it last stood (its pose then follows the line past its floor's
    /// edge), so a kill mid-crossing restarts it there.
    #[test]
    fn a_body_crossing_a_link_is_logged_where_it_last_stood() {
        use replica::kinds::sizes::Build;
        let (town, planner, floor, places, link, door, ground) = door_world();
        let surface = &town
            .surfaces_for(replica::kinds::sizes::Size::Standard)
            .unwrap()[&floor];
        let body = Id::new(Scope([7; 16]), 1).unwrap();
        let (_, inside) = sim::ground::exits::nearest(surface.pieces(), door).unwrap();
        let recorded = surface
            .place_built(
                body,
                Frame {
                    node: floor,
                    slot: None,
                },
                inside,
                replica::pose::Quat::IDENTITY,
                Build::STANDARD,
            )
            .unwrap()
            .pose;
        let placed: Placed = BTreeMap::from([(body, (recorded, None))]);
        let builds = BTreeMap::from([(body, Build::STANDARD)]);
        let mut b = bodies(
            town,
            planner,
            ground,
            Vec3::ZERO,
            &placed,
            places,
            Vec::new(),
            &builds,
        )
        .unwrap();
        assert!(b.moved().is_empty());
        // Out through the door and on past its end, at 1 m/s: half a second in, it is still crossing.
        let past = past_door(&b.town, floor, door);
        let far = Vec3::new(past.x * 2 - door.x, past.y, past.z * 2 - door.z);
        b.runner
            .controller
            .carry(
                body,
                sim::controller::Track {
                    link: Some(link),
                    line: vec![door, past, far],
                    speed: 1_000_000,
                    to: ground,
                    arrive: None,
                    hold: false,
                },
            )
            .unwrap();
        b.begin(0);
        for n in 1..=10 {
            b.step(n * 50_000);
        }
        let now = b.runner.controller.body(body).unwrap().pose;
        assert_ne!(
            now.position, recorded.position,
            "the body moved along the carry"
        );
        assert!(b.runner.controller.carried(body), "still crossing");
        // FOR-FABLE 8: its row mid-crossing is its place on the link, naming the link and how far along it.
        let rows = b.moved();
        assert_eq!(rows.len(), 1, "one row mid-crossing: {rows:?}");
        assert_eq!(
            (rows[0].0, rows[0].1),
            (body, now),
            "where it is on the link"
        );
        let (on, along) = rows[0].3.expect("the link it is on");
        assert_eq!(on, link, "the link it crosses");
        assert!(along > 0 && along < 1_000_000, "part way along: {along}");
        let written = worldd::bodies::row_on(body, &now, (on, along));
        assert_eq!(
            worldd::bodies::read_link(&written),
            Some((on, along)),
            "read back"
        );
        assert_eq!(
            b.placed()[&body].0,
            recorded,
            "the checkpoint keeps where it last stood"
        );
    }
}

#[cfg(test)]
mod arrival_tests {
    use super::*;

    const FACTS: &str = r#"{"places": [
        {"id": "e_1.area", "name": "place-region-campus-quad",
         "polygon": [[-29000, -109000], [5000, -109000], [5000, -85000], [-29000, -85000]]},
        {"id": "e_2.footpath", "name": "a-path", "line": [[0, 0], [10000, 4000]]},
        {"id": "e_3.area", "name": "bare"}
    ]}"#;

    /// A world names its arrival place by name or id; Souls arrive at the middle of its outline (Eden's campus quad:
    /// its fountain), or of its line; a place the facts lack, or one with no outline, is refused by name; a world that
    /// names none keeps its entry.
    #[test]
    fn an_arrival_place_is_the_middle_of_its_outline() {
        let facts = json::parse(FACTS).unwrap();
        assert_eq!(
            arrival_of(&facts, "place-region-campus-quad"),
            Ok((-12_000, -97_000))
        );
        assert_eq!(arrival_of(&facts, "e_1.area"), Ok((-12_000, -97_000)));
        assert_eq!(arrival_of(&facts, "a-path"), Ok((5_000, 2_000)));
        assert!(
            arrival_of(&facts, "nowhere")
                .unwrap_err()
                .starts_with("arrival-unknown")
        );
        assert!(
            arrival_of(&facts, "bare")
                .unwrap_err()
                .starts_with("arrival-unknown")
        );
        let named = json::parse(r#"{"arrival": "a-path"}"#).unwrap();
        assert_eq!(arrival(&named, FACTS), Ok(Some((5_000, 2_000))));
        let none = json::parse(r#"{"entry": [1, 2]}"#).unwrap();
        assert_eq!(arrival(&none, FACTS), Ok(None));
    }
}
