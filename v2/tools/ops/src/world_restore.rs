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
//!    (`--generation`, else the support folder's `generation` file). Every call is a read: the store is wrapped so a
//!    write is refused (`restore-read-only`), and a read-only key is enough.
//! 2. **Check** the checkpoint as a served world's start reads it ([`worldd::answers::restore`]): its CRC, every record
//!    against the hash that names it, its seed; its world and record must be the pointer's, and it must name its place
//!    in the log (K4b). One that does not is refused, never passed over.
//! 3. **Write the folder** in the shape the compactor leaves (`sim::log` rules 8 and 9): `checkpoints/ckpt-<record>`,
//!    and `log` with the log's header, a hole up to the checkpoint's place, then the records from there to the last
//!    one shipped, each encoded by the log's own record encoder and chained from the checkpoint's checksum, so they
//!    sit at the offsets the lost log had; `log.cut` names that place. The log is read back by the log's own reader
//!    from that place before the tool says it is done. A world with no checkpoint shipped gets its whole log from
//!    record 0 instead, written by the log's own writer, with no cut. The cut's note is the archive's part number
//!    there (`worldd`'s compactor, rule 5): for a world that is not a fork it is counted from the pieces before the
//!    checkpoint (inputs are not parts), the one read that is not O12's; a fork's archive numbers by record and reads
//!    no note.
//! 4. **`header`** from the pieces (every piece names the same T6 header bytes, or the restore is refused), and the
//!    world's own stores (its words and uploads, `tokens`, `tokens.souls`) by O20's restore
//!    ([`backup::restore_world`]) from `$SOULS_BACKUP_URL`'s bucket when it is set, else the world's store, with the
//!    key `$SOULS_BACKUP_KEY_FILE` names.
//! 5. **The support files** the release's bundle gives (a seed of the same facts for an imported world, `worldd fork`
//!    of the template at the world's pinned build for a created one), copied from `--from` when it is given:
//!    [`SUPPORT`]. Its `world.json` must name this instance.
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
use replica::directory::WorldRecord;
use replica::encode::to_hex;
use sim::log::{At, FileStore, Log};
use supervisor::bucket::{Bucket, Generation};
use worldd::shipping::{self, Piece};

use crate::world::err;

/// The epoch of a served world's log (`worldd serve` opens every log at it).
const EPOCH: u64 = 1;

/// What the release's bundle gives a placed world's folder (a seed's or a fork's), copied from `--from`. Everything else
/// in a folder is the bucket's, rebuilt by the world at its start, or allowed to be lost (`restore.md`).
pub const SUPPORT: [&str; 12] = [
    "world.json",
    "facts.json",
    "facts.courses",
    "header.kinds",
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

/// The store, read only: a restore writes nothing to the bucket.
struct ReadOnly<S>(S);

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

/// `ops world-restore ...`.
pub fn run(args: &[String]) -> R<()> {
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
    let fork = match &from {
        Some(f) => support_world(f, instance)?,
        None => false,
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
    let first = match &f.checkpoint {
        Some((record, bytes)) => {
            let place = checked_checkpoint(&to, &world, *record, bytes)?;
            let note = if fork {
                0
            } else {
                parts_before(&store, &f.record, *record)?
            };
            write_cut_log(
                &to.join("log"),
                place,
                note,
                &records_from(&f.pieces, *record, end)?,
            )?;
            *record
        }
        None => {
            write_whole_log(&to.join("log"), &records_from(&f.pieces, 0, end)?)?;
            0
        }
    };
    io(&to, std::fs::write(to.join("header"), &header))?;
    if let Some(g) = &generation {
        io(
            &to,
            std::fs::write(to.join(supervisor::GENERATION_FILE), format!("{g}\n")),
        )?;
    }
    // O20: the world's own stores, keyed by its lineage, from the backup's bucket (read only too).
    let lineage = to_hex(&world.lineage);
    let restored = match Bucket::from_env().transpose()? {
        Some(b) => backup::restore_world(&ReadOnly(b), &lineage, &to)?,
        None => backup::restore_world(&store, &lineage, &to)?,
    };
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
            "support: none copied (no --from): the folder needs world.json and the rest the release's bundle gives",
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
/// be this world's, hold `record` records and name its place in the log.
fn checked_checkpoint(to: &Path, world: &supervisor::World, record: u64, bytes: &[u8]) -> R<At> {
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
    match r.root.log {
        Some(at) if at.record == record => Ok(at),
        _ => refuse(
            "restore-checkpoint-no-place",
            format!("the checkpoint at record {record} names no place in the log"),
        ),
    }
}

/// The archive's part number at record `upto`: the records before it that are not inputs (`worldd`'s compactor,
/// rule 5), read from the pieces from record 0.
fn parts_before<S: Store>(store: &S, rec: &WorldRecord, upto: u64) -> R<u64> {
    let (mut at, mut parts) = (0, 0);
    while at < upto {
        let Some((_, p, _)) = shipping::piece_at(store, rec, at)? else {
            return refuse(
                "restore-gap",
                format!("no piece at record {at}, before the checkpoint at {upto}"),
            );
        };
        for b in p.records.iter().take((upto - at) as usize) {
            if !sim::recorder::is_input(b) {
                parts += 1;
            }
        }
        at += p.records.len() as u64;
    }
    Ok(parts)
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
    io(&cut, std::fs::write(&cut, cut_bytes(place, note)))?;
    if sim::log::compact::read_cut(path)?.map(|c| (c.at, c.note)) != Some((place, note)) {
        return refuse("restore-cut-bad", "the cut written does not read back");
    }
    read_back(path, Some(place), records)
}

/// A world with no checkpoint shipped: its whole log from record 0, by the log's own writer.
fn write_whole_log(path: &Path, records: &[Vec<u8>]) -> R<()> {
    let (mut log, found) = Log::open(FileStore::open(path)?, EPOCH)?;
    if !found.records.is_empty() {
        return refuse("restore-folder-not-empty", "the log has records already");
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

/// [`SUPPORT`] and [`SUPPORT_DIRS`] from `from`, those it has.
fn copy_support(from: &Path, to: &Path) -> R<()> {
    let mut copied = Vec::new();
    for name in SUPPORT.iter().chain(&SUPPORT_DIRS) {
        let (src, dst) = (from.join(name), to.join(name));
        let Ok(meta) = std::fs::symlink_metadata(&src) else {
            continue;
        };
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

    /// The cut file this writes is the one `sim::log::compact` reads.
    #[test]
    fn a_cut_reads_back() {
        let d = std::env::temp_dir().join(format!("ops-world-restore-cut-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).expect("a folder");
        let at = At {
            record: 7,
            offset: 4096,
            crc: 0xdead_beef,
        };
        std::fs::write(
            sim::log::compact::cut_path(&d.join("log")),
            cut_bytes(at, 5),
        )
        .expect("written");
        let cut = sim::log::compact::read_cut(&d.join("log"))
            .expect("reads")
            .expect("a cut");
        assert_eq!((cut.at, cut.note), (at, 5));
        let _ = std::fs::remove_dir_all(&d);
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
        assert_eq!(
            header_of(&[
                piece(0, 1),
                Piece {
                    header: vec![2],
                    ..piece(1, 1)
                }
            ])
            .err()
            .map(|e| e.name),
            Some("restore-header-differs")
        );
    }
}
