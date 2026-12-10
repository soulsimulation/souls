//! A creator's uploads (0.131 parity L12, #3697): a model or a picture sent to the world through G6's check and hold
//! point (`assets`), and the allowed ones served by hash. On only with `--uploads <dir>`.
//!
//! - **`POST /v2/creator-upload`** with `Authorization: Bearer <creator token>` and the file (GLB, PNG or JPEG) as the
//!   body, at most [`BODY_MOST`] bytes. A Soul's token or none is refused `token.refused` (401). The file is checked
//!   in a child process (`assets-check`, beside this program unless `--assets-check <path>`), stripped of metadata
//!   and passed through the hold point, as `assets::store::Store::upload` does. The answer is `200 {"hash":
//!   "1220<64 hex>", "state": "allowed" | "held", "format": "glb" | "png" | "jpeg", "bytes": n}` (a held upload's
//!   `reason` too), the hash being `souls/upload/1` over the stripped bytes; a refusal is `422 {"refused":
//!   "upload.<name>", "detail": ..}`, and nothing is kept.
//! - **Kept by hash:** an allowed upload's bytes in `<dir>/<hash>`, a held one's in `<dir>/held/<hash>`, so they
//!   outlast a restart. Releasing or removing a held upload is W9's. The bytes are on the disk only: this process
//!   keeps none once written (#6583).
//! - **The folder is the count (#6583):** at start the files of both folders whose names are a hash count against the
//!   world's quota, so a quota holds across a restart; a file already kept counts once. A `<hash>.part` left by a
//!   crash is removed; anything else there is neither counted nor touched.
//! - **The world's quota (#6471):** at most [`MOST_FILES`] files and [`MOST_BYTES`] bytes, allowed and held together,
//!   unless `--uploads-most-files <n>` and `--uploads-most-bytes <n>` (read by [`limits`]). An upload that would pass
//!   either is refused `upload.quota` (422, with the world's `files` and `bytes` and the `most_files` and
//!   `most_bytes`) before its check's child process starts, its body's length counted as its size (the kept bytes are
//!   never more). The same file sent again (its body this gateway kept already, or a clean file the folder holds)
//!   counts nothing and is not refused.
//! - **`GET /v2/uploads`** (the creator's token): the world's files, each `{"hash", "format", "bytes", "state":
//!   "allowed" | "held"}`, with the quota's figures. **`DELETE /v2/uploads/<hash>`** (the creator's token) removes one
//!   and frees its share of the quota, unless a kind the world defines names it (`looks.model: "upload:<hash>"`, read
//!   from the world's own definitions over the sync link): `upload.in-use` (409), naming the kind; `upload.unknown`
//!   (404) for a file the world does not hold; `upload.unchecked` (503) when the world did not say which kinds name it,
//!   or an edit naming it passed here and may still reach the world, and nothing is removed. A helper's token
//!   (`/v2/creator-helper`) neither lists nor removes. A removed file is no longer served here, but copies already served may stay in caches
//!   for up to a year (`GET /v2/uploads/<hash>` is immutable): the answer says so.
//! - **`GET /v2/uploads/<hash>`** serves an allowed upload's bytes, with their type and a year's immutable caching
//!   (the bytes are their hash's); held, removed or unknown is 404. No sign-in: a page draws what a world shows.
//! - **One at a time:** checks run on a blocking thread, one upload at a time per gateway, each logged with its size,
//!   time and outcome, never its bytes.
//! - **Walkable tops (#5916):** once an uploaded GLB's bytes are on the disk, its walkable tops are measured
//!   (`assets::tops`, at the model's own size) in the check's child process, under its memory and time bounds
//!   (`assets::child::Checker::tops`; past them, `tops.limit`), never in this one, one child at a time and never
//!   under the cache's lock. They are
//!   kept by (model SHA-256, fit box, rule version) in a cache of at most [`TOPS_KEPT`] answers, and
//!   answered as `"tops": {"version": 1, "floors": [..], "higher": [..]}`, each row a `geometry.floors` row
//!   (`top_mm`, `size_mm`, `at_mm`, whole mm of the model's frame) a record may carry. A model the rule cannot measure
//!   is kept all the same, and its refusal is answered by name: `"tops": {"refused": "tops.<name>", "detail": ..}`.
//!   Nothing here writes a kind's record: its `geometry.floors` stay the creator's, and floors need `solids_mm` with
//!   them, or a thing of the kind has no walk box (#6000).
//! - **A kind's model (I2, 0.134):** a creator's edit whose kind definition names an uploaded model (`looks.model:
//!   "upload:<hash>"`) is refused `kind.model-unknown` before the world sees it, unless the hash is an allowed upload
//!   here ([`edit_refusal`]); held, unknown or misspelt names are the same refusal.
//! - **Naming and removing are one at a time (#6471):** an edit naming an upload passes [`edit_refusal`] and a removal
//!   marks its file under one lock ([`Naming`]). While a removal is under way, an edit naming that file is refused
//!   `kind.model-unknown`; an edit that passed before is recorded until its expiry (at most [`NAMED_MOST_US`] on, and
//!   [`NAMED_SLACK_US`] after), and a removal that finds no kind naming the file in the world still refuses
//!   `upload.unchecked` until then, so a file is never removed from under a definition on its way. Keeping a file and
//!   removing one both happen under the store's lock, so a removal never counts a file the store counted and has not
//!   yet written, nor removes its `.part`. The file is removed on a task of its own that holds the mark until the file
//!   is gone, so a request dropped meanwhile never unmarks a file still there.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use assets::child::{self, Checker};
use assets::store::{State as Kept, Store, WorldLimits};
use assets::tops;
use axum::body::Bytes;
use axum::extract::{DefaultBodyLimit, Path as UrlPath, State};
use axum::http::{HeaderMap, StatusCode, header};
use axum::response::{IntoResponse, Response};
use replica::edit::Op;
use replica::edit::wire::{VERB, read as read_edit};
use replica::effects::Actor;
use replica::encode::{Value, to_hex};
use replica::ids::{Minter, Scope};
use replica::intents::Intent;
use replica::kinds::defined;
use replica::rules::json;

use crate::Gateway;
use crate::token::{Grant, Token};

/// Where a creator uploads.
pub const PATH: &str = "/v2/creator-upload";
/// Where an allowed upload is served, by its hash, and removed (`DELETE`, the creator's).
pub const SERVE: &str = "/v2/uploads/{hash}";
/// Where the creator lists the world's uploads.
pub const LIST: &str = "/v2/uploads";
/// The world's quota by default (#6471): files, allowed and held together.
pub const MOST_FILES: u64 = 200;
/// The world's quota by default (#6471): bytes, allowed and held together.
pub const MOST_BYTES: u64 = 200_000_000;
/// The most bodies this gateway remembers it kept, to know the same file sent again before its check.
const SENT_KEPT: usize = 4_096;
/// What a removal's answer says of the copies already served.
const CACHED: &str = "copies already served may stay in caches for up to a year";
/// The largest body read: today's 3 MB model limit and a little.
pub const BODY_MOST: usize = 3_100_000;
/// The most measurements of walkable tops kept; past it a model is measured and not kept. Each holds at most
/// `assets::tops::MAX_ROWS` rows of 40 bytes, so the cache stays under about 42 MB.
pub const TOPS_KEPT: usize = 256;

/// The uploads of this gateway's world.
pub struct Uploads {
    dir: PathBuf,
    store: Mutex<Store>,
    checker: Checker,
    tops: Mutex<tops::Cache>,
    measuring: Mutex<()>,
    /// The SHA-256 of each body this gateway kept, and the hash it was kept under (at most [`SENT_KEPT`]).
    sent: Mutex<std::collections::BTreeMap<[u8; 32], String>>,
    naming: Mutex<Naming>,
}

/// The longest an edit naming an upload keeps it from removal after it passed here, µs, whatever its expiry says.
pub const NAMED_MOST_US: i64 = 3_600_000_000;
/// How long past its expiry an edit naming an upload keeps it from removal, µs: one admitted at its expiry is applied
/// within a few ticks.
pub const NAMED_SLACK_US: i64 = 5_000_000;

/// The uploads edits name and those being removed, under one lock (see the module's notes).
#[derive(Default)]
struct Naming {
    /// The hashes whose removal is under way.
    removing: BTreeSet<String>,
    /// Each hash an edit that passed here named, and until when (unix µs) that edit may still reach the world.
    named: BTreeMap<String, i64>,
}

impl Naming {
    /// Whether edits naming `hashes` may go on, at `now`, sent with `expiry`: refused while any is being removed; else
    /// each is recorded as named until the edit's expiry.
    fn passes(&mut self, hashes: &[&str], expiry: i64, now: i64) -> bool {
        if hashes.iter().any(|h| self.removing.contains(*h)) {
            return false;
        }
        self.named.retain(|_, until| *until > now);
        let until = expiry
            .min(now.saturating_add(NAMED_MOST_US))
            .saturating_add(NAMED_SLACK_US);
        for h in hashes {
            let at = self.named.entry((*h).to_owned()).or_insert(until);
            *at = (*at).max(until);
        }
        true
    }

    /// Marks `hash` as being removed: false when another removal of it is under way.
    fn start(&mut self, hash: &str) -> bool {
        self.removing.insert(hash.to_owned())
    }

    /// Until when an edit that passed here may still name `hash`, when that is after `now`.
    fn named_until(&self, hash: &str, now: i64) -> Option<i64> {
        self.named.get(hash).copied().filter(|u| *u > now)
    }
}

/// A removal under way: its hash stays marked until this is dropped. It owns its gateway, so the removal's own task
/// can hold it until the file is gone, whatever becomes of the request.
struct Removing {
    gw: Arc<Gateway>,
    hash: String,
}

impl Drop for Removing {
    fn drop(&mut self) {
        let Some(up) = self.gw.uploads.get() else {
            return;
        };
        up.naming
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .removing
            .remove(&self.hash);
    }
}

impl Uploads {
    /// Uploads kept in `dir` (made if missing), checked by the `assets-check` program at `program`; with `hold`, every
    /// upload is held for review ([`HoldAll`]) instead of passing the shipped classifier, which allows.
    pub fn open(dir: &Path, program: PathBuf, hold: bool) -> Result<Uploads, String> {
        std::fs::create_dir_all(dir.join("held")).map_err(|e| format!("{}: {e}", dir.display()))?;
        if !program.is_file() {
            return Err(format!("no assets-check at {}", program.display()));
        }
        // The store's references are not kept: a page names an upload by its hash (#3697).
        let minter = Minter::new(Scope([0x55; 16]));
        let creator = replica::ids::Id::new(Scope([0; 16]), 1).ok_or("an id")?;
        let checker = Checker::new(program);
        let mut store = Store::new(creator, minter, checker.clone());
        if hold {
            store.classifier = Arc::new(HoldAll);
        }
        store.limits = WorldLimits {
            count: MOST_FILES,
            bytes: MOST_BYTES,
        };
        for folder in [dir.to_owned(), dir.join("held")] {
            count_folder(&folder, &mut store)?;
        }
        Ok(Uploads {
            dir: dir.to_owned(),
            store: Mutex::new(store),
            checker,
            tops: Mutex::new(tops::Cache::new()),
            measuring: Mutex::new(()),
            sent: Mutex::new(std::collections::BTreeMap::new()),
            naming: Mutex::new(Naming::default()),
        })
    }

    /// Removes the file at `path` and counts the folders again into a fresh store with the same limits and hold point,
    /// so the quota is what the folder holds (#6583's rule); both under the store's lock, under which every upload is
    /// counted and written, so no upload is half kept meanwhile. The quota's figures after it.
    fn remove_file(&self, path: &Path) -> Result<(WorldLimits, WorldLimits), String> {
        let mut store = self.store.lock().unwrap_or_else(|e| e.into_inner());
        std::fs::remove_file(path).map_err(|e| format!("not removed: {e}"))?;
        let minter = Minter::new(Scope([0x55; 16]));
        let mut fresh = Store::new(store.creator, minter, store.checker.clone());
        fresh.classifier = store.classifier.clone();
        fresh.classify_within = store.classify_within;
        fresh.limits = store.limits;
        let counted = [self.dir.clone(), self.dir.join("held")]
            .iter()
            .try_for_each(|folder| count_folder(folder, &mut fresh));
        if let Err(e) = counted {
            // The file is gone: the old count stays, one file over, until the next start counts the folders.
            eprintln!("gatewayd: uploads not counted again: {e}");
        } else {
            *store = fresh;
        }
        Ok((store.used(), store.limits))
    }

    /// Whether `body` is a file the world holds already: one this gateway kept (by its body) and still holds, or a
    /// clean file (one the check keeps as sent) the folder holds.
    fn holds(&self, body: &[u8]) -> bool {
        let here = |hash: &str| {
            self.dir.join(hash).is_file() || self.dir.join("held").join(hash).is_file()
        };
        let raw = replica::ids::sha256(body);
        let kept = self
            .sent
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&raw)
            .cloned();
        kept.is_some_and(|h| here(&h))
            || here(&to_hex(
                &replica::ids::Hash::of(replica::ids::Purpose::Upload, body).to_bytes(),
            ))
    }

    /// Remembers that `body` was kept as `hash`.
    fn kept(&self, body: &[u8], hash: &str) {
        let mut sent = self.sent.lock().unwrap_or_else(|e| e.into_inner());
        if sent.len() < SENT_KEPT {
            sent.insert(replica::ids::sha256(body), hash.to_owned());
        }
    }

    /// These uploads under `limits` in place of [`WorldLimits::default`].
    pub fn with_limits(self, limits: WorldLimits) -> Uploads {
        self.store.lock().unwrap_or_else(|e| e.into_inner()).limits = limits;
        self
    }

    /// What the world's limits count now: files, and their bytes.
    pub fn used(&self) -> WorldLimits {
        self.store.lock().unwrap_or_else(|e| e.into_inner()).used()
    }

    /// These uploads with their tops measured by `checker` (its program and bounds) in place of the store's.
    pub fn with_tops_checker(self, checker: Checker) -> Uploads {
        Uploads { checker, ..self }
    }

    /// The walkable tops of `glb` at its own size: kept, or measured now in the check's child process (never in this
    /// one), outside the cache's lock. An answer cut off by the child's bounds (`tops.limit`) is not kept.
    pub fn tops(&self, glb: &[u8]) -> Result<Arc<tops::Tops>, assets::check::Refused> {
        let key = tops::CacheKey::new(glb, None);
        let cache = || self.tops.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(answer) = cache().get(&key) {
            return answer.clone();
        }
        // One child at a time per gateway, as the check runs; the cache stays free meanwhile.
        let one = self.measuring.lock().unwrap_or_else(|e| e.into_inner());
        let answer = self.checker.tops(glb, None).map(Arc::new);
        drop(one);
        let mut kept = cache();
        match &answer {
            Err(r) if r.code == child::TOPS_LIMIT => answer,
            _ if kept.len() >= TOPS_KEPT => answer,
            _ => kept.keep(key, answer),
        }
    }
}

/// Whether `name` is a hash as a file here is named: `1220` and 64 lowercase hex digits.
fn is_hash(name: &str) -> bool {
    name.len() == 68
        && name.starts_with("1220")
        && name
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Counts the hash-named regular files of `folder` into `store`, and removes the `<hash>.part` files a crash left. An
/// unreadable folder stops the start; one entry that cannot be read or removed is said on stderr and passed over, so
/// one bad file never keeps the world's gateway down.
fn count_folder(folder: &Path, store: &mut Store) -> Result<(), String> {
    let entries = std::fs::read_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
    for entry in entries {
        let read = entry.and_then(|e| Ok((e.file_name(), e.path(), e.metadata()?)));
        let (name, path, meta) = match read {
            Ok(r) => r,
            Err(e) => {
                eprintln!(
                    "gatewayd: an upload in {} not counted: {e}",
                    folder.display()
                );
                continue;
            }
        };
        let Ok(name) = name.into_string() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        if name.strip_suffix(".part").is_some_and(is_hash) {
            if let Err(e) = std::fs::remove_file(&path) {
                eprintln!("gatewayd: {name} not removed: {e}");
            }
        } else if is_hash(&name) {
            store.counting(name, meta.len());
        }
    }
    Ok(())
}

/// The world's upload quota from the gateway's arguments: `--uploads-most-files <n>` files and
/// `--uploads-most-bytes <n>` bytes, [`MOST_FILES`] and [`MOST_BYTES`] when absent.
pub fn limits(arg: impl Fn(&str) -> Option<String>) -> Result<WorldLimits, String> {
    let mut limits = WorldLimits {
        count: MOST_FILES,
        bytes: MOST_BYTES,
    };
    for (name, to) in [
        ("--uploads-most-files", &mut limits.count),
        ("--uploads-most-bytes", &mut limits.bytes),
    ] {
        if let Some(v) = arg(name) {
            *to = v
                .parse()
                .map_err(|_| format!("{name} is a whole number, not {v:?}"))?;
        }
    }
    Ok(limits)
}

/// `--uploads-hold`: every upload is held for the owner's review (W9 releases it), none served until then.
pub struct HoldAll;

impl assets::hold::Classifier for HoldAll {
    fn name(&self) -> &str {
        "hold-all"
    }

    fn classify(&self, _: &assets::check::Checked) -> Result<assets::hold::Verdict, String> {
        Ok(assets::hold::Verdict::Hold(
            "held for the owner's review".into(),
        ))
    }
}

/// The routes' body limit.
pub fn limit() -> DefaultBodyLimit {
    DefaultBodyLimit::max(BODY_MOST)
}

fn json(status: StatusCode, body: String) -> Response {
    (
        status,
        [
            (header::CONTENT_TYPE, "application/json"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        body,
    )
        .into_response()
}

fn quoted(s: &str) -> String {
    let mut out = String::from('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if u32::from(c) < 0x20 => out.push_str(&format!("\\u{:04x}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn refuse(status: StatusCode, name: &str, detail: &str) -> Response {
    json(
        status,
        format!(
            "{{\"refused\":{},\"detail\":{}}}",
            quoted(name),
            quoted(detail)
        ),
    )
}

/// `POST /v2/creator-upload`.
pub async fn upload(State(gw): State<Arc<Gateway>>, headers: HeaderMap, body: Bytes) -> Response {
    let Some(up) = gw.uploads.get() else {
        return refuse(
            StatusCode::NOT_FOUND,
            "upload.off",
            "this world takes no uploads",
        );
    };
    let Some((actor, creator)) = creator_of(&gw, &headers) else {
        return refuse(
            StatusCode::UNAUTHORIZED,
            "token.refused",
            "a creator's token uploads",
        );
    };
    let size = body.len();
    // #6471: over the world's quota, refused before the check's child starts; the same file again counts nothing.
    let (used, most) = {
        let store = up.store.lock().unwrap_or_else(|e| e.into_inner());
        (store.used(), store.limits)
    };
    if (used.count >= most.count || used.bytes.saturating_add(size as u64) > most.bytes)
        && !up.holds(&body)
    {
        (gw.log)(&format!(
            "gatewayd: upload of {size} bytes refused upload.quota ({} files, {} bytes of {} and {})",
            used.count, used.bytes, most.count, most.bytes
        ));
        return json(
            StatusCode::UNPROCESSABLE_ENTITY,
            format!(
                "{{\"refused\":\"upload.quota\",\"detail\":{},{}}}",
                quoted(&format!(
                    "this world holds {} files, {} bytes, of at most {} files and {} bytes; this file is {size} bytes: \
                     remove one it no longer uses (god uploads remove <hash>)",
                    used.count, used.bytes, most.count, most.bytes
                )),
                figures(used, most)
            ),
        );
    }
    let sent = body.clone();
    let gw2 = gw.clone();
    let started = crate::times::stamp();
    let done = tokio::task::spawn_blocking(move || {
        let up = gw2.uploads.get().expect("checked above");
        let mut store = up.store.lock().unwrap_or_else(|e| e.into_inner());
        store.creator = creator;
        let (receipt, bytes) = store.upload(actor, &body)?;
        let record = store.record(receipt.reference).cloned();
        // Written under the store's lock, as it was counted: a removal counts the folders under it (#6471).
        let hash = to_hex(&receipt.hash.to_bytes());
        let wrote = match &receipt.state {
            Kept::Allowed => write_once(&up.dir.join(&hash), &bytes),
            Kept::Held(_) => write_once(&up.dir.join("held").join(&hash), &bytes),
            _ => Ok(()),
        };
        Ok::<_, assets::check::Refused>((receipt, record, bytes, wrote))
    })
    .await;
    let ms = crate::times::stamp().saturating_sub(started) / 1000;
    let (receipt, record, kept, wrote) = match done {
        Ok(Ok(r)) => r,
        Ok(Err(r)) => {
            (gw.log)(&format!(
                "gatewayd: upload of {size} bytes refused {} in {ms} ms",
                r.code
            ));
            return refuse(StatusCode::UNPROCESSABLE_ENTITY, r.code, &r.detail);
        }
        Err(_) => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "upload.failed",
                "the check stopped",
            );
        }
    };
    let hash = to_hex(&receipt.hash.to_bytes());
    let (state, reason, bytes) = match &receipt.state {
        Kept::Allowed => ("allowed", None, kept),
        Kept::Held(why) => ("held", Some(why.clone()), kept),
        _ => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "upload.failed",
                "the upload was not kept",
            );
        }
    };
    if let Err(e) = wrote {
        (gw.log)(&format!("gatewayd: upload {hash} not kept: {e}"));
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "upload.not-kept",
            "the upload could not be kept",
        );
    }
    up.kept(&sent, &hash);
    // Measured only once the bytes are on the disk, in the check's child process: whatever the model does, the upload
    // stands as kept.
    let tops = if record
        .as_ref()
        .is_some_and(|r| r.format == assets::check::Format::Glb)
    {
        let (gw2, glb) = (gw.clone(), bytes.clone());
        let measured = tokio::task::spawn_blocking(move || {
            gw2.uploads.get().expect("checked above").tops(&glb)
        })
        .await;
        Some(measured.unwrap_or_else(|_| {
            Err(assets::check::Refused {
                code: child::TOPS_LIMIT,
                measured: None,
                limit: None,
                detail: "the measurement stopped".into(),
            })
        }))
    } else {
        None
    };
    let ms = crate::times::stamp().saturating_sub(started) / 1000;
    let format = record.map_or("", |r| r.format.name());
    (gw.log)(&format!(
        "gatewayd: upload of {size} bytes {state} as {hash} ({format}, {} bytes{}) in {ms} ms",
        bytes.len(),
        match &tops {
            Some(Ok(t)) => format!(
                ", {} floor and {} higher tops",
                t.floors.len(),
                t.higher.len()
            ),
            Some(Err(r)) => format!(", tops refused {}", r.code),
            None => String::new(),
        }
    ));
    json(
        StatusCode::OK,
        format!(
            "{{\"hash\":\"{hash}\",\"state\":\"{state}\",\"format\":\"{format}\",\"bytes\":{}{}{}}}",
            bytes.len(),
            reason.map_or(String::new(), |r| format!(",\"reason\":{}", quoted(&r))),
            tops.map_or(String::new(), |t| format!(",\"tops\":{}", tops_json(&t)))
        ),
    )
}

/// One top as a `geometry.floors` row, `{"top_mm", "size_mm": [x, z], "at_mm": [x, z]}` in whole mm. A rectangle whose
/// centre falls on a half millimetre loses that half millimetre at its high side, so the row stays within the top.
pub fn floor_row(r: &tops::Row) -> String {
    let hi = [0, 1].map(|i| r.hi_mm[i] - (r.lo_mm[i] + r.hi_mm[i]).rem_euclid(2));
    let size = [0, 1].map(|i| hi[i] - r.lo_mm[i]);
    let at = [0, 1].map(|i| (r.lo_mm[i] + hi[i]) / 2);
    format!(
        "{{\"top_mm\":{},\"size_mm\":[{},{}],\"at_mm\":[{},{}]}}",
        r.top_mm, size[0], size[1], at[0], at[1]
    )
}

/// An upload's `tops`: the rule's version and the rows, or the refusal by name.
fn tops_json(t: &Result<Arc<tops::Tops>, assets::check::Refused>) -> String {
    let rows = |rs: &[tops::Row]| rs.iter().map(floor_row).collect::<Vec<_>>().join(",");
    match t {
        Ok(t) => format!(
            "{{\"version\":{},\"floors\":[{}],\"higher\":[{}]}}",
            tops::VERSION,
            rows(&t.floors),
            rows(&t.higher)
        ),
        Err(r) => format!(
            "{{\"refused\":{},\"detail\":{}}}",
            quoted(r.code),
            quoted(&r.detail)
        ),
    }
}

/// Writes `bytes` to `path` through a temporary file, once: bytes kept under their hash never change.
fn write_once(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if path.is_file() {
        return Ok(());
    }
    let tmp = path.with_extension("part");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(&tmp, path)
}

/// The type a stored upload is served with, from its first bytes (the check allowed only these three).
fn content_type(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(b"glTF") {
        "model/gltf-binary"
    } else if bytes.starts_with(b"\x89PNG") {
        "image/png"
    } else if bytes.starts_with(&[0xff, 0xd8]) {
        "image/jpeg"
    } else {
        "application/octet-stream"
    }
}

/// `GET /v2/uploads/<hash>`.
pub async fn serve(State(gw): State<Arc<Gateway>>, UrlPath(hash): UrlPath<String>) -> Response {
    let Some(up) = gw.uploads.get() else {
        return StatusCode::NOT_FOUND.into_response();
    };
    // Only a hash names a file here.
    if !is_hash(&hash) {
        return StatusCode::NOT_FOUND.into_response();
    }
    let path = up.dir.join(&hash);
    match tokio::task::spawn_blocking(move || std::fs::read(path)).await {
        Ok(Ok(bytes)) => (
            StatusCode::OK,
            [
                (header::CONTENT_TYPE, content_type(&bytes)),
                (header::CACHE_CONTROL, "public, max-age=31536000, immutable"),
            ],
            bytes,
        )
            .into_response(),
        _ => StatusCode::NOT_FOUND.into_response(),
    }
}

/// The creator signed in by `headers`' bearer token: its actor and id. None for any other token, or none.
fn creator_of(gw: &Gateway, headers: &HeaderMap) -> Option<(Actor, replica::ids::Id)> {
    if let Some(f) = gw.tokens_file.get() {
        f.refresh(&gw.tokens);
    }
    let grant = headers
        .get(header::AUTHORIZATION)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.strip_prefix("Bearer "))
        .and_then(|t| Token::parse(t.trim()))
        .and_then(|t| {
            gw.tokens
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .check(&t)
        });
    match grant {
        Some(Grant::Actor(actor @ Actor::Creator(creator))) => Some((actor, creator)),
        _ => None,
    }
}

/// [`creator_of`], the world's creator itself: a helper's token (#3727) is none.
fn owner_of(gw: &Gateway, headers: &HeaderMap) -> Option<(Actor, replica::ids::Id)> {
    creator_of(gw, headers).filter(|(_, id)| !crate::creator::is_helper(gw, *id))
}

/// The quota's figures as JSON members: `"files", "bytes", "most_files", "most_bytes"`.
fn figures(used: WorldLimits, most: WorldLimits) -> String {
    format!(
        "\"files\":{},\"bytes\":{},\"most_files\":{},\"most_bytes\":{}",
        used.count, used.bytes, most.count, most.bytes
    )
}

/// The format a kept file's first bytes say (the check allowed only these three).
fn format_of(head: &[u8]) -> &'static str {
    match content_type(head) {
        "model/gltf-binary" => "glb",
        "image/png" => "png",
        "image/jpeg" => "jpeg",
        _ => "unknown",
    }
}

/// The hash-named files of `folder`: each one's hash, format and size.
fn files_in(folder: &Path) -> Vec<(String, &'static str, u64)> {
    use std::io::Read;
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out: Vec<_> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().into_string().ok().filter(|n| is_hash(n))?;
            let meta = e.metadata().ok().filter(std::fs::Metadata::is_file)?;
            let mut head = [0u8; 4];
            let n = std::fs::File::open(e.path())
                .and_then(|mut f| f.read(&mut head))
                .unwrap_or(0);
            Some((name, format_of(&head[..n]), meta.len()))
        })
        .collect();
    out.sort();
    out
}

/// `GET /v2/uploads`: the world's files and its quota, for its creator.
pub async fn list(State(gw): State<Arc<Gateway>>, headers: HeaderMap) -> Response {
    let Some(up) = gw.uploads.get() else {
        return refuse(
            StatusCode::NOT_FOUND,
            "upload.off",
            "this world takes no uploads",
        );
    };
    if owner_of(&gw, &headers).is_none() {
        return refuse(
            StatusCode::UNAUTHORIZED,
            "token.refused",
            "the creator's own token lists the uploads",
        );
    }
    let dir = up.dir.clone();
    let rows = tokio::task::spawn_blocking(move || {
        let mut rows = Vec::new();
        for (folder, state) in [(dir.clone(), "allowed"), (dir.join("held"), "held")] {
            for (hash, format, bytes) in files_in(&folder) {
                rows.push(format!(
                    "{{\"hash\":\"{hash}\",\"format\":\"{format}\",\"bytes\":{bytes},\"state\":\"{state}\"}}"
                ));
            }
        }
        rows
    })
    .await
    .unwrap_or_default();
    let (used, most) = {
        let store = up.store.lock().unwrap_or_else(|e| e.into_inner());
        (store.used(), store.limits)
    };
    json(
        StatusCode::OK,
        format!(
            "{{\"uploads\":[{}],{}}}",
            rows.join(","),
            figures(used, most)
        ),
    )
}

/// Marks `hash` as being removed from `gw`'s uploads until the answer is dropped; `None` while another removal of it
/// is under way, or with no uploads.
fn start_removing(gw: &Arc<Gateway>, hash: &str) -> Option<Removing> {
    let up = gw.uploads.get()?;
    let mut naming = up.naming.lock().unwrap_or_else(|e| e.into_inner());
    naming.start(hash).then(|| Removing {
        gw: gw.clone(),
        hash: hash.to_owned(),
    })
}

/// `DELETE /v2/uploads/<hash>`: the creator removes a file no kind of the world names (see the module's notes).
pub async fn remove(
    State(gw): State<Arc<Gateway>>,
    headers: HeaderMap,
    UrlPath(hash): UrlPath<String>,
) -> Response {
    let Some(up) = gw.uploads.get() else {
        return refuse(
            StatusCode::NOT_FOUND,
            "upload.off",
            "this world takes no uploads",
        );
    };
    let Some((_, creator)) = owner_of(&gw, &headers) else {
        return refuse(
            StatusCode::UNAUTHORIZED,
            "token.refused",
            "the creator's own token removes an upload",
        );
    };
    let unknown = || {
        refuse(
            StatusCode::NOT_FOUND,
            "upload.unknown",
            "this world holds no upload by that hash",
        )
    };
    if !is_hash(&hash) {
        return unknown();
    }
    let (allowed, held) = (up.dir.join(&hash), up.dir.join("held").join(&hash));
    let (path, state) = if allowed.is_file() {
        (allowed, "allowed")
    } else if held.is_file() {
        (held, "held")
    } else {
        return unknown();
    };
    // Marked first, so no edit naming it passes from here on (see the module's notes).
    let Some(removing) = start_removing(&gw, &hash) else {
        return refuse(
            StatusCode::SERVICE_UNAVAILABLE,
            "upload.unchecked",
            "another removal of this upload is under way; nothing was removed",
        );
    };
    // Only an allowed upload can be named by a kind (I2 refuses any other): ask the world which of its kinds name it.
    if state == "allowed" {
        match kind_naming(&gw, Grant::Actor(Actor::Creator(creator)), &hash).await {
            Ok(None) => {}
            Ok(Some(kind)) => {
                return json(
                    StatusCode::CONFLICT,
                    format!(
                        "{{\"refused\":\"upload.in-use\",\"kind\":{},\"detail\":{}}}",
                        quoted(&kind),
                        quoted(&format!("the kind {kind} names this upload as its model"))
                    ),
                );
            }
            Err(why) => {
                return refuse(
                    StatusCode::SERVICE_UNAVAILABLE,
                    "upload.unchecked",
                    &format!(
                        "the world did not say which kinds name this upload ({why}); nothing was removed"
                    ),
                );
            }
        }
        let named = up
            .naming
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .named_until(&hash, crate::socket::unix_us());
        if let Some(until) = named {
            let s = (until - crate::socket::unix_us()).max(0) / 1_000_000 + 1;
            return refuse(
                StatusCode::SERVICE_UNAVAILABLE,
                "upload.unchecked",
                &format!(
                    "an edit naming this upload may still reach the world for {s} s; nothing was removed"
                ),
            );
        }
    }
    // On its own task, which runs to its end though the request is dropped, and the mark with it: an edit naming the
    // file is refused until it is gone.
    let up2 = gw.clone();
    let removed = tokio::task::spawn_blocking(move || {
        let removed = up2.uploads.get().expect("checked above").remove_file(&path);
        drop(removing);
        removed
    })
    .await
    .unwrap_or_else(|_| Err("the removal stopped".into()));
    let (used, most) = match removed {
        Ok(figures) => figures,
        Err(e) => {
            (gw.log)(&format!("gatewayd: upload {hash} not removed: {e}"));
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "upload.not-removed",
                "the upload could not be removed",
            );
        }
    };
    (gw.log)(&format!("gatewayd: upload {hash} ({state}) removed"));
    json(
        StatusCode::OK,
        format!(
            "{{\"removed\":\"{hash}\",\"state\":\"{state}\",\"cached\":{},{}}}",
            quoted(CACHED),
            figures(used, most)
        ),
    )
}

/// The most records [`kind_naming`] reads from the world, and their bytes: the root's own and its children's.
const READ_MOST: usize = 16_384;
const READ_BYTES_MOST: usize = 32 << 20;

/// The full name of a kind the world defines whose record names `upload:<hash>` as its model, read from the world's
/// own definitions (`souls:kind` nodes at its root) over the sync link, as `grant` sees them; each record checked
/// against the hash that named it. `Err` when the world did not answer whole.
async fn kind_naming(
    gw: &Gateway,
    grant: Grant,
    hash: &str,
) -> Result<Option<String>, &'static str> {
    use replica::encode::decode;
    use replica::ids::{Hash, Purpose};
    use replica::sync::wire;
    let want = format!("upload:{hash}");
    let ask = |m: BTreeMap<u64, Value>| gw.link.passive(grant, m);
    let records = |hashes: Vec<Vec<u8>>| async move {
        let mut out = Vec::new();
        for batch in hashes.chunks(64) {
            let raw = ask(BTreeMap::from([(
                wire::RECORDS,
                Value::Array(batch.iter().cloned().map(Value::Bytes).collect()),
            )]))
            .await
            .ok_or("no answer")?;
            let v = decode(&raw).map_err(|_| "an answer not read")?.value;
            let Value::Map(m) = v else {
                return Err("an answer not read");
            };
            let got = replica::sync::read_records(&m).map_err(|_| "an answer not read")?;
            if got.len() != batch.len() {
                return Err("an answer short");
            }
            for (h, record) in batch.iter().zip(got) {
                let v = decode(&record).map_err(|_| "a record not read")?.value;
                let Value::Map(r) = v else {
                    return Err("a record not read");
                };
                let public =
                    matches!(r.get(&5), Some(Value::Map(a)) if a.get(&1) == Some(&Value::Uint(1)));
                let purpose = if public {
                    Purpose::StatePublic
                } else {
                    Purpose::StatePrivate
                };
                if Hash::of(purpose, &record).to_bytes() != *h {
                    return Err("a record not its hash");
                }
                out.push(r);
            }
        }
        Ok::<_, &'static str>(out)
    };
    let raw = ask(BTreeMap::from([(wire::IDS, Value::Array(vec![]))]))
        .await
        .ok_or("no answer")?;
    let v = decode(&raw).map_err(|_| "an answer not read")?.value;
    let Value::Map(m) = v else {
        return Err("an answer not read");
    };
    let (_, roots) = replica::sync::read_hashes(&m).map_err(|_| "an answer not read")?;
    let roots = records(roots.into_iter().flatten().collect()).await?;
    let hashes_of = |r: &BTreeMap<u64, Value>| -> Vec<Vec<u8>> {
        match r.get(&10) {
            Some(Value::Array(c)) => c
                .iter()
                .filter_map(|c| match c {
                    Value::Bytes(h) => Some(h.clone()),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        }
    };
    // A chunk record (no id, `replica::tree::CHUNK`, #6675) continues its node's child list: its hashes are read as
    // the root's children, at any depth.
    let (mut todo, mut children, mut read): (Vec<Vec<u8>>, Vec<BTreeMap<u64, Value>>, usize) =
        (roots.iter().flat_map(&hashes_of).collect(), Vec::new(), 0);
    while !todo.is_empty() {
        read += todo.len();
        if read > READ_MOST {
            return Err("too many things at the world's root");
        }
        let mut next = Vec::new();
        for r in records(std::mem::take(&mut todo)).await? {
            if r.contains_key(&1) {
                children.push(r);
            } else {
                next.extend(hashes_of(&r));
            }
        }
        todo = next;
    }
    let definition = defined::kind().0.as_str();
    let mut bytes = 0usize;
    for r in children {
        if !matches!(r.get(&2), Some(Value::Text(k)) if k.as_str() == definition) {
            continue;
        }
        let fields = match r.get(&6) {
            Some(Value::Map(f)) => f.clone(),
            _ => BTreeMap::new(),
        };
        let name = match fields.get(&defined::NAME) {
            Some(Value::Text(n)) => n.as_str().to_owned(),
            _ => continue,
        };
        // A big record is a field record of its own (key 0 names it).
        let entry = match fields.get(&defined::ENTRY) {
            Some(Value::Bytes(b)) => Some(b.clone()),
            _ => {
                let big = match r.get(&0) {
                    Some(Value::Array(rows)) => rows.iter().find_map(|row| match row {
                        Value::Array(p) if p.first() == Some(&Value::Uint(defined::ENTRY)) => {
                            match p.get(1) {
                                Some(Value::Bytes(h)) => Some(h.clone()),
                                _ => None,
                            }
                        }
                        _ => None,
                    }),
                    _ => None,
                };
                match big {
                    Some(h) => records(vec![h]).await?.pop().and_then(|f| match f.get(&6) {
                        Some(Value::Map(m)) => match m.get(&defined::ENTRY) {
                            Some(Value::Bytes(b)) => Some(b.clone()),
                            _ => None,
                        },
                        _ => None,
                    }),
                    None => None,
                }
            }
        };
        let Some(entry) = entry else { continue };
        bytes += entry.len();
        if bytes > READ_BYTES_MOST {
            return Err("the world's definitions are too large to read");
        }
        if uploaded_model(&entry).as_deref() == Some(want.as_str()) {
            return Ok(Some(name));
        }
    }
    Ok(None)
}

/// The refusal a creator's edit gets when a kind it defines names an uploaded model this gateway does not hold.
pub const MODEL_UNKNOWN: &str = "kind.model-unknown";

/// I2: [`MODEL_UNKNOWN`] when `intent` is an edit placing a kind definition whose `looks.model` is `upload:<hash>` and
/// the hash is not an allowed upload of this gateway's world (held, unknown, written wrong, or no uploads here). Any
/// other intent passes: an edit the gateway cannot read is the world's to refuse by its own name. The same refusal
/// while the hash's removal is under way; an edit that passes is recorded as naming it ([`Naming`]).
pub fn edit_refusal(gw: &Gateway, intent: &Intent) -> Option<&'static str> {
    if intent.verb.as_str() != VERB {
        return None;
    }
    let ops = read_edit(&intent.parameters).ok()?;
    let definition = defined::kind().0.as_str();
    let named = ops.iter().filter_map(|op| match op {
        Op::Place { kind, fields, .. } if kind.as_str() == definition => {
            match fields.get(&defined::ENTRY) {
                Some(Value::Bytes(b)) => uploaded_model(b),
                _ => None,
            }
        }
        _ => None,
    });
    let models: Vec<String> = named.collect();
    if models.is_empty() {
        return None;
    }
    let Some(up) = gw.uploads.get() else {
        return Some(MODEL_UNKNOWN);
    };
    // #6471: each one allowed here and none being removed, and each recorded as named until the edit's expiry, all
    // under the one lock a removal marks its file under.
    let mut naming = up.naming.lock().unwrap_or_else(|e| e.into_inner());
    let mut hashes = Vec::new();
    for model in &models {
        match model.strip_prefix("upload:") {
            Some(h) if allowed(gw, h) => hashes.push(h),
            _ => return Some(MODEL_UNKNOWN),
        }
    }
    (!naming.passes(&hashes, intent.expiry, crate::socket::unix_us())).then_some(MODEL_UNKNOWN)
}

/// The entry's `looks.model` when it names an upload (`upload:` and anything after it).
fn uploaded_model(entry: &[u8]) -> Option<String> {
    let v = json::parse(std::str::from_utf8(entry).ok()?).ok()?;
    let m = v.get("looks")?.get("model")?.str()?;
    m.starts_with("upload:").then(|| m.to_owned())
}

/// Whether `hash` (`1220` and 64 lowercase hex digits) is an allowed upload kept here, as `GET /v2/uploads/<hash>` serves.
fn allowed(gw: &Gateway, hash: &str) -> bool {
    is_hash(hash)
        && gw
            .uploads
            .get()
            .is_some_and(|up| up.dir.join(hash).is_file())
}

#[cfg(test)]
mod naming_tests {
    use super::*;

    /// #6471: while a removal is under way an edit naming the file is refused; one that passed before keeps the file
    /// from removal until its expiry (bounded, with the slack), and the record lapses after it.
    #[test]
    fn naming_and_removing_exclude_each_other() {
        let (a, b) = (
            format!("1220{}", "aa".repeat(32)),
            format!("1220{}", "bb".repeat(32)),
        );
        let mut n = Naming::default();
        assert!(n.start(&a), "a removal of a starts");
        assert!(!n.start(&a), "a second removal of a waits for the first");
        assert!(
            !n.passes(&[&a, &b], 2_000_000, 0),
            "an edit naming a is refused while it is removed"
        );
        assert_eq!(n.named_until(&b, 0), None, "a refused edit records nothing");
        n.removing.remove(&a);
        assert!(n.passes(&[&b], 2_000_000, 0));
        assert_eq!(n.named_until(&b, 0), Some(2_000_000 + NAMED_SLACK_US));
        assert_eq!(
            n.named_until(&b, 2_000_000 + NAMED_SLACK_US),
            None,
            "lapsed at its expiry and the slack"
        );
        // An edit with no expiry keeps it for the bound alone.
        assert!(n.passes(&[&a], i64::MAX, 10));
        assert_eq!(
            n.named_until(&a, 10),
            Some(10 + NAMED_MOST_US + NAMED_SLACK_US)
        );
        // A later pass drops the lapsed records.
        assert!(n.passes(&[&a], 20, 3_000_000 + NAMED_SLACK_US));
        assert!(!n.named.contains_key(&b));
    }
}
