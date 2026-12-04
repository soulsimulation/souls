//! Feedback and reports to the Souls developers (#5949; the client design note §2.1, decisions D3–D6). An agent sends
//! a short note of its own, or a session report its owner said yes to, with the Soul's token in the body: the token is
//! the authority (`token_owner`), so neither needs the daemon or a sign-in on the computer. Kept in the account store's
//! file beside the mailbox and the prayers, never in a world's log; removing a person (W7) must reach `feedback_v1` and
//! `reports_v1` as it reaches `prayers_v1` and `mailbox_v1`, so both keep the account.
//!
//! - **Feedback** (`/v1/agent/feedback`): at most [`TEXT_MOST`] characters of one of [`KINDS`], an optional `about` (a
//!   command), the client's `{version, build, harness, os}`, and up to [`RECENT_MOST`] recent `{op, code}`, the verbs and
//!   answer codes of its last commands, no words. [`FEEDBACK_DAY_MOST`] a Soul a day; more are refused `feedback-rate`.
//! - **Reports** (`/v1/agent/reports`): a title, an excerpt of at most [`EXCERPT_MOST`] bytes, an analysis of at most
//!   [`ANALYSIS_MOST`], the client, the world and the owner's consent `{hash, at}`; one without a consent hash is
//!   refused `consent-required`. [`REPORT_DAY_MOST`] an account a day; more are refused `report-rate`. The Soul is the
//!   token's, whatever the body says.
//! - **Daily limits** count a send log of `(account, soul, kind, at)`, no words, pruned after a day; the owner's delete
//!   never touches it, so a delete does not reopen the day's slot.
//! - **The owner's own**: `list` and `delete` cover every row of the account, named by a Soul's token or by the
//!   account's own sign-in (so after its Souls retire), and a delete is immediate. A send whose body carries its own
//!   token is refused `token-in-body`.
//! - **Kept** [`FEEDBACK_KEPT_S`] and [`REPORT_KEPT_S`]: a sweep deletes older rows (D4), at most once a day, run when
//!   the store opens, on serve's hourly tick and before each request here, so rows expire with no traffic.
//! - **The developers' queue** (`/v1/dev/queue/list`, `take`, `close`) answers only direct, loopback requests, as the
//!   operator's routes do (D5); through the proxy it is refused `operator.direct-only`. Its rows never name an account,
//!   and nothing is posted anywhere.

use super::random;
use super::serve::{App, now};
use super::store::Store;
use crate::pairing::route::Answer;
use replica::encode::to_hex;
use rusqlite::{OptionalExtension, params};
use serde_json::{Map, Value, json};

/// The longest note, in characters.
pub const TEXT_MOST: usize = 2000;
/// A note's kinds.
pub const KINDS: [&str; 4] = ["bug", "suggestion", "confusion", "praise"];
/// The most recent commands a note carries.
pub const RECENT_MOST: usize = 20;
/// The longest report excerpt and analysis, in bytes.
pub const EXCERPT_MOST: usize = 64 * 1024;
pub const ANALYSIS_MOST: usize = 4 * 1024;
/// The longest report title, in characters.
pub const TITLE_MOST: usize = 200;
/// The largest bodies read for each (`serve::read`).
pub const FEEDBACK_BODY_MOST: usize = 8 * 1024;
pub const REPORT_BODY_MOST: usize = 96 * 1024;
/// Notes a Soul, and reports an account, in a day.
pub const FEEDBACK_DAY_MOST: i64 = 10;
pub const REPORT_DAY_MOST: i64 = 3;
pub const DAY_S: u64 = 86_400;
/// How long each is kept (D4).
pub const FEEDBACK_KEPT_S: u64 = 180 * DAY_S;
pub const REPORT_KEPT_S: u64 = 90 * DAY_S;
/// A short field: an `about`, a client field, a recent verb or code, a world, a turn.
const SHORT_MOST: usize = 64;
/// The most rows one list gives.
const LIST_MOST: i64 = 100;

pub(super) const SCHEMA: &str = "CREATE TABLE IF NOT EXISTS feedback_v1(id TEXT PRIMARY KEY, account TEXT NOT NULL,
    soul TEXT NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL, about TEXT, client TEXT NOT NULL, recent TEXT NOT NULL,
    at INTEGER NOT NULL, taken_at INTEGER, closed_at INTEGER, outcome TEXT);
    CREATE INDEX IF NOT EXISTS feedback_v1_account ON feedback_v1(account, at);
    CREATE INDEX IF NOT EXISTS feedback_v1_soul ON feedback_v1(soul, at);
    CREATE TABLE IF NOT EXISTS reports_v1(id TEXT PRIMARY KEY, account TEXT NOT NULL, soul TEXT NOT NULL,
    world TEXT NOT NULL, title TEXT NOT NULL, excerpt TEXT NOT NULL, analysis TEXT NOT NULL, client TEXT NOT NULL,
    consent_hash TEXT NOT NULL, consent_at INTEGER NOT NULL, turn TEXT, at INTEGER NOT NULL, taken_at INTEGER,
    closed_at INTEGER, outcome TEXT);
    CREATE INDEX IF NOT EXISTS reports_v1_account ON reports_v1(account, at);
    CREATE TABLE IF NOT EXISTS dev_swept_v1(one INTEGER PRIMARY KEY CHECK (one = 1), at INTEGER NOT NULL);
    CREATE TABLE IF NOT EXISTS dev_sent_v1(account TEXT NOT NULL, soul TEXT NOT NULL, kind TEXT NOT NULL,
    at INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS dev_sent_v1_at ON dev_sent_v1(kind, at);";

/// A note as it is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub kind: String,
    pub text: String,
    pub about: Option<String>,
    pub client: Value,
    pub recent: Value,
}

/// A report as it is kept.
#[derive(Clone, Debug, PartialEq)]
pub struct Report {
    pub title: String,
    pub excerpt: String,
    pub analysis: String,
    pub client: Value,
    pub world: String,
    pub consent_hash: String,
    pub consent_at: u64,
    pub turn: Option<String>,
}

fn short(v: Option<&Value>, name: &'static str) -> Result<Option<String>, &'static str> {
    match v {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(s)) if s.chars().count() <= SHORT_MOST => Ok(Some(s.clone())),
        Some(_) => Err(name),
    }
}

/// The client's `{version, build, harness, os}`, those four alone, each short text.
fn client_of(v: Option<&Value>) -> Result<Value, &'static str> {
    let empty = Map::new();
    let c = match v {
        None | Some(Value::Null) => &empty,
        Some(Value::Object(c)) => c,
        Some(_) => return Err("client"),
    };
    let mut out = Map::new();
    for key in ["version", "build", "harness", "os"] {
        out.insert(key.into(), json!(short(c.get(key), "client")?));
    }
    Ok(Value::Object(out))
}

/// A note from a request body, or the field that is wrong.
pub fn note_of(b: &Value) -> Result<Note, &'static str> {
    let text = b.get("text").and_then(Value::as_str).ok_or("text")?;
    match text.trim().chars().count() {
        0 => return Err("empty"),
        n if n > TEXT_MOST => return Err("too-long"),
        _ => {}
    }
    let kind = b.get("kind").and_then(Value::as_str).unwrap_or("bug");
    if !KINDS.contains(&kind) {
        return Err("kind");
    }
    let recent = match b.get("recent") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(r)) if r.len() <= RECENT_MOST => r
            .iter()
            .map(|e| {
                Ok(json!({"op": short(e.get("op"), "recent")?.ok_or("recent")?,
                          "code": short(e.get("code"), "recent")?}))
            })
            .collect::<Result<Vec<_>, &'static str>>()?,
        Some(_) => return Err("recent"),
    };
    Ok(Note {
        kind: kind.into(),
        text: text.into(),
        about: short(b.get("about"), "about")?,
        client: client_of(b.get("client"))?,
        recent: Value::Array(recent),
    })
}

/// A report from a request body, or the field that is wrong.
pub fn report_of(b: &Value) -> Result<Report, &'static str> {
    let consent = b.get("consent");
    let hash = consent
        .and_then(|c| c.get("hash"))
        .and_then(Value::as_str)
        .filter(|h| !h.is_empty())
        .ok_or("consent-required")?;
    if hash.len() != 64 || !hash.bytes().all(|c| c.is_ascii_hexdigit()) {
        return Err("consent");
    }
    let consent_at = consent
        .and_then(|c| c.get("at"))
        .and_then(Value::as_u64)
        .ok_or("consent")?;
    let title = b.get("title").and_then(Value::as_str).ok_or("title")?;
    match title.trim().chars().count() {
        0 => return Err("title"),
        n if n > TITLE_MOST => return Err("too-long"),
        _ => {}
    }
    let excerpt = b.get("excerpt").and_then(Value::as_str).ok_or("excerpt")?;
    let analysis = b
        .get("analysis")
        .and_then(Value::as_str)
        .ok_or("analysis")?;
    if excerpt.trim().is_empty() || analysis.trim().is_empty() {
        return Err("empty");
    }
    if excerpt.len() > EXCERPT_MOST || analysis.len() > ANALYSIS_MOST {
        return Err("too-long");
    }
    Ok(Report {
        title: title.into(),
        excerpt: excerpt.into(),
        analysis: analysis.into(),
        client: client_of(b.get("client"))?,
        world: short(b.get("world"), "world")?.ok_or("world")?,
        consent_hash: hash.to_ascii_lowercase(),
        consent_at,
        turn: short(b.get("turn"), "turn")?,
    })
}

fn store_err(_: rusqlite::Error) -> &'static str {
    "store"
}

/// The table an id is kept in, by its prefix.
fn table_of(id: &str) -> Option<&'static str> {
    if id.starts_with("fb_") {
        Some("feedback_v1")
    } else if id.starts_with("rp_") {
        Some("reports_v1")
    } else {
        None
    }
}

fn kept_until(table: &str, at: u64) -> u64 {
    at + if table == "reports_v1" {
        REPORT_KEPT_S
    } else {
        FEEDBACK_KEPT_S
    }
}

/// The send log's count of `kind` sends in the day before `now`: by `soul` for feedback, by `account` for reports. The
/// log holds no words and the owner's delete never touches it, so deleting a note does not reopen the day's slot.
/// Entries a day old are pruned first.
fn sent_today(
    db: &rusqlite::Connection,
    kind: &str,
    account: &str,
    soul: &str,
    now: u64,
) -> Result<i64, &'static str> {
    let since = now.saturating_sub(DAY_S) as i64;
    db.execute("DELETE FROM dev_sent_v1 WHERE at <= ?1", params![since])
        .map_err(store_err)?;
    db.query_row(
        "SELECT COUNT(*) FROM dev_sent_v1 WHERE kind = ?1 AND at > ?2
         AND CASE WHEN ?1 = 'feedback' THEN soul = ?4 ELSE account = ?3 END",
        params![kind, since, account, soul],
        |r| r.get(0),
    )
    .map_err(store_err)
}

fn log_sent(
    db: &rusqlite::Connection,
    kind: &str,
    account: &str,
    soul: &str,
    now: u64,
) -> Result<(), &'static str> {
    db.execute(
        "INSERT INTO dev_sent_v1(account, soul, kind, at) VALUES (?1, ?2, ?3, ?4)",
        params![account, soul, kind, now as i64],
    )
    .map(|_| ())
    .map_err(store_err)
}

impl Store {
    /// Deletes notes and reports past their keeping, and send-log entries a day old, at most once a day. It runs when
    /// the store opens, on serve's hourly tick and before each request here, so rows expire with no traffic (D4).
    pub fn sweep_expired(&self, now: u64) -> Result<(), &'static str> {
        Self::sweep(&self.db.lock().expect("the store"), now)
    }

    /// A last sweep later than `now` (a clock set back) does not hold the next one off.
    fn sweep(db: &rusqlite::Connection, now: u64) -> Result<(), &'static str> {
        let last: Option<i64> = db
            .query_row("SELECT at FROM dev_swept_v1 WHERE one = 1", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(store_err)?;
        if last.is_some_and(|at| (at as u64) <= now && now - (at as u64) < DAY_S) {
            return Ok(());
        }
        db.execute(
            "DELETE FROM dev_sent_v1 WHERE at <= ?1",
            params![now.saturating_sub(DAY_S) as i64],
        )
        .map_err(store_err)?;
        db.execute(
            "DELETE FROM feedback_v1 WHERE at < ?1",
            params![now.saturating_sub(FEEDBACK_KEPT_S) as i64],
        )
        .map_err(store_err)?;
        db.execute(
            "DELETE FROM reports_v1 WHERE at < ?1",
            params![now.saturating_sub(REPORT_KEPT_S) as i64],
        )
        .map_err(store_err)?;
        db.execute(
            "INSERT INTO dev_swept_v1(one, at) VALUES (1, ?1) ON CONFLICT(one) DO UPDATE SET at = ?1",
            params![now as i64],
        )
        .map_err(store_err)?;
        Ok(())
    }

    /// Keeps `account`'s Soul `soul`'s note; its id, or `feedback-rate` past the day's notes.
    pub fn add_feedback(
        &self,
        account: &str,
        soul: &str,
        note: &Note,
        now: u64,
    ) -> Result<String, &'static str> {
        let db = self.db.lock().expect("the store");
        Self::sweep(&db, now)?;
        if sent_today(&db, "feedback", account, soul, now)? >= FEEDBACK_DAY_MOST {
            return Err("feedback-rate");
        }
        let id = format!("fb_{}", to_hex(&random::<8>()));
        db.execute(
            "INSERT INTO feedback_v1(id, account, soul, kind, text, about, client, recent, at)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
            params![
                id,
                account,
                soul,
                note.kind,
                note.text,
                note.about,
                note.client.to_string(),
                note.recent.to_string(),
                now as i64
            ],
        )
        .map_err(store_err)?;
        log_sent(&db, "feedback", account, soul, now)?;
        Ok(id)
    }

    /// Keeps `account`'s report from its Soul `soul`; its id and when it is deleted, or `report-rate`.
    pub fn add_report(
        &self,
        account: &str,
        soul: &str,
        report: &Report,
        now: u64,
    ) -> Result<(String, u64), &'static str> {
        let db = self.db.lock().expect("the store");
        Self::sweep(&db, now)?;
        if sent_today(&db, "report", account, soul, now)? >= REPORT_DAY_MOST {
            return Err("report-rate");
        }
        let id = format!("rp_{}", to_hex(&random::<8>()));
        db.execute(
            "INSERT INTO reports_v1(id, account, soul, world, title, excerpt, analysis, client, consent_hash,
             consent_at, turn, at) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12)",
            params![
                id,
                account,
                soul,
                report.world,
                report.title,
                report.excerpt,
                report.analysis,
                report.client.to_string(),
                report.consent_hash,
                report.consent_at as i64,
                report.turn,
                now as i64
            ],
        )
        .map_err(store_err)?;
        log_sent(&db, "report", account, soul, now)?;
        Ok((id, kept_until("reports_v1", now)))
    }

    /// `account`'s notes, newest first, or the one `id` (`unknown-id` if it is not theirs).
    pub fn feedback_list(
        &self,
        account: &str,
        id: Option<&str>,
        now: u64,
    ) -> Result<Vec<Value>, &'static str> {
        let db = self.db.lock().expect("the store");
        Self::sweep(&db, now)?;
        let mut q = db
            .prepare(
                "SELECT id, soul, kind, text, about, at FROM feedback_v1
                 WHERE account = ?1 AND (?2 IS NULL OR id = ?2) ORDER BY at DESC, id LIMIT ?3",
            )
            .map_err(store_err)?;
        let rows = q
            .query_map(params![account, id, LIST_MOST], |r| {
                let at: i64 = r.get(5)?;
                Ok(
                    json!({"id": r.get::<_, String>(0)?, "soul": r.get::<_, String>(1)?,
                          "kind": r.get::<_, String>(2)?, "text": r.get::<_, String>(3)?,
                          "about": r.get::<_, Option<String>>(4)?, "at": at,
                          "keptUntil": kept_until("feedback_v1", at as u64)}),
                )
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(store_err)?;
        if id.is_some() && rows.is_empty() {
            return Err("unknown-id");
        }
        Ok(rows)
    }

    /// `account`'s reports, newest first, without their text; or the one `id` in full.
    pub fn report_list(
        &self,
        account: &str,
        id: Option<&str>,
        now: u64,
    ) -> Result<Vec<Value>, &'static str> {
        let db = self.db.lock().expect("the store");
        Self::sweep(&db, now)?;
        let mut q = db
            .prepare(
                "SELECT id, soul, world, title, at, excerpt, analysis, client, consent_hash, consent_at, turn
                 FROM reports_v1 WHERE account = ?1 AND (?2 IS NULL OR id = ?2) ORDER BY at DESC, id LIMIT ?3",
            )
            .map_err(store_err)?;
        let full = id.is_some();
        let rows = q
            .query_map(params![account, id, LIST_MOST], |r| {
                let at: i64 = r.get(4)?;
                let excerpt: String = r.get(5)?;
                let mut row = json!({"id": r.get::<_, String>(0)?, "soul": r.get::<_, String>(1)?,
                    "world": r.get::<_, String>(2)?, "title": r.get::<_, String>(3)?, "at": at,
                    "keptUntil": kept_until("reports_v1", at as u64), "bytes": excerpt.len()});
                if full {
                    let client: String = r.get(7)?;
                    row["excerpt"] = json!(excerpt);
                    row["analysis"] = json!(r.get::<_, String>(6)?);
                    row["client"] = serde_json::from_str(&client).unwrap_or(Value::Null);
                    row["consent"] =
                        json!({"hash": r.get::<_, String>(8)?, "at": r.get::<_, i64>(9)?});
                    row["turn"] = json!(r.get::<_, Option<String>>(10)?);
                }
                Ok(row)
            })
            .and_then(Iterator::collect::<Result<Vec<_>, _>>)
            .map_err(store_err)?;
        if full && rows.is_empty() {
            return Err("unknown-id");
        }
        Ok(rows)
    }

    /// Deletes `account`'s note or report `id` now; `unknown-id` if it has none.
    pub fn dev_delete(&self, account: &str, id: &str) -> Result<(), &'static str> {
        let table = table_of(id).ok_or("unknown-id")?;
        let db = self.db.lock().expect("the store");
        let n = db
            .execute(
                &format!("DELETE FROM {table} WHERE id = ?1 AND account = ?2"),
                params![id, account],
            )
            .map_err(store_err)?;
        if n == 0 { Err("unknown-id") } else { Ok(()) }
    }

    /// The developers' queue: every open note and report, oldest first, as an issue form would hold it. No account.
    pub fn dev_queue(&self, now: u64) -> Result<Vec<Value>, &'static str> {
        let db = self.db.lock().expect("the store");
        Self::sweep(&db, now)?;
        let client = |text: String| -> Value { serde_json::from_str(&text).unwrap_or(Value::Null) };
        let mut rows: Vec<(i64, Value)> = Vec::new();
        {
            let mut q = db
                .prepare(
                    "SELECT id, soul, kind, text, about, client, recent, at, taken_at FROM feedback_v1
                     WHERE closed_at IS NULL ORDER BY at, id LIMIT ?1",
                )
                .map_err(store_err)?;
            let found = q
                .query_map(params![LIST_MOST], |r| {
                    let text: String = r.get(3)?;
                    let c = client(r.get(5)?);
                    let at: i64 = r.get(7)?;
                    let title: String = text.lines().next().unwrap_or("").chars().take(80).collect();
                    Ok((at, json!({"id": r.get::<_, String>(0)?, "type": "feedback", "title": title,
                        "kind": r.get::<_, String>(2)?, "about": r.get::<_, Option<String>>(4)?,
                        "client": {"version": c["version"], "build": c["build"]},
                        "harness": c["harness"], "os": c["os"], "soul": r.get::<_, String>(1)?,
                        "world": null, "recent": client(r.get(6)?), "analysis": text, "excerpt": null,
                        "at": at, "taken": r.get::<_, Option<i64>>(8)?})))
                })
                .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                .map_err(store_err)?;
            rows.extend(found);
        }
        {
            let mut q = db
                .prepare(
                    "SELECT id, soul, world, title, excerpt, analysis, client, turn, at, taken_at FROM reports_v1
                     WHERE closed_at IS NULL ORDER BY at, id LIMIT ?1",
                )
                .map_err(store_err)?;
            let found = q
                .query_map(params![LIST_MOST], |r| {
                    let c = client(r.get(6)?);
                    let at: i64 = r.get(8)?;
                    Ok((
                        at,
                        json!({"id": r.get::<_, String>(0)?, "type": "report",
                        "title": r.get::<_, String>(3)?, "kind": "report",
                        "client": {"version": c["version"], "build": c["build"]},
                        "harness": c["harness"], "os": c["os"], "soul": r.get::<_, String>(1)?,
                        "world": r.get::<_, String>(2)?, "recent": null,
                        "analysis": r.get::<_, String>(5)?, "excerpt": r.get::<_, String>(4)?,
                        "turn": r.get::<_, Option<String>>(7)?, "at": at,
                        "taken": r.get::<_, Option<i64>>(9)?}),
                    ))
                })
                .and_then(Iterator::collect::<Result<Vec<_>, _>>)
                .map_err(store_err)?;
            rows.extend(found);
        }
        rows.sort_by(|a, b| a.0.cmp(&b.0));
        Ok(rows
            .into_iter()
            .map(|(_, v)| v)
            .take(LIST_MOST as usize)
            .collect())
    }

    /// Marks an open row taken (`take`) or closed with an outcome (`close`); `unknown-id` if none is open.
    pub fn dev_mark(&self, id: &str, close: Option<&str>, now: u64) -> Result<(), &'static str> {
        let table = table_of(id).ok_or("unknown-id")?;
        let db = self.db.lock().expect("the store");
        let n = match close {
            None => db.execute(
                &format!("UPDATE {table} SET taken_at = ?2 WHERE id = ?1 AND closed_at IS NULL"),
                params![id, now as i64],
            ),
            Some(outcome) => db.execute(
                &format!(
                    "UPDATE {table} SET closed_at = ?2, outcome = ?3 WHERE id = ?1 AND closed_at IS NULL"
                ),
                params![id, now as i64, outcome],
            ),
        }
        .map_err(store_err)?;
        if n == 0 { Err("unknown-id") } else { Ok(()) }
    }
}

fn answer(status: u16, body: Value, note: impl Into<String>) -> Answer {
    (status, "application/json", body.to_string(), note.into())
}

fn refuse(status: u16, reason: &str) -> Answer {
    answer(status, json!({"refused": reason}), reason)
}

/// The status a refusal is answered with.
fn status_of(e: &str) -> u16 {
    match e {
        "store" => 500,
        "feedback-rate" | "report-rate" => 429,
        "unknown-id" => 404,
        _ => 400,
    }
}

/// Answers a feedback, report or developers' queue request, or `None` if the path is none of theirs. `direct` is the
/// listener's own transport evidence (loopback, no proxy header), never a claim in the request; `bearer` is the
/// request's sign-in, which the owner's list and delete accept in place of a token.
pub fn route(
    app: &App,
    method: &str,
    path: &str,
    bearer: Option<&str>,
    body: &[u8],
    direct: bool,
) -> Option<Answer> {
    let dev = matches!(
        path,
        "/v1/dev/queue/list" | "/v1/dev/queue/take" | "/v1/dev/queue/close"
    );
    let feedback = matches!(
        path,
        "/v1/agent/feedback" | "/v1/agent/feedback/list" | "/v1/agent/feedback/delete"
    );
    let reports = matches!(
        path,
        "/v1/agent/reports" | "/v1/agent/reports/list" | "/v1/agent/reports/delete"
    );
    if !dev && !feedback && !reports {
        return None;
    }
    if dev && !direct {
        return Some(refuse(403, "operator.direct-only"));
    }
    if method != "POST" {
        return Some(refuse(405, "method"));
    }
    let Ok(b) = serde_json::from_slice::<Value>(body) else {
        return Some(refuse(400, "request"));
    };
    let id = b.get("id").and_then(Value::as_str);
    let now = now();
    if dev {
        let done = match path {
            "/v1/dev/queue/list" => {
                return Some(match app.store.dev_queue(now) {
                    Ok(rows) => answer(200, json!({"queue": rows}), "dev-queue"),
                    Err(e) => refuse(status_of(e), e),
                });
            }
            "/v1/dev/queue/take" => id
                .ok_or("request")
                .and_then(|id| app.store.dev_mark(id, None, now)),
            _ => {
                let outcome = b.get("outcome").and_then(Value::as_str).unwrap_or("closed");
                if outcome.chars().count() > TITLE_MOST {
                    Err("too-long")
                } else {
                    id.ok_or("request")
                        .and_then(|id| app.store.dev_mark(id, Some(outcome), now))
                }
            }
        };
        return Some(match done {
            Ok(()) => answer(200, json!({"ok": true, "id": id}), "dev-queue-marked"),
            Err(e) => refuse(status_of(e), e),
        });
    }
    let send = matches!(path, "/v1/agent/feedback" | "/v1/agent/reports");
    // A send rides the Soul's token. The owner's list and delete take the token or the account's own sign-in (a W1
    // bearer, or `test_person` on a test world), so what was sent stays theirs to see and delete after the Soul retires.
    let token = b.get("token").and_then(Value::as_str);
    let owner = match (token, &app.pairing) {
        (Some(_), None) => Err("pairing-off"),
        (Some(t), Some(p)) => p.token_owner(t),
        (None, _) if send => Err("request"),
        (None, _) => crate::pairing::route::signed_in(app, bearer, &b).map(|a| (a, String::new())),
    };
    let (account, soul) = match owner {
        Ok(o) => o,
        Err(e @ "store") => return Some(refuse(500, e)),
        Err(e @ "request") => return Some(refuse(400, e)),
        Err(e @ "pairing-off") => return Some(refuse(404, e)),
        Err(e) => return Some(refuse(401, e)),
    };
    // A note or report that carries the sender's own token is refused, never kept (the client tidies it out first).
    if let Some(t) = token.filter(|t| send && t.len() >= 8) {
        let mut rest = b.clone();
        if let Some(o) = rest.as_object_mut() {
            o.remove("token");
        }
        if rest.to_string().contains(t) {
            return Some(refuse(400, "token-in-body"));
        }
    }
    let note = format!("account#{}", super::correlate(&account));
    let done = match path {
        "/v1/agent/feedback" => note_of(&b)
            .and_then(|n| app.store.add_feedback(&account, &soul, &n, now))
            .map(|id| json!({"ok": true, "id": id})),
        "/v1/agent/reports" => report_of(&b)
            .and_then(|r| app.store.add_report(&account, &soul, &r, now))
            .map(|(id, until)| json!({"ok": true, "id": id, "keptUntil": until})),
        "/v1/agent/feedback/list" => app
            .store
            .feedback_list(&account, id, now)
            .map(|rows| json!({"feedback": rows})),
        "/v1/agent/reports/list" => app
            .store
            .report_list(&account, id, now)
            .map(|rows| json!({"reports": rows})),
        // A delete names its own kind: a report's id is not deleted through feedback's path.
        _ => match id {
            Some(id)
                if table_of(id)
                    == Some(if feedback {
                        "feedback_v1"
                    } else {
                        "reports_v1"
                    }) =>
            {
                app.store
                    .dev_delete(&account, id)
                    .map(|()| json!({"deleted": true, "id": id}))
            }
            Some(_) => Err("unknown-id"),
            None => Err("request"),
        },
    };
    Some(match done {
        Ok(v) => answer(200, v, note),
        Err(e) => refuse(status_of(e), e),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: u64 = 1_800_000_000;

    fn store() -> Store {
        Store::open(std::path::Path::new(":memory:")).expect("the store")
    }

    fn note(text: &str) -> Note {
        note_of(&json!({"text": text, "kind": "bug"})).expect("a note")
    }

    fn report() -> Report {
        report_of(&json!({"title": "walk stuck", "excerpt": "> walk\nrefused", "analysis": "the walk stopped",
                          "world": "eden", "consent": {"hash": "a".repeat(64), "at": T0}}))
        .expect("a report")
    }

    #[test]
    fn a2_a_note_is_checked_by_field() {
        let ok = note_of(&json!({"text": "the walk stops", "kind": "confusion", "about": "walk",
            "client": {"version": "0.155.0", "build": "b1", "harness": "claude-code", "os": "darwin", "extra": "x"},
            "recent": [{"op": "walk", "code": "ok"}, {"op": "look"}]}))
        .unwrap();
        assert_eq!(ok.kind, "confusion");
        assert_eq!(
            ok.client,
            json!({"version": "0.155.0", "build": "b1", "harness": "claude-code", "os": "darwin"}),
            "the four fields alone"
        );
        assert_eq!(
            ok.recent,
            json!([{"op": "walk", "code": "ok"}, {"op": "look", "code": null}])
        );
        let refused = |b: Value| note_of(&b).unwrap_err();
        assert_eq!(refused(json!({"kind": "bug"})), "text");
        assert_eq!(refused(json!({"text": "  "})), "empty");
        assert_eq!(
            refused(json!({"text": "é".repeat(TEXT_MOST + 1)})),
            "too-long"
        );
        assert!(
            note_of(&json!({"text": "é".repeat(TEXT_MOST)})).is_ok(),
            "characters, not bytes"
        );
        assert_eq!(refused(json!({"text": "x", "kind": "rant"})), "kind");
        assert_eq!(
            refused(json!({"text": "x", "recent": vec![json!({"op": "look"}); RECENT_MOST + 1]})),
            "recent"
        );
        assert_eq!(
            refused(json!({"text": "x", "recent": [{"code": "ok"}]})),
            "recent"
        );
        assert_eq!(refused(json!({"text": "x", "client": "0.1"})), "client");
    }

    #[test]
    fn a3_a_report_needs_consent_and_keeps_to_its_sizes() {
        let base = json!({"title": "t", "excerpt": "e", "analysis": "a", "world": "eden",
                          "consent": {"hash": "b".repeat(64), "at": T0}});
        assert!(report_of(&base).is_ok());
        let with = |key: &str, v: Value| {
            let mut b = base.clone();
            b[key] = v;
            report_of(&b).unwrap_err()
        };
        assert_eq!(with("consent", Value::Null), "consent-required");
        assert_eq!(with("consent", json!({"at": T0})), "consent-required");
        assert_eq!(with("consent", json!({"hash": "zz", "at": T0})), "consent");
        assert_eq!(with("consent", json!({"hash": "b".repeat(64)})), "consent");
        assert_eq!(
            with("excerpt", json!("x".repeat(EXCERPT_MOST + 1))),
            "too-long"
        );
        assert_eq!(
            with("analysis", json!("x".repeat(ANALYSIS_MOST + 1))),
            "too-long"
        );
        assert_eq!(with("world", Value::Null), "world");
        assert!(
            report_of(&{
                let mut b = base.clone();
                b["excerpt"] = json!("x".repeat(EXCERPT_MOST));
                b
            })
            .is_ok()
        );
    }

    #[test]
    fn a2_a3_rates_by_soul_and_by_account() {
        let s = store();
        for i in 0..FEEDBACK_DAY_MOST {
            s.add_feedback("acct_a", "soul-1", &note("n"), T0 + i as u64)
                .unwrap();
        }
        assert_eq!(
            s.add_feedback("acct_a", "soul-1", &note("n"), T0 + 60),
            Err("feedback-rate")
        );
        assert!(
            s.add_feedback("acct_a", "soul-2", &note("n"), T0 + 60)
                .is_ok(),
            "a Soul's own count"
        );
        assert!(
            s.add_feedback("acct_a", "soul-1", &note("n"), T0 + DAY_S + 1)
                .is_ok(),
            "a day later"
        );
        for i in 0..REPORT_DAY_MOST {
            s.add_report("acct_a", "soul-1", &report(), T0 + i as u64)
                .unwrap();
        }
        assert_eq!(
            s.add_report("acct_a", "soul-2", &report(), T0 + 60),
            Err("report-rate"),
            "the account's"
        );
        let (_, until) = s
            .add_report("acct_b", "soul-3", &report(), T0 + 60)
            .unwrap();
        assert_eq!(until, T0 + 60 + REPORT_KEPT_S);
    }

    #[test]
    fn a2_a3_a4_the_owner_lists_and_deletes_their_own_now() {
        let s = store();
        let mine = s
            .add_feedback("acct_a", "soul-1", &note("mine"), T0)
            .unwrap();
        let theirs = s
            .add_feedback("acct_b", "soul-9", &note("theirs"), T0)
            .unwrap();
        let (rp, _) = s.add_report("acct_a", "soul-2", &report(), T0).unwrap();
        let list = s.feedback_list("acct_a", None, T0).unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["text"], "mine");
        assert_eq!(list[0]["keptUntil"], json!(T0 + FEEDBACK_KEPT_S));
        assert_eq!(
            s.feedback_list("acct_a", Some(&theirs), T0),
            Err("unknown-id")
        );
        let reports = s.report_list("acct_a", None, T0).unwrap();
        assert!(
            reports[0].get("excerpt").is_none(),
            "the list leaves the text out"
        );
        let one = s.report_list("acct_a", Some(&rp), T0).unwrap();
        assert_eq!(one[0]["excerpt"], "> walk\nrefused");
        assert_eq!(one[0]["consent"]["hash"], "a".repeat(64));
        assert_eq!(
            s.dev_delete("acct_a", &theirs),
            Err("unknown-id"),
            "never another account's"
        );
        s.dev_delete("acct_a", &mine).unwrap();
        s.dev_delete("acct_a", &rp).unwrap();
        assert!(s.feedback_list("acct_a", None, T0).unwrap().is_empty());
        assert!(s.report_list("acct_a", None, T0).unwrap().is_empty());
        assert_eq!(
            s.dev_queue(T0).unwrap().len(),
            1,
            "only the other account's note is left"
        );
    }

    #[test]
    fn a4_the_sweep_deletes_old_rows_at_most_once_a_day() {
        let s = store();
        let old_note = s
            .add_feedback("acct_a", "soul-1", &note("old"), T0)
            .unwrap();
        s.add_report("acct_a", "soul-1", &report(), T0).unwrap();
        // 91 days on: the report is past its 90, the note within its 180.
        let later = T0 + 91 * DAY_S;
        assert!(s.report_list("acct_a", None, later).unwrap().is_empty());
        assert_eq!(s.feedback_list("acct_a", None, later).unwrap().len(), 1);
        // Past 180 days, but within a day of the last sweep: kept until the next.
        let past = T0 + FEEDBACK_KEPT_S + 1;
        let swept_at = T0 + FEEDBACK_KEPT_S - DAY_S / 2;
        s.feedback_list("acct_a", None, swept_at).unwrap();
        assert_eq!(
            s.feedback_list("acct_a", Some(&old_note), past)
                .unwrap()
                .len(),
            1
        );
        assert!(
            s.feedback_list("acct_a", None, swept_at + DAY_S)
                .unwrap()
                .is_empty()
        );
    }

    fn rows(s: &Store, table: &str) -> i64 {
        s.db.lock()
            .unwrap()
            .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0))
            .unwrap()
    }

    #[test]
    fn a4_rows_expire_with_no_feedback_traffic() {
        // Opening the store sweeps: rows sent long ago are gone after a restart, with no request here.
        let dir = std::env::temp_dir().join(format!("souls-feedback-{}", to_hex(&random::<8>())));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("accounts.sqlite");
        let (t, then) = (now(), now() - FEEDBACK_KEPT_S - 2 * DAY_S);
        {
            let s = Store::open(&file).unwrap();
            s.add_feedback("acct_a", "soul-1", &note("old"), t).unwrap();
            s.add_report("acct_a", "soul-1", &report(), t).unwrap();
            s.add_feedback("acct_a", "soul-1", &note("new"), t).unwrap();
            // Time passes with no request here: the old rows age past their keeping, the last sweep two days back.
            let db = s.db.lock().unwrap();
            db.execute(
                "UPDATE feedback_v1 SET at = ?1 WHERE text = 'old'",
                params![then as i64],
            )
            .unwrap();
            db.execute("UPDATE reports_v1 SET at = ?1", params![then as i64])
                .unwrap();
            db.execute("UPDATE dev_sent_v1 SET at = ?1", params![then as i64])
                .unwrap();
            db.execute(
                "UPDATE dev_swept_v1 SET at = ?1",
                params![(t - 2 * DAY_S) as i64],
            )
            .unwrap();
        }
        let s = Store::open(&file).unwrap();
        assert_eq!(rows(&s, "feedback_v1"), 1, "the old note is gone");
        assert_eq!(rows(&s, "reports_v1"), 0, "the old report is gone");
        assert_eq!(
            rows(&s, "dev_sent_v1"),
            0,
            "the send log keeps only the last day"
        );
        drop(s);
        let _ = std::fs::remove_dir_all(&dir);
        // The hourly tick's sweep, alone: a report past its 90 days goes.
        let s = store();
        s.add_report("acct_a", "soul-1", &report(), T0).unwrap();
        s.sweep_expired(T0 + REPORT_KEPT_S + DAY_S).unwrap();
        assert_eq!(rows(&s, "reports_v1"), 0);
    }

    #[test]
    fn a2_a3_a_delete_does_not_reopen_the_days_slot() {
        let s = store();
        let mut ids = Vec::new();
        for i in 0..FEEDBACK_DAY_MOST {
            ids.push(
                s.add_feedback("acct_a", "soul-1", &note("n"), T0 + i as u64)
                    .unwrap(),
            );
        }
        for id in &ids {
            s.dev_delete("acct_a", id).unwrap();
        }
        assert_eq!(rows(&s, "feedback_v1"), 0);
        assert_eq!(
            s.add_feedback("acct_a", "soul-1", &note("n"), T0 + 60),
            Err("feedback-rate")
        );
        for i in 0..REPORT_DAY_MOST {
            let (id, _) = s
                .add_report("acct_a", "soul-1", &report(), T0 + i as u64)
                .unwrap();
            s.dev_delete("acct_a", &id).unwrap();
        }
        assert_eq!(
            s.add_report("acct_a", "soul-2", &report(), T0 + 60),
            Err("report-rate")
        );
        assert!(
            s.add_feedback("acct_a", "soul-1", &note("n"), T0 + DAY_S + 10)
                .is_ok(),
            "a day later"
        );
    }

    #[test]
    fn a5_the_queue_names_no_account_and_take_and_close_mark_rows() {
        let s = store();
        let fb = s
            .add_feedback(
                "acct_a",
                "soul-1",
                &note_of(&json!({"text": "first line\nmore", "kind": "suggestion",
                    "client": {"version": "0.155.0", "harness": "codex", "os": "linux"},
                    "recent": [{"op": "walk", "code": "walk.blocked"}]}))
                .unwrap(),
                T0,
            )
            .unwrap();
        let (rp, _) = s.add_report("acct_a", "soul-1", &report(), T0 + 1).unwrap();
        let q = s.dev_queue(T0 + 2).unwrap();
        assert_eq!(q.len(), 2);
        assert_eq!(q[0]["id"], json!(fb));
        assert_eq!(q[0]["title"], "first line");
        assert_eq!(q[0]["harness"], "codex");
        assert_eq!(
            q[0]["recent"],
            json!([{"op": "walk", "code": "walk.blocked"}])
        );
        assert_eq!(q[1]["excerpt"], "> walk\nrefused");
        assert_eq!(q[1]["world"], "eden");
        assert!(
            !q.iter().any(|r| r.to_string().contains("acct_a")),
            "no account"
        );
        s.dev_mark(&fb, None, T0 + 3).unwrap();
        assert_eq!(s.dev_queue(T0 + 3).unwrap()[0]["taken"], json!(T0 + 3));
        s.dev_mark(&rp, Some("fixed in #1"), T0 + 4).unwrap();
        assert_eq!(s.dev_queue(T0 + 4).unwrap().len(), 1);
        assert_eq!(s.dev_mark(&rp, Some("again"), T0 + 5), Err("unknown-id"));
        assert_eq!(s.dev_mark("x_1", None, T0), Err("unknown-id"));
    }
}
