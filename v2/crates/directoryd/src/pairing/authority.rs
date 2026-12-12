//! Exact placed-world authority routing. The fixed root-owned registry is private, never a client-supplied path.
use super::{Pairing, is_creator_grant, is_soul_grant};
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::host::{Hosts, UNREACHABLE};

/// How long a request waits for a world's owner record from the world store before it uses the owner last read
/// (after a restart, the one the world's tokens file was last written with). A store stall (5 to 60 s on production,
/// 24 Nov) never holds a request longer, and only one read per world is in flight at a time.
pub const OWNER_WITHIN: Duration = Duration::from_secs(2);

/// Each world's owner as last read, by instance (`creator`, `generation`), and the instances being read now.
#[derive(Default)]
pub(super) struct Owners {
    known: BTreeMap<String, (String, u64)>,
    reading: BTreeSet<String>,
    /// The owner each world's tokens file was last written with, by instance, as its host agent took it (`tokens`).
    written: BTreeMap<String, (String, u64)>,
}

impl Owners {
    /// Keeps `owner` as this world's last read unless the one kept is newer ([`newer`]): a late or stale answer
    /// never takes a world back from the owner a handoff gave it.
    fn remember(&mut self, instance: &str, owner: (String, u64)) {
        if self
            .known
            .get(instance)
            .is_none_or(|kept| !newer(kept, &owner))
        {
            self.known.insert(instance.to_owned(), owner);
        }
    }
}

/// Whether owner `a` (`creator`, `generation`) comes after `b`: a later generation, or at the same one a named
/// creator after none (a handoff is pending at its next generation with no creator, then names the recipient).
/// Generations only go up, so an older owner is never the current one.
fn newer(a: &(String, u64), b: &(String, u64)) -> bool {
    (a.1, !a.0.is_empty()) > (b.1, !b.0.is_empty())
}

/// The waits before each further try of a removal's file write: a short-lived failure (a full disk freed, a
/// temporary file in the way) costs at most 150 ms under the pairing store's lock. A machine whose host agent did not
/// answer is marked down by the first try ([`crate::host`]), so the later ones fail at once.
const REMOVAL_RETRIES: [Duration; 2] = [Duration::from_millis(25), Duration::from_millis(125)];

/// `write`, tried again after each of [`REMOVAL_RETRIES`] while it fails; its last error.
pub(super) fn retried(mut write: impl FnMut() -> std::io::Result<()>) -> std::io::Result<()> {
    let mut result = write();
    for wait in REMOVAL_RETRIES {
        if result.is_ok() {
            break;
        }
        std::thread::sleep(wait);
        result = write();
    }
    result
}

/// World files built under the pairing store's lock and sent once it is released ([`Pairing::flush`]), so a machine
/// that is slow to take them never holds the store, nor another machine's worlds. By (instance, file): the newest text,
/// its sequence and machine, and for `tokens` the owner it names. Each world has one writer at a time, which always
/// sends the newest text: an older one is never sent after a newer.
#[derive(Default)]
pub(super) struct Outbox {
    next: u64,
    files: BTreeMap<(String, &'static str), Outgoing>,
    writers: BTreeMap<String, std::sync::Arc<std::sync::Mutex<()>>>,
}

#[derive(Clone)]
struct Outgoing {
    seq: u64,
    machine: Option<String>,
    text: String,
    owner: Option<(String, u64)>,
}

/// The world files owed: every world's (`full`, as at start-up) or these worlds'.
#[derive(Default)]
pub(super) struct Owed {
    full: bool,
    worlds: BTreeSet<String>,
}

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS paired_world_tokens_v1(
    grant_text TEXT NOT NULL, world TEXT NOT NULL, device TEXT NOT NULL, token_hash TEXT NOT NULL,
    PRIMARY KEY(grant_text, world));";

#[derive(Clone)]
pub(super) struct Authority {
    pub world: String,
    /// The machine the world runs on (`None`: this one), whose host agent holds its files.
    pub machine: Option<String>,
    pub creator: String,
    pub generation: u64,
    /// The registry's instance and founding creator, checked against the world's current owner record.
    pub(super) instance: String,
    founder: String,
    /// The owner was read from the world store just now, not taken from the last read.
    pub fresh: bool,
}

impl Authority {
    pub(super) fn creator_grant(&self) -> String {
        format!("creator-{}", self.creator.replace(':', "-"))
    }
}

fn regular(path: &Path) -> Result<(), &'static str> {
    let mut at = PathBuf::new();
    for part in path.components() {
        at.push(part);
        let meta = std::fs::symlink_metadata(&at).map_err(|_| "world-authority-unavailable")?;
        if meta.file_type().is_symlink() {
            return Err("world-authority-invalid");
        }
    }
    Ok(())
}

/// The current creator and generation of the world a registry row names, if `current` is that world's owner record.
fn current_owner(
    authority: &Authority,
    current: &crate::worlds::list::handoff::Ownership,
) -> Result<(String, u64), &'static str> {
    let expected = format!(
        "{}-{}",
        replica::encode::to_hex(&current.lineage),
        crate::accounts::principal_text(current.zone).replace(':', "-")
    );
    if expected != authority.instance
        || crate::accounts::principal_text(current.founder) != authority.founder
    {
        return Err("world-authority-mismatch");
    }
    Ok((
        current
            .creator
            .map(crate::accounts::principal_text)
            .unwrap_or_default(),
        current.generation,
    ))
}

/// The directory's own copy of the map of placed worlds (`DIRECTORYD_PLACED`, in its own folder): each world placed
/// through it, `{instance, creator, machine}`, and no folder. Absent: none yet.
pub const PLACED_ENV: &str = "DIRECTORYD_PLACED";
const PLACED_FORMAT: &str = "souls/placed-worlds/1";

fn placed(file: Option<&Path>) -> Result<serde_json::Map<String, Value>, &'static str> {
    let Some(file) = file else {
        return Ok(Default::default());
    };
    let bytes = match std::fs::read(file) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Default::default()),
        Err(_) => return Err("world-authority-unavailable"),
        Ok(b) => b,
    };
    let value: Value = serde_json::from_slice(&bytes).map_err(|_| "world-authority-invalid")?;
    if value["format"] != PLACED_FORMAT {
        return Err("world-authority-invalid");
    }
    value["worlds"]
        .as_object()
        .cloned()
        .ok_or("world-authority-invalid")
}

/// Records a world placed on `machine` (`None`: this one) in the directory's copy of the map ([`PLACED_ENV`]'s file): written whole,
/// renamed into place. A world already recorded with another instance is refused, and nothing is written.
pub fn record_placed(
    file: &Path,
    world: &str,
    instance: &str,
    creator: &str,
    machine: Option<&str>,
) -> Result<(), &'static str> {
    let mut worlds = placed(Some(file))?;
    let mut row = serde_json::json!({"instance": instance, "creator": creator});
    if let Some(m) = machine {
        row["machine"] = m.into();
    }
    match worlds.get(world) {
        Some(kept) if *kept == row => return Ok(()),
        Some(kept) if kept["instance"] != instance => return Err("world-authority-conflict"),
        _ => {}
    }
    worlds.insert(world.to_owned(), row);
    let text = serde_json::json!({"format": PLACED_FORMAT, "worlds": worlds}).to_string();
    crate::durable::replace(file, &file.with_extension("tmp"), text.as_bytes())
        .map_err(|_| "world-authority-unavailable")
}

impl Pairing {
    /// The host agents ([`crate::host`]): every world's files are written, and its gateway asked, only through them.
    fn hosts(&self) -> Result<&Hosts, &'static str> {
        self.hosts.as_ref().ok_or("world-authority-unavailable")
    }

    /// Whether the gateway of `authority`'s world holds a session of `grant` now, asked of its machine's host agent
    /// outside the pairing store's lock. A machine that does not answer is `world-starting`.
    pub(super) fn connected(
        &self,
        authority: &Authority,
        grant: &str,
    ) -> Result<bool, &'static str> {
        let body = serde_json::json!({"world": authority.instance, "grant": grant});
        match self
            .hosts()?
            .call(authority.machine.as_deref(), "presence", &body)
        {
            Ok(a) => match a["presence"].as_str() {
                Some("connected") => Ok(true),
                Some("disconnected") => Ok(false),
                Some("unavailable") => Err("presence-unavailable"),
                _ => Err("presence-invalid"),
            },
            Err(e) if e == UNREACHABLE => Err("world-starting"),
            Err(_) => Err("presence-unavailable"),
        }
    }

    /// Whether the machine of `authority`'s world answers now: a pairing there is refused `world-starting` when not.
    fn answering(&self, authority: &Authority) -> Result<(), &'static str> {
        let body = serde_json::json!({"world": authority.instance});
        self.hosts()?
            .call(authority.machine.as_deref(), "souls", &body)
            .map(|_| ())
            .map_err(|_| "world-starting")
    }

    /// The owner `authority`'s tokens file names: the one of the text waiting to be sent, else the one its host agent
    /// last took. Kept in memory only.
    fn header(&self, authority: &Authority) -> Option<(String, u64)> {
        let waiting = self
            .outbox
            .lock()
            .ok()?
            .files
            .get(&(authority.instance.clone(), "tokens"))
            .and_then(|o| o.owner.clone());
        waiting.or_else(|| {
            self.owners
                .lock()
                .ok()?
                .written
                .get(&authority.instance)
                .cloned()
        })
    }

    /// One of a world's files (`tokens` or `tokens.souls`) built from the store, under its lock: kept as the newest
    /// text to send, which [`Pairing::flush`] sends once the lock is released.
    pub(super) fn queue(
        &self,
        authority: &Authority,
        file: &'static str,
        text: String,
        owner: Option<(String, u64)>,
    ) {
        let mut outbox = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
        outbox.next += 1;
        let seq = outbox.next;
        outbox.files.insert(
            (authority.instance.clone(), file),
            Outgoing {
                seq,
                machine: authority.machine.clone(),
                text,
                owner,
            },
        );
    }

    /// Sends the newest text waiting for each of `instance`'s files to its machine's host agent (`tokens`), outside the
    /// pairing store's lock, one writer per world. The agent answers after the files are on that machine's disk; no
    /// answer, a refusal or a timeout is a failed write, and the text stays waiting. `removal`: tried again after each
    /// of [`REMOVAL_RETRIES`] while it fails.
    pub(super) fn flush(&self, instance: &str, removal: bool) -> Result<(), String> {
        let writer = {
            let mut outbox = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
            outbox
                .writers
                .entry(instance.to_owned())
                .or_default()
                .clone()
        };
        let _one = writer.lock().unwrap_or_else(|e| e.into_inner());
        let waiting: Vec<_> = {
            let outbox = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
            ["tokens", "tokens.souls"]
                .into_iter()
                .filter_map(|file| {
                    let key = (instance.to_owned(), file);
                    outbox.files.get(&key).cloned().map(|out| (key, out))
                })
                .collect()
        };
        let Some((_, first)) = waiting.first() else {
            return Ok(());
        };
        let mut body = serde_json::json!({"world": instance});
        for ((_, file), out) in &waiting {
            body[if *file == "tokens" { "tokens" } else { "souls" }] = out.text.as_str().into();
        }
        let hosts = self.hosts().map_err(str::to_owned)?;
        let send = || {
            hosts
                .call(first.machine.as_deref(), "tokens", &body)
                .map(|_| ())
                .map_err(std::io::Error::other)
        };
        if removal { retried(send) } else { send() }.map_err(|e| e.to_string())?;
        let mut outbox = self.outbox.lock().unwrap_or_else(|e| e.into_inner());
        for (key, out) in &waiting {
            if outbox.files.get(key).is_some_and(|o| o.seq == out.seq) {
                outbox.files.remove(key);
            }
        }
        drop(outbox);
        let owner = waiting.into_iter().find_map(|(_, out)| out.owner);
        if let (Some(owner), Ok(mut owners)) = (owner, self.owners.lock()) {
            owners.written.insert(instance.to_owned(), owner);
        }
        Ok(())
    }

    /// [`Pairing::flush`] for the worlds `worlds` names (by name, instance or alias), each on its own: one whose
    /// machine does not take its files is owed to the copier and the others are still sent. The first failure.
    pub(super) fn flush_worlds(
        &self,
        worlds: &BTreeSet<String>,
        removal: bool,
    ) -> Result<(), String> {
        if self.authority_file.is_none() {
            return Ok(());
        }
        let rows = self.registry().map_err(str::to_owned)?.unwrap_or_default();
        let mut first = Ok(());
        let mut done = BTreeSet::new();
        for world in worlds {
            let Some(row) = rows.get(world) else {
                continue;
            };
            if !done.insert(row.instance.clone()) {
                continue;
            }
            if let Err(e) = self.flush(&row.instance, removal) {
                eprintln!(
                    "directoryd: degraded: world-files {}: {e}; owed to the copier",
                    row.world
                );
                self.owe(Some(&row.world));
                if first.is_ok() {
                    first = Err(e);
                }
            }
        }
        first
    }

    /// Every text still waiting, sent (the copier's backstop); true while some still wait.
    fn flush_all(&self) -> bool {
        let instances: BTreeSet<String> = self
            .outbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .files
            .keys()
            .map(|(i, _)| i.clone())
            .collect();
        for instance in &instances {
            let _ = self.flush(instance, false);
        }
        !self
            .outbox
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .files
            .is_empty()
    }

    /// The registry as the root-owned file names it, without asking the world store: enough to know a world is
    /// placed. Its creators are the founding ones until [`Pairing::verified`] reads the current owner.
    fn registry(&self) -> Result<Option<BTreeMap<String, Authority>>, &'static str> {
        let Some(path) = &self.authority_file else {
            return Ok(None);
        };
        regular(path)?;
        let bytes = std::fs::read(path).map_err(|_| "world-authority-unavailable")?;
        if bytes.len() > 1 << 20 {
            return Err("world-authority-invalid");
        }
        let value: Value = serde_json::from_slice(&bytes).map_err(|_| "world-authority-invalid")?;
        if value["format"] != "souls/world-authority/1" {
            return Err("world-authority-invalid");
        }
        // The placement's map names this machine's worlds (and its folder, `worldsRoot`, which the directory never
        // reads); the directory's own copy ([`placed`]) every world placed through it, with its machine.
        let mut rows = value["worlds"]
            .as_object()
            .ok_or("world-authority-invalid")?
            .clone();
        for (world, row) in placed(self.placed_file.as_deref())? {
            match rows.get(&world) {
                Some(kept) if kept["instance"] != row["instance"] => {
                    return Err("world-authority-invalid");
                }
                _ => {
                    rows.insert(world, row);
                }
            }
        }
        let mut out = BTreeMap::new();
        for (world, row) in &rows {
            let instance = row["instance"].as_str().ok_or("world-authority-invalid")?;
            let parts: Vec<_> = instance.split('-').collect();
            if !super::souls::is_world(world)
                || parts.len() != 3
                || parts[..2]
                    .iter()
                    .any(|p| p.len() != 32 || replica::encode::from_hex(p).is_err())
                || parts[2].parse::<u64>().is_err()
            {
                return Err("world-authority-invalid");
            }
            let creator = row["creator"].as_str().ok_or("world-authority-invalid")?;
            if crate::accounts::principal_from_text(creator).is_none() {
                return Err("world-authority-invalid");
            }
            let machine = match row.get("machine") {
                None => None,
                Some(m) => Some(m.as_str().ok_or("world-authority-invalid")?.to_owned()),
            };
            let authority = Authority {
                world: world.clone(),
                machine,
                creator: creator.to_owned(),
                generation: 0,
                instance: instance.to_owned(),
                founder: creator.to_owned(),
                fresh: false,
            };
            if out.insert(world.clone(), authority.clone()).is_some()
                || out.insert(instance.to_owned(), authority).is_some()
            {
                return Err("world-authority-invalid");
            }
        }
        // Imported aliases must be explicit operator bindings, never a guessed public-name fallback.
        if let Some(aliases) = value.get("aliases") {
            for (alias, target) in aliases.as_object().ok_or("world-authority-invalid")? {
                if !super::souls::is_world(alias) {
                    return Err("world-authority-invalid");
                }
                let target = out
                    .get(target.as_str().ok_or("world-authority-invalid")?)
                    .cloned()
                    .ok_or("world-authority-invalid")?;
                if out.insert(alias.clone(), target).is_some() {
                    return Err("world-authority-invalid");
                }
            }
        }
        Ok(Some(out))
    }

    /// One registry row checked against its world's current owner record, with that owner's creator and generation.
    /// Only this world's record is read, so a slow or failing read of another world never refuses this one. A read
    /// unanswered after [`OWNER_WITHIN`] (or one already in flight) gives way to the owner last read; a mismatch is
    /// never covered by it.
    fn verified(&self, mut authority: Authority) -> Result<Authority, &'static str> {
        let Some(read) = self.owner_reader.get() else {
            return Ok(authority);
        };
        let (creator, generation) = match self.read_owner(read, &authority) {
            Some(found) => {
                authority.fresh = true;
                found?
            }
            None => {
                let last = self.last_owner(&authority);
                eprintln!(
                    "directoryd: degraded: world-owner-unavailable {}: {}",
                    authority.world,
                    if last.is_some() {
                        "the store is slow; the owner last read stands"
                    } else {
                        "the store is slow and no owner was read before"
                    }
                );
                last.ok_or("world-authority-unavailable")?
            }
        };
        authority.creator = creator;
        authority.generation = generation;
        Ok(authority)
    }

    /// This world's owner from the store, if it answers within [`OWNER_WITHIN`]; a late answer still becomes the
    /// owner last read. `None`: the store did not answer in time, is out of reach, or is being read for this world
    /// already. Any other answer of the store (the world is missing, or its record differs from the registry's or is
    /// invalid) is a refusal the owner last read never covers, and that owner is forgotten.
    fn read_owner(
        &self,
        read: &super::OwnerReader,
        authority: &Authority,
    ) -> Option<Result<(String, u64), &'static str>> {
        if !self
            .owners
            .lock()
            .ok()?
            .reading
            .insert(authority.instance.clone())
        {
            return None;
        }
        let (send, answer) = std::sync::mpsc::channel();
        let (read, owners, row) = (read.clone(), self.owners.clone(), authority.clone());
        std::thread::spawn(move || {
            let found = read(&row.world)
                .map_err(|e| match e.as_str() {
                    // Only a store out of reach (a transport error or a timeout) may pass to the owner last read.
                    "store-unreachable" | "world-authority-unavailable" => {
                        "world-authority-unavailable"
                    }
                    _ => {
                        eprintln!("directoryd: world-owner {}: {e}", row.world);
                        match e.as_str() {
                            "world-missing" => "world-authority-missing",
                            "handoff-authority-mismatch" => "world-authority-mismatch",
                            _ => "world-authority-invalid",
                        }
                    }
                })
                .and_then(|current| current_owner(&row, &current));
            if let Ok(mut owners) = owners.lock() {
                owners.reading.remove(&row.instance);
                match &found {
                    Ok(owner) => owners.remember(&row.instance, owner.clone()),
                    Err("world-authority-unavailable") => {}
                    Err(_) => {
                        owners.known.remove(&row.instance);
                    }
                }
            }
            let _ = send.send(found);
        });
        match answer.recv_timeout(OWNER_WITHIN) {
            Ok(Err("world-authority-unavailable")) | Err(_) => None,
            Ok(found) => Some(found),
        }
    }

    /// The newer ([`newer`]) of the owner last read for this world and the one its tokens file was last written with
    /// by this run: what the world's gateway holds already.
    fn last_owner(&self, authority: &Authority) -> Option<(String, u64)> {
        let known = self
            .owners
            .lock()
            .ok()
            .and_then(|o| o.known.get(&authority.instance).cloned());
        match (known, self.header(authority)) {
            (Some(k), Some(f)) => Some(if newer(&f, &k) { f } else { k }),
            (k, f) => k.or(f),
        }
    }

    /// Every placed world, each checked against its current owner record (for the files written for all worlds).
    pub(super) fn authorities(&self) -> Result<Option<BTreeMap<String, Authority>>, &'static str> {
        let Some(rows) = self.registry()? else {
            return Ok(None);
        };
        let mut checked: BTreeMap<String, Authority> = BTreeMap::new();
        let mut out = BTreeMap::new();
        for (key, row) in rows {
            let authority = match checked.get(&row.world) {
                Some(a) => a.clone(),
                None => {
                    let a = self.verified(row)?;
                    checked.insert(a.world.clone(), a.clone());
                    a
                }
            };
            out.insert(key, authority);
        }
        Ok(Some(out))
    }

    /// The placed world `world` names (by name, instance or alias), checked against its own owner record only.
    pub(super) fn authority(&self, world: Option<&str>) -> Result<Option<Authority>, &'static str> {
        match self.registry()? {
            None => Ok(None),
            Some(mut rows) => {
                let row = rows
                    .remove(world.ok_or("world-required")?)
                    .ok_or("world-unplaced")?;
                self.verified(row).map(Some)
            }
        }
    }

    /// Whether `world` is placed, from the registry alone: a pairing request is kept without reading the world
    /// store, and its world's owner is checked when the request is approved.
    pub(super) fn placed(&self, world: &str) -> Result<(), &'static str> {
        match self.registry()? {
            None => Ok(()),
            Some(rows) if rows.contains_key(world) => Ok(()),
            Some(_) => Err("world-unplaced"),
        }
    }

    pub(super) fn request_world(
        db: &Connection,
        code: &str,
    ) -> Result<Option<String>, &'static str> {
        db.query_row(
            "SELECT world FROM pair_request_worlds_v1 WHERE code=?1",
            params![code],
            |r| r.get(0),
        )
        .optional()
        .map_err(|_| "store")
    }

    pub(super) fn soul_for_request(
        &self,
        grant: &str,
        code: &str,
    ) -> Result<Option<(String, Option<String>)>, &'static str> {
        let Some((account, legacy_device)) = self.soul_of(grant)? else {
            return Ok(None);
        };
        let db = self.db.lock().expect("the store");
        let world = Self::request_world(&db, code)?;
        let device = match self.authority(world.as_deref())? {
            None => legacy_device,
            Some(authority) => db
                .query_row(
                    "SELECT device FROM paired_world_tokens_v1 WHERE grant_text=?1 AND world=?2",
                    params![grant, authority.world],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| "store")?,
        };
        Ok(Some((account, device)))
    }

    pub(super) fn check_world(&self, code: &str, grant: &str) -> Result<(), &'static str> {
        let db = self.db.lock().expect("the store");
        let world = Self::request_world(&db, code)?;
        let Some(authority) = self.authority(world.as_deref())? else {
            return Ok(());
        };
        if is_creator_grant(grant) && grant != authority.creator_grant() {
            return Err("not-the-creator");
        }
        if is_soul_grant(grant) {
            let previous: Option<String> = db
                .query_row(
                    "SELECT world FROM soul_profiles_v1 WHERE grant_text=?1",
                    params![grant],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| "store")?
                .flatten();
            if let Some(previous) = previous
                && self
                    .authority(Some(&previous))?
                    .is_none_or(|a| a.world != authority.world)
            {
                return Err("soul-in-another-world");
            }
        }
        // Asked outside the store's lock: a machine that does not answer holds no other pairing.
        drop(db);
        self.answering(&authority)
    }

    pub(super) fn write_world_tokens(&self, db: &Connection) -> std::io::Result<bool> {
        let Some(rows) = self.authorities().map_err(std::io::Error::other)? else {
            return Ok(false);
        };
        self.all_world_tokens(db, &rows)?;
        Ok(true)
    }

    /// Every world's tokens file.
    fn all_world_tokens(
        &self,
        db: &Connection,
        rows: &BTreeMap<String, Authority>,
    ) -> std::io::Result<()> {
        for (key, authority) in rows {
            if key == &authority.world {
                self.world_tokens(db, authority)?;
            }
        }
        Ok(())
    }

    /// One world's tokens file, from the store, queued whole for its machine ([`Pairing::queue`]). Every writer holds
    /// the pairing store's lock, and under it the owner written is never older than the one the file names, so an owner
    /// read before a handoff never takes the world back ([`newer`]). Only an owner read just now may put a pending
    /// handoff's `none` over its named recipient (a handoff whose final step never came is undone); the world is then
    /// owed, so the recipient is named again from the next read once the handoff is finished.
    fn world_tokens(&self, db: &Connection, authority: &Authority) -> std::io::Result<()> {
        let ours = (authority.creator.clone(), authority.generation);
        let authority = &match self.header(authority) {
            Some(file) if file.1 > ours.1 || (newer(&file, &ours) && !authority.fresh) => {
                Authority {
                    creator: file.0,
                    generation: file.1,
                    ..authority.clone()
                }
            }
            Some(file) if newer(&file, &ours) => {
                self.owe(Some(&authority.world));
                authority.clone()
            }
            _ => authority.clone(),
        };
        let mut query = db.prepare("SELECT grant_text, token_hash FROM paired_world_tokens_v1 WHERE world=?1 ORDER BY 1").map_err(std::io::Error::other)?;
        let values = query
            .query_map(params![authority.world], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })
            .map_err(std::io::Error::other)?;
        let mut text = format!(
            "# World-bound pairing authority\n# souls-creator/1 {} {}\n",
            authority.generation,
            if authority.creator.is_empty() {
                "none"
            } else {
                &authority.creator
            }
        );
        for value in values {
            let (grant, hash) = value.map_err(std::io::Error::other)?;
            if !is_creator_grant(&grant) || grant == authority.creator_grant() {
                text.push_str(&format!("{grant} {hash}\n"));
            }
        }
        let owner = (authority.creator.clone(), authority.generation);
        self.queue(authority, "tokens", text, Some(owner));
        Ok(())
    }

    /// The two files of one world, its gateway's tokens and its Souls notices, from the store: what a pairing,
    /// revoke, retire or profile change of a Soul there needs, and nothing of another world.
    pub(super) fn publish_world(
        &self,
        db: &Connection,
        authority: &Authority,
    ) -> std::io::Result<()> {
        self.world_tokens(db, authority)?;
        let rows = self.registry().map_err(std::io::Error::other)?;
        self.world_souls(db, &rows.unwrap_or_default(), authority)
    }

    /// The Souls of `grant`'s worlds: those its tokens are bound to and the one its profile names.
    pub(super) fn worlds_of(
        db: &Connection,
        grant: &str,
    ) -> Result<BTreeSet<String>, &'static str> {
        let mut q = db
            .prepare(
                "SELECT world FROM paired_world_tokens_v1 WHERE grant_text=?1
                 UNION SELECT world FROM soul_profiles_v1 WHERE grant_text=?1 AND world IS NOT NULL",
            )
            .map_err(|_| "store")?;
        let rows = q
            .query_map(params![grant], |r| r.get::<_, String>(0))
            .map_err(|_| "store")?;
        rows.collect::<Result<_, _>>().map_err(|_| "store")
    }

    /// After a change to the Souls of `worlds`, already kept in the store: under a registry, each world's files are
    /// written now when its owner can be had, and owed to the copier ([`Pairing::copy_owed`]) when not, so a slow
    /// world store never refuses the change nor loses it. Without a registry, `legacy` writes the gateway's one file.
    pub(super) fn publish(
        &self,
        db: &Connection,
        worlds: &BTreeSet<String>,
        legacy: impl FnOnce() -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if self.authority_file.is_none() {
            return legacy();
        }
        for world in worlds {
            let _ = self.publish_one(db, world);
        }
        Ok(())
    }

    /// One world's files, as [`Pairing::publish`] writes them: `Err` (with the reason) when they could not be
    /// written. Unless they were written from an owner read just now, the world is owed to the copier.
    fn publish_one(&self, db: &Connection, world: &str) -> Result<(), String> {
        let written = match self.authority(Some(world)) {
            Ok(Some(a)) => self
                .publish_world(db, &a)
                .map(|()| a.fresh)
                .map_err(|e| e.to_string()),
            Ok(None) | Err("world-unplaced") => Ok(true),
            Err(e) => Err(e.to_owned()),
        };
        match written {
            Ok(true) => Ok(()),
            Ok(false) => {
                self.owe(Some(world));
                Ok(())
            }
            Err(e) => {
                eprintln!("directoryd: degraded: world-files {world}: {e}; owed to the copier");
                self.owe(Some(world));
                Err(e)
            }
        }
    }

    /// After a revoke or a retire (`retire`) of Souls in `worlds`, already kept in the store: lines only leave the
    /// files, so each world's files are rewritten at once with the owner its tokens file already names, and no owner
    /// is read. The files are queued here, under the store's lock, and sent by the caller once it is released
    /// ([`Pairing::flush_worlds`], `removal`): a send that fails is tried again ([`REMOVAL_RETRIES`]); one that still
    /// fails is owed to the copier, which rewrites the world from the store. A revoke is then refused by name
    /// (`tokens-file`), since the gateway must stop accepting its token before it answers; a retire stands, as the
    /// store already holds it, and its other worlds are still written. A world whose file names no owner yet is
    /// written as [`Pairing::publish`] writes it.
    pub(super) fn publish_removal(
        &self,
        db: &Connection,
        worlds: &BTreeSet<String>,
        retire: bool,
        legacy: impl FnOnce() -> Result<(), &'static str>,
    ) -> Result<(), &'static str> {
        if self.authority_file.is_none() {
            return legacy();
        }
        let owe = |world: Option<&str>, refusal: &'static str| {
            let name = world.unwrap_or("every world");
            eprintln!("directoryd: degraded: world-files {name}: {refusal}; owed to the copier");
            self.owe(world);
            if retire { Ok(()) } else { Err(refusal) }
        };
        let Ok(rows) = self.registry() else {
            return owe(None, "tokens-file");
        };
        let rows = rows.unwrap_or_default();
        for world in worlds {
            let Some(row) = rows.get(world) else {
                continue;
            };
            let Some((creator, generation)) = self.header(row) else {
                if self.publish_one(db, world).is_err() && !retire {
                    return Err("tokens-file");
                }
                continue;
            };
            let authority = Authority {
                creator,
                generation,
                ..row.clone()
            };
            if self.world_tokens(db, &authority).is_err() {
                owe(Some(world), "tokens-file")?;
                continue;
            }
            if retire && self.world_souls(db, &rows, &authority).is_err() {
                owe(Some(world), "souls-file")?;
            }
        }
        Ok(())
    }

    /// Owes the copier every world's files, as a start whose world store did not answer does.
    pub fn owe_all(&self) {
        self.owe(None);
    }

    /// Owes the copier every world's files (`None`) or one world's.
    pub(super) fn owe(&self, world: Option<&str>) {
        let mut owed = self.owed.lock().unwrap_or_else(|e| e.into_inner());
        match world {
            None => owed.full = true,
            Some(w) => {
                owed.worlds.insert(w.to_owned());
            }
        }
    }

    /// One pass of the copier: writes the world files a slow store kept back, each from its owner read fresh; a file
    /// written from the owner last read is owed again until the store answers. True while some are still owed (the
    /// caller waits longer before each next pass, as R17's retries do).
    pub fn copy_owed(&self) -> bool {
        let owed = std::mem::take(&mut *self.owed.lock().unwrap_or_else(|e| e.into_inner()));
        if owed.full
            && let Err(e) = self.reconcile_current_authority()
        {
            eprintln!("directoryd: degraded: {e}: the world files already written stand; retrying");
            self.owe(None);
        }
        for world in &owed.worlds {
            self.publish_placed(world);
        }
        let waiting = self.flush_all();
        let owed = self.owed.lock().unwrap_or_else(|e| e.into_inner());
        waiting || owed.full || !owed.worlds.is_empty()
    }

    /// One world's files, from its owner read now (before the pairing store is locked), or owed to the copier when
    /// the owner cannot be had fresh. Also what the directory's own create calls once its world is placed (27 Nov):
    /// a new world's tokens file is the fork's, with no creator marker, so its gateway (`--creator-authority-required`)
    /// refused its creator's page God Mode until the directory next started or the creator's agent paired there.
    pub fn publish_placed(&self, world: &str) {
        let written = match self.authority(Some(world)) {
            Ok(Some(a)) => {
                let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
                let queued = self.publish_world(&db, &a).is_ok();
                drop(db);
                queued && self.flush(&a.instance, false).is_ok() && a.fresh
            }
            Ok(None) | Err("world-unplaced") => true,
            Err(_) => false,
        };
        if !written {
            self.owe(Some(world));
        }
    }
}

impl Pairing {
    /// Install the trusted existing Worlds reader before the listener accepts requests.
    pub fn current_owner_reader(&self, read: super::OwnerReader) -> Result<(), String> {
        self.owner_reader
            .set(read)
            .map_err(|_| "world-authority-already-configured".to_owned())
    }

    pub fn requires_world_authority(&self) -> bool {
        self.authority_file.is_some()
    }

    /// Every key the world-authority map names `world` by (its own name, its instance and its aliases), and the name
    /// itself; the name alone with no map. A Soul's profile names its world by whichever its request used (#5006).
    pub fn world_keys(&self, world: &str) -> Result<Vec<String>, &'static str> {
        let mut keys: Vec<String> = match self.registry()? {
            None => Vec::new(),
            Some(rows) => rows
                .into_iter()
                .filter(|(_, a)| a.world == world)
                .map(|(k, _)| k)
                .collect(),
        };
        if !keys.iter().any(|k| k == world) {
            keys.push(world.to_owned());
        }
        Ok(keys)
    }

    /// Whether a handoff of `world` can be published here: the registry names it by its own name (#5006), not an
    /// alias or instance, as the world's row is named. Read from the registry file alone, before an acceptance writes
    /// anything, so a directory that could never publish one refuses at once, by the registry's own reason.
    pub fn can_hand_on(&self, world: &str) -> Result<(), &'static str> {
        match self.registry()? {
            None => Err("world-authority-required"),
            Some(rows) if rows.get(world).is_some_and(|a| a.world == world) => Ok(()),
            Some(_) => Err("world-unplaced"),
        }
    }

    /// Every world's files, from each world's owner (read before the pairing store is locked, so a slow world store
    /// holds no request). A world whose owner came from the last read is owed to the copier until the store answers.
    /// Refused by name: `world-authority-unavailable` (no owner to be had), `world-authority-mismatch`, or
    /// `world-authority-publication` (a file or the store).
    pub fn reconcile_current_authority(&self) -> Result<(), String> {
        let rows = self.authorities().map_err(str::to_owned)?;
        let db = self.db.lock().map_err(|_| "store")?;
        let Some(rows) = rows else {
            return self
                .write_tokens(&db)
                .and_then(|()| self.write_souls(&db))
                .map_err(|_| "world-authority-publication".to_owned());
        };
        self.all_world_tokens(&db, &rows)
            .and_then(|()| self.all_world_souls(&db, &rows))
            .map_err(|_| "world-authority-publication".to_owned())?;
        drop(db);
        let mut failed = None;
        for (key, authority) in &rows {
            if key == &authority.world && self.flush(&authority.instance, false).is_err() {
                self.owe(Some(key));
                failed.get_or_insert("world-authority-publication".to_owned());
            }
        }
        if let Some(e) = failed {
            return Err(e);
        }
        for (key, authority) in &rows {
            if key == &authority.world && !authority.fresh {
                self.owe(Some(key));
            }
        }
        Ok(())
    }

    /// Materialize only this already-fenced world's creator; ordinary Souls and other worlds are untouched. Only an
    /// owner read from the store just now may hand a world over.
    pub fn materialize_handoff(
        &self,
        pending: &crate::worlds::list::handoff::Pending,
    ) -> Result<(), String> {
        let authority = self
            .authority(Some(&pending.world))
            .map_err(str::to_owned)?
            .ok_or("world-authority-required")?;
        if !authority.fresh {
            return Err("world-authority-unavailable".into());
        }
        if !authority.creator.is_empty() || authority.generation != pending.generation {
            return Err("handoff-stale".into());
        }
        let rows = self
            .registry()
            .map_err(str::to_owned)?
            .ok_or("world-authority-required")?;
        let mut db = self.db.lock().map_err(|_| "store")?;
        let tx = db.transaction().map_err(|_| "store")?;
        let grant = format!(
            "creator-{}",
            crate::accounts::principal_text(pending.creator).replace(':', "-")
        );
        let prior: Option<String> = tx
            .query_row(
                "SELECT account FROM paired_souls_v1 WHERE grant_text=?1",
                params![grant],
                |r| r.get(0),
            )
            .optional()
            .map_err(|_| "store")?;
        if prior.is_some_and(|a| a != pending.account) {
            return Err("handoff-account-mismatch".into());
        }
        let mut q = tx.prepare("SELECT grant_text FROM paired_world_tokens_v1 WHERE world=?1 AND grant_text LIKE 'creator-%'").map_err(|_| "store")?;
        let old = q
            .query_map(params![authority.world], |r| r.get::<_, String>(0))
            .map_err(|_| "store")?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "store")?;
        drop(q);
        tx.execute(
            "DELETE FROM paired_world_tokens_v1 WHERE world=?1 AND grant_text LIKE 'creator-%'",
            params![authority.world],
        )
        .map_err(|_| "store")?;
        for grant in old {
            tx.execute("UPDATE paired_souls_v1 SET device=NULL,token_hash=NULL WHERE grant_text=?1 AND NOT EXISTS(SELECT 1 FROM paired_world_tokens_v1 WHERE grant_text=?1)",params![grant]).map_err(|_| "store")?;
            Pairing::forget_handed(&tx, &grant).map_err(|_| "store")?;
        }
        let grant = format!(
            "creator-{}",
            crate::accounts::principal_text(pending.creator).replace(':', "-")
        );
        tx.execute(
            "INSERT OR IGNORE INTO paired_souls_v1(grant_text,account) VALUES(?1,?2)",
            params![grant, pending.account],
        )
        .map_err(|_| "store")?;
        // An approved old request cannot mint a replacement credential after the handoff.
        let mut q=tx.prepare("SELECT r.code,w.world FROM pair_requests_v1 r JOIN pair_request_worlds_v1 w ON w.code=r.code WHERE r.scope='creator' AND r.state IN ('pending','approved')").map_err(|_|"store")?;
        let requests = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(|_| "store")?
            .collect::<Result<Vec<_>, _>>()
            .map_err(|_| "store")?;
        drop(q);
        for (code, world) in requests {
            if rows.get(&world).is_some_and(|a| a.world == authority.world) {
                tx.execute("UPDATE pair_requests_v1 SET state='refused',refusal='not-the-creator' WHERE code=?1",params![code]).map_err(|_|"store")?;
            }
        }
        tx.commit().map_err(|_| "store")?;
        // The next marker is installed before final CAS. World admission still sees pending until that CAS.
        let mut next = authority;
        next.creator = crate::accounts::principal_text(pending.creator);
        self.world_tokens(&db, &next)
            .map_err(|_| "world-authority-publication".to_owned())?;
        drop(db);
        self.flush(&next.instance, false)
            .map_err(|_| "world-authority-publication".to_owned())?;
        // The recipient is the owner last read from now on: a store that stalls before the finished handoff is read
        // never writes the pending `none` back over it.
        if let Ok(mut owners) = self.owners.lock() {
            owners.remember(&next.instance, (next.creator.clone(), next.generation));
        }
        Ok(())
    }
}
