//! The account store (W1): one SQLite file with one owning program. It maps each exact (issuer, subject) to a random
//! account id (`acct_<uuid>`, today's `provider_accounts_v1` shape, so the accounts import X11 reads it as it is), and
//! each account to a random principal id, the only one that enters effects. The program holds SQLite's exclusive
//! lock for as long as it has the file open, so a second program opening it is refused; a consistent copy is taken
//! through the owner with SQLite's online backup, never by copying the file.

use super::{principal_from_text, principal_text, random};
use replica::ids::{Id, Scope};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use std::path::Path;
use std::sync::Mutex;
use std::time::Duration;

/// A signed-in account: its id, kept here and in the page, and its principal id, the one worlds see.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Account {
    pub account: String,
    pub principal: Id,
}

/// The store's errors, by name.
#[derive(Debug)]
pub enum StoreError {
    /// Another program holds the file.
    Owned,
    Sqlite(rusqlite::Error),
}

impl std::fmt::Display for StoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            StoreError::Owned => write!(f, "store-owned: another program holds the account store"),
            StoreError::Sqlite(e) => write!(f, "store: {e}"),
        }
    }
}

impl From<rusqlite::Error> for StoreError {
    fn from(e: rusqlite::Error) -> StoreError {
        StoreError::Sqlite(e)
    }
}

pub struct Store {
    pub(super) db: Mutex<Connection>,
}

impl Store {
    /// Opens (or creates) the store at `path` and takes it for this program alone.
    pub fn open(path: &Path) -> Result<Store, StoreError> {
        let db = Connection::open(path)?;
        db.busy_timeout(Duration::ZERO)?;
        // Exclusive locking before WAL: the WAL index then lives in this process's memory, and the lock taken by the
        // first write below is held until the program closes the file.
        db.pragma_update(None, "locking_mode", "EXCLUSIVE")?;
        let owned = |e: rusqlite::Error| match e.sqlite_error_code() {
            Some(rusqlite::ErrorCode::DatabaseBusy | rusqlite::ErrorCode::DatabaseLocked) => {
                StoreError::Owned
            }
            _ => StoreError::Sqlite(e),
        };
        db.pragma_update(None, "journal_mode", "WAL")
            .map_err(owned)?;
        db.execute_batch(
            "PRAGMA synchronous=FULL;
             BEGIN EXCLUSIVE;
             CREATE TABLE IF NOT EXISTS provider_accounts_v1(account_id TEXT PRIMARY KEY, issuer TEXT NOT NULL,
               subject TEXT NOT NULL, created_at INTEGER NOT NULL, UNIQUE(issuer, subject));
             CREATE TABLE IF NOT EXISTS account_principals_v1(account_id TEXT PRIMARY KEY
               REFERENCES provider_accounts_v1(account_id), principal_id TEXT NOT NULL UNIQUE,
               created_at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS account_grants_v1(account_id TEXT NOT NULL
               REFERENCES provider_accounts_v1(account_id), grant_text TEXT NOT NULL, follow TEXT,
               UNIQUE(account_id, grant_text));
             CREATE TABLE IF NOT EXISTS revoked_sessions_v1(issuer TEXT NOT NULL, session_id TEXT NOT NULL,
               revoked_at INTEGER NOT NULL, PRIMARY KEY(issuer, session_id));
             CREATE TABLE IF NOT EXISTS mailbox_v1(id TEXT PRIMARY KEY, soul TEXT NOT NULL, text TEXT NOT NULL,
               at INTEGER NOT NULL, state TEXT NOT NULL, outcome TEXT, closed_at INTEGER);
             CREATE INDEX IF NOT EXISTS mailbox_v1_open ON mailbox_v1(state, at);
             CREATE TABLE IF NOT EXISTS prayers_v1(id TEXT PRIMARY KEY, soul TEXT NOT NULL, scope TEXT NOT NULL,
               text TEXT NOT NULL, at INTEGER NOT NULL, answer TEXT, answered_at INTEGER, delivered INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS prayers_v1_scope ON prayers_v1(scope, at);
             CREATE INDEX IF NOT EXISTS prayers_v1_soul ON prayers_v1(soul, at);
             COMMIT;",
        )
        .map_err(owned)?;
        db.execute_batch(super::now::SCHEMA).map_err(owned)?;
        db.execute_batch(super::feedback::SCHEMA).map_err(owned)?;
        let store = Store { db: Mutex::new(db) };
        // Notes and reports past their keeping go at the start too, with no feedback request (#5949, D4).
        if let Err(e) = store.sweep_expired(super::serve::now()) {
            eprintln!("directoryd: degraded: feedback sweep: {e}; retried hourly");
        }
        Ok(store)
    }

    /// The account for (issuer, subject), made with its principal on the first sign-in.
    pub fn sign_in(&self, issuer: &str, subject: &str, now: u64) -> Result<Account, StoreError> {
        let mut db = self.db.lock().expect("the store");
        let tx = db.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let found: Option<String> = tx
            .query_row(
                "SELECT account_id FROM provider_accounts_v1 WHERE issuer = ?1 AND subject = ?2",
                params![issuer, subject],
                |r| r.get(0),
            )
            .optional()?;
        let account = match found {
            Some(a) => a,
            None => {
                let a = account_id();
                tx.execute(
                    "INSERT INTO provider_accounts_v1(account_id, issuer, subject, created_at) VALUES (?1, ?2, ?3, ?4)",
                    params![a, issuer, subject, now as i64],
                )?;
                a
            }
        };
        let principal: Option<String> = tx
            .query_row(
                "SELECT principal_id FROM account_principals_v1 WHERE account_id = ?1",
                params![account],
                |r| r.get(0),
            )
            .optional()?;
        let principal = match principal.as_deref().and_then(principal_from_text) {
            Some(p) => p,
            None => {
                let p = Id::new(Scope(random()), 0).expect("counter 0 is an id");
                tx.execute(
                    "INSERT INTO account_principals_v1(account_id, principal_id, created_at) VALUES (?1, ?2, ?3)",
                    params![account, principal_text(p), now as i64],
                )?;
                p
            }
        };
        tx.commit()?;
        Ok(Account { account, principal })
    }

    /// Records that `account` owns `grant` (a Soul, `soul-…`, or a world it creates, `creator-…`; V13b), with the
    /// body the page follows for it, if any.
    pub fn own(&self, account: &str, grant: &str, follow: Option<&str>) -> Result<(), StoreError> {
        let db = self.db.lock().expect("the store");
        db.execute(
            "INSERT INTO account_grants_v1(account_id, grant_text, follow) VALUES (?1, ?2, ?3)
             ON CONFLICT(account_id, grant_text) DO UPDATE SET follow = excluded.follow",
            params![account, grant, follow],
        )?;
        Ok(())
    }

    /// What `account` owns: each grant and the body the page follows for it, in the order recorded.
    pub fn grants(&self, account: &str) -> Result<Vec<(String, Option<String>)>, StoreError> {
        let db = self.db.lock().expect("the store");
        let mut q = db.prepare(
            "SELECT grant_text, follow FROM account_grants_v1 WHERE account_id = ?1 ORDER BY rowid",
        )?;
        let rows = q.query_map(params![account], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    /// Records that a session was signed out: it gets no view token again, however long its token holds.
    pub fn revoke_session(&self, issuer: &str, session: &str, now: u64) -> Result<(), StoreError> {
        let db = self.db.lock().expect("the store");
        db.execute(
            "INSERT OR IGNORE INTO revoked_sessions_v1(issuer, session_id, revoked_at) VALUES (?1, ?2, ?3)",
            params![issuer, session, now as i64],
        )?;
        Ok(())
    }

    /// Whether a session was signed out.
    pub fn revoked(&self, issuer: &str, session: &str) -> Result<bool, StoreError> {
        let db = self.db.lock().expect("the store");
        Ok(db
            .query_row(
                "SELECT 1 FROM revoked_sessions_v1 WHERE issuer = ?1 AND session_id = ?2",
                params![issuer, session],
                |_| Ok(()),
            )
            .optional()?
            .is_some())
    }

    /// When an account was made, seconds since 1970 (W3's limits for a new account).
    pub fn made(&self, account: &str) -> Result<u64, StoreError> {
        let db = self.db.lock().expect("the store");
        let at: i64 = db.query_row(
            "SELECT created_at FROM provider_accounts_v1 WHERE account_id = ?1",
            params![account],
            |r| r.get(0),
        )?;
        Ok(at as u64)
    }

    /// A consistent copy of the store at `to`, taken while it is in use (SQLite's online backup), for O20 to ship.
    pub fn backup(&self, to: &Path) -> Result<(), StoreError> {
        let db = self.db.lock().expect("the store");
        let mut dst = Connection::open(to)?;
        let b = rusqlite::backup::Backup::new(&db, &mut dst)?;
        b.run_to_completion(256, Duration::ZERO, None)?;
        Ok(())
    }

    /// The Soul X11 brought over for today's Soul `former` at `world` (`imported_souls_v1`, R18): its grant and the
    /// account that owns it (`souls_v1`). `None` when the store holds no import or none for that Soul.
    pub fn imported_soul(
        &self,
        world: &str,
        former: &str,
    ) -> Result<Option<(String, String)>, StoreError> {
        let db = self.db.lock().expect("the store");
        let tables: i64 = db.query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name IN ('imported_souls_v1', 'souls_v1')",
            [],
            |r| r.get(0),
        )?;
        if tables < 2 {
            return Ok(None);
        }
        let row: Option<(String, String)> = db
            .query_row(
                "SELECT i.soul, s.account_id FROM imported_souls_v1 i JOIN souls_v1 s ON s.soul = i.soul
                 WHERE i.world = ?1 AND i.old_soul = ?2",
                params![world, former],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()?;
        Ok(row.and_then(|(soul, account)| {
            principal_from_text(&soul).map(|id| (super::view::grant_text("soul", id), account))
        }))
    }

    /// The Souls X11 brought over for any of `worlds` (`imported_souls_v1`), each as its grant and owning account
    /// (`souls_v1`), for the count an archive waits on (#5006). Empty when the store holds no import.
    pub fn imported_in(&self, worlds: &[String]) -> Result<Vec<(String, String)>, StoreError> {
        let db = self.db.lock().expect("the store");
        let tables: i64 = db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('imported_souls_v1','souls_v1')", [], |r| r.get(0))?;
        if tables != 2 {
            return Ok(Vec::new());
        }
        let mut query = db.prepare(
            "SELECT i.soul, s.account_id FROM imported_souls_v1 i JOIN souls_v1 s ON s.soul = i.soul WHERE i.world = ?1",
        )?;
        let mut out = Vec::new();
        for world in worlds {
            let rows = query.query_map(params![world], |r| {
                Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
            })?;
            for row in rows {
                let (soul, account) = row?;
                if let Some(id) = principal_from_text(&soul) {
                    out.push((super::view::grant_text("soul", id), account));
                }
            }
        }
        Ok(out)
    }

    /// Existing live imported Souls owned by this account, before their first v2 agent connection (W15).
    pub fn imported_souls(
        &self,
        account: &str,
    ) -> Result<Vec<(String, String, String, String)>, StoreError> {
        let db = self.db.lock().expect("the store");
        let tables: i64 = db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('imported_souls_v1','souls_v1')", [], |r| r.get(0))?;
        if tables != 2 {
            return Ok(Vec::new());
        }
        let mut query = db.prepare(
            "SELECT i.soul,i.world,s.name,s.description FROM imported_souls_v1 i
            JOIN souls_v1 s ON s.soul=i.soul WHERE s.account_id=?1 ORDER BY i.soul",
        )?;
        let rows = query.query_map(params![account], |r| {
            Ok((r.get::<_, String>(0)?, r.get(1)?, r.get(2)?, r.get(3)?))
        })?;
        let mut out = Vec::new();
        for row in rows {
            let (soul, world, name, description) = row?;
            if let Some(id) = principal_from_text(&soul) {
                out.push((
                    super::view::grant_text("soul", id),
                    world,
                    name,
                    description,
                ));
            }
        }
        Ok(out)
    }

    /// The looks of this account's imported Souls (#7598, #7620): each one's old body as the import kept it
    /// (`legacy_looks_v1`, eden-residents.mjs and keep-souls.mjs), by grant, as its humanoid look's params (JSON
    /// text). The world gets the same look only when the Soul's agent first joins (`births.json`), so this is where a
    /// Soul that never joined has one. A body that is not a humanoid look with params, or too long to wear, is left out.
    pub fn imported_looks(
        &self,
        account: &str,
    ) -> Result<std::collections::BTreeMap<String, String>, StoreError> {
        let db = self.db.lock().expect("the store");
        let tables: i64 = db.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('imported_souls_v1','souls_v1','legacy_looks_v1')", [], |r| r.get(0))?;
        let mut out = std::collections::BTreeMap::new();
        if tables != 3 {
            return Ok(out);
        }
        let mut query = db.prepare(
            "SELECT i.soul, l.body FROM imported_souls_v1 i JOIN souls_v1 s ON s.soul = i.soul
             JOIN legacy_looks_v1 l ON l.soul = i.soul WHERE s.account_id = ?1",
        )?;
        let rows = query.query_map(params![account], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
        })?;
        for row in rows {
            let (soul, body) = row?;
            let Ok(body) = serde_json::from_str::<serde_json::Value>(&body) else {
                continue;
            };
            let params = body.get("params").filter(|p| p.is_object());
            if let (Some(id), Some("humanoid"), Some(params)) = (
                principal_from_text(&soul),
                body.get("family").and_then(|f| f.as_str()),
                params,
            ) {
                // as births.json takes it (eden-residents.mjs `lookOf`): at most the bytes a worn look may take
                let text = params.to_string();
                if text.len() <= crate::pairing::souls::LOOK_MOST {
                    out.insert(super::view::grant_text("soul", id), text);
                }
            }
        }
        Ok(out)
    }

    /// How many accounts the store holds.
    pub fn accounts(&self) -> Result<u64, StoreError> {
        let db = self.db.lock().expect("the store");
        Ok(
            db.query_row("SELECT COUNT(*) FROM provider_accounts_v1", [], |r| {
                r.get::<_, i64>(0)
            })? as u64,
        )
    }
}

/// `acct_` and a random (version 4) UUID, as today's registry writes it.
fn account_id() -> String {
    let mut b: [u8; 16] = random();
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    let h = replica::encode::to_hex(&b);
    format!(
        "acct_{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    )
}
