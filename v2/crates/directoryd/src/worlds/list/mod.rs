//! The list of worlds, and making one from it (Engine v2 W3, #2799).
//!
//! 1. **One object, one read.** Every world made through the directory has a row in one object, `world-list`:
//!    `{"worlds": [{name, label, template, lineage, zone, creator, made}]}`, written after G9's create on condition of
//!    the version read. Each list request reads this one authoritative object, including operator archive changes;
//!    it asks no world anything, so it wakes none. Awake or asleep comes from the
//!    world records this machine's directory has cached, never from the store or a world.
//! 2. **Create** takes a name, a template and the creator's label, and runs G9's create
//!    ([`crate::worlds::create`]) with the starter: the fork, in its own process (`worldd fork`).
//! 3. **A request key.** Each create carries the page's key for that one click. Creates are made one at a time, and
//!    the answer is kept by key, so the same key twice makes one world and answers the second with the first's world.
//! 4. **Per-account limits** ([`Limits`], today's): five worlds an account; an account in its first day two, and one
//!    an hour. A refusal names the limit and when to retry. They stop abuse and count toward no bar. They count only
//!    worlds made through New world: an imported world (its row's template [`IMPORTED`], [`register`]) counts toward
//!    no account's limits. Completed archives free ownership allowance but still count toward first-day creation
//!    limits; unfinished operations retain their allowance. A site owner ([`SITE_OWNERS_ENV`]) has none.
//! 5. **The label is free text, not identity.** A label already on another account's world is refused.
//! 6. **A world's settings** (W9, #2827), today's two owner switches, by its creator alone: `unlisted` takes the row
//!    off the list (the row's flag alone: it wakes no world), and `closed` closes it to visitors (today's one travel
//!    switch; it refuses nothing until travel exists, X9). Each is a field of the row, written on condition of the
//!    version read, and the list shows it from this machine's copy at once. An unlisted world stays on its own
//!    creator's list, signed in ([`Worlds::list_for`], #3698), and on nobody else's.
//! 7. **The list's picture** (G10, #2800), set by the creator with the settings, from a shot: it passes G6's check
//!    and hold point with [`PICTURE_BYTES`] and [`PICTURE_SIDE`], is kept stripped of metadata, and is one field of
//!    the world's row, `picture`, a `data:` URL; a row without one lists `picture: null`.
//! 8. **The welcome** (#3702), set by the creator ([`Worlds::set_welcome`]): words a visitor is shown on arrival, one
//!    field of the row, `welcome`, so the list carries it and a Soul's pairing answer names it.
//! 9. **The Souls in it now** (26 Nov), `souls` on each row: what the world's `health.json` says (worldd's count of
//!    the Souls embodied there, written every 2 s), asked of its machine's host agent (`souls`, #6591), at most every
//!    [`SOULS_EVERY`] seconds a world, outside the directory's lock, so the list still asks no world anything. Each
//!    machine is asked on its own thread: one that does not answer within its 2 s lists no Souls for its worlds and
//!    holds no other machine's. A world with no such file (never started), or one written more than [`SOULS_FRESH`]
//!    seconds ago (not running now), lists `souls: null`. The home page's card shows it. `activities` beside it
//!    (#6808) comes from the same answer under the same rule: the started joint activities with two or more members
//!    in the world's public copy (worldd's stream writer counts them every 10 s of world time); `activities: null`
//!    when the file does not say or is not fresh.
//! 10. **A create ends** (27 Nov). A create the placement has not finished within [`PLACE_WITHIN`] of its `made` is
//!     asked of the placement once more ([`Start::probe`]): placed, its row is ready; not placed, it ends, its row
//!     taken off the list and its name record removed, and its click is answered `create-failed`. Every create checks
//!     the others ([`Worlds::end_stale_creates`]), and so does the directory at its start, so no unplaced name is held
//!     for good. A placement not known (its status unreadable or unparseable, or written in the last ten minutes)
//!     keeps the create, and so does a row any ready row shares a name and lineage with. The name record goes only after
//!     the row itself was removed and a second probe still finds no placement. The probe asks the placement of the
//!     machine the row names (`status` of its host agent, #6591), wherever the directory runs; a machine that does not
//!     answer is not known, so its creates are kept. The placement re-reads the create's records after writing its
//!     status; they are sent with the request (#7105) and hold for a bound that ends at least
//!     [`crate::host::RECORDS_FOR`] before rule 10 may act, so no placement is asked in a create's last two minutes.
//! 11. **The machine's room** (#5491). A new create the machine cannot hold is refused `world-limit-machine`, for
//!     every account, site owners too: the directory reads its own slice's live numbers at that moment ([`fit`]).

pub mod archive;
pub mod fit;
pub mod handoff;
pub mod http;
mod placement;
pub mod register;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use replica::effects::{Refusal, read_id};
use replica::encode::{Name, Value, decode, from_hex, to_hex};
use replica::ids::{Id, sha256};
use serde_json::{Value as Json, json};

use crate::accounts::{principal_text, random};
use crate::directory::store::{R, Store, When, refuse};
use crate::directory::{Claim, Directory};
use crate::worlds::create::{Create, NameRecord, Source, create};

/// The list's one object.
pub const KEY: &str = "world-list";
/// The template an imported world's row names ([`register`]): made by no create, so it counts toward no limit.
pub const IMPORTED: &str = "imported";
/// The site's owners, canonical account ids, comma separated (the variable the ops page and the launcher read): no
/// limit of rule 4 applies to them.
pub const SITE_OWNERS_ENV: &str = "SIM_SITE_OWNERS";
/// The folder the list is kept in when no bucket is set ([`from_env`]), and its default.
pub const WORLD_STORE_ENV: &str = "DIRECTORYD_WORLD_STORE";
pub const WORLD_STORE_DEFAULT: &str = "directory";
/// The most bytes a world's list picture may have, after its metadata is stripped (rule 7).
pub const PICTURE_BYTES: u64 = 131_072;
/// The longest side of a world's list picture, px (rule 7).
pub const PICTURE_SIDE: u64 = 1280;
/// The most characters a world's welcome may have (#3702).
pub const WELCOME_MOST: usize = 500;
/// How old, in seconds, the Souls the list gives may be (rule 9).
pub const SOULS_EVERY: u64 = 30;
/// A world's `health.json` written longer ago than this, in seconds, gives no Souls (rule 9).
pub const SOULS_FRESH: u64 = 120;
/// The most name records one request reads at once (#8068): a creator's worlds' records are read side by side.
pub const READ_TOGETHER: usize = 16;

/// A file as the list's picture (rule 7): G6's check with the picture's limits, then the hold point; the stripped
/// bytes as a `data:` URL, or the refusal's name.
pub fn list_picture(file: &[u8]) -> Result<String, String> {
    let limits = assets::check::Limits {
        bytes: PICTURE_BYTES,
        image_bytes: PICTURE_BYTES,
        side: PICTURE_SIDE,
        textures: 1,
        pixels: PICTURE_SIDE * PICTURE_SIDE,
        ..assets::check::Limits::default()
    };
    let checked = assets::check::check(file, &limits).map_err(|r| r.code.to_string())?;
    if checked.format == assets::check::Format::Glb {
        return Err("picture-format".into());
    }
    let checked = std::sync::Arc::new(checked);
    match assets::hold::judge(
        std::sync::Arc::new(assets::hold::NoClassifier),
        checked.clone(),
        assets::hold::CLASSIFY_WITHIN,
    ) {
        assets::hold::Verdict::Allow => {}
        assets::hold::Verdict::Hold(_) => return Err("picture-held".into()),
        assets::hold::Verdict::Reject(_) => return Err("picture-rejected".into()),
    }
    let mut b = crate::accounts::b64url(&checked.bytes)
        .replace('-', "+")
        .replace('_', "/");
    b.push_str(&"=".repeat((4 - b.len() % 4) % 4));
    Ok(format!("data:image/{};base64,{b}", checked.format.name()))
}

/// How long, in seconds from its `made`, a create may stay unplaced (rule 10). Past it, a create the placement never
/// finished ends: the same click is refused `create-failed`, the row leaves the list and the name is free again.
pub const PLACE_WITHIN: u64 = 15 * 60;

/// Per-account limits (rule 4), as settings.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Worlds an account may have.
    pub most: usize,
    /// How long an account is new, seconds.
    pub new_for: u64,
    /// Worlds a new account may make.
    pub new_most: usize,
    /// Seconds a new account waits between two worlds.
    pub new_gap: u64,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            most: 5,
            new_for: 24 * 3600,
            new_most: 2,
            new_gap: 3600,
        }
    }
}

/// A limit's refusal: its name, the limit in words, and seconds until a retry can pass (`None`: not by waiting).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Over {
    pub name: &'static str,
    pub limit: String,
    pub retry_after: Option<u64>,
}

impl Limits {
    /// Whether an account may create, given its occupied allowance and all its creation times (archives included).
    pub fn check(
        &self,
        account_made: u64,
        occupied: usize,
        made: &[u64],
        now: u64,
    ) -> Result<(), Over> {
        if occupied >= self.most {
            return Err(Over {
                name: "world-limit",
                limit: format!("{} worlds an account", self.most),
                retry_after: None,
            });
        }
        let new_until = account_made + self.new_for;
        if now < new_until {
            if made.len() >= self.new_most {
                return Err(Over {
                    name: "world-limit-new-account",
                    limit: format!("{} worlds in an account's first day", self.new_most),
                    retry_after: Some(new_until - now),
                });
            }
            if let Some(last) = made.iter().max()
                && now < last + self.new_gap
            {
                return Err(Over {
                    name: "world-limit-hourly",
                    limit: "one world an hour in an account's first day".into(),
                    retry_after: Some((last + self.new_gap - now).min(new_until - now)),
                });
            }
        }
        Ok(())
    }
}

/// A create, as the page sends it.
#[derive(Clone, Debug)]
pub struct Ask {
    /// The page's key for one click.
    pub key: String,
    pub name: String,
    pub template: String,
    pub label: String,
    /// The world's time zone (#8253), an IANA name its creator chose: put on its row ([`TIME_ZONE`]) from its
    /// create, so it starts on it the first time. Not part of the click's identity: a retry of the click keeps the
    /// first ask's.
    pub time_zone: Option<String>,
}

/// What the starter is asked to start: G9's fork of `template` as the world `name`, under `lineage`, through its
/// creator.
pub struct Start<'a> {
    pub name: &'a str,
    pub template: &'a Path,
    pub lineage: [u8; 16],
    pub creator: Id,
    pub claim: Option<&'a Claim>,
    /// Stable, creator-bound durable request identity.
    pub request: &'a str,
    /// Only ask whether this world was placed (Ok) or not (`world-starting`); nothing is started. Any other refusal is
    /// not known. A probe names no request: it is matched by name and lineage.
    pub probe: bool,
    /// The machine the world's row names (`None`: this one), whose host agent places it.
    pub machine: Option<&'a str>,
    /// What its placement places it from, sent with the request (#7105): `intent` (the stored create), `name` (the
    /// name's record, hex) and `row` (the list row's name, lineage, zone and creator). `None` on a probe.
    pub records: Option<&'a Json>,
    /// When rule 10 may end this create (its `made` and [`PLACE_WITHIN`]), if it may: the starter, at the moment it
    /// sends the request, bounds how long the records hold so the placement's re-read comes before it.
    pub place_by: Option<u64>,
}

pub type Starter = Box<dyn Fn(&Start) -> R<()> + Send + Sync>;

/// A published template: its folder and its manifest's lineage and zone (`{1: name, 2: lineage, 3: zone, 4: hash}`).
#[derive(Clone, Debug)]
pub struct Template {
    pub dir: PathBuf,
    pub lineage: [u8; 16],
    pub zone: Id,
}

impl Template {
    pub fn read(dir: &Path) -> R<Template> {
        let path = dir.join("template");
        let bytes = std::fs::read(&path)
            .or_else(|e| refuse("template-io", format!("{}: {e}", path.display())))?;
        let v = decode(&bytes)
            .or_else(|e| refuse("encoding", e.to_string()))?
            .value;
        let Value::Map(m) = v else {
            return refuse("template-not-a-manifest", path.display().to_string());
        };
        let (Some(Value::Bytes(l)), Some(zone)) = (m.get(&2), m.get(&3)) else {
            return refuse("template-not-a-manifest", path.display().to_string());
        };
        let Ok(lineage) = <[u8; 16]>::try_from(l.as_slice()) else {
            return refuse("template-not-a-manifest", path.display().to_string());
        };
        Ok(Template {
            dir: dir.to_owned(),
            lineage,
            zone: read_id(zone)?,
        })
    }
}

struct Inner<S: Store> {
    dir: Directory<S>,
}

/// The list and create, over one directory.
pub struct Worlds<S: Store> {
    inner: Mutex<Inner<S>>,
    /// The directory's store, read without the list's lock (#7591): a read that answers a request (the list, a
    /// creator's worlds, a world's owner) writes nothing, and the list's rows and records carry their own versions, so it
    /// never waits behind another request's reads, nor holds one up.
    reads: S,
    handoffs: Mutex<()>,
    /// The cached copy of [`KEY`]: its version and rows (rule 1).
    cache: Mutex<Option<(String, Vec<Json>)>>,
    /// The name records read, by world name (#8068). A record is written once and never changed, and is removed only
    /// after its row (rule 10, which drops it here too), so one kept here is used for a row of its own
    /// lineage without reading it again; a row of another lineage (the name taken again) reads it again. A record changed
    /// by hand in the store is seen after the directory restarts.
    records: Mutex<BTreeMap<String, NameRecord>>,
    pub templates: BTreeMap<String, Template>,
    pub limits: Limits,
    /// Rule 4: accounts no limit applies to ([`SITE_OWNERS_ENV`]).
    pub site_owners: std::collections::BTreeSet<String>,
    starter: Starter,
    /// Read-only placement confirmation and publication for an interrupted create, when the host path is configured.
    recovery: Option<recovery::Placement>,
    /// The host agent of every world machine (#6591): where a world is placed, and its Souls asked (rule 9).
    pub hosts: Option<crate::host::Hosts>,
    /// Rule 9: the counts asked of the worlds' machines: when (seconds), and by world folder.
    counts_read: Mutex<(u64, BTreeMap<String, Counts>)>,
    /// Rule 11: what one more world is counted at, and the slice whose numbers are read (`None`: not checked).
    pub fit: fit::Fit,
    pub slice: Option<PathBuf>,
}

/// A world's folder name from its row: `<lineage hex>-<zone scope hex>-<zone counter>` (`worldd serve`'s).
fn folder_of(row: &Json) -> Option<String> {
    let lineage = row.get("lineage")?.as_str()?;
    let (scope, counter) = row.get("zone")?.as_str()?.split_once(':')?;
    Some(format!("{lineage}-{scope}-{counter}"))
}

/// What a world's `health.json` counts (rule 9): the Souls embodied in it and its started joint activities, each
/// none when the file does not say.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub souls: Option<u64>,
    pub activities: Option<u64>,
}

/// What a world's `health.json` counts (rule 9), as its machine's host agent says (`souls`), if it was written within
/// [`SOULS_FRESH`] seconds: an older file is a world not running there now (asleep, stopped or moved away).
fn counts_of_answer(answer: &Json) -> Counts {
    let fresh = answer
        .get("age_ms")
        .and_then(Json::as_u64)
        .is_some_and(|age| age / 1000 <= SOULS_FRESH);
    if !fresh {
        return Counts::default();
    }
    let n = |k: &str| answer.get(k).and_then(Json::as_u64);
    Counts {
        souls: n("souls"),
        activities: n("activities"),
    }
}

fn row_creator(row: &Json) -> Option<&str> {
    row.get("creator").and_then(Json::as_str)
}

impl<S: Store> Worlds<S> {
    pub fn new(
        dir: Directory<S>,
        templates: BTreeMap<String, Template>,
        starter: Starter,
    ) -> Worlds<S>
    where
        S: Clone,
    {
        Worlds {
            reads: dir.store.clone(),
            inner: Mutex::new(Inner { dir }),
            handoffs: Mutex::new(()),
            cache: Mutex::new(None),
            records: Mutex::new(BTreeMap::new()),
            templates,
            limits: Limits::default(),
            site_owners: Default::default(),
            starter,
            recovery: None,
            hosts: None,
            counts_read: Mutex::new((0, BTreeMap::new())),
            fit: fit::Fit::default(),
            slice: None,
        }
    }

    /// Rule 9: each world's counts (`(folder, machine)`), asked again once [`SOULS_EVERY`] seconds have passed since
    /// the last asking, or the clock went back past it (a world not asked before is asked now). Each machine is asked
    /// on its own thread, so one that does not answer never holds the others; once one of its worlds gets no answer,
    /// its other worlds are not asked this time ([`crate::host`] marks it down) and list no Souls; nor are those past one
    /// call's limit (2 s) of asking it in all.
    fn counts_of(&self, worlds: &[(String, Option<String>)], now: u64) -> BTreeMap<String, Counts> {
        let Some(hosts) = &self.hosts else {
            return BTreeMap::new();
        };
        let mut read = self.counts_read.lock().unwrap_or_else(|e| e.into_inner());
        if now < read.0 || now - read.0 >= SOULS_EVERY {
            *read = (now, BTreeMap::new());
        }
        let mut by_machine: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
        for (folder, machine) in worlds {
            if !read.1.contains_key(folder) {
                by_machine
                    .entry(hosts.machine(machine.as_deref()))
                    .or_default()
                    .push(folder);
            }
        }
        let asked: Vec<(String, Counts)> = std::thread::scope(|scope| {
            let threads: Vec<_> = by_machine
                .into_iter()
                .map(|(machine, folders)| {
                    scope.spawn(move || {
                        // One machine's worlds are asked within one call's limit in all: a machine that answers
                        // slowly lists no Souls for the worlds past it, this pass.
                        // A wall-time bound on the asking, not world time.
                        #[allow(clippy::disallowed_methods)]
                        let started = std::time::Instant::now();
                        let mut counts = Vec::new();
                        for folder in folders {
                            #[allow(clippy::disallowed_methods)]
                            let left =
                                crate::host::limit("souls").saturating_sub(started.elapsed());
                            let answer = if left.is_zero() {
                                Counts::default()
                            } else {
                                hosts
                                    .call_within(
                                        Some(machine),
                                        "souls",
                                        &json!({"world": folder}),
                                        left,
                                    )
                                    .map(|a| counts_of_answer(&a))
                                    .unwrap_or_default()
                            };
                            counts.push((folder.to_owned(), answer));
                        }
                        counts
                    })
                })
                .collect();
            threads
                .into_iter()
                .flat_map(|t| t.join().unwrap_or_default())
                .collect()
        });
        read.1.extend(asked);
        worlds
            .iter()
            .map(|(f, _)| (f.clone(), read.1.get(f).copied().unwrap_or_default()))
            .collect()
    }

    /// The lineages (hex) of the worlds whose current creator is `creator`, unlisted and fenced ones too: the worlds a
    /// creator grant's prayers and view token cover (G11, #3335). A world with a handoff pending has no creator.
    pub fn created_by(&self, creator: Id) -> R<Vec<String>>
    where
        S: Sync,
    {
        self.created_by_each(&[creator])?
            .remove(&creator)
            .unwrap_or(Ok(Vec::new()))
    }

    /// [`Worlds::created_by`] for each of `creators`, from one read of the list (#7591: a view token for an account
    /// with several creator grants read it once a grant), outside the list's lock. A world whose ownership cannot be
    /// read (a torn or bad row) is that creator's refusal alone: every other creator's worlds are still answered.
    ///
    /// Their worlds' name records are read side by side, and kept here (#8068: read one after another,
    /// ten worlds made a view token take a bucket read each, 1.5 s).
    pub fn created_by_each(&self, creators: &[Id]) -> R<BTreeMap<Id, R<Vec<String>>>>
    where
        S: Sync,
    {
        let (_, rows) = read_rows(&self.reads)?;
        let mut out: BTreeMap<Id, R<Vec<String>>> =
            creators.iter().map(|c| (*c, Ok(Vec::new()))).collect();
        // Only a row that names one of them and has no handoff pending can have it as its current creator, so only
        // those rows' name records are read (#7586: one bucket read a world on the list made a view token take
        // seconds).
        let theirs: Vec<(Id, &Json)> = rows
            .iter()
            .filter(|r| r.get(handoff::PENDING).is_none())
            .filter_map(|r| {
                let creator = row_creator(r).and_then(crate::accounts::principal_from_text)?;
                out.contains_key(&creator).then_some((creator, r))
            })
            .collect();
        self.read_records(theirs.iter().map(|(_, r)| *r));
        for (creator, row) in theirs {
            let Some(Ok(worlds)) = out.get_mut(&creator) else {
                continue;
            };
            match self.ownership_kept(row) {
                Ok(owner) if owner.creator == Some(creator) => worlds.push(to_hex(&owner.lineage)),
                Ok(_) => {}
                Err(e) => {
                    out.insert(creator, Err(e));
                }
            }
        }
        Ok(out)
    }

    /// [`handoff::ownership`] of `row`, from the name record kept here when it is the record of the row's own lineage,
    /// otherwise read and kept (#8068).
    fn ownership_kept(&self, row: &Json) -> R<handoff::Ownership> {
        let name = row.get("name").and_then(Json::as_str);
        let lineage = row.get("lineage").and_then(Json::as_str);
        let kept = name.and_then(|n| {
            let records = self.records.lock().unwrap_or_else(|e| e.into_inner());
            records
                .get(n)
                .filter(|r| Some(to_hex(&r.lineage).as_str()) == lineage)
                .cloned()
        });
        let record = match (kept, name) {
            (Some(r), _) => r,
            (None, Some(n)) => {
                let r = handoff::record(&self.reads, n)?;
                self.records
                    .lock()
                    .unwrap_or_else(|e| e.into_inner())
                    .insert(n.to_owned(), r.clone());
                r
            }
            (None, None) => return handoff::ownership(&self.reads, row),
        };
        handoff::ownership_of(&record, row)
    }

    /// Reads the name records of `rows`' worlds not kept here yet, at most [`READ_TOGETHER`] at once, and keeps them
    /// (#8068). A record that cannot be read is not kept: [`Worlds::ownership_kept`] reads it again and answers its
    /// refusal.
    fn read_records<'a>(&self, rows: impl Iterator<Item = &'a Json>)
    where
        S: Sync,
    {
        let names: Vec<&str> = {
            let records = self.records.lock().unwrap_or_else(|e| e.into_inner());
            rows.filter_map(|r| {
                let name = r.get("name").and_then(Json::as_str)?;
                let lineage = r.get("lineage").and_then(Json::as_str);
                let kept = records
                    .get(name)
                    .is_some_and(|k| Some(to_hex(&k.lineage).as_str()) == lineage);
                (!kept).then_some(name)
            })
            .collect()
        };
        let lanes = names.len().min(READ_TOGETHER);
        if lanes < 2 {
            return;
        }
        let (store, records, names) = (&self.reads, &self.records, &names);
        std::thread::scope(|scope| {
            for lane in 0..lanes {
                scope.spawn(move || {
                    for name in names.iter().skip(lane).step_by(lanes) {
                        if let Ok(r) = handoff::record(store, name) {
                            records
                                .lock()
                                .unwrap_or_else(|e| e.into_inner())
                                .insert((*name).to_owned(), r);
                        }
                    }
                });
            }
        });
    }

    /// The rows of the worlds `creator` made and still holds, unlisted ones too, as the list shows a row, archived and
    /// archiving ones left out (#7589: the release checks' clean-up finds the worlds they made by it). Read outside
    /// the list's lock, as [`Worlds::created_by_each`] is (#7591); only the rows that name `creator` and have no
    /// handoff pending have their name records read (#7586).
    pub fn mine(&self, creator: Id) -> R<Json> {
        let (_, rows) = read_rows(&self.reads)?;
        let mut out = Vec::new();
        for mut row in rows.into_iter().filter(|r| {
            r.get(handoff::PENDING).is_none()
                && row_creator(r).and_then(crate::accounts::principal_from_text) == Some(creator)
        }) {
            if self.ownership_kept(&row)?.creator == Some(creator) && archive::active(&row).is_ok()
            {
                handoff::public_row(&mut row);
                out.push(row);
            }
        }
        Ok(json!({ "worlds": out }))
    }

    /// Rule 11 (#5491, #6540): the machine a new world goes to, `None` for this one when there are no host agents.
    /// With them, the first machine in the list's order that accepts new worlds and has room for one more beside its
    /// own creates still being placed: this machine by its own slice, another by its host agent's `facts` (a machine
    /// whose agent does not answer is passed over). Numbers that cannot be read are not checked, as on a laptop. No
    /// machine with room: `world-limit-machine`, every machine full.
    fn machine_with_room(&self, rows: &[Json]) -> R<Option<String>> {
        let full = || Refusal {
            name: fit::MACHINE_FULL,
            detail: json!({"limit": fit::MACHINE_FULL_LINE, "retry_after": null}).to_string(),
        };
        let placing = |machine: Option<&str>| {
            rows.iter()
                .filter(|r| r.get("ready") == Some(&Json::Bool(false)))
                .filter(|r| {
                    machine.is_none_or(|m| {
                        self.hosts.as_ref().is_some_and(|h| {
                            h.machine(r.get("machine").and_then(Json::as_str)) == m
                        })
                    })
                })
                .count()
        };
        let here = || self.slice.as_deref().and_then(fit::read);
        let Some(hosts) = &self.hosts else {
            return match here() {
                Some(m) if self.fit.check(&m, placing(None)).is_err() => Err(full()),
                _ => Ok(None),
            };
        };
        for (machine, accepts) in &hosts.machines {
            if !accepts {
                continue;
            }
            let numbers = if *machine == hosts.here {
                here()
            } else {
                match hosts.call(Some(machine), "facts", &json!({})) {
                    Ok(facts) => fit::from_facts(&facts["slice"]),
                    Err(_) => continue,
                }
            };
            if numbers.is_none_or(|m| self.fit.check(&m, placing(Some(machine))).is_ok()) {
                return Ok(Some(machine.clone()));
            }
        }
        Err(full())
    }

    /// Rule 10 for every unplaced create past [`PLACE_WITHIN`] at `now` (seconds): the creates it ended.
    pub fn end_stale_creates(&self, now: u64) -> R<usize> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.end_stale(&mut inner, now)
    }

    fn end_stale(&self, inner: &mut Inner<S>, now: u64) -> R<usize> {
        let (_, rows) = read_rows(&inner.dir.store)?;
        let mut ended = 0;
        for row in &rows {
            if self.end_if_stale(inner, row, now)? {
                ended += 1;
            }
        }
        Ok(ended)
    }

    /// Rule 10 for a click asked again: whether its create ended before (past [`PLACE_WITHIN`], unready, and no row of
    /// its name and lineage left on the list), so the click never makes its world again.
    fn ended(&self, inner: &Inner<S>, row: &Json, now: u64) -> R<bool> {
        let made = row.get("made").and_then(Json::as_u64);
        if row.get("ready") != Some(&Json::Bool(false))
            || made.is_none_or(|m| now < m.saturating_add(PLACE_WITHIN))
        {
            return Ok(false);
        }
        let (_, rows) = read_rows(&inner.dir.store)?;
        if rows
            .iter()
            .any(|r| r.get("name") == row.get("name") && r.get("lineage") == row.get("lineage"))
        {
            return Ok(false);
        }
        // A name record of this lineage still there (a stop between the row's removal and the record's): the click
        // goes on, lists the row again, and a later ask ends it whole.
        let Some(name) = row.get("name").and_then(Json::as_str) else {
            return Ok(true);
        };
        Ok(match inner.dir.store.get(&NameRecord::key(name))? {
            None => true,
            Some(o) => NameRecord::read(&o.bytes).map_or(true, |n| {
                Some(to_hex(&n.lineage).as_str()) != row.get("lineage").and_then(Json::as_str)
            }),
        })
    }

    /// Rule 10 for one row: whether its create ended now. A row that is ready, has no `ready: false`, is within
    /// [`PLACE_WITHIN`] or whose placement is not known stays; one the placement did place is marked ready.
    fn end_if_stale(&self, inner: &mut Inner<S>, row: &Json, now: u64) -> R<bool> {
        let made = row.get("made").and_then(Json::as_u64);
        if row.get("ready") != Some(&Json::Bool(false))
            || made.is_none_or(|m| now < m.saturating_add(PLACE_WITHIN))
        {
            return Ok(false);
        }
        let text = |k| row.get(k).and_then(Json::as_str);
        let (Some(name), Some(lineage_text), Some(creator_text)) =
            (text("name"), text("lineage"), text("creator"))
        else {
            return Ok(false);
        };
        let lineage: Option<[u8; 16]> = from_hex(lineage_text).ok().and_then(|b| b.try_into().ok());
        let (Some(lineage), Some(creator)) =
            (lineage, crate::accounts::principal_from_text(creator_text))
        else {
            return Ok(false);
        };
        let template = text("template")
            .and_then(|t| self.templates.get(t))
            .map(|t| t.dir.clone())
            .unwrap_or_default();
        let ours = |r: &Json| {
            r.get("name").and_then(Json::as_str) == Some(name)
                && r.get("lineage").and_then(Json::as_str) == Some(lineage_text)
        };
        let same = |r: &Json| ours(r) && r.get("ready") == Some(&Json::Bool(false));
        let probe = || match (self.starter)(&Start {
            name,
            template: &template,
            lineage,
            creator,
            claim: None,
            request: "",
            probe: true,
            machine: text("machine"),
            records: None,
            place_by: None,
        }) {
            Ok(()) => Some(true),
            Err(e) if e.name == "world-starting" => Some(false),
            Err(_) => None,
        };
        let Some(placed) = probe() else {
            return Ok(false);
        };
        let (etag, rows) = read_rows(&inner.dir.store)?;
        if !rows.iter().any(same) {
            // No unready row of this world (another create's, ready, or gone already): nothing ends here, and the
            // name record is never touched (it may name a listed, ready world).
            return Ok(false);
        }
        let ((etag, rows), removed) = write_rows(&inner.dir.store, etag, rows, |rows| {
            if placed {
                for r in rows.iter_mut().filter(|r| same(r)) {
                    r["ready"] = json!(true);
                }
                return Ok(Vec::new());
            }
            // Only while no row of this world is ready: then the unready one alone goes.
            if rows.iter().any(|r| ours(r) && !same(r)) {
                return Ok(Vec::new());
            }
            let removed: Vec<Json> = rows.iter().filter(|r| same(r)).cloned().collect();
            rows.retain(|r| !same(r));
            Ok(removed)
        })?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some((etag, rows));
        if placed || removed.is_empty() {
            return Ok(false);
        }
        // The row went first, then the placement is asked again: a placement writes its status before it re-reads the
        // row (place-created-world.mjs), so one of the two sees the other. A status that appeared meanwhile puts the
        // row back and keeps the name; the placement, seeing the row back, goes on.
        if probe() != Some(false) {
            let (etag, rows) = read_rows(&inner.dir.store)?;
            let (rows, ()) = write_rows(&inner.dir.store, etag, rows, |rows| {
                if !rows
                    .iter()
                    .any(|r| r.get("name").and_then(Json::as_str) == Some(name))
                {
                    rows.extend(removed.iter().cloned());
                }
                Ok(())
            })?;
            *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
            return Ok(false);
        }
        // Matched on name and lineage alone: a pending world handed off has a new row creator, never a new founder.
        if let Some(o) = inner.dir.store.get(&NameRecord::key(name))?
            && NameRecord::read(&o.bytes).is_ok_and(|n| n.lineage == lineage)
        {
            inner.dir.store.delete(&NameRecord::key(name))?;
            self.records
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(name);
        }
        Ok(true)
    }

    /// The list (rule 1): every world's row, with whether it is awake by this machine's cached directory, and the
    /// templates a world may be made from.
    pub fn list(&self) -> R<Json> {
        self.list_for(None)
    }

    /// The list as `viewer` sees it (#3698): the public list, and with a signed-in viewer also the unlisted worlds
    /// that viewer created, each still marked `unlisted`. Nobody else's unlisted world is in it.
    pub fn list_for(&self, viewer: Option<Id>) -> R<Json> {
        // #7591: the list and its records are read outside the list's lock; it is taken below only for this machine's
        // cached directory, which no store read waits on.
        let (_, rows) = read_rows(&self.reads)?;
        let mut kept = Vec::with_capacity(rows.len());
        for r in rows {
            if archive::active(&r).is_err() {
                continue;
            }
            // An unlisted row's name record is read only when the row names the viewer (#7586).
            let shown = r.get("unlisted") != Some(&Json::Bool(true))
                || viewer.is_some_and(|v| {
                    row_creator(&r).and_then(crate::accounts::principal_from_text) == Some(v)
                        && self.ownership_kept(&r).is_ok_and(|o| o.creator == Some(v))
                });
            if shown {
                kept.push(r);
            }
        }
        let mut rows = kept;
        // Locks are taken in one order, the directory then the cached copy.
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for row in &mut rows {
            handoff::public_row(row);
            let awake = (|| {
                let lineage: [u8; 16] = from_hex(row.get("lineage")?.as_str()?)
                    .ok()?
                    .try_into()
                    .ok()?;
                let zone = crate::accounts::principal_from_text(row.get("zone")?.as_str()?)?;
                let rec = inner.dir.cached_world(&lineage, zone)?;
                Some(rec.current().is_some() && rec.wake.is_none())
            })();
            row["awake"] = json!(awake.unwrap_or(false));
            if row.get("picture").is_none() {
                row["picture"] = Json::Null;
            }
        }
        drop(inner);
        // Rule 9: the Souls and the joint activities in each world now, read outside the directory's lock.
        let worlds: Vec<(String, Option<String>)> = rows
            .iter()
            .filter_map(|r| {
                let machine = r.get("machine").and_then(Json::as_str).map(str::to_owned);
                folder_of(r).map(|f| (f, machine))
            })
            .collect();
        let counts = self.counts_of(&worlds, crate::accounts::serve::now());
        for row in &mut rows {
            let c = folder_of(row)
                .and_then(|f| counts.get(&f).copied())
                .unwrap_or_default();
            row["souls"] = json!(c.souls);
            row["activities"] = json!(c.activities);
        }
        Ok(json!({"worlds": rows, "templates": self.templates.keys().collect::<Vec<_>>()}))
    }

    /// Makes a world for `creator` (an account made at `account_made`), at `now` (seconds): rules 2 to 5.
    pub fn create(
        &self,
        ask: &Ask,
        creator: Id,
        account_made: u64,
        now: u64,
    ) -> Result<Json, Refusal> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.make(&mut inner, ask, creator, account_made, now, true)
    }

    /// [`Worlds::create`] for the signed-in `account`: a site owner ([`Worlds::site_owners`]) has no limits.
    pub fn create_for(
        &self,
        ask: &Ask,
        creator: Id,
        account: &str,
        account_made: u64,
        now: u64,
    ) -> Result<Json, Refusal> {
        let limited = !self.site_owners.contains(account);
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.make(&mut inner, ask, creator, account_made, now, limited)
    }

    fn make(
        &self,
        inner: &mut Inner<S>,
        ask: &Ask,
        creator: Id,
        account_made: u64,
        now: u64,
        limited: bool,
    ) -> Result<Json, Refusal> {
        if ask.key.is_empty() || ask.key.len() > 64 {
            return refuse(
                "key-missing",
                "a create carries the page's key for the click, 1 to 64 bytes",
            );
        }
        if ask
            .time_zone
            .as_deref()
            .is_some_and(|z| !is_time_zone_name(z))
        {
            return refuse(
                "time-zone-invalid",
                ask.time_zone.clone().unwrap_or_default(),
            );
        }
        let label = ask.label.trim();
        if label.is_empty() || label.chars().count() > 40 {
            return refuse(
                "label-not-allowed",
                "a creator's label is 1 to 40 characters",
            );
        }
        let Some(template) = self.templates.get(&ask.template) else {
            return refuse("template-missing", ask.template.clone());
        };
        let who = principal_text(creator);
        let request = to_hex(&sha256(format!("{who}:{}", ask.key).as_bytes()));
        let intent_key = format!("world-create/{request}");
        let fingerprint =
            json!({"name": ask.name, "template": ask.template, "label": label, "creator": who});
        let mut intent = match inner.dir.store.get(&intent_key)? {
            Some(o) => {
                let value: Json = serde_json::from_slice(&o.bytes)
                    .or_else(|_| refuse("create-intent-invalid", "the stored create request"))?;
                if value.get("ask") != Some(&fingerprint) {
                    return refuse(
                        "create-key-reused",
                        "this click already names a different world request",
                    );
                }
                if self.end_if_stale(inner, &value["row"], now)?
                    || self.ended(inner, &value["row"], now)?
                {
                    return refuse(
                        "create-failed",
                        format!(
                            "{} was not placed within {} minutes; the name is free again",
                            ask.name,
                            PLACE_WITHIN / 60
                        ),
                    );
                }
                value
            }
            None => {
                crate::worlds::create::check_name(&ask.name)?;
                self.end_stale(inner, now)?;
                let (_, rows) = read_rows(&inner.dir.store)?;
                let owned: Vec<_> = rows
                    .iter()
                    .filter(|r| row_creator(r) == Some(&who))
                    .filter(|r| r.get("template").and_then(Json::as_str) != Some(IMPORTED))
                    .collect();
                // Only a completed archive frees a slot. Pending creation, archiving, restoring and unknown
                // states remain charged; retained creation times still enforce the first-day abuse limits.
                let occupied = owned
                    .iter()
                    .filter(|r| {
                        r.get("ready") == Some(&Json::Bool(false))
                            || r.get(archive::FIELD)
                                .and_then(|a| a.get("state"))
                                .and_then(Json::as_str)
                                != Some("archived")
                    })
                    .count();
                let made: Vec<u64> = owned
                    .iter()
                    .filter_map(|r| r.get("made").and_then(Json::as_u64))
                    .collect();
                if limited && let Err(o) = self.limits.check(account_made, occupied, &made, now) {
                    return Err(Refusal {
                        name: o.name,
                        detail: json!({"limit": o.limit, "retry_after": o.retry_after}).to_string(),
                    });
                }
                // Rule 11: the machine it goes to, the first with room (#6540).
                let machine = self.machine_with_room(&rows)?;
                if rows.iter().any(|r| {
                    r.get("label").and_then(Json::as_str) == Some(label)
                        && row_creator(r) != Some(&who)
                }) {
                    return refuse("label-taken", label.to_owned());
                }
                if inner.dir.store.get(&NameRecord::key(&ask.name))?.is_some() {
                    return refuse("name-taken", ask.name.clone());
                }
                let lineage: [u8; 16] = random();
                let mut value = json!({"request": request, "ask": fingerprint, "row": {
                    "name": ask.name, "label": label, "template": ask.template,
                    "lineage": to_hex(&lineage), "zone": principal_text(template.zone),
                    "creator": who, "made": now, "ready": false,
                }});
                if let Some(z) = &ask.time_zone {
                    value["row"][TIME_ZONE] = json!(z);
                }
                // Where it runs (#6591), written once, at placement. A row that names no machine is on this one.
                if let Some(machine) = machine
                    && self.hosts.as_ref().is_some_and(|h| h.here != machine)
                {
                    value["row"]["machine"] = json!(machine);
                }
                inner.dir.store.put(
                    &intent_key,
                    &serde_json::to_vec(&value).unwrap(),
                    When::Absent,
                )?;
                value
            }
        };
        let (_, current_rows) = read_rows(&inner.dir.store)?;
        if let Some(current) = current_rows
            .iter()
            .find(|r| r.get("name").and_then(Json::as_str) == Some(ask.name.as_str()))
        {
            archive::active(current)?;
        }
        let mut row = intent["row"].clone();
        if row.get("ready") == Some(&Json::Bool(true)) {
            return Ok(json!({"world": row, "epoch": 1}));
        }
        let lineage: [u8; 16] = from_hex(row["lineage"].as_str().unwrap_or_default())
            .ok()
            .and_then(|s| s.try_into().ok())
            .ok_or_else(|| Refusal {
                name: "create-intent-invalid",
                detail: "lineage".into(),
            })?;
        if row["zone"] != principal_text(template.zone) || row["creator"] != who {
            return refuse(
                "create-intent-invalid",
                "the template or creator no longer matches",
            );
        }
        let build = placement::build_pin()?;
        let claim = match inner.dir.store.get(&NameRecord::key(&ask.name))? {
            None => Some(
                create(
                    &mut inner.dir,
                    Create {
                        name: &ask.name,
                        creator,
                        source: Source::Template {
                            lineage: template.lineage,
                        },
                        lineage,
                        zone: template.zone,
                        build: &build,
                    },
                    |_| Ok(()),
                )?
                .0,
            ),
            Some(o) => {
                let named = NameRecord::read(&o.bytes)?;
                if named.creator != creator
                    || named.lineage != lineage
                    || named.zone != template.zone
                    || named.source != template.lineage
                {
                    return refuse("name-taken", ask.name.clone());
                }
                // A crash after name reservation may precede the build/claim; the supervisor owns later epochs.
                inner.dir.set_build(&lineage, template.zone, &build)?;
                if inner
                    .dir
                    .world(&lineage, template.zone)?
                    .current()
                    .is_none()
                {
                    Some(inner.dir.claim(&lineage, template.zone)?)
                } else {
                    None
                }
            }
        };
        let (etag, rows) = read_rows(&inner.dir.store)?;
        let (rows, ()) = write_rows(&inner.dir.store, etag, rows, |rows| {
            if let Some(current) = rows.iter().find(|r| r.get("name") == row.get("name")) {
                archive::active(current)?;
            }
            if !rows.iter().any(|r| r.get("name") == row.get("name")) {
                rows.push(row.clone());
            }
            Ok(())
        })?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
        // The world's machine places it from these alone (#7105), never from the directory's store; the starter
        // bounds how long they hold by `place_by`, read on its own clock when it sends them.
        let records = match inner.dir.store.get(&NameRecord::key(&ask.name))? {
            Some(named) => Some(json!({
                "intent": intent,
                "name": to_hex(&named.bytes),
                "row": {"name": row["name"], "lineage": row["lineage"], "zone": row["zone"], "creator": row["creator"]},
            })),
            None => None,
        };
        (self.starter)(&Start {
            name: &ask.name,
            template: &template.dir,
            lineage,
            creator,
            claim: claim.as_ref(),
            request: &request,
            probe: false,
            machine: row.get("machine").and_then(Json::as_str),
            records: records.as_ref(),
            place_by: row
                .get("made")
                .and_then(Json::as_u64)
                .map(|made| made.saturating_add(PLACE_WITHIN)),
        })?;
        row["ready"] = json!(true);
        let (etag, rows) = read_rows(&inner.dir.store)?;
        let (rows, ()) = write_rows(&inner.dir.store, etag, rows, |rows| {
            let found = rows
                .iter_mut()
                .find(|r| r.get("name") == row.get("name"))
                .ok_or_else(|| Refusal {
                    name: "create-intent-invalid",
                    detail: "the world row is absent".into(),
                })?;
            archive::active(found)?;
            // Keep concurrent settings/authority metadata rather than replacing the current row from an old intent.
            found["ready"] = json!(true);
            Ok(())
        })?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
        intent["row"] = row.clone();
        let prior = inner.dir.store.get(&intent_key)?.ok_or_else(|| Refusal {
            name: "create-intent-invalid",
            detail: "the create request is absent".into(),
        })?;
        inner.dir.store.put(
            &intent_key,
            &serde_json::to_vec(&intent).unwrap(),
            When::Is(&prior.etag),
        )?;
        Ok(json!({"world": row, "epoch": 1}))
    }

    /// A world's settings (rules 6 and 7): `creator` sets `unlisted`, `closed` and the list's `picture` (a checked
    /// `data:` URL, [`list_picture`]) on the row of `world` (each may be `None`, left as it is; all `None` reads the
    /// row). Answers the row. Writes the list's one object alone.
    pub fn settings(
        &self,
        world: &str,
        creator: Id,
        unlisted: Option<bool>,
        closed: Option<bool>,
        picture: Option<&str>,
    ) -> Result<Json, Refusal> {
        self.settings_by(world, Some(creator), unlisted, closed, picture)
    }

    /// The operator's `unlisted` (#8240) on the row of `world`, whoever its creator is: what the site's `set-unlisted`
    /// sets for a world with no old twin, asked only on the directory's own machine ([`http::operator_settings`]).
    /// Answers the row as [`Self::settings`] does.
    pub fn operator_unlisted(&self, world: &str, unlisted: bool) -> Result<Json, Refusal> {
        self.settings_by(world, None, Some(unlisted), None, None)
    }

    /// The settings as `by` sets them: its creator, or (`None`) the operator, who may set any row's.
    fn settings_by(
        &self,
        world: &str,
        by: Option<Id>,
        unlisted: Option<bool>,
        closed: Option<bool>,
        picture: Option<&str>,
    ) -> Result<Json, Refusal> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (etag, rows) = read_rows(&inner.dir.store)?;
        let set = |rows: &mut Vec<Json>| -> R<Json> {
            let Some(row) = rows
                .iter_mut()
                .find(|r| r.get("name").and_then(Json::as_str) == Some(world))
            else {
                return refuse("world-missing", world.to_owned());
            };
            if let Some(creator) = by
                && handoff::ownership(&inner.dir.store, row)?.creator != Some(creator)
            {
                return refuse("not-the-creator", world.to_owned());
            }
            for (k, v) in [("unlisted", unlisted), ("closed", closed)] {
                if let Some(v) = v {
                    row[k] = json!(v);
                }
            }
            if let Some(p) = picture {
                row["picture"] = json!(p);
            }
            let mut public = row.clone();
            handoff::public_row(&mut public);
            Ok(public)
        };
        if unlisted.is_none() && closed.is_none() && picture.is_none() {
            return set(&mut rows.clone());
        }
        let (rows, row) = write_rows(&inner.dir.store, etag, rows, set)?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
        Ok(row)
    }

    /// A world's time zone (#8253): the IANA name the site's registry holds for `world`, set on its row as
    /// [`TIME_ZONE`] (`None` clears it), which its world reads at its start ([`time_zone_of`]) for its calendar's
    /// offsets. Only the operator's direct route sets it (`/v1/worlds/operator/time-zone`); a name that is not a zone
    /// name is refused `time-zone-invalid`. With `fill`, a row that already names a zone keeps it (the launcher's
    /// fill at its start never undoes a creator's own choice). Answers the row; one left as it is is not written.
    pub fn set_time_zone(
        &self,
        world: &str,
        zone: Option<&str>,
        fill: bool,
    ) -> Result<Json, Refusal> {
        self.time_zone(world, None, zone, fill)
    }

    /// [`Worlds::set_time_zone`] by the world's creator, from its settings (`time_zone` in
    /// `POST /v1/worlds/settings`): refused `not-the-creator` to anyone else, checked in the same conditional write.
    pub fn creator_time_zone(
        &self,
        world: &str,
        creator: Id,
        zone: Option<&str>,
    ) -> Result<Json, Refusal> {
        self.time_zone(world, Some(creator), zone, false)
    }

    fn time_zone(
        &self,
        world: &str,
        creator: Option<Id>,
        zone: Option<&str>,
        fill: bool,
    ) -> Result<Json, Refusal> {
        if zone.is_some_and(|z| !is_time_zone_name(z)) {
            return refuse("time-zone-invalid", zone.unwrap_or_default().to_owned());
        }
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (etag, rows) = read_rows(&inner.dir.store)?;
        let set = |rows: &mut Vec<Json>| -> R<Json> {
            let Some(row) = rows
                .iter_mut()
                .find(|r| r.get("name").and_then(Json::as_str) == Some(world))
            else {
                return refuse("world-missing", world.to_owned());
            };
            if creator.is_some() && handoff::ownership(&inner.dir.store, row)?.creator != creator {
                return refuse("not-the-creator", world.to_owned());
            }
            let named = row.get(TIME_ZONE).is_some_and(Json::is_string);
            match (zone, row.as_object_mut()) {
                _ if fill && named => {}
                (Some(z), Some(o)) => {
                    o.insert(TIME_ZONE.into(), json!(z));
                }
                (None, Some(o)) => {
                    o.remove(TIME_ZONE);
                }
                _ => {}
            }
            let mut public = row.clone();
            handoff::public_row(&mut public);
            Ok(public)
        };
        let held = rows
            .iter()
            .find(|r| r.get("name").and_then(Json::as_str) == Some(world))
            .map(|r| r.get(TIME_ZONE).and_then(Json::as_str));
        if held == Some(zone) || (fill && matches!(held, Some(Some(_)))) {
            return set(&mut rows.clone());
        }
        let (rows, row) = write_rows(&inner.dir.store, etag, rows, set)?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
        Ok(row)
    }

    /// A world's welcome (rule 8, #3702): `creator` sets the words visitors are shown on arrival; empty words clear
    /// it. At most [`WELCOME_MOST`] characters, no control characters but line breaks (`welcome-too-long`,
    /// `welcome-not-text`). Answers the row.
    pub fn set_welcome(&self, world: &str, creator: Id, words: &str) -> Result<Json, Refusal> {
        let words = words.trim();
        if words.chars().count() > WELCOME_MOST {
            return refuse(
                "welcome-too-long",
                format!("at most {WELCOME_MOST} characters"),
            );
        }
        if words.chars().any(|c| c.is_control() && c != '\n') {
            return refuse("welcome-not-text", "no control characters but line breaks");
        }
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (etag, rows) = read_rows(&inner.dir.store)?;
        let set = |rows: &mut Vec<Json>| -> R<Json> {
            let Some(row) = rows
                .iter_mut()
                .find(|r| r.get("name").and_then(Json::as_str) == Some(world))
            else {
                return refuse("world-missing", world.to_owned());
            };
            if handoff::ownership(&inner.dir.store, row)?.creator != Some(creator) {
                return refuse("not-the-creator", world.to_owned());
            }
            if let Some(o) = row.as_object_mut() {
                if words.is_empty() {
                    o.remove("welcome");
                } else {
                    o.insert("welcome".into(), json!(words));
                }
            }
            let mut public = row.clone();
            handoff::public_row(&mut public);
            Ok(public)
        };
        let (rows, row) = write_rows(&inner.dir.store, etag, rows, set)?;
        *self.cache.lock().unwrap_or_else(|e| e.into_inner()) = Some(rows);
        Ok(row)
    }

    /// The welcome of the world named `world`, if it has one (#3702).
    pub fn welcome_of(&self, world: &str) -> R<Option<String>> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let (_, rows) = read_rows(&inner.dir.store)?;
        Ok(rows
            .iter()
            .find(|r| r.get("name").and_then(Json::as_str) == Some(world))
            .and_then(|r| r.get("welcome")?.as_str().map(str::to_owned)))
    }

    /// Whether `who` is the creator of the world named `world` (`world-missing` when there is none).
    pub fn is_creator(&self, world: &str, who: Id) -> R<bool> {
        Ok(self.ownership(world)?.creator == Some(who))
    }
}

/// The one creator of the world `lineage`/`zone`, as its directory record names it (G1e, #3532): its row in the list
/// gives its name, and the validated mutable authority its current creator. `None` when pending or no row
/// for it, or the name record is missing, malformed or not this world's: authority that does not validate names no
/// creator (refused closed), while a failed store read is an error.
pub fn creator_of<S: Store>(store: &S, lineage: &[u8; 16], zone: Id) -> R<Option<Id>> {
    let (_, rows) = read_rows(store)?;
    let (l, z) = (to_hex(lineage), principal_text(zone));
    let Some(row) = rows.iter().find(|r| {
        r.get("lineage").and_then(Json::as_str) == Some(&l)
            && r.get("zone").and_then(Json::as_str) == Some(&z)
    }) else {
        return Ok(None);
    };
    match handoff::ownership(store, row) {
        Ok(o) => Ok(o.creator),
        Err(e) if e.name.starts_with("handoff-authority") => Ok(None),
        Err(e) => Err(e),
    }
}

/// A row's time zone (#8253): the IANA name its world's calendar takes its offsets from.
pub const TIME_ZONE: &str = "time_zone";

/// Whether `z` reads as an IANA zone name (`America/Los_Angeles`, `UTC`): letters, digits and `/_+-`, no empty or dot
/// part, at most 64 characters. Whether the zone exists is the world's tz database's to say.
pub fn is_time_zone_name(z: &str) -> bool {
    !z.is_empty()
        && z.len() <= 64
        && z.split('/').all(|p| !p.is_empty() && p != "." && p != "..")
        && z.chars()
            .all(|c| c.is_ascii_alphanumeric() || "/_+-".contains(c))
}

/// The time zone the row of the world `lineage`/`zone` names (#8253), read as [`creator_of`] reads its creator: `None`
/// when no row is listed for it or it names none. Given as the row holds it: whether it is a zone is the world's tz
/// database's to say.
pub fn time_zone_of<S: Store>(store: &S, lineage: &[u8; 16], zone: Id) -> R<Option<String>> {
    let (_, rows) = read_rows(store)?;
    let (l, z) = (to_hex(lineage), principal_text(zone));
    Ok(rows
        .iter()
        .find(|r| {
            r.get("lineage").and_then(Json::as_str) == Some(&l)
                && r.get("zone").and_then(Json::as_str) == Some(&z)
        })
        .and_then(|r| r.get(TIME_ZONE).and_then(Json::as_str))
        .map(str::to_owned))
}

fn read_rows<S: Store>(store: &S) -> R<(String, Vec<Json>)> {
    match store.get(KEY)? {
        None => Ok((String::new(), Vec::new())),
        Some(o) => {
            let mut v: Json = serde_json::from_slice(&o.bytes)
                .or_else(|e| refuse("list-not-a-list", e.to_string()))?;
            match v.get_mut("worlds").map(Json::take) {
                Some(Json::Array(rows)) => Ok((o.etag, rows)),
                _ => refuse("list-not-a-list", KEY),
            }
        }
    }
}

/// Changes the rows with `change` and writes them on condition of the version read; a write refused because another
/// machine wrote reads again and changes the new rows.
fn write_rows<S: Store, T>(
    store: &S,
    mut etag: String,
    mut rows: Vec<Json>,
    change: impl Fn(&mut Vec<Json>) -> R<T>,
) -> R<((String, Vec<Json>), T)> {
    for _ in 0..16 {
        let mut next = rows.clone();
        let out = change(&mut next)?;
        let bytes = json!({ "worlds": next }).to_string().into_bytes();
        let when = if etag.is_empty() {
            When::Absent
        } else {
            When::Is(&etag)
        };
        match store.put(KEY, &bytes, when) {
            Ok(e) => return Ok(((e, next), out)),
            Err(e) if e.name == "precondition-failed" => (etag, rows) = read_rows(store)?,
            Err(e) => return Err(e),
        }
    }
    refuse("contended", KEY)
}

/// The starter that runs the fork in its own process: `<worldd> fork --from <template>/ckpt --to <worlds>/<name>
/// --through <creator> --scope <lineage>`.
pub fn worldd_starter(worldd: PathBuf, worlds: PathBuf) -> Starter {
    Box::new(move |s: &Start| {
        if s.probe {
            return refuse(
                "start-failed",
                "this starter cannot say whether a world was placed",
            );
        }
        let out = std::process::Command::new(&worldd)
            .arg("fork")
            .arg("--from")
            .arg(s.template.join("ckpt"))
            .arg("--to")
            .arg(worlds.join(s.name))
            .arg("--through")
            .arg(principal_text(s.creator))
            .arg("--scope")
            .arg(to_hex(&s.lineage))
            .output()
            .or_else(|e| refuse("start-failed", format!("worldd: {e}")))?;
        if !out.status.success() {
            return refuse(
                "start-failed",
                String::from_utf8_lossy(&out.stderr).trim().to_owned(),
            );
        }
        Ok(())
    })
}

/// The site owners [`SITE_OWNERS_ENV`] names: its comma-separated account ids, trimmed, empty ones dropped.
pub fn site_owners(text: &str) -> std::collections::BTreeSet<String> {
    text.split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The list and create the environment names, or `None` when `DIRECTORYD_TEMPLATES` is not set:
/// `DIRECTORYD_TEMPLATES` (a folder of published templates, one folder each), `DIRECTORYD_WORLDS` (where new worlds'
/// folders go), `DIRECTORYD_WORLDD` (the world program). The directory's store is the one W8's environment names, or
/// an in-memory one for a local run.
pub fn from_env(machine: &str) -> Option<R<Worlds<&'static (dyn Store + Send + Sync)>>> {
    let templates = PathBuf::from(std::env::var_os("DIRECTORYD_TEMPLATES")?);
    let run = || -> R<Worlds<&'static (dyn Store + Send + Sync)>> {
        let store: Box<dyn Store + Send + Sync> = match crate::directory::s3::S3::from_env() {
            Some(s) => Box::new(s?),
            None => Box::new(crate::directory::folder::Folder::new(PathBuf::from(
                std::env::var_os(WORLD_STORE_ENV).unwrap_or_else(|| WORLD_STORE_DEFAULT.into()),
            ))),
        };
        let store: &'static (dyn Store + Send + Sync) = Box::leak(store);
        let mut found = BTreeMap::new();
        let entries =
            std::fs::read_dir(&templates).or_else(|e| refuse("template-io", e.to_string()))?;
        for e in entries.flatten() {
            // A folder named as imported rows are is no template: its worlds would count toward no limit (rule 4).
            if e.path().join("template").is_file() && e.file_name() != IMPORTED {
                found.insert(
                    e.file_name().to_string_lossy().into_owned(),
                    Template::read(&e.path())?,
                );
            }
        }
        let var = |k: &str, d: &str| PathBuf::from(std::env::var_os(k).unwrap_or_else(|| d.into()));
        let machine = Name::new(machine).ok_or_else(|| Refusal {
            name: "machine-name",
            detail: machine.to_owned(),
        })?;
        // Every world machine's host agent, this one's too (#6591): the keys are read once, here.
        let hosts = crate::host::configured()
            .or_else(|e| refuse("host-key-missing", e))?
            .clone();
        let placed = std::env::var_os(crate::pairing::PLACED_ENV).map(PathBuf::from);
        let mut worlds = Worlds::new(
            Directory::new(store, machine),
            found,
            placement::starter(hosts.clone(), placed.clone(), crate::accounts::serve::now),
        );
        worlds.recovery = Some(recovery::Placement::new(hosts.clone(), placed));
        worlds.hosts = Some(hosts);
        worlds.fit = fit::Fit::from_env();
        let slice = var(fit::SLICE_ENV, fit::SLICE_DEFAULT);
        eprintln!(
            "directoryd: worlds: {}",
            fit::describe(fit::read(&slice).as_ref())
        );
        worlds.slice = Some(slice);
        // Rule 10 at the start: a create left unplaced by an earlier run ends now, not at the next create.
        match worlds.end_stale_creates(crate::accounts::serve::now()) {
            Ok(0) => {}
            Ok(n) => eprintln!(
                "directoryd: worlds: {n} unplaced create(s) ended (create-failed), their names free"
            ),
            Err(e) => eprintln!(
                "directoryd: worlds: unplaced creates not checked: {}",
                e.name
            ),
        }
        worlds.site_owners = site_owners(&std::env::var(SITE_OWNERS_ENV).unwrap_or_default());
        Ok(worlds)
    };
    Some(run())
}

mod recovery;
#[cfg(test)]
mod recovery_tests;
#[cfg(test)]
mod tests;
