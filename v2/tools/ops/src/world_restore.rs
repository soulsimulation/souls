//! `ops world-restore <instance> --to <folder>` (#6590): a placed world's folder, the one `worldd serve` runs, rebuilt
//! from the bucket alone. Runbook: `v2/docs/runbook/restore.md` ("The one command"); the operator's wrapper is
//! `v2/tools/ops/world-restore.sh`.
//!
//! ```text
//! ops world-restore <instance> --to <new folder> [--from <support folder>] [--store <store>] [--generation <label>]
//! ```
//!
//! 1. **Fetch,** as O12's restore does ([`shipping::fetch`]): the directory record, the checkpoint pointer, one
//!    checkpoint and the pieces after it, each piece's CRC checked and a gap refused. The store is `--store`, else
//!    `$WORLDD_STORE`, else `$DIRECTORY_STORE_URL` (as `worldd serve` reads it), under the world's store generation
//!    (`--generation`, else the support folder's `generation` file, else the label the world's own stores last
//!    shipped, #6752, read first from where step 4 reads them). Every call is a read: the store is wrapped so a
//!    write is refused (`restore-read-only`), and a read-only key is enough.
//! 2. **Check** the checkpoint as a served world's start reads it ([`worldd::answers::restore`]): its CRC, every record
//!    against the hash that names it, its seed; its world and record must be the pointer's, and it must name its place
//!    in the log (K4b), at or before its record: the log's durable place when it was sealed, which may trail the
//!    record it holds (#7041). One that does not is refused, never passed over.
//! 3. **Write the folder** in the shape the compactor leaves (`sim::log` rules 8 and 9): `checkpoints/ckpt-<record>`,
//!    and `log` with the log's header, a hole up to the place it is kept from, then the records from there to the
//!    last one shipped, each encoded by the log's own record encoder, so they sit at the offsets the lost log had;
//!    `log.cut` names that place and its note, the archive's part number there (`worldd`'s compactor, rule 5). The log
//!    is read back by the log's own reader before the tool says it is done. Where it is kept from is where the
//!    compactor would have kept it: a fork's from the checkpoint's place (its archive numbers by record and fills what
//!    it lacks from the pieces); any other world's from the part its archive's closed objects reach in the store (read
//!    as its archiver opens it), or the checkpoint if that is earlier, so the archive resumes with no gap; an archive
//!    that reaches past the pieces' last part is refused (`restore-archive-ahead`), never numbered over. That reads
//!    the pieces from record 0, the one read beyond O12's: the place of every record is worked out as the writer made
//!    it, and the checkpoint's must come out exactly. A world with no checkpoint shipped gets its whole log from
//!    record 0, written by the log's own writer, with no cut.
//! 4. **`header`** from the pieces (every piece names the same T6 header bytes, or the restore is refused), and the
//!    world's own stores (its words, `tokens`, `tokens.souls`, the gateway's `uploads/`, `generation`) by O20's restore
//!    ([`backup::restore_world`]) from `$SOULS_BACKUP_URL`'s bucket when it is set, else the world's store, with the
//!    key `$SOULS_BACKUP_KEY_FILE` names.
//! 5. **The support files** the release's bundle gives (a seed of the same facts for an imported world, `worldd fork`
//!    of the template at the world's pinned build for a created one), copied from `--from` when it is given:
//!    [`SUPPORT`]. Its `world.json` must name this instance. The world's own `facts.json` and `world.json` are among
//!    its stores (#7797), shipped when it is placed or reseeded: step 4 brings them back, and the support folder's are
//!    used only when the bucket holds none, so an imported world needs nothing from the lost machine.
//!
//! It claims nothing. **Who claims is decided by how the folder is started:** `worldd serve` with no store runs a drill
//! copy that claims and ships nothing; with the store it takes the next epoch as any restart does
//! ([`shipping::take_over`]), and the store then refuses the old writer (`claim-taken`). The folder must not exist or
//! be empty: a restore never writes over a world.
//!
//! Prints the fetch's lines, then `world-restore: <instance> records <first> to <end>, checkpoint <record|none>,
//! <n> stores, header <hash>, build <the build the directory pins>`.

use std::io::{Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use archive::{R, refuse};
use directoryd::directory::store::{Object, Store, When};
use replica::encode::{Name, to_hex};
use sim::log::{At, FileStore, Log};
use supervisor::bucket::{Bucket, Generation, Under};
use worldd::shipping::{self, Piece};

use crate::world::err;

/// The epoch of a served world's log (`worldd serve` opens every log at it).
const EPOCH: u64 = 1;

/// What the release's bundle gives a placed world's folder (a seed's or a fork's), copied from `--from`. Everything else
/// in a folder is the bucket's, rebuilt by the world at its start, or allowed to be lost (`restore.md`).
pub const SUPPORT: [&str; 13] = [
    "world.json",
    "facts.json",
    "facts.courses",
    "header.kinds",
    // A fork's kept kinds text (#7715): the pinned revisions a later build makes otherwise are served from it.
    "world.kinds",
    "boot",
    "bodies.json",
    "births.json",
    "entry.json",
    "moves.json",
    "stock.json",
    "library",
    "entries",
];

/// Folders of support beside [`SUPPORT`]'s, copied whole.
const SUPPORT_DIRS: [&str; 1] = ["hatches"];

/// The store, read only: a restore writes nothing to the bucket (`ops stores-restore` too).
pub(crate) struct ReadOnly<S>(pub(crate) S);

impl<S: Store> Store for ReadOnly<S> {
    fn get(&self, key: &str) -> R<Option<Object>> {
        self.0.get(key)
    }

    fn put(&self, key: &str, _: &[u8], _: When) -> R<String> {
        refuse("restore-read-only", format!("a write to {key}"))
    }

    fn list(&self, prefix: &str) -> R<Vec<String>> {
        self.0.list(prefix)
    }

    fn delete(&self, key: &str) -> R<()> {
        refuse("restore-read-only", format!("a delete of {key}"))
    }
}

fn io<T>(path: &Path, r: std::io::Result<T>) -> R<T> {
    r.or_else(|e| refuse("io", format!("{}: {e}", path.display())))
}

fn say(line: &str) {
    println!("{line}");
}

const USAGE: &str = "ops world-restore <instance> --to <new folder> [--from <support folder>] [--store <store>] \
                     [--generation <label>]";

/// `ops world-restore ...`. A refusal after the folder is begun takes away what it wrote (the folder was empty or
/// absent), so the restore can be run again.
pub fn run(args: &[String]) -> R<()> {
    let to = args
        .iter()
        .position(|a| a == "--to")
        .and_then(|k| args.get(k + 1))
        .map(PathBuf::from);
    // Only a folder that was absent or empty is ever cleaned: a world's folder is never touched.
    let blank = to.as_ref().map(|t| match std::fs::read_dir(t) {
        Ok(mut d) => d.next().is_none().then_some(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Some(false),
        Err(_) => None,
    });
    let out = restore(args);
    if out.is_err()
        && let (Some(to), Some(Some(existed))) = (&to, blank)
    {
        if existed {
            for e in std::fs::read_dir(to).into_iter().flatten().flatten() {
                let p = e.path();
                let _ = std::fs::remove_dir_all(&p).or_else(|_| std::fs::remove_file(&p));
            }
        } else {
            let _ = std::fs::remove_dir_all(to);
        }
    }
    out
}

fn restore(args: &[String]) -> R<()> {
    let arg = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|k| args.get(k + 1))
            .cloned()
    };
    let (Some(instance), Some(to)) = (args.first(), arg("--to")) else {
        return refuse("usage", USAGE);
    };
    let world = supervisor::World::parse(instance).map_err(|e| err("usage", &e))?;
    let to = PathBuf::from(to);
    let from = arg("--from").map(PathBuf::from);
    let env = |k: &str| std::env::var(k).ok().filter(|v| !v.trim().is_empty());
    let Some(spec) = arg("--store")
        .or_else(|| env("WORLDD_STORE"))
        .or_else(|| env("DIRECTORY_STORE_URL"))
    else {
        return refuse(
            "usage",
            format!("{USAGE}: no store (--store, $WORLDD_STORE or $DIRECTORY_STORE_URL)"),
        );
    };
    let generation = match (arg("--generation"), &from) {
        (Some(g), _) => Some(g),
        (None, Some(f)) => supervisor::generation(f).map_err(|e| err("generation-bad", &e))?,
        (None, None) => None,
    };
    if std::fs::read_dir(&to).is_ok_and(|mut d| d.next().is_some()) {
        return refuse(
            "restore-folder-not-empty",
            format!("{}: a restore never writes over a world", to.display()),
        );
    }
    // #6752: else the label the world's stores last shipped. Its copy is keyed outside every generation, so it is read
    // before the world's objects, from the backup's bucket or the world's store as the other stores are (step 4).
    let generation = match generation {
        Some(g) => Some(g),
        None => {
            io(&to, std::fs::create_dir_all(&to))?;
            let lineage = to_hex(&world.lineage);
            let got = match Bucket::from_env().transpose()?.map(Bucket::for_world) {
                Some(b) => backup::restore_world_store(&ReadOnly(b), &lineage, &to, "generation")?,
                None => backup::restore_world_store(
                    &ReadOnly(Bucket::from_spec(&spec)?.for_world()),
                    &lineage,
                    &to,
                    "generation",
                )?,
            };
            let label = got
                .map(|_| supervisor::generation(&to).map_err(|e| err("generation-bad", &e)))
                .transpose()?
                .flatten();
            if let Some(g) = &label {
                say(&format!(
                    "generation: {g}, as the world's stores last shipped it"
                ));
            }
            label
        }
    };
    // #7797: the world's own `world.json` and `facts.json` are among its stores; the support folder's are used only
    // when the bucket holds none. Whether it is a fork is read from the support's `world.json`, else the world's own.
    let fork = match &from {
        Some(f) if f.join("world.json").is_file() => support_world(f, instance)?,
        _ => {
            io(&to, std::fs::create_dir_all(&to))?;
            let lineage = to_hex(&world.lineage);
            let got = match Bucket::from_env().transpose()?.map(Bucket::for_world) {
                Some(b) => backup::restore_world_store(&ReadOnly(b), &lineage, &to, "world-json")?,
                None => backup::restore_world_store(
                    &ReadOnly(Bucket::from_spec(&spec)?.for_world()),
                    &lineage,
                    &to,
                    "world-json",
                )?,
            };
            got.is_some() && support_world(&to, instance)?
        }
    };
    let store = ReadOnly(Generation::new(
        Bucket::from_spec(&spec)?.for_world(),
        world,
        generation.as_deref(),
    ));
    let f = shipping::fetch(&store, &world.lineage, world.zone)?;
    for line in &f.log {
        say(line);
    }
    let header = header_of(&f.pieces)?;
    let end = f
        .pieces
        .last()
        .map_or(0, |p| p.first + p.records.len() as u64);
    io(&to, std::fs::create_dir_all(&to))?;
    let first = rebuild_log(
        &to,
        &world,
        f.checkpoint.as_ref().map(|(r, b)| (*r, b.as_slice())),
        fork,
        &f.pieces,
        |at| Ok(shipping::piece_at(&store, &f.record, at)?.map(|p| p.1)),
        |kind| archived(&store, instance, &world, &header, kind),
    )?;
    io(&to, std::fs::write(to.join("header"), &header))?;
    // O20: the world's own stores, keyed by its lineage, from the backup's bucket (read only too).
    let lineage = to_hex(&world.lineage);
    let restored = match Bucket::from_env().transpose()?.map(Bucket::for_world) {
        Some(b) => backup::restore_world(&ReadOnly(b), &lineage, &to)?,
        None => backup::restore_world(&store, &lineage, &to)?,
    };
    // The label the log was fetched under, written after the world's stores: a shipped label never overrides it.
    if let Some(g) = &generation {
        io(
            &to,
            std::fs::write(to.join(supervisor::GENERATION_FILE), format!("{g}\n")),
        )?;
    }
    for r in &restored {
        say(&format!(
            "store {}: {} files, {} bytes",
            r.name, r.files, r.bytes
        ));
    }
    if let Some(f) = &from {
        copy_support(f, &to)?;
    } else {
        say(
            "support: none copied (no --from): the folder has the world's own world.json and facts.json when its stores \
             shipped them; the rest is a seed of those facts on its build (or a fork of its template)",
        );
    }
    let hash = replica::effects::Header::read(&header)?.hash().to_bytes();
    say(&format!(
        "world-restore: {instance} records {first} to {end}, checkpoint {}, {} stores, header {}, build {}",
        f.checkpoint
            .as_ref()
            .map_or_else(|| "none".to_owned(), |(r, _)| r.to_string()),
        restored.len(),
        to_hex(&hash),
        to_hex(&f.record.build)
    ));
    Ok(())
}

/// The folder's `checkpoints/` and `log` from the shipped checkpoint (`record` and its bytes) and the pieces through
/// their end (`pieces` as fetched, `piece(at)` a piece starting at `at` read from the store); the record the log starts at.
/// The log is kept from the checkpoint's place, which is at or before its record (`sim::checkpoint` rule 7: the log's
/// durable place when it was sealed), or from earlier as [`kept_log`] says: for a world that is not a fork, from the
/// part `reach(kind)` gives, its archive's closed objects' reach for the checkpoint's root kind, if that is earlier
/// (#6761). A world with no checkpoint is kept from record 0.
fn rebuild_log(
    to: &Path,
    world: &supervisor::World,
    checkpoint: Option<(u64, &[u8])>,
    fork: bool,
    pieces: &[Piece],
    piece: impl FnMut(u64) -> R<Option<Piece>>,
    reach: impl FnOnce(Name) -> R<u64>,
) -> R<u64> {
    let end = pieces
        .last()
        .map_or(0, |p| p.first + p.records.len() as u64);
    Ok(match checkpoint {
        // A fork's archive numbers by record and fills what it lacks from the pieces: the log from the checkpoint's
        // place.
        Some((record, bytes)) if fork => {
            let (place, _) = checked_checkpoint(to, world, record, bytes)?;
            write_cut_log(
                &to.join("log"),
                place,
                0,
                &records_from(pieces, place.record, end)?,
            )?;
            place.record
        }
        // Any other world's archive resumes at its last closed object's end and numbers parts from the cut's note: the
        // log is kept from that part's record (or the checkpoint's place, if earlier), as the compactor keeps it. At
        // its start the world brings its public history to that part from the archive's closed objects (#6761).
        // Every record's place is worked out as the writer made it, and the checkpoint's must come out exactly.
        Some((record, bytes)) => {
            let (place, kind) = checked_checkpoint(to, world, record, bytes)?;
            let archived = reach(kind)?;
            let (cut, note, records) = kept_log(piece, place, end, archived)?;
            say(&format!(
                "log: kept from record {} (part {note}; the archive's closed objects reach part {archived})",
                cut.record
            ));
            write_cut_log(&to.join("log"), cut, note, &records)?;
            cut.record
        }
        None => {
            write_whole_log(&to.join("log"), &records_from(pieces, 0, end)?)?;
            0
        }
    })
}

/// Whether the support folder's `world.json` is a fork's, once it is checked to name `instance`.
fn support_world(from: &Path, instance: &str) -> R<bool> {
    let path = from.join("world.json");
    let text = io(&path, std::fs::read_to_string(&path))?;
    let meta =
        replica::rules::json::parse(&text).map_err(|e| err("restore-support-invalid", &e))?;
    if meta.get("name").and_then(|v| v.str()) != Some(instance) {
        return refuse(
            "restore-support-mismatch",
            format!("{}: not the world {instance}", path.display()),
        );
    }
    Ok(meta.get("fork") == Some(&replica::rules::json::Value::Bool(true)))
}

/// The T6 header bytes every piece names: one, or the restore is refused.
fn header_of(pieces: &[Piece]) -> R<Vec<u8>> {
    let Some(first) = pieces.first() else {
        return refuse(
            "restore-nothing-shipped",
            "the bucket holds no piece of this world's log",
        );
    };
    if pieces.iter().any(|p| p.header != first.header) {
        return refuse("restore-header-differs", "the pieces name two headers");
    }
    Ok(first.header.clone())
}

/// The records `from..end` the pieces hold, in order.
fn records_from(pieces: &[Piece], from: u64, end: u64) -> R<Vec<Vec<u8>>> {
    let start = pieces.first().map_or(end, |p| p.first);
    if from < start || from > end {
        return refuse(
            "restore-gap",
            format!("the pieces hold records {start} to {end}; the log needs them from {from}"),
        );
    }
    Ok(pieces
        .iter()
        .flat_map(|p| (p.first..).zip(&p.records))
        .filter(|(n, _)| *n >= from)
        .map(|(_, b)| b.clone())
        .collect())
}

/// Writes the shipped checkpoint to `<to>/checkpoints/` and reads it as a served world's start does: it must verify,
/// be this world's, hold `record` records and name its place in the log, at or before `record` (the log's durable
/// place when it was sealed, often a few records behind: #7041). That place is where the log is opened from.
fn checked_checkpoint(
    to: &Path,
    world: &supervisor::World,
    record: u64,
    bytes: &[u8],
) -> R<(At, Name)> {
    let dir = to.join("checkpoints");
    io(&dir, std::fs::create_dir_all(&dir))?;
    let path = dir.join(format!("ckpt-{record:020}"));
    io(&path, std::fs::write(&path, bytes))?;
    let Some(r) = worldd::answers::restore(&dir)? else {
        return refuse("checkpoint-missing", "the shipped checkpoint did not read");
    };
    if !r.rejected.is_empty() || r.root.record != record {
        return refuse(
            "restore-checkpoint-bad",
            format!("the shipped checkpoint at record {record} does not verify"),
        );
    }
    if r.root.version.lineage.0 != world.lineage || r.root.version.zone != world.zone {
        return refuse(
            "restore-checkpoint-world",
            "the checkpoint is another world's",
        );
    }
    let kind = r
        .tree
        .node(r.tree.root())
        .map(|n| n.kind().clone())
        .ok_or_else(|| err("restore-checkpoint-bad", "the checkpoint has no root"))?;
    match r.root.log {
        Some(at) if at.record <= record => Ok((at, kind)),
        Some(at) => refuse(
            "restore-checkpoint-no-place",
            format!(
                "the checkpoint at record {record} names the log's place at record {}, after it",
                at.record
            ),
        ),
        None => refuse(
            "restore-checkpoint-no-place",
            format!("the checkpoint at record {record} names no place in the log"),
        ),
    }
}

/// How far the world's archive in the store reaches: the part its last closed object ends at (0 with none). Read as
/// `worldd serve`'s archiver opens it (its keys under the world's history folder), through the read-only store.
fn archived<S: Store>(
    store: &S,
    instance: &str,
    world: &supervisor::World,
    header: &[u8],
    kind: Name,
) -> R<u64> {
    let prefix = format!("h/{instance}/{}/", to_hex(&world.lineage));
    let header = replica::effects::Header::read(header)?;
    let history = Under { store, prefix };
    let archiver = archive::Archiver::open(history, "", &header, world.zone, kind)?;
    Ok(archiver.durable_cursor())
}

/// The log a restart keeps, from record 0 through `end` as `piece(at)` gives the pieces (each starting at `at`): its
/// first place, the archive's part number there, and the records from there. Kept from the first record whose part
/// number is `archived` (the parts before it are in the archive's closed objects), or from the last part's record at or
/// before the checkpoint's `place` if that is earlier. Each record's place is worked out as the log's writer made it
/// (offset and chain checksum), and the checkpoint's must be met exactly. An archive whose next part is past the
/// pieces' last is refused (`restore-archive-ahead`): the restored world would number new parts the archive holds.
fn kept_log(
    mut piece: impl FnMut(u64) -> R<Option<Piece>>,
    place: At,
    end: u64,
    archived: u64,
) -> R<(At, u64, Vec<Vec<u8>>)> {
    if place.record > end {
        return refuse(
            "restore-gap",
            format!(
                "the pieces end at {end}, before the checkpoint at {}",
                place.record
            ),
        );
    }
    let salt = sim::log::Header::new(EPOCH).salt;
    // The place of the next record, and the parts before it.
    let mut here = At {
        record: 0,
        offset: sim::log::HEADER_LEN as u64,
        crc: salt,
    };
    let mut parts = 0;
    // Where the log may start so far and its part number; the records since; whether that is decided.
    let (mut from, mut kept, mut decided) = ((here, 0), Vec::new(), false);
    let (mut queue, mut scratch) = (std::collections::VecDeque::new(), Vec::new());
    loop {
        if here.record == place.record && here != place {
            return refuse(
                "restore-place-differs",
                format!(
                    "record {}: the pieces do not lead to the checkpoint's place",
                    place.record
                ),
            );
        }
        if !decided {
            if parts != from.1 {
                (from, kept) = ((here, parts), Vec::new());
            }
            decided = parts == archived || here.record == place.record;
        }
        if here.record >= end {
            break;
        }
        if queue.is_empty() {
            let Some(p) = piece(here.record)? else {
                return refuse("restore-gap", format!("no piece at record {}", here.record));
            };
            queue.extend(p.records);
        }
        let Some(b) = queue.pop_front() else {
            return refuse(
                "restore-gap",
                format!("an empty piece at record {}", here.record),
            );
        };
        scratch.clear();
        let crc = sim::log::encode_record(&mut scratch, salt, here.crc, &b)?;
        if !sim::recorder::is_input(&b) {
            parts += 1;
        }
        kept.push(b);
        here = At {
            record: here.record + 1,
            offset: here.offset + scratch.len() as u64,
            crc,
        };
    }
    if archived > parts {
        return refuse(
            "restore-archive-ahead",
            format!(
                "the archive's next part is {archived}, but the shipped pieces end at part {parts} (record {end}): \
                 the restored world would number new parts the archive already holds"
            ),
        );
    }
    Ok((from.0, from.1, kept))
}

/// The log as the compactor leaves it: the header, a hole to `place`, the records from there chained from its
/// checksum, and `log.cut` naming `place` with `note`. Read back from `place` by the log's own reader.
fn write_cut_log(path: &Path, place: At, note: u64, records: &[Vec<u8>]) -> R<()> {
    if place.record == 0 {
        return write_whole_log(path, records);
    }
    let header = sim::log::Header::new(EPOCH);
    let mut bytes = Vec::new();
    let mut prev = place.crc;
    for r in records {
        prev = sim::log::encode_record(&mut bytes, header.salt, prev, r)?;
    }
    let file = io(path, std::fs::File::create_new(path))?;
    io(
        path,
        (|| {
            let mut f = &file;
            f.write_all(&header.to_bytes())?;
            // The hole: no blocks on the disk, the same offsets after it.
            file.set_len(place.offset)?;
            f.seek(SeekFrom::Start(place.offset))?;
            f.write_all(&bytes)?;
            file.sync_all()
        })(),
    )?;
    let cut = sim::log::compact::cut_path(path);
    io(
        &cut,
        (|| {
            let mut f = std::fs::File::create_new(&cut)?;
            f.write_all(&cut_bytes(place, note))?;
            f.sync_all()
        })(),
    )?;
    if sim::log::compact::read_cut(path)?.map(|c| (c.at, c.note)) != Some((place, note)) {
        return refuse("restore-cut-bad", "the cut written does not read back");
    }
    read_back(path, Some(place), records)
}

/// A world with no checkpoint shipped: its whole log from record 0, by the log's own writer.
fn write_whole_log(path: &Path, records: &[Vec<u8>]) -> R<()> {
    let (mut log, found) = Log::open(FileStore::open(path)?, EPOCH)?;
    if !found.records.is_empty() {
        return refuse("restore-log-not-empty", "the log has records already");
    }
    for r in records {
        log.append(r.clone())?;
    }
    log.wait_durable(records.len() as u64)?;
    drop(log.close());
    read_back(path, None, records)
}

/// The log read by its own reader from `place` (or record 0): exactly `records`.
fn read_back(path: &Path, place: Option<At>, records: &[Vec<u8>]) -> R<()> {
    let (log, found) = Log::open_at(FileStore::open(path)?, EPOCH, place)?;
    drop(log.close());
    let first = place.map_or(0, |p| p.record);
    if found.first != first || found.records != records {
        return refuse(
            "restore-log-bad",
            format!(
                "the log written reads back {} records from {}, not {} from {first}",
                found.records.len(),
                found.first,
                records.len()
            ),
        );
    }
    Ok(())
}

/// `log.cut`'s bytes (`sim::log::compact`, rule 2): record, offset, chain checksum, note and their CRC-32C,
/// little-endian. [`sim::log::compact::read_cut`] reads them back before the log is.
fn cut_bytes(at: At, note: u64) -> [u8; 32] {
    let mut b = [0u8; 32];
    b[0..8].copy_from_slice(&at.record.to_le_bytes());
    b[8..16].copy_from_slice(&at.offset.to_le_bytes());
    b[16..20].copy_from_slice(&at.crc.to_le_bytes());
    b[20..28].copy_from_slice(&note.to_le_bytes());
    let c = sim::log::crc32c(0, &b[..28]);
    b[28..32].copy_from_slice(&c.to_le_bytes());
    b
}

/// [`SUPPORT`] and [`SUPPORT_DIRS`] from `from`, those it has, but a file the world's own stores brought back from the
/// bucket (its `facts.json` and `world.json`, #7797): the world's own copy is kept.
fn copy_support(from: &Path, to: &Path) -> R<()> {
    let mut copied = Vec::new();
    for name in SUPPORT.iter().chain(&SUPPORT_DIRS) {
        let (src, dst) = (from.join(name), to.join(name));
        let Ok(meta) = std::fs::symlink_metadata(&src) else {
            continue;
        };
        if meta.is_file() && dst.is_file() {
            continue;
        }
        if meta.is_dir() {
            copy_dir(&src, &dst)?;
        } else if meta.is_file() {
            io(&dst, std::fs::copy(&src, &dst))?;
        } else {
            return refuse(
                "restore-support-invalid",
                format!("{}: not a file or a folder", src.display()),
            );
        }
        copied.push(*name);
    }
    say(&format!("support: {}", copied.join(", ")));
    Ok(())
}

fn copy_dir(from: &Path, to: &Path) -> R<()> {
    io(to, std::fs::create_dir_all(to))?;
    for e in io(from, std::fs::read_dir(from))? {
        let e = io(from, e)?;
        let (src, dst) = (e.path(), to.join(e.file_name()));
        let kind = io(&src, e.file_type())?;
        if kind.is_dir() {
            copy_dir(&src, &dst)?;
        } else if kind.is_file() {
            io(&dst, std::fs::copy(&src, &dst))?;
        } else {
            return refuse(
                "restore-support-invalid",
                format!("{}: not a file or a folder", src.display()),
            );
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own: tests run at once in one process.
    fn scratch(tag: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!(
            "ops-world-restore-{tag}-{}-{n}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a folder");
        d
    }

    /// An input record (`sim::recorder::is_input`): not an archive part.
    fn input(k: u8) -> Vec<u8> {
        let mark = sim::recorder::MARK.as_bytes();
        let mut b = vec![0xa2, 0x00, 0x60 | mark.len() as u8];
        b.extend_from_slice(mark);
        b.push(k);
        b
    }

    /// Records 0 to 9, 3 and 7 inputs, each piece three records long; and each record's place as the log's writer
    /// leaves it.
    type World = (
        Vec<Vec<u8>>,
        Vec<At>,
        Box<dyn FnMut(u64) -> R<Option<Piece>>>,
    );

    fn world() -> World {
        let records: Vec<Vec<u8>> = (0..10u8)
            .map(|k| {
                if k == 3 || k == 7 {
                    input(k)
                } else {
                    vec![k; 5 + k as usize]
                }
            })
            .collect();
        let d = scratch("places");
        let (mut log, _) = Log::open(FileStore::open(&d.join("log")).unwrap(), EPOCH).unwrap();
        let mut places = Vec::new();
        for r in &records {
            places.push(log.durable_at());
            log.append(r.clone()).unwrap();
            log.wait_durable(places.len() as u64).unwrap();
        }
        places.push(log.durable_at());
        drop(log.close());
        let _ = std::fs::remove_dir_all(&d);
        let all = records.clone();
        let piece = move |at: u64| {
            Ok((at < 10).then(|| Piece {
                header: vec![1],
                first: at,
                records: all[at as usize..(at as usize + 3).min(10)].to_vec(),
            }))
        };
        (records, places, Box::new(piece))
    }

    /// The log is kept from the archive's last part (inputs are not parts), or from the checkpoint when that is earlier,
    /// and a checkpoint the pieces do not lead to is refused.
    #[test]
    fn the_log_is_kept_from_the_archives_reach() {
        let (records, places, _) = world();
        let kept = |archived: u64, place: At| {
            let (_, _, piece) = world();
            kept_log(piece, place, 10, archived)
        };
        // Parts 0, 1, 2 are records 0, 1, 2; record 3 is an input, so part 3 is record 4: kept from record 3.
        let (cut, note, rest) = kept(3, places[6]).unwrap();
        assert_eq!((cut, note), (places[3], 3));
        assert_eq!(rest, records[3..].to_vec());
        // The archive reaches past the checkpoint (record 8), to the pieces' end (8 parts): kept from the record after
        // the last part before it, 7 (an input; part 6 is record 8).
        let (cut, note, rest) = kept(8, places[8]).unwrap();
        assert_eq!((cut, note, rest.len()), (places[7], 6, 3));
        let (cut, note, _) = kept(8, places[7]).unwrap();
        assert_eq!((cut, note), (places[7], 6));
        // #7641: an archive past the pieces' last part is refused, naming both, never numbered over.
        let ahead = kept(9, places[8]).expect_err("refused");
        assert_eq!(ahead.name, "restore-archive-ahead");
        assert!(
            ahead.detail.contains("next part is 9")
                && ahead.detail.contains("end at part 8 (record 10)"),
            "{}",
            ahead.detail
        );
        // Nothing archived: the whole log.
        let (cut, note, rest) = kept(0, places[5]).unwrap();
        assert_eq!((cut, note, rest), (places[0], 0, records.clone()));
        let wrong = At {
            crc: places[6].crc ^ 1,
            ..places[6]
        };
        assert_eq!(
            kept(3, wrong).err().map(|e| e.name),
            Some("restore-place-differs")
        );
        assert_eq!(
            kept(
                3,
                At {
                    record: 11,
                    ..places[6]
                }
            )
            .err()
            .map(|e| e.name),
            Some("restore-gap")
        );
    }

    /// The log written from a place holds the lost log's bytes at the same offsets, its cut reads back, and the log's
    /// own reader reads it from there.
    #[test]
    fn a_cut_log_has_the_lost_logs_bytes() {
        let (records, places, _) = world();
        let d = scratch("cut");
        let (mut log, _) = Log::open(FileStore::open(&d.join("lost")).unwrap(), EPOCH).unwrap();
        for r in &records {
            log.append(r.clone()).unwrap();
        }
        log.wait_durable(10).unwrap();
        drop(log.close());
        write_cut_log(&d.join("log"), places[4], 3, &records[4..]).expect("written and read back");
        let (lost, kept) = (
            std::fs::read(d.join("lost")).unwrap(),
            std::fs::read(d.join("log")).unwrap(),
        );
        assert_eq!(lost.len(), kept.len());
        let at = places[4].offset as usize;
        assert_eq!(kept[at..], lost[at..]);
        assert_eq!(kept[..sim::log::HEADER_LEN], lost[..sim::log::HEADER_LEN]);
        assert!(
            kept[sim::log::HEADER_LEN..at].iter().all(|b| *b == 0),
            "a hole before the cut"
        );
        let cut = sim::log::compact::read_cut(&d.join("log"))
            .unwrap()
            .expect("a cut");
        assert_eq!((cut.at, cut.note), (places[4], 3));
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A checkpoint of an empty world at `record`, naming the log's place `place` as a served world's does when it
    /// is sealed (`sim::checkpoint` rule 7).
    fn checkpoint(world: &supervisor::World, record: u64, place: At) -> Vec<u8> {
        use replica::ids::{Minter, Scope, Version};
        let d = scratch("ckpt");
        let mut c = sim::checkpoint::Checkpoints::open(&d, 1, Default::default()).unwrap();
        let kind = replica::encode::Name::new("souls:place@1").unwrap();
        let mut tree = replica::tree::Tree::start(world.zone, kind);
        let version = Version {
            lineage: Scope(world.lineage),
            zone: world.zone,
            epoch: EPOCH,
            sequence: tree.next(),
        };
        let minter = Minter::at(Scope(world.lineage), 1);
        c.take_at(&mut tree, version, record, Some((place, &minter)), b"")
            .unwrap();
        c.wait().unwrap();
        drop(c);
        let bytes = std::fs::read(d.join(format!("ckpt-{record:020}"))).unwrap();
        let _ = std::fs::remove_dir_all(&d);
        bytes
    }

    /// #7041: a checkpoint names the log's durable place when it was sealed, which trails its record while the log is
    /// behind. Cut at any record, with its place at any record up to it, a fork's folder and any other world's get a
    /// log that a served world's start opens from that place, holding every record from there; a place after its
    /// record is refused.
    #[test]
    fn a_checkpoint_cut_at_any_record_restores() {
        let (records, places, _) = world();
        let world_ = supervisor::World::parse(&format!("{0}-{0}-0", "11".repeat(16))).unwrap();
        let pieces: Vec<Piece> = (0..10)
            .step_by(3)
            .map(|at| Piece {
                header: vec![1],
                first: at,
                records: records[at as usize..(at as usize + 3).min(10)].to_vec(),
            })
            .collect();
        for record in 1..=10u64 {
            for fork in [false, true] {
                for p in 0..=record as usize {
                    let bytes = checkpoint(&world_, record, places[p]);
                    let to = scratch("any");
                    let (_, _, piece) = world();
                    let first = rebuild_log(
                        &to,
                        &world_,
                        Some((record, &bytes)),
                        fork,
                        &pieces,
                        piece,
                        |_| Ok(0),
                    )
                    .unwrap_or_else(|e| panic!("record {record}, place {p}, fork {fork}: {e}"));
                    assert!(first <= p as u64, "kept from {first}, after the place {p}");
                    let (log, found) = Log::open_at(
                        FileStore::open(&to.join("log")).unwrap(),
                        EPOCH,
                        Some(places[p]),
                    )
                    .unwrap();
                    drop(log.close());
                    assert_eq!(
                        (found.first, found.records),
                        (p as u64, records[p..].to_vec()),
                        "record {record}, place {p}, fork {fork}: opened from the checkpoint's place"
                    );
                    let _ = std::fs::remove_dir_all(&to);
                }
                if record < 10 {
                    let bytes = checkpoint(&world_, record, places[record as usize + 1]);
                    let to = scratch("after");
                    let (_, _, piece) = world();
                    let refused = rebuild_log(
                        &to,
                        &world_,
                        Some((record, &bytes)),
                        fork,
                        &pieces,
                        piece,
                        |_| Ok(0),
                    );
                    assert_eq!(
                        refused.err().map(|e| e.name),
                        Some("restore-checkpoint-no-place")
                    );
                    let _ = std::fs::remove_dir_all(&to);
                }
            }
        }
    }

    /// The records a log needs from a record on, and a gap refused.
    #[test]
    fn records_from_the_pieces() {
        let piece = |first: u64, n: u8| Piece {
            header: vec![1],
            first,
            records: (0..n).map(|k| vec![first as u8 + k]).collect(),
        };
        let pieces = [piece(3, 2), piece(5, 3)];
        assert_eq!(
            records_from(&pieces, 4, 8).expect("held"),
            vec![vec![4], vec![5], vec![6], vec![7]]
        );
        assert_eq!(
            records_from(&pieces, 2, 8).err().map(|e| e.name),
            Some("restore-gap")
        );
        let other = Piece {
            header: vec![2],
            ..piece(1, 1)
        };
        assert_eq!(
            header_of(&[piece(0, 1), other]).err().map(|e| e.name),
            Some("restore-header-differs")
        );
    }
}
