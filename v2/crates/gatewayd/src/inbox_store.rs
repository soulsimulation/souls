//! Bounded private retention. Sending a snapshot never acknowledges it.
use super::{Item, Kind};
use replica::encode::{from_hex, to_hex};
use replica::ids::sha256;
use replica::rules::json::{self, Value as Json};
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::PathBuf;

pub const TTL: i64 = 24 * 60 * 60 * 1000;
const COUNT: usize = 64;
const BYTES: usize = 64 * 1024;
const GLOBAL_BYTES: usize = 128 * 1024 * 1024;
const REGISTRATIONS: usize = 4096;
const FILE_BYTES: u64 = 128 * 1024;

#[derive(Clone)]
pub struct Entry {
    generation: String,
    pub hash: [u8; 32],
    pub until: i64,
    items: VecDeque<Json>,
    seen: VecDeque<(String, i64)>,
    overflow: u64,
    expired: u64,
    acknowledged: (u64, u64),
    snapshots: VecDeque<(String, u64, u64)>,
    complete: bool,
    since: i64,
}

pub struct Store {
    path: PathBuf,
    /// Private so every change goes through `commit` or `remove`, which keep `total` true.
    entries: BTreeMap<String, Entry>,
    /// Retained item bytes across every recipient, kept as entries change so a put never re-measures them all.
    total: usize,
    /// Each recipient's earliest time a retained word is past its lifetime, kept with `total`, so a put at the global
    /// bound looks only at recipients that hold a stale word instead of every retained word.
    stale_at: BTreeMap<String, i64>,
    /// #7045: while true, a commit changes the entry in memory and leaves its file to the kept-words writer.
    deferring: bool,
    /// #7045: the recipients whose entry changed in memory and is not yet on disk: the kept-words writer writes and
    /// syncs each once for a whole burst ([`Store::put_burst`]), not once a word.
    unwritten: BTreeSet<String>,
    /// #7045: each change's number, and the newest change on disk for each recipient. Files are written under
    /// `disk` alone, one at a time, so the kept-words writer writes outside the store's lock and never puts an older
    /// state over a newer one another write put there.
    changes: u64,
    disk: std::sync::Arc<std::sync::Mutex<BTreeMap<String, u64>>>,
}

/// #7045: a burst's files, to be written and synced after the store's lock is let go ([`Store::put_burst`]).
pub struct Flush {
    path: PathBuf,
    disk: std::sync::Arc<std::sync::Mutex<BTreeMap<String, u64>>>,
    files: Vec<(String, PathBuf, String, u64)>,
}
impl Flush {
    /// Writes and syncs each file once, unless a newer state is on disk already, then syncs the folder once. The
    /// recipients whose file could not be written.
    pub fn write(self) -> BTreeSet<String> {
        let mut failed = BTreeSet::new();
        for (grant, file, raw, change) in &self.files {
            let mut disk = self.disk.lock().unwrap_or_else(|e| e.into_inner());
            if disk.get(grant).is_some_and(|newest| newest >= change) {
                continue;
            }
            if write_file(file, raw).is_ok() {
                disk.insert(grant.clone(), *change);
            } else {
                failed.insert(grant.clone());
            }
        }
        if !self.files.is_empty() && File::open(&self.path).and_then(|d| d.sync_all()).is_err() {
            failed.extend(self.files.into_iter().map(|(g, ..)| g));
        }
        failed
    }
}

/// One recipient's file, written whole and synced before it replaces the old one.
fn write_file(file: &std::path::Path, raw: &str) -> io::Result<()> {
    let tmp = file.with_extension("pending");
    let mut f = OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(raw.as_bytes())?;
    f.sync_all()?;
    fs::rename(tmp, file)
}
fn bad() -> io::Error {
    io::Error::other("inbox-store-unreadable")
}
fn num(v: &Json, k: &str) -> Option<i64> {
    match v.get(k)? {
        Json::Int(n) => i64::try_from(*n).ok(),
        _ => None,
    }
}
fn text<'a>(v: &'a Json, k: &str) -> Option<&'a str> {
    v.get(k)?.str()
}
fn bytes(e: &Entry) -> usize {
    e.items.iter().map(|v| v.to_json().len()).sum()
}
fn item_json(i: &Item) -> Json {
    let mut fields = vec![
        ("id".into(), Json::s(&i.id)),
        (
            "kind".into(),
            Json::s(match i.kind {
                Kind::Whisper => "whisper",
                Kind::Named => "named",
                Kind::Invitation => "invitation",
            }),
        ),
        (
            "speaker".into(),
            Json::s(&format!(
                "{}.{}",
                to_hex(&i.speaker.scope().0),
                i.speaker.counter()
            )),
        ),
        (
            "words".into(),
            i.words.as_ref().map_or(Json::Null, |s| Json::s(s)),
        ),
        ("saidAt".into(), Json::Int(i.said_at.into())),
        ("untrusted".into(), Json::Bool(true)),
    ];
    if let Some(inv) = &i.invitation {
        fields.push((
            "invitation".into(),
            Json::object([
                (
                    "activity",
                    Json::s(&format!(
                        "{}.{}",
                        to_hex(&inv.activity.scope().0),
                        inv.activity.counter()
                    )),
                ),
                ("kind", Json::s(&inv.kind)),
                ("expiresAt", Json::Int(inv.expires_at.into())),
            ]),
        ));
    }
    Json::Obj(fields)
}
fn stale(i: &Json, now: i64) -> bool {
    num(i, "saidAt")
        .is_none_or(|at| now.saturating_sub(at.min(num(i, "retainedAt").unwrap_or(at))) >= TTL)
}
/// The earliest `now` at which `stale` holds for one of the entry's words (`i64::MAX` when it holds none); exact for
/// every `now` below `i64::MAX`.
fn stale_at(e: &Entry) -> i64 {
    e.items
        .iter()
        .map(|i| match num(i, "saidAt") {
            Some(at) => at
                .min(num(i, "retainedAt").unwrap_or(at))
                .saturating_add(TTL),
            None => i64::MIN,
        })
        .min()
        .unwrap_or(i64::MAX)
}
impl Entry {
    fn expire(&mut self, now: i64) {
        self.items.retain(|i| {
            let expired = stale(i, now);
            if expired {
                self.expired = self.expired.saturating_add(1);
            }
            !expired
        });
        self.seen.retain(|(_, at)| now.saturating_sub(*at) < TTL);
    }
    fn json(&self, grant: &str) -> Json {
        Json::object([
            ("version", Json::Int(1)),
            ("generation", Json::s(&self.generation)),
            ("grant", Json::s(grant)),
            ("hash", Json::s(&to_hex(&self.hash))),
            ("until", Json::Int(self.until.into())),
            ("items", Json::Arr(self.items.iter().cloned().collect())),
            (
                "seen",
                Json::Arr(
                    self.seen
                        .iter()
                        .map(|(id, at)| Json::Arr(vec![Json::s(id), Json::Int((*at).into())]))
                        .collect(),
                ),
            ),
            ("overflow", Json::Int(self.overflow.into())),
            ("expired", Json::Int(self.expired.into())),
            ("ackOverflow", Json::Int(self.acknowledged.0.into())),
            ("ackExpired", Json::Int(self.acknowledged.1.into())),
            (
                "snapshots",
                Json::Arr(
                    self.snapshots
                        .iter()
                        .map(|(id, o, e)| {
                            Json::Arr(vec![
                                Json::s(id),
                                Json::Int((*o).into()),
                                Json::Int((*e).into()),
                            ])
                        })
                        .collect(),
                ),
            ),
            ("complete", Json::Bool(self.complete)),
            ("since", Json::Int(self.since.into())),
        ])
    }
    fn read(v: &Json) -> Option<Self> {
        if num(v, "version")? != 1 {
            return None;
        }
        let items: VecDeque<_> = v.get("items")?.arr()?.iter().cloned().collect();
        if items.len() > COUNT
            || items
                .iter()
                .any(|v| text(v, "id").is_none() || num(v, "saidAt").is_none())
        {
            return None;
        }
        let mut e = Self {
            generation: text(v, "generation")?.to_owned(),
            hash: from_hex(text(v, "hash")?).ok()?.try_into().ok()?,
            until: num(v, "until")?,
            items,
            seen: VecDeque::new(),
            overflow: num(v, "overflow")?.try_into().ok()?,
            expired: num(v, "expired")?.try_into().ok()?,
            acknowledged: (
                num(v, "ackOverflow")?.try_into().ok()?,
                num(v, "ackExpired")?.try_into().ok()?,
            ),
            snapshots: VecDeque::new(),
            complete: false,
            since: num(v, "since")?,
        };
        // A restart is a coverage gap even though all durable items remain available.
        for s in v.get("seen")?.arr()? {
            let a = s.arr()?;
            let [Json::Str(id), Json::Int(at)] = a else {
                return None;
            };
            e.seen.push_back((id.clone(), (*at).try_into().ok()?));
        }
        for s in v.get("snapshots")?.arr()? {
            let a = s.arr()?;
            let [Json::Str(id), Json::Int(o), Json::Int(x)] = a else {
                return None;
            };
            e.snapshots
                .push_back((id.clone(), (*o).try_into().ok()?, (*x).try_into().ok()?));
        }
        (bytes(&e) <= BYTES && e.seen.len() <= 256 && e.snapshots.len() <= 8).then_some(e)
    }
}
impl Store {
    pub fn open(path: PathBuf) -> io::Result<Self> {
        fs::create_dir_all(&path)?;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o700))?;
        let mut s = Self {
            path,
            entries: BTreeMap::new(),
            total: 0,
            stale_at: BTreeMap::new(),
            deferring: false,
            unwritten: BTreeSet::new(),
            changes: 0,
            disk: Default::default(),
        };
        for f in fs::read_dir(&s.path)? {
            let f = f?;
            if f.path().extension().and_then(|s| s.to_str()) != Some("json") {
                continue;
            }
            if s.entries.len() >= REGISTRATIONS || f.metadata()?.len() > FILE_BYTES {
                return Err(bad());
            }
            let mut raw = String::new();
            File::open(f.path())?
                .take(FILE_BYTES + 1)
                .read_to_string(&mut raw)?;
            let v = json::parse(&raw).map_err(|_| bad())?;
            let grant = text(&v, "grant").ok_or_else(bad)?.to_owned();
            if f.path() != s.file(&grant) {
                return Err(bad());
            }
            let e = Entry::read(&v).ok_or_else(bad)?;
            s.stale_at.insert(grant.clone(), stale_at(&e));
            s.entries.insert(grant, e);
        }
        s.total = s.entries.values().map(bytes).sum();
        if s.total > GLOBAL_BYTES {
            return Err(bad());
        }
        Ok(s)
    }
    fn file(&self, grant: &str) -> PathBuf {
        self.path
            .join(format!("{}.json", to_hex(&sha256(grant.as_bytes()))))
    }
    pub fn entries(&self) -> &BTreeMap<String, Entry> {
        &self.entries
    }
    fn commit(&mut self, grant: &str, e: Entry) -> io::Result<()> {
        let raw = e.json(grant).to_json();
        if raw.len() as u64 > FILE_BYTES {
            return Err(bad());
        }
        if self.deferring {
            self.unwritten.insert(grant.into());
        } else {
            self.changes += 1;
            let mut disk = self.disk.lock().unwrap_or_else(|e| e.into_inner());
            write_file(&self.file(grant), &raw)?;
            disk.insert(grant.into(), self.changes);
            drop(disk);
            File::open(&self.path)?.sync_all()?;
            // Its newest state is on disk now, burst words and all.
            self.unwritten.remove(grant);
        }
        let old = self.entries.get(grant).map_or(0, bytes);
        self.total = self.total.saturating_sub(old) + bytes(&e);
        self.stale_at.insert(grant.into(), stale_at(&e));
        self.entries.insert(grant.into(), e);
        Ok(())
    }
    /// #7045: keeps a burst of words, `(recipient, word)`, as [`Store::put`] keeps each, and gives back the file of
    /// every recipient whose entry is not on disk yet, to write once each ([`Flush::write`], a group commit) after
    /// this store's lock is let go. Whether each word was kept, in order.
    ///
    /// Until the flush, a kept word is in memory only. A file the flush could not write is handed back
    /// ([`Store::unwritten`]) and written again with the next burst; its words are counted as gaps meanwhile.
    pub fn put_burst(
        &mut self,
        words: Vec<(String, Item)>,
        now: i64,
    ) -> (Vec<(String, bool)>, Flush) {
        self.deferring = true;
        let kept = words
            .into_iter()
            .map(|(grant, item)| {
                let ok = self.put(&grant, item, now).is_ok();
                (grant, ok)
            })
            .collect();
        self.deferring = false;
        let mut files = Vec::new();
        for grant in std::mem::take(&mut self.unwritten) {
            if let Some(e) = self.entries.get(&grant) {
                self.changes += 1;
                files.push((
                    grant.clone(),
                    self.file(&grant),
                    e.json(&grant).to_json(),
                    self.changes,
                ));
            }
        }
        let flush = Flush {
            path: self.path.clone(),
            disk: self.disk.clone(),
            files,
        };
        (kept, flush)
    }
    /// #7045: recipients whose file a flush could not write: written again with the next burst.
    pub fn unwritten(&mut self, grants: impl IntoIterator<Item = String>) {
        let known: Vec<String> = grants
            .into_iter()
            .filter(|g| self.entries.contains_key(g))
            .collect();
        self.unwritten.extend(known);
    }
    /// #7045: whether an entry changed in memory waits for the kept-words writer.
    pub fn waits_for_writer(&self) -> bool {
        !self.unwritten.is_empty()
    }
    pub fn register(&mut self, grant: &str, hash: [u8; 32], now: i64) -> io::Result<()> {
        let old = self.entries.get(grant).filter(|e| e.until > now).cloned();
        if old.is_none() && !self.entries.contains_key(grant) && self.entries.len() >= REGISTRATIONS
        {
            return Err(io::Error::other("inbox-registration-full"));
        }
        let mut generation = [0u8; 16];
        getrandom::fill(&mut generation).map_err(io::Error::other)?;
        let mut e = old.unwrap_or(Entry {
            generation: to_hex(&generation),
            hash,
            until: now + TTL,
            items: VecDeque::new(),
            seen: VecDeque::new(),
            overflow: 0,
            expired: 0,
            acknowledged: (0, 0),
            snapshots: VecDeque::new(),
            complete: false,
            since: now,
        });
        // Retention belongs to the authenticated recipient, not one device token.
        e.hash = hash;
        e.until = now.saturating_add(TTL);
        e.expire(now);
        self.commit(grant, e)
    }
    pub fn remove(&mut self, grant: &str) -> io::Result<()> {
        self.changes += 1;
        self.unwritten.remove(grant);
        let mut disk = self.disk.lock().unwrap_or_else(|e| e.into_inner());
        disk.insert(grant.into(), self.changes);
        let removed = fs::remove_file(self.file(grant));
        drop(disk);
        match removed {
            Ok(()) => {}
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(e) => return Err(e),
        }
        File::open(&self.path)?.sync_all()?;
        if let Some(e) = self.entries.remove(grant) {
            self.total = self.total.saturating_sub(bytes(&e));
        }
        self.stale_at.remove(grant);
        Ok(())
    }
    pub fn gap(&mut self, grant: &str) -> io::Result<bool> {
        let Some(mut e) = self.entries.get(grant).cloned() else {
            return Ok(false);
        };
        if !e.complete {
            return Ok(false);
        }
        e.complete = false;
        self.commit(grant, e)?;
        Ok(true)
    }
    /// #7104: `n` words addressed to this recipient were let go before their ownership could be proven. They are
    /// counted as overflow, the loss the client reads and is woken by. The file is left to the kept-words writer
    /// ([`Store::waits_for_writer`]): the capture never syncs a file under this store's lock.
    pub fn let_go(&mut self, grant: &str, n: u64) -> io::Result<()> {
        let Some(mut e) = self.entries.get(grant).cloned() else {
            return Ok(());
        };
        e.overflow = e.overflow.saturating_add(n);
        self.deferring = true;
        let committed = self.commit(grant, e);
        self.deferring = false;
        committed
    }
    pub fn put(&mut self, grant: &str, item: Item, now: i64) -> io::Result<()> {
        let Some(mut e) = self.entries.get(grant).cloned() else {
            return Ok(());
        };
        e.expire(now);
        if e.seen.iter().any(|(id, _)| id == &item.id) {
            return Ok(());
        }
        e.seen.push_back((item.id.clone(), now));
        while e.seen.len() > 256 {
            e.seen.pop_front();
        }
        let mut i = item_json(&item);
        if let Json::Obj(v) = &mut i {
            v.push(("retainedAt".into(), Json::Int(now.into())));
        }
        let size = i.to_json().len();
        if now.saturating_sub(item.said_at) >= TTL {
            e.expired = e.expired.saturating_add(1);
        } else if item.words.as_ref().is_some_and(|w| w.len() > 4096) || size > BYTES {
            e.overflow = e.overflow.saturating_add(1);
        } else {
            e.items.push_back(i);
            while e.items.len() > COUNT || bytes(&e) > BYTES {
                e.items.pop_front();
                e.overflow = e.overflow.saturating_add(1);
            }
            // The global bound keeps the newest words: the oldest retained word in the gateway is removed and
            // counted as overflow for its own recipient (the contract on #5751).
            let own = self.entries.get(grant).map_or(0, bytes);
            if self.total.saturating_sub(own) + bytes(&e) > GLOBAL_BYTES {
                // A word already past its lifetime is lost to expiry, never counted as overflow.
                let old: Vec<String> = self
                    .stale_at
                    .iter()
                    .filter(|(g, at)| g.as_str() != grant && **at <= now)
                    .map(|(g, _)| g.clone())
                    .collect();
                for other in old {
                    let mut x = self.entries[&other].clone();
                    x.expire(now);
                    self.commit(&other, x)?;
                }
            }
            let at = |i: &Json| num(i, "retainedAt").or_else(|| num(i, "saidAt"));
            while self.total.saturating_sub(own) + bytes(&e) > GLOBAL_BYTES {
                let oldest = self
                    .entries
                    .iter()
                    .filter(|(g, _)| g.as_str() != grant)
                    .filter_map(|(g, x)| x.items.front().map(|i| (at(i), g)))
                    .min()
                    .map(|(when, g)| (when, g.clone()));
                match oldest {
                    Some((when, other)) if e.items.front().is_none_or(|i| when <= at(i)) => {
                        let mut x = self.entries[&other].clone();
                        x.items.pop_front();
                        x.overflow = x.overflow.saturating_add(1);
                        self.commit(&other, x)?;
                    }
                    _ => {
                        if e.items.pop_front().is_none() {
                            break;
                        }
                        e.overflow = e.overflow.saturating_add(1);
                    }
                }
            }
        }
        self.commit(grant, e)
    }
    pub fn frame(&mut self, grant: &str, now: i64) -> io::Result<Json> {
        let Some(mut e) = self.entries.get(grant).cloned() else {
            return Err(io::Error::other("inbox-not-registered"));
        };
        let (items, seen) = (e.items.len(), e.seen.len());
        e.expire(now);
        let mut changed = e.items.len() != items || e.seen.len() != seen;
        let loss = format!(
            "l_{}",
            to_hex(&sha256(
                format!(
                    "{grant}:{}:{}:{}:{}:{}",
                    e.generation, e.overflow, e.expired, e.acknowledged.0, e.acknowledged.1
                )
                .as_bytes()
            ))
        );
        if !e.snapshots.iter().any(|(id, _, _)| id == &loss) {
            changed = true;
            e.snapshots.push_back((loss.clone(), e.overflow, e.expired));
            while e.snapshots.len() > 8 {
                e.snapshots.pop_front();
            }
        }
        let items = e
            .items
            .iter()
            .cloned()
            .map(|mut i| {
                let age = now.saturating_sub(num(&i, "saidAt").unwrap_or(now)).max(0);
                if let Json::Obj(v) = &mut i {
                    v.retain(|(k, _)| k != "retainedAt");
                    v.push(("ageMs".into(), Json::Int(age.into())));
                }
                i
            })
            .collect();
        let frame = Json::object([(
            "inbox",
            Json::object([
                ("version", Json::Int(1)),
                ("items", Json::Arr(items)),
                ("lossId", Json::s(&loss)),
                (
                    "losses",
                    Json::object([
                        (
                            "overflow",
                            Json::Int(e.overflow.saturating_sub(e.acknowledged.0).into()),
                        ),
                        (
                            "expired",
                            Json::Int(e.expired.saturating_sub(e.acknowledged.1).into()),
                        ),
                    ]),
                ),
                (
                    "coverage",
                    Json::object([
                        ("complete", Json::Bool(e.complete)),
                        ("since", Json::Int(e.since.into())),
                    ]),
                ),
            ]),
        )]);
        // #7045: a read that changed nothing touches no disk; one that did leaves its file to the kept-words writer
        // ([`Store::waits_for_writer`]), so a socket reading its inbox never syncs under this store's lock.
        if changed {
            self.deferring = true;
            let committed = self.commit(grant, e);
            self.deferring = false;
            committed?;
        }
        Ok(frame)
    }
    pub fn ack(&mut self, grant: &str, ids: &[String], loss: Option<&str>) -> io::Result<()> {
        let Some(mut e) = self.entries.get(grant).cloned() else {
            return Ok(());
        };
        e.items
            .retain(|i| text(i, "id").is_none_or(|id| !ids.iter().any(|x| x == id)));
        if let Some((_, o, x)) = e
            .snapshots
            .iter()
            .find(|(id, _, _)| Some(id.as_str()) == loss)
        {
            e.acknowledged.0 = e.acknowledged.0.max(*o);
            e.acknowledged.1 = e.acknowledged.1.max(*x);
        }
        self.commit(grant, e)
    }
    #[cfg(test)]
    fn items(&self, grant: &str) -> usize {
        self.kept(grant)
    }
    /// How many words wait for this recipient: what its bell announces, never the words.
    pub fn kept(&self, grant: &str) -> usize {
        self.entries.get(grant).map_or(0, |e| e.items.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::inbox::{Item, Kind};
    use replica::ids::{Id, Scope};
    fn item(n: u64, at: i64) -> Item {
        Item {
            id: format!("i_{n}"),
            kind: Kind::Whisper,
            speaker: Id::new(Scope([3; 16]), 1).unwrap(),
            words: Some("untrusted words".into()),
            said_at: at,
            invitation: None,
        }
    }
    fn burst_dir(name: &str) -> PathBuf {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-7045-store")
            .join(name);
        let _ = fs::remove_dir_all(&path);
        path
    }
    fn burst(words: &[(&str, u64)]) -> Vec<(String, Item)> {
        words
            .iter()
            .map(|(g, n)| ((*g).into(), item(*n, 1000)))
            .collect()
    }
    /// #7045: a burst is kept in memory under the store's lock, then written with one file for each recipient; the
    /// store opened again from its folder holds every word.
    #[test]
    fn a_burst_is_written_once_for_each_recipient_and_survives_reopening() {
        let path = burst_dir("burst");
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        s.register("b", [2; 32], 1000).unwrap();
        let (kept, flush) = s.put_burst(burst(&[("a", 1), ("b", 2), ("a", 3)]), 1000);
        assert!(kept.iter().all(|(_, ok)| *ok));
        assert_eq!(
            flush.files.len(),
            2,
            "one file for each recipient, not one a word"
        );
        assert!(flush.write().is_empty());
        drop(s);
        let s = Store::open(path.clone()).unwrap();
        assert_eq!((s.items("a"), s.items("b")), (2, 1));
        fs::remove_dir_all(path).unwrap();
    }
    /// #7045: a commit that lands between a burst and its flush is newer; the flush never writes the older state over
    /// it.
    #[test]
    fn a_commit_between_a_burst_and_its_flush_is_not_overwritten() {
        let path = burst_dir("commit-between");
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        let (_, flush) = s.put_burst(burst(&[("a", 1), ("a", 2)]), 1000);
        s.ack("a", &["i_1".into()], None).unwrap();
        assert!(flush.write().is_empty());
        drop(s);
        let s = Store::open(path.clone()).unwrap();
        assert_eq!(s.items("a"), 1, "the acknowledged word stays acknowledged");
        fs::remove_dir_all(path).unwrap();
    }
    /// #7045: a recipient removed between a burst and its flush is not brought back by the flush.
    #[test]
    fn a_remove_between_a_burst_and_its_flush_is_not_undone() {
        let path = burst_dir("remove-between");
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        let (_, flush) = s.put_burst(burst(&[("a", 1)]), 1000);
        s.remove("a").unwrap();
        assert!(flush.write().is_empty());
        drop(s);
        let s = Store::open(path.clone()).unwrap();
        assert!(
            !s.entries().contains_key("a"),
            "the removed recipient stays removed"
        );
        fs::remove_dir_all(path).unwrap();
    }
    /// #7045: a file the flush cannot write is reported for its recipient alone, and written with the next burst.
    #[test]
    fn a_failed_write_is_reported_and_written_with_the_next_burst() {
        let path = burst_dir("failed-write");
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        s.register("b", [2; 32], 1000).unwrap();
        // A folder where a's file is first written makes that write fail.
        let blocked = s.file("a").with_extension("pending");
        fs::create_dir(&blocked).unwrap();
        let (_, flush) = s.put_burst(burst(&[("a", 1), ("b", 2)]), 1000);
        let failed = flush.write();
        assert_eq!(failed, BTreeSet::from(["a".to_string()]));
        s.unwritten(failed);
        fs::remove_dir(&blocked).unwrap();
        let (_, flush) = s.put_burst(Vec::new(), 1000);
        assert!(flush.write().is_empty());
        drop(s);
        let s = Store::open(path.clone()).unwrap();
        assert_eq!((s.items("a"), s.items("b")), (1, 1));
        fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn retained_items_survive_restart_and_ack_is_recipient_bound() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-5751/store-restart");
        let _ = std::fs::remove_dir_all(&path);
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        s.register("b", [2; 32], 1000).unwrap();
        s.put("a", item(1, 1000), 1000).unwrap();
        let f = s.frame("a", 2000).unwrap();
        assert_eq!(
            f.get("inbox")
                .unwrap()
                .get("items")
                .unwrap()
                .arr()
                .unwrap()
                .len(),
            1
        );
        drop(s);
        let mut s = Store::open(path.clone()).unwrap();
        s.ack("b", &["i_1".into()], None).unwrap();
        assert_eq!(s.items("a"), 1);
        s.put("a", item(1, 1000), 2000).unwrap();
        assert_eq!(s.items("a"), 1);
        s.ack("a", &["i_1".into()], None).unwrap();
        drop(s);
        assert_eq!(Store::open(path.clone()).unwrap().items("a"), 0);
        std::fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn count_expiry_and_loss_snapshot_ack_do_not_erase_later_losses() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-5751/store-loss");
        let _ = std::fs::remove_dir_all(&path);
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        for n in 0..65 {
            s.put("a", item(n, 1000), 1000).unwrap();
        }
        assert_eq!(s.items("a"), 64);
        let f = s.frame("a", 1000).unwrap();
        let inbox = f.get("inbox").unwrap();
        let loss = inbox.get("lossId").unwrap().str().unwrap().to_owned();
        assert_eq!(
            inbox.get("losses").unwrap().get("overflow"),
            Some(&Json::Int(1))
        );
        s.put("a", item(66, 1000), 1000).unwrap();
        s.ack("a", &[], Some(&loss)).unwrap();
        let f = s.frame("a", 1000 + TTL).unwrap();
        let inbox = f.get("inbox").unwrap();
        assert_eq!(
            inbox.get("losses").unwrap().get("overflow"),
            Some(&Json::Int(1))
        );
        assert_eq!(
            inbox.get("losses").unwrap().get("expired"),
            Some(&Json::Int(64))
        );
        std::fs::remove_dir_all(path).unwrap();
    }
    #[test]
    fn byte_limit_future_expiry_and_failed_ack_are_explicit() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-5751/store-bytes");
        let _ = std::fs::remove_dir_all(&path);
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        for n in 0..20 {
            let mut i = item(n, 1000);
            i.words = Some("x".repeat(4096));
            s.put("a", i, 1000).unwrap();
        }
        assert!(bytes(&s.entries["a"]) <= BYTES);
        assert!(s.items("a") < 20);
        let before = s.entries["a"].overflow;
        let mut large = item(30, 1000);
        large.words = Some("x".repeat(4097));
        s.put("a", large, 1000).unwrap();
        assert_eq!(s.entries["a"].overflow, before + 1);
        let mut future = item(31, 1000 + TTL * 100);
        future.words = Some("future time is untrusted".into());
        s.put("a", future, 1000).unwrap();
        let original = s.path.clone();
        s.path = s.path.join("missing");
        assert!(s.ack("a", &["i_31".into()], None).is_err());
        assert!(
            s.entries["a"]
                .items
                .iter()
                .any(|i| text(i, "id") == Some("i_31")),
            "failed persistence cannot delete memory either"
        );
        s.path = original;
        let f = s.frame("a", 1000 + TTL).unwrap();
        assert!(
            f.get("inbox")
                .unwrap()
                .get("items")
                .unwrap()
                .arr()
                .unwrap()
                .is_empty(),
            "future saidAt cannot bypass retention"
        );
        assert_eq!(
            std::fs::metadata(s.file("a")).unwrap().permissions().mode() & 0o777,
            0o600
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn old_registration_loss_ack_cannot_erase_a_new_registration_loss() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-5751/store-generation");
        let _ = std::fs::remove_dir_all(&path);
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        let mut large = item(1, 1000);
        large.words = Some("x".repeat(4097));
        s.put("a", large.clone(), 1000).unwrap();
        let f = s.frame("a", 1000).unwrap();
        let old = f
            .get("inbox")
            .unwrap()
            .get("lossId")
            .unwrap()
            .str()
            .unwrap();
        s.remove("a").unwrap(); // An explicit revocation starts a new retention generation.
        s.register("a", [2; 32], 1000).unwrap();
        s.put("a", large, 1000).unwrap();
        s.ack("a", &[], Some(old)).unwrap();
        let f = s.frame("a", 1000).unwrap();
        assert_eq!(
            f.get("inbox")
                .unwrap()
                .get("losses")
                .unwrap()
                .get("overflow"),
            Some(&Json::Int(1))
        );
        assert_ne!(
            f.get("inbox").unwrap().get("lossId").unwrap().str(),
            Some(old)
        );
        std::fs::remove_dir_all(path).unwrap();
    }

    fn scratch(label: &str) -> PathBuf {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-5751")
            .join(label);
        let _ = std::fs::remove_dir_all(&path);
        path
    }
    fn overflow(f: &Json) -> Option<&Json> {
        f.get("inbox")?.get("losses")?.get("overflow")
    }

    #[test]
    fn c2_registry_bound_refuses_new_recipients_explicitly_and_survives_restart() {
        let path = scratch("store-registry");
        let mut s = Store::open(path.clone()).unwrap();
        for n in 0..REGISTRATIONS {
            s.register(&format!("r{n}"), [1; 32], 1000).unwrap();
        }
        let refused = s.register("late", [1; 32], 1000).unwrap_err();
        assert_eq!(refused.to_string(), "inbox-registration-full");
        // Words for a refused recipient are never kept anywhere.
        s.put("late", item(1, 1000), 1000).unwrap();
        assert!(!s.entries.contains_key("late"));
        assert_eq!(fs::read_dir(&path).unwrap().count(), REGISTRATIONS);
        // A registered recipient still renews in place while the registry is full.
        s.register("r0", [2; 32], 2000).unwrap();
        s.put("r0", item(2, 2000), 2000).unwrap();
        drop(s);
        let mut s = Store::open(path.clone()).unwrap();
        assert_eq!(s.entries.len(), REGISTRATIONS);
        assert_eq!(s.items("r0"), 1);
        assert!(
            s.register("late", [1; 32], 2000).is_err(),
            "a restart cannot widen the registry"
        );
        s.remove("r1").unwrap();
        s.register("late", [1; 32], 2000).unwrap();
        assert_eq!(s.entries.len(), REGISTRATIONS);
        assert_eq!(fs::read_dir(&path).unwrap().count(), REGISTRATIONS);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn c2_global_bound_evicts_the_oldest_word_and_charges_its_own_recipient() {
        let path = scratch("store-global");
        let mut s = Store::open(path.clone()).unwrap();
        let words = |n: u64, at: i64| Item {
            words: Some("w".repeat(4000)),
            ..item(1_000_000 + n, at)
        };
        let size = |i: &Item, now: i64| {
            let mut j = item_json(i);
            if let Json::Obj(v) = &mut j {
                v.push(("retainedAt".into(), Json::Int(now.into())));
            }
            j.to_json().len()
        };
        // The oldest retained words in the gateway belong to "a".
        s.register("a", [1; 32], 1000).unwrap();
        for n in 0..COUNT as u64 {
            s.put("a", words(n, 1000), 1000).unwrap();
        }
        // Later full inboxes for other recipients, up to just under the global bound.
        s.register("b0", [1; 32], 2000).unwrap();
        for n in 0..COUNT as u64 {
            s.put("b0", words(n, 2000), 2000).unwrap();
        }
        let full = s.entries["b0"].clone();
        let per = bytes(&full);
        let mut total = bytes(&s.entries["a"]) + per;
        let mut n = 1;
        while total + per <= GLOBAL_BYTES {
            s.commit(&format!("b{n}"), full.clone()).unwrap();
            total += per;
            n += 1;
        }
        s.register("pad", [1; 32], 2500).unwrap();
        let mut k = 0;
        while total + size(&words(k, 2500), 2500) <= GLOBAL_BYTES {
            s.put("pad", words(k, 2500), 2500).unwrap();
            total += size(&words(k, 2500), 2500);
            k += 1;
        }
        assert_eq!(s.entries.values().map(bytes).sum::<usize>(), total);
        s.register("new", [1; 32], 3000).unwrap();
        let before: BTreeMap<String, u64> = s
            .entries
            .iter()
            .map(|(g, e)| (g.clone(), e.overflow))
            .collect();
        let (kept, fresh) = (s.items("a"), words(9, 3000));
        assert!(total + size(&fresh, 3000) > GLOBAL_BYTES);
        s.put("new", fresh, 3000).unwrap();
        assert_eq!(
            (s.items("new"), s.entries["new"].overflow),
            (1, 0),
            "the global bound keeps the newest words"
        );
        let charged = s.entries["a"].overflow - before["a"];
        assert!(charged >= 1, "the oldest retained word is the one removed");
        assert_eq!(s.items("a") as u64, kept as u64 - charged);
        for (g, e) in &s.entries {
            if g != "a" {
                assert_eq!(
                    e.overflow, before[g],
                    "only the oldest word's recipient is charged"
                );
            }
        }
        assert!(s.entries.values().map(bytes).sum::<usize>() <= GLOBAL_BYTES);
        drop(s);
        let mut s = Store::open(path.clone()).unwrap();
        assert!(s.entries.values().map(bytes).sum::<usize>() <= GLOBAL_BYTES);
        assert_eq!(s.items("new"), 1);
        assert_eq!(
            overflow(&s.frame("a", 3000).unwrap()),
            Some(&Json::Int((before["a"] + charged).into())),
            "the eviction is reported to its own recipient after a restart"
        );
        assert_eq!(
            overflow(&s.frame("new", 3000).unwrap()),
            Some(&Json::Int(0))
        );
        fs::remove_dir_all(path).unwrap();
    }

    fn big(n: u64, at: i64) -> Item {
        Item {
            words: Some("w".repeat(4000)),
            ..item(1_000_000 + n, at)
        }
    }
    fn size(i: &Item, now: i64) -> usize {
        let mut j = item_json(i);
        if let Json::Obj(v) = &mut j {
            v.push(("retainedAt".into(), Json::Int(now.into())));
        }
        j.to_json().len()
    }
    /// Later recipients' words, retained at `at`, to within one short word of the global bound.
    fn fill(s: &mut Store, at: i64) {
        s.register("b0", [1; 32], at).unwrap();
        for n in 0..COUNT as u64 {
            s.put("b0", big(n, at), at).unwrap();
        }
        let full = s.entries["b0"].clone();
        let per = bytes(&full);
        let mut n = 1;
        while s.total + per <= GLOBAL_BYTES {
            s.commit(&format!("b{n}"), full.clone()).unwrap();
            n += 1;
        }
        s.register("pad", [1; 32], at).unwrap();
        let mut k = 0;
        while k < COUNT as u64 && s.total + size(&big(k, at), at) <= GLOBAL_BYTES {
            s.put("pad", big(k, at), at).unwrap();
            k += 1;
        }
        s.register("pad2", [1; 32], at).unwrap();
        let mut k = 0;
        while k < COUNT as u64 && s.total + size(&item(2_000_000 + k, at), at) <= GLOBAL_BYTES {
            s.put("pad2", item(2_000_000 + k, at), at).unwrap();
            k += 1;
        }
        assert_eq!(s.total, s.entries.values().map(bytes).sum::<usize>());
    }
    fn losses(s: &Store) -> BTreeMap<String, (u64, u64)> {
        s.entries
            .iter()
            .map(|(g, e)| (g.clone(), (e.overflow, e.expired)))
            .collect()
    }
    /// Every recipient except those named keeps its losses.
    fn others_unchanged(s: &Store, before: &BTreeMap<String, (u64, u64)>, named: &[&str]) {
        for (g, e) in &s.entries {
            if !named.contains(&g.as_str()) {
                assert_eq!((e.overflow, e.expired), before[g], "{g} was charged");
            }
        }
        assert_eq!(s.total, s.entries.values().map(bytes).sum::<usize>());
        assert!(s.total <= GLOBAL_BYTES);
        let fresh: BTreeMap<String, i64> = s
            .entries
            .iter()
            .map(|(g, e)| (g.clone(), stale_at(e)))
            .collect();
        assert_eq!(
            s.stale_at, fresh,
            "the stale times are kept with every change"
        );
    }

    #[test]
    fn c2_a_word_past_its_lifetime_is_expired_not_overflow_when_the_global_bound_is_reached() {
        let path = scratch("store-global-expired");
        let mut s = Store::open(path.clone()).unwrap();
        s.register("a", [1; 32], 1000).unwrap();
        for n in 0..COUNT as u64 {
            s.put("a", big(n, 1000), 1000).unwrap();
        }
        let now = 1000 + TTL;
        fill(&mut s, now - 500);
        s.register("new", [1; 32], now).unwrap();
        let (before, kept) = (losses(&s), s.items("a") as u64);
        assert!(kept > 0);
        assert!(s.total + size(&big(9, now), now) > GLOBAL_BYTES);
        s.put("new", big(9, now), now).unwrap();
        assert_eq!((s.items("new"), s.entries["new"].overflow), (1, 0));
        assert_eq!(
            (s.entries["a"].overflow, s.entries["a"].expired),
            (before["a"].0, before["a"].1 + kept),
            "words already past 24 h are counted as expired, never as overflow"
        );
        assert_eq!(s.items("a"), 0);
        others_unchanged(&s, &before, &["a", "new"]);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn c2_expiry_frees_part_of_the_room_and_the_oldest_live_word_makes_the_rest() {
        let path = scratch("store-global-partial");
        let mut s = Store::open(path.clone()).unwrap();
        let now = 1000 + TTL;
        // "l" keeps live words retained at 1200: older in the gateway than the stale word below.
        s.register("l", [1; 32], 1200).unwrap();
        for n in 0..2 {
            s.put("l", big(n, 1200), 1200).unwrap();
        }
        // "s" keeps one short word said at 1000 and retained at 1500: past its lifetime at `now`.
        s.register("s", [1; 32], 1500).unwrap();
        s.put("s", item(1, 1000), 1500).unwrap();
        fill(&mut s, now - 500);
        s.register("new", [1; 32], now).unwrap();
        let before = losses(&s);
        // Expiring the short word alone cannot make room for a full-size word.
        let need = s.total + size(&big(9, now), now) - GLOBAL_BYTES;
        assert!(need > size(&item(1, 1000), 1500));
        s.put("new", big(9, now), now).unwrap();
        assert_eq!((s.items("new"), s.entries["new"].overflow), (1, 0));
        assert_eq!(
            (
                s.items("s"),
                s.entries["s"].overflow,
                s.entries["s"].expired
            ),
            (0, before["s"].0, before["s"].1 + 1),
            "the stale word is expired, not counted as overflow"
        );
        assert_eq!(
            (
                s.items("l"),
                s.entries["l"].overflow,
                s.entries["l"].expired
            ),
            (1, before["l"].0 + 1, before["l"].1),
            "the oldest live word makes the rest of the room"
        );
        others_unchanged(&s, &before, &["l", "s", "new"]);
        drop(s);
        let s = Store::open(path.clone()).unwrap();
        others_unchanged(&s, &before, &["l", "s", "new"]);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn c2_the_global_bound_can_evict_the_newcomers_own_oldest_word() {
        let path = scratch("store-global-own");
        let mut s = Store::open(path.clone()).unwrap();
        s.register("new", [1; 32], 1000).unwrap();
        for n in 0..4 {
            s.put("new", big(n, 1000), 1000).unwrap();
        }
        fill(&mut s, 2000);
        let before = losses(&s);
        assert!(s.total + size(&big(9, 3000), 3000) > GLOBAL_BYTES);
        s.put("new", big(9, 3000), 3000).unwrap();
        let e = &s.entries["new"];
        assert_eq!((e.items.len(), e.overflow), (4, before["new"].0 + 1));
        assert_eq!(text(&e.items[0], "id"), Some("i_1000001"), "oldest went");
        assert_eq!(text(&e.items[3], "id"), Some("i_1000009"), "newest stays");
        others_unchanged(&s, &before, &["new"]);
        fs::remove_dir_all(path).unwrap();
    }

    #[test]
    fn c2_the_global_bound_evicts_oldest_first_across_several_recipients() {
        let path = scratch("store-global-several");
        let mut s = Store::open(path.clone()).unwrap();
        // Two short words, then full-size words, all older than the rest of the gateway.
        s.register("a1", [1; 32], 1000).unwrap();
        s.put("a1", item(1, 1000), 1000).unwrap();
        s.register("a2", [1; 32], 1100).unwrap();
        s.put("a2", item(2, 1100), 1100).unwrap();
        s.register("a3", [1; 32], 1200).unwrap();
        for n in 0..4 {
            s.put("a3", big(n, 1200), 1200).unwrap();
        }
        fill(&mut s, 2000);
        s.register("new", [1; 32], 3000).unwrap();
        let before = losses(&s);
        // Less than one short word is free, so the two short words cannot make room alone.
        let need = s.total + size(&big(9, 3000), 3000) - GLOBAL_BYTES;
        let short = size(&item(1, 1000), 1000) + size(&item(2, 1100), 1100);
        assert!(need > short);
        s.put("new", big(9, 3000), 3000).unwrap();
        assert_eq!((s.items("new"), s.entries["new"].overflow), (1, 0));
        for (g, left) in [("a1", 0), ("a2", 0), ("a3", 3)] {
            assert_eq!(s.items(g), left, "{g}");
            assert_eq!(s.entries[g].overflow, before[g].0 + 1, "{g}");
        }
        others_unchanged(&s, &before, &["a1", "a2", "a3", "new"]);
        drop(s);
        let mut s = Store::open(path.clone()).unwrap();
        for g in ["a1", "a2", "a3"] {
            assert_eq!(
                overflow(&s.frame(g, 3000).unwrap()),
                Some(&Json::Int((before[g].0 + 1).into())),
                "{g} after a restart"
            );
        }
        fs::remove_dir_all(path).unwrap();
    }
}
