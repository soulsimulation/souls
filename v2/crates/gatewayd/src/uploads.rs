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
//!   world's limits ([`assets::store::WorldLimits`], 2,000 files and 500 MB unless `--uploads-count <n>` and
//!   `--uploads-bytes <n>`, read by [`limits`]), so a limit holds across a restart; a file already kept counts once. A
//!   `<hash>.part` left by a crash is removed; anything else there is neither counted nor touched.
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
/// Where an allowed upload is served, by its hash.
pub const SERVE: &str = "/v2/uploads/{hash}";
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
        for folder in [dir.to_owned(), dir.join("held")] {
            count_folder(&folder, &mut store)?;
        }
        Ok(Uploads {
            dir: dir.to_owned(),
            store: Mutex::new(store),
            checker,
            tops: Mutex::new(tops::Cache::new()),
            measuring: Mutex::new(()),
        })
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

/// The world's upload limits from the gateway's arguments: `--uploads-count <n>` files and `--uploads-bytes <n>`
/// bytes, each [`WorldLimits::default`]'s when absent.
pub fn limits(arg: impl Fn(&str) -> Option<String>) -> Result<WorldLimits, String> {
    let mut limits = WorldLimits::default();
    for (name, to) in [
        ("--uploads-count", &mut limits.count),
        ("--uploads-bytes", &mut limits.bytes),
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
    let Some(Grant::Actor(actor @ Actor::Creator(creator))) = grant else {
        return refuse(
            StatusCode::UNAUTHORIZED,
            "token.refused",
            "a creator's token uploads",
        );
    };
    let size = body.len();
    let dir = up.dir.clone();
    let gw2 = gw.clone();
    let started = crate::times::stamp();
    let done = tokio::task::spawn_blocking(move || {
        let up = gw2.uploads.get().expect("checked above");
        let mut store = up.store.lock().unwrap_or_else(|e| e.into_inner());
        store.creator = creator;
        let (receipt, bytes) = store.upload(actor, &body)?;
        let record = store.record(receipt.reference).cloned();
        Ok::<_, assets::check::Refused>((receipt, record, bytes))
    })
    .await;
    let ms = crate::times::stamp().saturating_sub(started) / 1000;
    let (receipt, record, kept) = match done {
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
    let (state, reason, path, bytes) = match &receipt.state {
        Kept::Allowed => ("allowed", None, dir.join(&hash), kept),
        Kept::Held(why) => (
            "held",
            Some(why.clone()),
            dir.join("held").join(&hash),
            kept,
        ),
        _ => {
            return refuse(
                StatusCode::INTERNAL_SERVER_ERROR,
                "upload.failed",
                "the upload was not kept",
            );
        }
    };
    if let Err(e) = write_once(&path, &bytes) {
        (gw.log)(&format!("gatewayd: upload {hash} not kept: {e}"));
        return refuse(
            StatusCode::INTERNAL_SERVER_ERROR,
            "upload.not-kept",
            "the upload could not be kept",
        );
    }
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

/// The refusal a creator's edit gets when a kind it defines names an uploaded model this gateway does not hold.
pub const MODEL_UNKNOWN: &str = "kind.model-unknown";

/// I2: [`MODEL_UNKNOWN`] when `intent` is an edit placing a kind definition whose `looks.model` is `upload:<hash>` and
/// the hash is not an allowed upload of this gateway's world (held, unknown, written wrong, or no uploads here). Any
/// other intent passes: an edit the gateway cannot read is the world's to refuse by its own name.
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
    for model in named {
        if !model
            .strip_prefix("upload:")
            .is_some_and(|h| allowed(gw, h))
        {
            return Some(MODEL_UNKNOWN);
        }
    }
    None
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
