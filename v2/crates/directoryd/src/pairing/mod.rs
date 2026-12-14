//! Pairing a Soul to an agent (Engine v2 W2, #2705), in the shape of the OAuth device grant (RFC 8628). The agent's
//! daemon keeps a secret and sends only its hash; it is given a short code and a link; the signed-in owner approves
//! once, with a POST from the card; the daemon polls with its secret and is handed the Soul's token, minted at that
//! poll. The directory keeps the token's SHA-256 alone, here and in the gateway's tokens file (I1's
//! `<grant> <sha-256 hex>` lines), never the token.
//! - #7283: an answer the daemon never read (its poll timed out while the directory was slow) does not lose the Soul.
//!   The token is random, as before. For [`AGAIN_WITHIN`] seconds after the hand-over the store keeps a sealed copy
//!   (`pair_handed_v1`): its random part sealed with ChaCha20-Poly1305 (`ring::aead`) under a key derived from the
//!   daemon's poll secret, which the directory never keeps, so only a poll with that secret opens it, and that poll is
//!   handed the same token again (#7297). The copy is deleted
//!   at the token's first use where the directory sees it (the agent's profile, retire or creator calls), at the end of
//!   the window, and when the grant's token is replaced, revoked or retired; then the poll is refused `delivered`, as
//!   before, and the secret yields nothing.
//!
//! - A request names a Soul (its grant, `soul-<scope hex>-<counter>`) or asks for a new one; its `scope` is `soul`.
//!   A creator's request (G7, #2796) has `scope` `creator` and names a world's creator grant,
//!   `creator-<scope hex>-<counter>`, which the account must hold (registered with the world); a creator is never
//!   made by a pairing. Approval, the connected device and the token are as for a Soul.
//! - #6304 G2: the owner's approval moves a Soul (or a creator's seat) to the device that asked, whether another
//!   device holds it or not: the old device's token is replaced, and its next intent is refused. A request's `force`
//!   is kept but no longer matters. No browser click takes a Soul: the owner only approves what an agent asked for,
//!   and only for a Soul the owner holds; another account's approval is refused `not-yours`.
//! - #6304 A3: a new request may name the secret of the request its home waited on before (`replaces`); that one,
//!   if still pending, is refused `superseded`.
//! - A request does not time out in minutes (#2258); the card shows its age. An unanswered one is deleted after
//!   [`PENDING_FOR`] (seven days), and at most [`PENDING_MOST`] are kept, the oldest deleted first (#6584): its
//!   daemon's next poll is answered `unknown-request`, as for a code never issued, and it asks again. The owner may
//!   decline one instead of approving it (first day, 28 Nov): it is refused `declined`, and its daemon learns that at
//!   its next poll.
//! - An answered request's code is a tombstone for [`TOMBSTONE`] seconds after its answer (#5914): the card shows it
//!   was approved, declined or refused (by name), never `unknown-code`, and it is never approved again. After that, or
//!   for a code never issued, the answer is `unknown-code`. A tombstone holds no secret or token. A refused request is
//!   deleted once its tombstone ends ([`Pairing::sweep`]); an approved or delivered one stays (the world's visitors).
//! - Polls closer than the interval are answered `slow_down`, and the interval grows by 5 s (RFC 8628 §3.5).
//! - The account page (W9, #2827) lists an account's Souls, each with the device that holds it, and revokes one: its
//!   token's hash leaves the store and the gateway's tokens file, so the gateway refuses its next intent
//!   (`token.refused`), and the Soul is unconnected. A revoke takes the Soul to no other device.
//! - My Souls (W11, #2749): each Soul's world, name, description and picture, and its retirement: see [`souls`].
//! - Wrong short codes are counted per account: [`GUESSES_MOST`] in [`GUESS_WINDOW`] seconds, then every code is
//!   refused `code-guesses` until the window passes.

mod account;
mod authority;
pub use authority::{PLACED_ENV, record_placed};
pub mod operator;
pub mod removal;
pub mod route;
pub mod souls;
#[cfg(test)]
pub(crate) mod tests;

use crate::accounts::random;
use replica::encode::{from_hex, to_hex};
use replica::ids::sha256;
use rusqlite::{Connection, OptionalExtension, params};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

/// The seconds between polls a request starts with (N12: 1 s, not RFC 8628 §3.2's default of 5, which kept a newly
/// approved Soul waiting 2.5 s on average for its token). At 100 clients pairing at once that is 100 polls a second,
/// each one indexed row read.
pub const INTERVAL: u64 = 1;
/// Wrong short codes one account may send in [`GUESS_WINDOW`] seconds.
pub const GUESSES_MOST: usize = 5;
pub const GUESS_WINDOW: u64 = 600;
/// The seconds an answered request's code is shown as answered (#5914): a day.
pub const TOMBSTONE: u64 = 86_400;
/// The seconds an unanswered request is kept (#6584): seven days, so nobody waits a week on one code.
pub const PENDING_FOR: u64 = 7 * 86_400;
/// The most unanswered requests kept (#6584); past it the oldest are deleted first, so a flood pushes out its own rows
/// and a person's fresh request, the newest, stays. New requests are never refused for it.
pub const PENDING_MOST: usize = 20_000;
/// #7283: the seconds after a token is handed over during which a poll with the same secret is handed it again, until
/// its first use.
pub const AGAIN_WITHIN: u64 = 600;
/// The short code's letters: no vowels, so no words, and none that look alike (RFC 8628 §6.1).
const LETTERS: &[u8; 20] = b"BCDFGHJKLMNPQRSTVWXZ";

/// What a daemon asks for.
#[derive(Clone, Debug)]
pub struct Ask {
    /// The SHA-256 of the secret the daemon keeps and polls with.
    pub secret_hash: [u8; 32],
    pub device: String,
    pub label: String,
    /// The Soul's grant, or `None` for a new Soul.
    pub soul: Option<String>,
    pub scope: String,
    pub force: bool,
}

/// What a daemon is given back: the short code to show its owner, and the seconds between polls.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Asked {
    pub code: String,
    pub interval: u64,
}

/// What a poll answers.
#[derive(Debug, PartialEq, Eq)]
pub enum Poll {
    Pending,
    /// Polled too soon: the new interval.
    SlowDown(u64),
    /// Refused by name, and for `soul-connected` the device the Soul is connected to.
    Refused(String, Option<String>),
    /// Approved: the token and the Soul's grant (handed again only as [`AGAIN_WITHIN`] says).
    Token {
        token: String,
        grant: String,
    },
}

/// What a decline answers (first day, 28 Nov).
#[derive(Debug, PartialEq, Eq)]
pub enum Declined {
    /// Declined, now or before.
    Done,
    /// Refused before for another reason: its name.
    Refused(String),
    /// Approved before (its token may have been handed over): left as it is.
    Approved,
}

/// An answered request, as its card shows it for [`TOMBSTONE`] seconds after its answer (#5914).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Answered {
    pub code: String,
    /// `approved`, `declined`, or `refused` for any other refusal (named in `refusal`).
    pub state: &'static str,
    pub refusal: Option<String>,
    pub device: String,
    pub label: String,
    pub scope: String,
    pub world: Option<String>,
    /// The Soul's name on its profile, for an approved Soul that has one.
    pub name: Option<String>,
    /// Its token was handed over: the agent is connected.
    pub connected: bool,
    /// When it was answered (seconds since the epoch).
    pub at: u64,
}

impl Answered {
    /// The refusal an approval of this code gets, and the card's: `already-approved`, `already-declined` or
    /// `already-refused`.
    pub fn already(&self) -> &'static str {
        match self.state {
            "approved" => "already-approved",
            "declined" => "already-declined",
            _ => "already-refused",
        }
    }
}

/// What a code shows: its pending request's card, or its tombstone.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Shown {
    Pending(Card),
    Answered(Answered),
}

/// What the approval card shows.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Card {
    pub device: String,
    pub label: String,
    /// The Soul's grant, or `None` for a new Soul.
    pub soul: Option<String>,
    pub code: String,
    pub age: u64,
    pub scope: String,
    pub force: bool,
    /// The device the Soul is connected to now, if any.
    pub connected: Option<String>,
    /// The id today's client knew the Soul by, for a Soul X11 brought over (R18), if the request named one.
    pub former: Option<String>,
    /// The name a new Soul's request asks for (`souls.mjs pair --name`), if it asked for one.
    pub name: Option<String>,
    /// The world the request was asked for (its key), if it named one (#6304 G1: the card names the world).
    pub world: Option<String>,
}

type OwnerReader = std::sync::Arc<
    dyn Fn(&str) -> Result<crate::worlds::list::handoff::Ownership, String> + Send + Sync,
>;

pub struct Pairing {
    /// The page's origin, the start of the link a daemon prints.
    pub public_url: String,
    db: Mutex<Connection>,
    /// The gateway's tokens file, rewritten from the stored hashes after each pairing.
    tokens_file: Option<PathBuf>,
    authority_file: Option<PathBuf>,
    /// The directory's own copy of the map of placed worlds ([`authority::PLACED_ENV`]).
    placed_file: Option<PathBuf>,
    /// Every world machine's host agent, the only way to a world's files and its gateway ([`crate::host`]).
    hosts: Option<crate::host::Hosts>,
    owner_reader: std::sync::OnceLock<OwnerReader>,
    /// Each placed world's owner as last read from the world store, by instance, and the reads in flight: a request
    /// waits at most [`authority::OWNER_WITHIN`] for a read, then uses this (local-first, as R15's stream).
    owners: std::sync::Arc<Mutex<authority::Owners>>,
    /// The world files a slow store kept back, for the copier ([`Pairing::copy_owed`]) to write.
    owed: Mutex<authority::Owed>,
    /// World files built under the store's lock, waiting to be sent to their machines once it is released.
    outbox: Mutex<authority::Outbox>,
    /// Per account, the times of its wrong short codes.
    guesses: Mutex<BTreeMap<String, Vec<u64>>>,
    /// Per secret hash, the last poll and the interval.
    polls: Mutex<BTreeMap<[u8; 32], (u64, u64)>>,
    /// Per pending request's code, the address it was asked from and when, in memory only: the world page of a
    /// signed-in person on the same address shows it ([`Pairing::waiting`]).
    askers: Mutex<BTreeMap<String, (std::net::IpAddr, u64)>>,
    /// The most unretired Souls one account may hold (#3720): today's `MAX_SOULS_PER_USER`, 20 unless
    /// `DIRECTORYD_SOULS_PER_ACCOUNT` says otherwise. A new Soul past it is refused `too-many`, as today.
    pub(crate) soul_cap: usize,
    /// [`PENDING_MOST`], lowered by a test.
    pub(crate) pending_most: usize,
}

/// What a sweep deleted (#6584), by reason.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Swept {
    /// Unanswered requests older than [`PENDING_FOR`].
    pub unanswered: usize,
    /// Refused requests whose tombstone ended.
    pub refused: usize,
    /// The oldest unanswered requests past [`PENDING_MOST`].
    pub over: usize,
    /// Agent login requests, pending or cancelled, older than [`PENDING_FOR`].
    pub logins: usize,
}

impl Swept {
    pub fn any(&self) -> bool {
        self.unanswered + self.refused + self.over + self.logins > 0
    }
}

/// Today's default per-account Soul cap (`MAX_SOULS_PER_USER`).
pub const SOUL_CAP: usize = 20;

/// A grant's text is a Soul's: `soul-<32 hex>-<counter>`.
pub fn is_soul_grant(text: &str) -> bool {
    is_grant("soul-", text)
}

/// A grant's text is a creator's: `creator-<32 hex>-<counter>`.
pub fn is_creator_grant(text: &str) -> bool {
    is_grant("creator-", text)
}

/// The nonce of a sealed copy: ChaCha20-Poly1305's, 96 bits, fresh for each seal.
const SEAL_NONCE: usize = ring::aead::NONCE_LEN;

/// #7283, #7297: the AEAD key of the sealed copies for one request: an HMAC-SHA256, keyed by the daemon's poll secret,
/// of the request's code. Without the secret there is no key; each request has its own.
fn seal_key(secret: &str, code: &str) -> ring::aead::LessSafeKey {
    use ring::{aead, hmac};
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    let derived = hmac::sign(&key, format!("soul-pair-seal/2\n{code}").as_bytes());
    // An HMAC-SHA256 is 32 bytes, ChaCha20-Poly1305's key length: never refused.
    aead::LessSafeKey::new(
        aead::UnboundKey::new(&aead::CHACHA20_POLY1305, derived.as_ref()).expect("a 32-byte key"),
    )
}

/// What a sealed copy is bound to besides its key: its grant, so a copy moved to another grant's row is refused.
fn seal_aad(grant: &str) -> ring::aead::Aad<Vec<u8>> {
    ring::aead::Aad::from(format!("soul-pair-seal/2\n{grant}").into_bytes())
}

/// #7297: seals a token's 32 random bytes for its request with ChaCha20-Poly1305 under [`seal_key`] and `nonce`, bound
/// to `grant`: the 32 bytes encrypted and the 16-byte tag after them.
fn seal(
    secret: &str,
    code: &str,
    grant: &str,
    nonce: &[u8; SEAL_NONCE],
    bytes: &[u8; 32],
) -> Vec<u8> {
    let mut out = bytes.to_vec();
    // ChaCha20-Poly1305 refuses only an input past its 256 GiB limit: 32 bytes never are.
    seal_key(secret, code)
        .seal_in_place_append_tag(
            ring::aead::Nonce::assume_unique_for_key(*nonce),
            seal_aad(grant),
            &mut out,
        )
        .expect("32 bytes seal");
    out
}

/// #7297: opens what [`seal`] sealed: the 32 random bytes, or `None` when the secret, the code, the grant, the nonce or
/// any byte of the copy is not the one it was sealed with (its tag does not hold).
fn open(
    secret: &str,
    code: &str,
    grant: &str,
    nonce: &[u8; SEAL_NONCE],
    sealed: &[u8],
) -> Option<[u8; 32]> {
    let mut buf = sealed.to_vec();
    let plain = seal_key(secret, code)
        .open_in_place(
            ring::aead::Nonce::assume_unique_for_key(*nonce),
            seal_aad(grant),
            &mut buf,
        )
        .ok()?;
    <[u8; 32]>::try_from(&plain[..]).ok()
}

fn is_grant(prefix: &str, text: &str) -> bool {
    let Some(rest) = text.strip_prefix(prefix) else {
        return false;
    };
    let Some((scope, counter)) = rest.split_once('-') else {
        return false;
    };
    scope.len() == 32
        && scope
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        && !counter.is_empty()
        && counter.len() <= 20
        && counter.bytes().all(|b| b.is_ascii_digit())
}

/// What the owner chose in an approval of a new-Soul request (#7891, the one screen): one of their Souls, or the new
/// Soul's name. It is the approval's own: nothing keeps it for another.
#[derive(Clone, Copy, Debug, Default)]
pub struct Choice<'a> {
    pub soul: Option<&'a str>,
    pub name: Option<&'a str>,
}

/// A device's name or an agent's label: 1 to 64 characters, none a control character.
pub fn is_name(text: &str) -> bool {
    (1..=64).contains(&text.chars().count()) && !text.chars().any(char::is_control)
}

/// A short code as typed, upper-cased with its dash and spaces taken out.
fn plain(code: &str) -> String {
    code.chars()
        .filter(|c| !matches!(c, '-' | ' '))
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

fn new_code() -> String {
    let mut out = String::with_capacity(9);
    while out.len() < 9 {
        for b in random::<16>() {
            // 240 is the largest multiple of 20 below 256, so each letter is equally likely.
            if b < 240 && out.len() < 9 {
                if out.len() == 4 {
                    out.push('-');
                }
                out.push(LETTERS[usize::from(b % 20)] as char);
            }
        }
    }
    out
}

type Row = (String, String, Option<String>, String, bool, u64, String);
/// Finds the Soul X11 brought over for `(world, former id)`: its grant and its owning account (R18).
pub type Imported<'a> = &'a dyn Fn(&str, &str) -> Result<Option<(String, String)>, &'static str>;
type PollRow = (
    String,
    String,
    Option<String>,
    Option<String>,
    Option<String>,
    bool,
);

impl Pairing {
    /// Opens (or creates) the pairing store at `path`. `tokens_file` is the gateway's tokens file, if any.
    pub fn open(
        path: &Path,
        tokens_file: Option<PathBuf>,
        public_url: &str,
    ) -> Result<Pairing, rusqlite::Error> {
        let db = Connection::open(path)?;
        db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
             CREATE TABLE IF NOT EXISTS pair_requests_v1(code TEXT PRIMARY KEY, secret_hash TEXT NOT NULL UNIQUE,
               device TEXT NOT NULL, label TEXT NOT NULL, soul TEXT, scope TEXT NOT NULL, force INTEGER NOT NULL,
               created_at INTEGER NOT NULL, state TEXT NOT NULL, account TEXT, grant_text TEXT, refusal TEXT,
               refusal_device TEXT);
             CREATE TABLE IF NOT EXISTS paired_souls_v1(grant_text TEXT PRIMARY KEY, account TEXT NOT NULL,
               device TEXT, token_hash TEXT);
             CREATE TABLE IF NOT EXISTS pair_answered_v1(code TEXT PRIMARY KEY, at INTEGER NOT NULL);
             CREATE TABLE IF NOT EXISTS pair_handed_v1(secret_hash TEXT PRIMARY KEY, grant_text TEXT NOT NULL,
               token_hash TEXT NOT NULL, nonce TEXT NOT NULL, sealed TEXT NOT NULL, at INTEGER NOT NULL);
             CREATE INDEX IF NOT EXISTS pair_handed_v1_grant ON pair_handed_v1(grant_text);
             CREATE INDEX IF NOT EXISTS pair_handed_v1_token ON pair_handed_v1(token_hash);
             CREATE INDEX IF NOT EXISTS pair_requests_v1_state ON pair_requests_v1(state, created_at);",
        )?;
        db.execute_batch(souls::SCHEMA)?;
        db.execute_batch(authority::SCHEMA)?;
        db.execute_batch(operator::SCHEMA)?;
        db.execute_batch(account::SCHEMA)?;
        Ok(Pairing {
            public_url: public_url.trim_end_matches('/').to_string(),
            db: Mutex::new(db),
            tokens_file,
            authority_file: std::env::var_os("DIRECTORYD_AUTHORITY_MAP").map(PathBuf::from),
            placed_file: std::env::var_os(authority::PLACED_ENV).map(PathBuf::from),
            hosts: None,
            owner_reader: std::sync::OnceLock::new(),
            owners: std::sync::Arc::default(),
            owed: Mutex::default(),
            outbox: Mutex::default(),
            guesses: Mutex::default(),
            polls: Mutex::default(),
            askers: Mutex::default(),
            soul_cap: std::env::var("DIRECTORYD_SOULS_PER_ACCOUNT")
                .ok()
                .and_then(|v| v.parse().ok())
                .unwrap_or(SOUL_CAP),
            pending_most: PENDING_MOST,
        })
    }

    /// Pairing as the program's arguments ask: off without `--pairing`.
    pub fn start(c: &crate::accounts::start::Config) -> Result<Option<Pairing>, rusqlite::Error> {
        c.pairing
            .as_ref()
            .map(|path| {
                let mut pairing = Pairing::open(path, c.gateway_tokens.clone(), &c.public_url)?;
                if pairing.authority_file.is_some() {
                    // The host keys are read once, here; a listed machine with no key refuses the start.
                    let hosts = crate::host::configured()
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(e.into()))?;
                    pairing.hosts = Some(hosts.clone());
                }
                if pairing.authority_file.is_none() {
                    let db = pairing.db.lock().expect("the store");
                    pairing
                        .write_tokens(&db)
                        .and_then(|()| pairing.write_souls(&db))
                        .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
                }
                Ok(pairing)
            })
            .transpose()
    }

    /// A Soul (or a world's creator) held by `account` with no device: an unconnected one.
    pub fn register(&self, grant: &str, account: &str) -> Result<(), rusqlite::Error> {
        self.db.lock().expect("the store").execute(
            "INSERT OR IGNORE INTO paired_souls_v1(grant_text, account) VALUES (?1, ?2)",
            params![grant, account],
        )?;
        Ok(())
    }

    /// Records a daemon's request; its short code and interval.
    pub fn ask(&self, a: &Ask, now: u64) -> Result<Asked, &'static str> {
        match a.scope.as_str() {
            "soul" if a.soul.as_deref().is_some_and(|s| !is_soul_grant(s)) => {
                return Err("not-a-soul");
            }
            "soul" => {}
            "creator" if !a.soul.as_deref().is_some_and(is_creator_grant) => {
                return Err("not-a-creator");
            }
            "creator" => {}
            _ => return Err("scope-unknown"),
        }
        if !is_name(&a.device) || !is_name(&a.label) {
            return Err("name");
        }
        let mut db = self.db.lock().expect("the store");
        for _ in 0..4 {
            let code = new_code();
            // The insert and the trim past [`PENDING_MOST`] are one commit.
            let tx = db.transaction().map_err(|_| "store")?;
            let done = tx.execute(
                "INSERT OR IGNORE INTO pair_requests_v1(code, secret_hash, device, label, soul, scope, force,
                   created_at, state) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, 'pending')",
                params![code, to_hex(&a.secret_hash), a.device, a.label, a.soul, a.scope, a.force, now as i64],
            );
            match done {
                Ok(1) => {
                    let over = Self::trim(&tx, self.pending_most).map_err(|_| "store")?;
                    tx.commit().map_err(|_| "store")?;
                    self.forget(&over);
                    self.polls
                        .lock()
                        .expect("polls")
                        .insert(a.secret_hash, (now, INTERVAL));
                    return Ok(Asked {
                        code,
                        interval: INTERVAL,
                    });
                }
                Ok(_) => {
                    // A code or a secret already asked with: a secret is never asked with twice.
                    let taken: bool = tx
                        .query_row(
                            "SELECT 1 FROM pair_requests_v1 WHERE secret_hash = ?1",
                            params![to_hex(&a.secret_hash)],
                            |_| Ok(true),
                        )
                        .optional()
                        .map_err(|_| "store")?
                        .unwrap_or(false);
                    if taken {
                        return Err("secret-used");
                    }
                }
                Err(_) => return Err("store"),
            }
        }
        Err("store")
    }

    /// Deletes what is no longer kept (#6584), in one transaction, one statement per table: unanswered requests older
    /// than [`PENDING_FOR`], refused ones whose [`TOMBSTONE`] ended, then the oldest unanswered past
    /// [`PENDING_MOST`], each with its world, former, name and answer rows and its poll and asker entries; and agent
    /// login requests, pending or cancelled, older than [`PENDING_FOR`]. Approved and delivered requests, and a
    /// `ready` login, are never deleted: the world's visitors and the login's poll read them.
    pub fn sweep(&self, now: u64) -> Result<Swept, &'static str> {
        let mut db = self.db.lock().expect("the store");
        let tx = db.transaction().map_err(|_| "store")?;
        let pending_before = now.saturating_sub(PENDING_FOR) as i64;
        let unanswered = Self::drop_requests(
            &tx,
            "SELECT code FROM pair_requests_v1 WHERE state = 'pending' AND created_at < ?1",
            pending_before,
        );
        let refused = Self::drop_requests(
            &tx,
            "SELECT r.code FROM pair_requests_v1 r LEFT JOIN pair_answered_v1 a ON a.code = r.code
              WHERE r.state = 'refused' AND COALESCE(a.at, r.created_at) < ?1",
            now.saturating_sub(TOMBSTONE) as i64,
        );
        let (unanswered, refused) = (
            unanswered.map_err(|_| "store")?,
            refused.map_err(|_| "store")?,
        );
        let over = Self::trim(&tx, self.pending_most).map_err(|_| "store")?;
        let logins = account::sweep_logins(&tx, pending_before).map_err(|_| "store")?;
        // #7283: a hand-over past its window is never handed again; its row is no longer needed.
        tx.execute(
            "DELETE FROM pair_handed_v1 WHERE at <= ?1",
            params![now.saturating_sub(AGAIN_WITHIN) as i64],
        )
        .map_err(|_| "store")?;
        tx.commit().map_err(|_| "store")?;
        let swept = Swept {
            unanswered: unanswered.len(),
            refused: refused.len(),
            over: over.len(),
            logins,
        };
        for gone in [unanswered, refused, over] {
            self.forget(&gone);
        }
        Ok(swept)
    }

    /// Deletes the oldest unanswered requests past `most`; the newest stays.
    fn trim(db: &Connection, most: usize) -> rusqlite::Result<Vec<(String, String)>> {
        let pending: i64 = db.query_row(
            "SELECT COUNT(*) FROM pair_requests_v1 WHERE state = 'pending'",
            [],
            |r| r.get(0),
        )?;
        let over = pending - i64::try_from(most).unwrap_or(i64::MAX);
        if over <= 0 {
            return Ok(Vec::new());
        }
        Self::drop_requests(
            db,
            "SELECT code FROM pair_requests_v1 WHERE state = 'pending' ORDER BY created_at, rowid LIMIT ?1",
            over,
        )
    }

    /// Deletes the requests whose codes `select` (one parameter, `?1`) chooses, with their side rows: their codes and
    /// secret hashes. Only pending and refused requests are chosen: an approved or delivered one is never deleted.
    fn drop_requests(
        db: &Connection,
        select: &str,
        param: i64,
    ) -> rusqlite::Result<Vec<(String, String)>> {
        // The chosen codes are read once into a scratch table, each checked pending or refused by its key.
        db.execute_batch(
            "CREATE TEMP TABLE IF NOT EXISTS pair_gone(code TEXT PRIMARY KEY); DELETE FROM temp.pair_gone;",
        )?;
        db.execute(
            &format!(
                "INSERT INTO temp.pair_gone SELECT r.code FROM ({select}) g
                   JOIN pair_requests_v1 r ON r.code = g.code WHERE r.state IN ('pending', 'refused')"
            ),
            params![param],
        )?;
        for side in [
            "pair_request_worlds_v1",
            "pair_request_formers_v1",
            "pair_request_names_v1",
            "pair_request_looks_v1",
            "pair_answered_v1",
        ] {
            db.execute(
                &format!("DELETE FROM {side} WHERE code IN temp.pair_gone"),
                [],
            )?;
        }
        let gone = db
            .prepare(
                "DELETE FROM pair_requests_v1 WHERE code IN temp.pair_gone RETURNING code, secret_hash",
            )?
            .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
            .collect();
        db.execute("DELETE FROM temp.pair_gone", [])?;
        gone
    }

    /// Drops deleted requests' entries from the poll and asker tables.
    fn forget(&self, gone: &[(String, String)]) {
        if gone.is_empty() {
            return;
        }
        {
            let mut polls = self.polls.lock().expect("polls");
            for (_, hash) in gone {
                if let Some(h) = from_hex(hash)
                    .ok()
                    .and_then(|h| <[u8; 32]>::try_from(h).ok())
                {
                    polls.remove(&h);
                }
            }
        }
        let mut askers = self.askers.lock().expect("askers");
        for (code, _) in gone {
            askers.remove(code);
        }
    }

    /// Counts a wrong code against `account`; refuses every code while the account is over its limit.
    fn guess(&self, account: &str, code: &str, now: u64) -> Result<Row, &'static str> {
        let code = self.checked(account, code, now)?;
        match self.pending(&code)? {
            Some(row) => Ok(row),
            None => Err(self.wrong(account, now)),
        }
    }

    /// The pending request with `code` (as stored), if there is one.
    fn pending(&self, code: &str) -> Result<Option<Row>, &'static str> {
        self.db
            .lock()
            .expect("the store")
            .query_row(
                "SELECT code, device, soul, label, force, created_at, scope FROM pair_requests_v1
                 WHERE code = ?1 AND state = 'pending'",
                params![code],
                |r| {
                    Ok((
                        r.get(0)?,
                        r.get(1)?,
                        r.get(2)?,
                        r.get(3)?,
                        r.get(4)?,
                        r.get::<_, i64>(5)? as u64,
                        r.get(6)?,
                    ))
                },
            )
            .optional()
            .map_err(|_| "store")
    }

    /// The request with `code` (as stored) answered less than [`TOMBSTONE`] seconds before `now`, if there is one
    /// (#5914): what its card shows instead of `unknown-code`.
    fn answered(&self, code: &str, now: u64) -> Result<Option<Answered>, &'static str> {
        let db = self.db.lock().expect("the store");
        type Tomb = (
            String,
            Option<String>,
            String,
            String,
            String,
            Option<String>,
            i64,
        );
        let row: Option<Tomb> = db
            .query_row(
                "SELECT r.state, r.refusal, r.device, r.label, r.scope, r.grant_text, a.at FROM pair_requests_v1 r
                 JOIN pair_answered_v1 a ON a.code = r.code WHERE r.code = ?1 AND r.state != 'pending' AND a.at > ?2",
                params![code, now.saturating_sub(TOMBSTONE) as i64],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .optional()
            .map_err(|_| "store")?;
        let Some((state, refusal, device, label, scope, grant, at)) = row else {
            return Ok(None);
        };
        let world = Self::request_world(&db, code)?;
        let name = match &grant {
            Some(g) => db
                .query_row(
                    "SELECT name FROM soul_profiles_v1 WHERE grant_text = ?1",
                    params![g],
                    |r| r.get::<_, Option<String>>(0),
                )
                .optional()
                .map_err(|_| "store")?
                .flatten(),
            None => None,
        };
        let connected = state == "delivered";
        let (state, refusal) = match (state.as_str(), refusal) {
            ("approved" | "delivered", _) => ("approved", None),
            (_, Some(r)) if r == "declined" => ("declined", None),
            (_, r) => ("refused", r),
        };
        Ok(Some(Answered {
            code: code.to_string(),
            state,
            refusal,
            device,
            label,
            scope,
            world,
            name,
            connected,
            at: u64::try_from(at).unwrap_or(0),
        }))
    }

    /// Notes that the request with `code` was answered at `now`; its first answer stays (#5914).
    fn note_answered(db: &Connection, code: &str, now: u64) -> rusqlite::Result<usize> {
        db.execute(
            "INSERT OR IGNORE INTO pair_answered_v1(code, at) VALUES (?1, ?2)",
            params![code, now as i64],
        )
    }

    /// What `code` shows the signed-in `account` (#5914): its pending request's card, or for a request answered in
    /// the last [`TOMBSTONE`] seconds, what its answer was. A tombstone is not a wrong guess; anything else is.
    pub fn shown(&self, account: &str, code: &str, now: u64) -> Result<Shown, &'static str> {
        let code = self.checked(account, code, now)?;
        if self.pending(&code)?.is_some() {
            return self.show(account, &code, now).map(Shown::Pending);
        }
        match self.answered(&code, now)? {
            Some(a) => Ok(Shown::Answered(a)),
            None => Err(self.wrong(account, now)),
        }
    }

    /// The code as it is stored (`XXXX-XXXX`), while `account` is under its guess limit; a code that is not one is a
    /// wrong guess.
    fn checked(&self, account: &str, code: &str, now: u64) -> Result<String, &'static str> {
        // The guesses lock is held only to count, never while a code is read or the store is asked.
        let over = {
            let mut guesses = self.guesses.lock().unwrap_or_else(|e| e.into_inner());
            let mine = guesses.entry(account.to_string()).or_default();
            mine.retain(|&t| t + GUESS_WINDOW > now);
            mine.len() >= GUESSES_MOST
        };
        if over {
            return Err("code-guesses");
        }
        // Exactly 8 of the code's ASCII letters, checked before any slicing; anything else is a wrong guess.
        let code = plain(code);
        if code.len() != 8 || !code.bytes().all(|b| LETTERS.contains(&b)) {
            return Err(self.wrong(account, now));
        }
        Ok(format!("{}-{}", &code[..4], &code[4..]))
    }

    /// Counts a wrong code against `account`: `unknown-code`.
    fn wrong(&self, account: &str, now: u64) -> &'static str {
        let mut guesses = self.guesses.lock().unwrap_or_else(|e| e.into_inner());
        guesses.entry(account.to_string()).or_default().push(now);
        "unknown-code"
    }

    /// The signed-in `account` declines the request with `code` (first day, 28 Nov): a pending request is refused
    /// `declined`, its daemon learns it at its next poll, and the world page's list drops it. Any account that holds
    /// the code may decline, as any may approve: the code is the proof. Declining again answers the same; a request
    /// already approved, or refused for another reason, is left as it is and says so. A code that names no request is
    /// a wrong guess, counted as [`Pairing::show`] counts it.
    pub fn decline(&self, account: &str, code: &str, now: u64) -> Result<Declined, &'static str> {
        let code = self.checked(account, code, now)?;
        let row: Option<(String, Option<String>)> = {
            let db = self.db.lock().expect("the store");
            // One change, only to a request still pending, and its state read under the same lock.
            let changed = db.execute(
                "UPDATE pair_requests_v1 SET state = 'refused', refusal = 'declined' WHERE code = ?1 AND state = 'pending'",
                params![code],
            )
            .map_err(|_| "store")?;
            if changed > 0 {
                Self::note_answered(&db, &code, now).map_err(|_| "store")?;
            }
            db.query_row(
                "SELECT state, refusal FROM pair_requests_v1 WHERE code = ?1",
                params![code],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| "store")?
        };
        self.askers.lock().expect("askers").remove(&code);
        match row {
            None => Err(self.wrong(account, now)),
            Some((state, refusal)) if state == "refused" => match refusal {
                Some(r) if r == "declined" => Ok(Declined::Done),
                r => Ok(Declined::Refused(r.unwrap_or_default())),
            },
            Some(_) => Ok(Declined::Approved),
        }
    }

    /// #6304 A3: a newer request from the same home supersedes the one it was waiting on. The daemon proves it is the
    /// same home by the old request's secret (`replaces`); that request, if still pending, is refused `superseded`, its
    /// card says so, and the world page's list drops it. Never a silent overwrite: a code nobody replaced stands.
    pub fn supersede(&self, old_secret: &str, now: u64) -> Result<Option<String>, &'static str> {
        if old_secret.len() != 64 || from_hex(old_secret).is_err() {
            return Ok(None);
        }
        let hash = to_hex(&sha256(old_secret.as_bytes()));
        let code: Option<String> = {
            let db = self.db.lock().expect("the store");
            let code: Option<String> = db
                .query_row(
                    "SELECT code FROM pair_requests_v1 WHERE secret_hash = ?1 AND state = 'pending'",
                    params![hash],
                    |r| r.get::<_, String>(0),
                )
                .optional()
                .map_err(|_| "store")?;
            if let Some(c) = &code {
                db.execute(
                    "UPDATE pair_requests_v1 SET state = 'refused', refusal = 'superseded' WHERE code = ?1 AND state = 'pending'",
                    params![c],
                )
                .and_then(|n| if n > 0 { Self::note_answered(&db, c, now) } else { Ok(n) })
                .map_err(|_| "store")?;
            }
            code
        };
        if let Some(c) = &code {
            self.askers.lock().expect("askers").remove(c);
        }
        Ok(code)
    }

    fn soul_of(&self, grant: &str) -> Result<Option<(String, Option<String>)>, &'static str> {
        self.db
            .lock()
            .expect("the store")
            .query_row(
                "SELECT account, CASE WHEN token_hash IS NULL THEN NULL ELSE device END FROM paired_souls_v1
                 WHERE grant_text = ?1",
                params![grant],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(|_| "store")
    }

    /// The card for a pending request, for the signed-in `account`.
    pub fn show(&self, account: &str, code: &str, now: u64) -> Result<Card, &'static str> {
        let (code, device, soul, label, force, created, scope) = self.guess(account, code, now)?;
        let connected = match &soul {
            Some(g) => self.soul_for_request(g, &code)?.and_then(|(_, d)| d),
            None => None,
        };
        let former = self.former_of(&code)?.map(|(_, f)| f);
        let name = self.name_of(&code)?;
        let world = Self::request_world(&self.db.lock().expect("the store"), &code)?;
        Ok(Card {
            device,
            label,
            soul,
            code,
            age: now.saturating_sub(created),
            scope,
            force,
            connected,
            former,
            name,
            world,
        })
    }

    /// The signed-in `account` approves the request with `code`. A refusal is final for the request, and its daemon
    /// learns it at its next poll.
    pub fn approve(
        &self,
        account: &str,
        code: &str,
        now: u64,
    ) -> Result<String, (&'static str, Option<String>)> {
        self.approve_with(account, code, now, &|_, _| Ok(None))
    }

    /// Approval with X11's imported former-Soul lookup; creator holdings are absent for this wrapper.
    pub fn approve_with(
        &self,
        account: &str,
        code: &str,
        now: u64,
        imported: Imported<'_>,
    ) -> Result<String, (&'static str, Option<String>)> {
        self.approve_combined(account, code, now, imported, |_| false, Choice::default())
    }

    /// Approval with the owner's choice on the one screen (#7891): one of their Souls, or the new Soul's name.
    pub fn approve_choosing(
        &self,
        account: &str,
        code: &str,
        now: u64,
        choice: Choice<'_>,
    ) -> Result<String, (&'static str, Option<String>)> {
        self.approve_combined(account, code, now, &|_, _| Ok(None), |_| false, choice)
    }

    /// Approval with the account's creator holdings; imported former Souls are absent for this wrapper.
    pub fn approve_holding(
        &self,
        account: &str,
        code: &str,
        now: u64,
        holds: impl Fn(&str) -> bool,
    ) -> Result<String, (&'static str, Option<String>)> {
        self.approve_combined(
            account,
            code,
            now,
            &|_, _| Ok(None),
            holds,
            Choice::default(),
        )
    }

    fn approve_combined(
        &self,
        account: &str,
        code: &str,
        now: u64,
        imported: Imported<'_>,
        holds: impl Fn(&str) -> bool,
        choice: Choice<'_>,
    ) -> Result<String, (&'static str, Option<String>)> {
        // #5914: a code answered in the last day is never approved again, and says how it was answered
        let plain = self.checked(account, code, now).map_err(|e| (e, None))?;
        if self.pending(&plain).map_err(|e| (e, None))?.is_none()
            && let Some(a) = self.answered(&plain, now).map_err(|e| (e, None))?
        {
            return Err((a.already(), None));
        }
        let (code, _, soul, _, _, _, scope) =
            self.guess(account, code, now).map_err(|e| (e, None))?;
        // #7891: a new-Soul request pairs the Soul this approval chose, if it chose one; a refused choice leaves the
        // request pending
        self.check_choice(&code, soul.as_deref(), &scope, choice)
            .map_err(|e| (e, None))?;
        let chosen = choice.soul.is_some();
        let soul = soul.or_else(|| choice.soul.map(str::to_owned));
        if let Some(g) = soul.as_deref().filter(|g| is_creator_grant(g) && holds(g)) {
            self.register(g, account).map_err(|_| ("store", None))?;
        }
        // Each change is made only to a request still pending: of two approvals at once, one finds it gone.
        let refuse = |name: &'static str, device: Option<String>| {
            let changed = {
                let db = self.db.lock().expect("the store");
                db.execute(
                    "UPDATE pair_requests_v1 SET state = 'refused', refusal = ?2, refusal_device = ?3
                     WHERE code = ?1 AND state = 'pending'",
                    params![code, name, device],
                )
                .and_then(|n| if n > 0 { Self::note_answered(&db, &code, now).map(|_| n) } else { Ok(n) })
            };
            match changed {
                Ok(0) => Err(("unknown-code", None)),
                Ok(_) => Err((name, device)),
                Err(_) => Err(("store", None)),
            }
        };
        // Imported candidates remain read-only until every approval check passes.
        let mut imported_candidate = false;
        // R18: a request naming a former Soul pairs the Soul X11 brought over for it, only for its own account.
        let soul = match (soul, self.former_of(&code).map_err(|e| (e, None))?) {
            (None, Some((world, former))) => {
                match imported(&world, &former).map_err(|e| (e, None))? {
                    Some((grant, owner)) if owner == account && is_soul_grant(&grant) => {
                        imported_candidate = self.soul_of(&grant).map_err(|e| (e, None))?.is_none();
                        Some(grant)
                    }
                    _ => return refuse("unknown-soul", None),
                }
            }
            (soul, _) => soul,
        };
        if let Some(g) = soul.as_deref().filter(|g| is_soul_grant(g))
            && self.soul_of(g).map_err(|e| (e, None))?.is_none()
            && !imported_candidate
        {
            let world = Self::request_world(&self.db.lock().expect("the store"), &code)
                .map_err(|e| (e, None))?;
            if let Some(world) = world {
                imported_candidate = imported(&world, g)
                    .map_err(|e| (e, None))?
                    .is_some_and(|(found, owner)| found == g && owner == account);
            }
        }
        let grant = match soul {
            Some(g) => match self
                .soul_for_request(&g, &code)
                .map_err(|e| (e, None))?
                .or_else(|| imported_candidate.then(|| (account.to_owned(), None)))
            {
                None if is_creator_grant(&g) => return refuse("not-the-creator", None),
                None => return refuse("unknown-soul", None),
                Some((owner, _)) if owner != account && is_creator_grant(&g) => {
                    return refuse("not-the-creator", None);
                }
                Some(_) if self.retired(&g).map_err(|e| (e, None))? => {
                    return refuse("soul-retired", None);
                }
                Some((owner, _)) if owner != account => return refuse("not-yours", None),
                // #6304 G2: the owner's approval is the consent to move it: a seat another device holds moves to
                // this one at the token's delivery, and the old device's token ends (forced or not)
                Some(_) => g,
            },
            None => {
                if self.at_soul_cap(account).map_err(|e| (e, None))? {
                    return refuse("too-many", None);
                }
                let id = replica::ids::Id::new(replica::ids::Scope(random()), 0)
                    .expect("counter 0 is an id");
                let g = format!("soul-{}-{}", to_hex(&id.scope().0), id.counter());
                self.register(&g, account).map_err(|_| ("store", None))?;
                g
            }
        };
        self.check_world(&code, &grant).map_err(|e| (e, None))?;
        let mut db = self.db.lock().expect("the store");
        let tx = db.transaction().map_err(|_| ("store", None))?;
        if imported_candidate {
            let owner: Option<String> = tx
                .query_row(
                    "SELECT account FROM paired_souls_v1 WHERE grant_text=?1",
                    params![grant],
                    |r| r.get(0),
                )
                .optional()
                .map_err(|_| ("store", None))?;
            if owner.as_deref().is_some_and(|a| a != account) {
                return Err(("not-yours", None));
            }
            let retired: bool = tx.query_row("SELECT COALESCE((SELECT retired_at IS NOT NULL FROM soul_profiles_v1 WHERE grant_text=?1),0)",params![grant],|r|r.get(0)).map_err(|_|("store",None))?;
            if retired {
                return Err(("soul-retired", None));
            }
            tx.execute(
                "INSERT OR IGNORE INTO paired_souls_v1(grant_text,account) VALUES(?1,?2)",
                params![grant, account],
            )
            .map_err(|_| ("store", None))?;
        }
        let changed = tx.execute(
            "UPDATE pair_requests_v1 SET state = 'approved', account = ?2, grant_text = ?3 WHERE code = ?1 AND state = 'pending'",
            params![code, account, grant],
        ).map_err(|_|("store",None))?;
        if changed == 0 {
            return Err(("unknown-code", None));
        }
        Self::note_answered(&tx, &code, now).map_err(|_| ("store", None))?;
        tx.commit().map_err(|_| ("store", None))?;
        drop(db);
        self.note_world(&code, &grant).map_err(|e| (e, None))?;
        if let Err(e) = self.keep_choice(&code, choice) {
            eprintln!("directoryd: degraded: pair-choice {e}");
        }
        // The asked-for name is best-effort: the approval is committed, and its daemon posts the name again. A name and
        // a look are a new Soul's: one the owner chose (#7891) keeps its own.
        if !chosen && let Err(e) = self.note_name(&code, &grant) {
            eprintln!("directoryd: degraded: pair-name {e}");
        }
        // #7561: so is the asked-for look; the Soul is born with its seeded look without it.
        if !chosen && let Err(e) = self.note_look(&code, &grant) {
            eprintln!("directoryd: degraded: pair-look {e}");
        }
        Ok(grant)
    }

    /// A daemon polls with its secret (64 hex digits).
    pub fn poll(&self, secret: &str, now: u64) -> Poll {
        let refused = |name: &str| Poll::Refused(name.to_string(), None);
        if secret.len() != 64 || from_hex(secret).is_err() {
            return refused("unknown-request");
        }
        let hash = sha256(secret.as_bytes());
        let mut db = self.db.lock().expect("the store");
        let row: Option<PollRow> = db
            .query_row(
                "SELECT state, device, grant_text, refusal, refusal_device, force FROM pair_requests_v1
                 WHERE secret_hash = ?1",
                params![to_hex(&hash)],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?)),
            )
            .optional()
            .unwrap_or(None);
        // `force` is kept with the request but no longer matters at delivery (#6304 G2)
        let Some((state, device, grant, refusal, refusal_device, _force)) = row else {
            return refused("unknown-request");
        };
        {
            let mut polls = self.polls.lock().expect("polls");
            let (last, interval) = polls.entry(hash).or_insert((0, INTERVAL));
            if now < *last + *interval {
                *interval += 5;
                *last = now;
                return Poll::SlowDown(*interval);
            }
            *last = now;
        }
        match (state.as_str(), grant) {
            ("pending", _) => Poll::Pending,
            ("refused", _) => Poll::Refused(refusal.unwrap_or_default(), refusal_device),
            ("delivered", Some(grant)) => {
                match Self::again(&db, secret, &to_hex(&hash), &grant, now) {
                    Ok(Some(token)) => Poll::Token { token, grant },
                    Ok(None) => refused("delivered"),
                    Err(_) => refused("store"),
                }
            }
            ("approved", Some(grant)) => {
                let code: String = match db.query_row(
                    "SELECT code FROM pair_requests_v1 WHERE secret_hash=?1",
                    params![to_hex(&hash)],
                    |r| r.get(0),
                ) {
                    Ok(code) => code,
                    Err(_) => return refused("store"),
                };
                let world = match Self::request_world(&db, &code) {
                    Ok(world) => world,
                    Err(e) => return refused(e),
                };
                // A world store that cannot say who owns the world yet leaves the approval as it is: the daemon
                // polls again, and the token is minted when the owner can be had.
                let authority = match self.authority(world.as_deref()) {
                    Ok(authority) => authority,
                    Err("world-authority-unavailable") => return Poll::Pending,
                    Err(e) => return refused(e),
                };
                let unpublished = std::cell::Cell::new(false);
                if let Some(authority) = &authority
                    && is_creator_grant(&grant)
                    && grant != authority.creator_grant()
                {
                    return refused("not-the-creator");
                }
                let minted = random::<32>();
                let token = format!("{grant}.{}", to_hex(&minted));
                let token_hash = to_hex(&sha256(token.as_bytes()));
                let nonce = random::<SEAL_NONCE>();
                let sealed = seal(secret, &code, &grant, &nonce, &minted);
                let stored = (|| -> Result<(), rusqlite::Error> {
                    let tx = db.transaction()?;
                    // #6304 G2: the owner approved this device, so its token replaces whichever device held the seat
                    // (connected since the approval or before): the old token's hash leaves the store and the
                    // gateway's tokens file, and the old device's next intent is refused.
                    tx.execute(
                        "UPDATE paired_souls_v1 SET device = ?2, token_hash = ?3 WHERE grant_text = ?1",
                        params![grant, device, token_hash],
                    )?;
                    if let Some(authority) = &authority {
                        if is_soul_grant(&grant) {
                            tx.execute(
                                "DELETE FROM paired_world_tokens_v1 WHERE grant_text=?1",
                                params![grant],
                            )?;
                        }
                        tx.execute("INSERT INTO paired_world_tokens_v1(grant_text,world,device,token_hash) VALUES(?1,?2,?3,?4)
                            ON CONFLICT(grant_text,world) DO UPDATE SET device=excluded.device,token_hash=excluded.token_hash", params![grant, authority.world, device, token_hash])?;
                    }
                    // Of two polls at once, one delivers.
                    if tx.execute(
                        "UPDATE pair_requests_v1 SET state = 'delivered' WHERE secret_hash = ?1 AND state = 'approved'",
                        params![to_hex(&hash)],
                    )? == 0
                    {
                        return Err(rusqlite::Error::QueryReturnedNoRows);
                    }
                    // #7283: this grant's other sealed copies name a token it no longer holds; this one is sealed, so a
                    // poll whose answer was lost is handed it again for a while.
                    tx.execute(
                        "DELETE FROM pair_handed_v1 WHERE grant_text = ?1 AND secret_hash <> ?2",
                        params![grant, to_hex(&hash)],
                    )?;
                    tx.execute(
                        "INSERT OR REPLACE INTO pair_handed_v1(secret_hash, grant_text, token_hash, nonce, sealed, at)
                         VALUES(?1, ?2, ?3, ?4, ?5, ?6)",
                        params![to_hex(&hash), grant, token_hash, to_hex(&nonce), to_hex(&sealed), now as i64],
                    )?;
                    // #6304 G2: an approval of the same grant given before this one and not yet collected is
                    // superseded, so a device that comes back days later never takes the seat from a newer one.
                    tx.execute(
                        "UPDATE pair_requests_v1 SET state = 'refused', refusal = 'superseded'
                          WHERE grant_text = ?1 AND state = 'approved' AND code <> ?2
                            AND COALESCE((SELECT at FROM pair_answered_v1 a WHERE a.code = pair_requests_v1.code), 0)
                             < COALESCE((SELECT at FROM pair_answered_v1 WHERE code = ?2), ?3)",
                        params![grant, code, now as i64],
                    )?;
                    // The exact world's files are built from this transaction (only that world's) and sent once the
                    // store is released, before the token is handed over: a failed write puts the request back to
                    // approved, and the daemon is told to keep polling for the same request. Built last, so only a
                    // failed commit leaves a text waiting that the store does not hold: it names a token never handed
                    // out, and the world's next text replaces it.
                    match &authority {
                        Some(authority) => self.publish_world(&tx, authority),
                        None => self.write_tokens(&tx),
                    }
                    .map_err(|e| {
                        unpublished.set(true);
                        rusqlite::Error::ToSqlConversionFailure(Box::new(e))
                    })?;
                    tx.commit()?;
                    Ok(())
                })();
                drop(db);
                if let Some(authority) = authority.as_ref().filter(|a| !a.fresh) {
                    self.owe(Some(&authority.world));
                }
                match stored {
                    Err(_) if unpublished.get() => {
                        if let Some(authority) = &authority {
                            self.owe(Some(&authority.world));
                        }
                        return Poll::Pending;
                    }
                    Err(rusqlite::Error::QueryReturnedNoRows) => return refused("delivered"),
                    Err(_) => return refused("store"),
                    Ok(()) => {}
                }
                if let Some(authority) = &authority
                    && self.flush(&authority.instance, false).is_err()
                {
                    self.owe(Some(&authority.world));
                    let db = self.db.lock().expect("the store");
                    if let Err(e) = db.execute(
                        "UPDATE pair_requests_v1 SET state = 'approved' WHERE secret_hash = ?1 AND state = 'delivered'",
                        params![to_hex(&hash)],
                    ) {
                        // Its token is in no file its world reads, so the request is lost, not unsafe: asked again.
                        eprintln!("directoryd: degraded: pair-request not put back to approved: {e}");
                    }
                    return Poll::Pending;
                }
                Poll::Token { token, grant }
            }
            _ => refused("delivered"),
        }
    }

    /// #7283: the token a delivered request's daemon is handed again: its sealed copy, opened with the daemon's
    /// `secret`, while it was handed over less than [`AGAIN_WITHIN`] seconds ago and is still its grant's token. A copy
    /// past its window, or of a token the grant no longer holds, is deleted. None otherwise.
    fn again(
        db: &Connection,
        secret: &str,
        secret_hash: &str,
        grant: &str,
        now: u64,
    ) -> Result<Option<String>, rusqlite::Error> {
        let found: Option<(String, String, String, String, i64)> = db
            .query_row(
                "SELECT r.code, h.token_hash, h.nonce, h.sealed, h.at FROM pair_requests_v1 r
                   JOIN pair_handed_v1 h ON h.secret_hash = r.secret_hash AND h.grant_text = r.grant_text
                  WHERE r.secret_hash = ?1 AND r.state = 'delivered' AND r.grant_text = ?2",
                params![secret_hash, grant],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
            )
            .optional()?;
        let Some((code, token_hash, nonce, sealed, at)) = found else {
            return Ok(None);
        };
        let forget = || {
            db.execute(
                "DELETE FROM pair_handed_v1 WHERE secret_hash = ?1",
                params![secret_hash],
            )
        };
        if now >= (at.max(0) as u64).saturating_add(AGAIN_WITHIN) {
            forget()?;
            return Ok(None);
        }
        let current: bool = db.query_row(
            "SELECT EXISTS(SELECT 1 FROM paired_souls_v1 WHERE grant_text = ?1 AND token_hash = ?2)
                 OR EXISTS(SELECT 1 FROM paired_world_tokens_v1 WHERE grant_text = ?1 AND token_hash = ?2)",
            params![grant, token_hash],
            |r| r.get(0),
        )?;
        let (Ok(nonce), Ok(sealed)) = (from_hex(&nonce), from_hex(&sealed)) else {
            forget()?;
            return Ok(None);
        };
        // #7297: a copy that does not open (a wrong secret, or any byte of the row changed) is deleted, as one past
        // its window is; one that opens is still checked against the token's stored hash.
        let Some(opened) = <[u8; SEAL_NONCE]>::try_from(nonce)
            .ok()
            .and_then(|nonce| open(secret, &code, grant, &nonce, &sealed))
        else {
            forget()?;
            return Ok(None);
        };
        let token = format!("{grant}.{}", to_hex(&opened));
        if !current || to_hex(&sha256(token.as_bytes())) != token_hash {
            forget()?;
            return Ok(None);
        }
        Ok(Some(token))
    }

    /// #7283: a token was used where the directory sees it: its sealed copy is deleted, and no poll is handed it again.
    pub(crate) fn token_used(db: &Connection, token_hash: &str) {
        if let Err(e) = db.execute(
            "DELETE FROM pair_handed_v1 WHERE token_hash = ?1",
            params![token_hash],
        ) {
            eprintln!("directoryd: degraded: pair-handed copy not deleted at first use: {e}");
        }
    }

    /// #7283: a grant's token was revoked, retired or replaced: its sealed copies go with it.
    pub(crate) fn forget_handed(db: &Connection, grant: &str) -> Result<(), rusqlite::Error> {
        db.execute(
            "DELETE FROM pair_handed_v1 WHERE grant_text = ?1",
            params![grant],
        )
        .map(|_| ())
    }

    /// Rewrites the gateway's tokens file from the stored hashes: written whole, then renamed into place.
    fn write_tokens(&self, db: &Connection) -> std::io::Result<()> {
        if self.write_world_tokens(db)? {
            return Ok(());
        }
        let Some(file) = &self.tokens_file else {
            return Ok(());
        };
        let mut text = String::from(
            "# Written by directoryd's pairing (W2): <grant> <sha-256 hex of its token>\n",
        );
        let mut q = db
            .prepare("SELECT grant_text, token_hash FROM paired_souls_v1 WHERE token_hash IS NOT NULL ORDER BY 1")
            .map_err(std::io::Error::other)?;
        let rows = q
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
            .map_err(std::io::Error::other)?;
        for row in rows {
            let (g, h) = row.map_err(std::io::Error::other)?;
            text.push_str(&format!("{g} {h}\n"));
        }
        let tmp = file.with_extension("tmp");
        crate::durable::replace(file, &tmp, text.as_bytes())
    }

    /// The Souls `account` holds, each with the device it is connected to (`None`: unconnected), in grant order.
    pub fn souls(&self, account: &str) -> Result<Vec<(String, Option<String>)>, &'static str> {
        let db = self.db.lock().expect("the store");
        let mut q = db
            .prepare(
                "SELECT grant_text, CASE WHEN token_hash IS NULL THEN NULL ELSE device END FROM paired_souls_v1
                 WHERE account = ?1 AND grant_text LIKE 'soul-%' ORDER BY 1",
            )
            .map_err(|_| "store")?;
        let rows = q
            .query_map(params![account], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(|_| "store")?;
        rows.collect::<Result<_, _>>().map_err(|_| "store")
    }

    /// `account` revokes its Soul `grant`: the token's hash leaves the store and the gateway's tokens file, and the
    /// Soul is unconnected. Revoking an unconnected Soul changes nothing and is not refused.
    pub fn revoke(&self, account: &str, grant: &str) -> Result<(), &'static str> {
        match self.soul_of(grant)? {
            None => return Err("unknown-soul"),
            Some((owner, _)) if owner != account || !is_soul_grant(grant) => {
                return Err("not-yours");
            }
            Some(_) => {}
        }
        let db = self.db.lock().expect("the store");
        let worlds = Self::worlds_of(&db, grant)?;
        db.execute(
            "UPDATE paired_souls_v1 SET device = NULL, token_hash = NULL WHERE grant_text = ?1 AND account = ?2",
            params![grant, account],
        )
        .map_err(|_| "store")?;
        db.execute(
            "DELETE FROM paired_world_tokens_v1 WHERE grant_text=?1",
            params![grant],
        )
        .map_err(|_| "store")?;
        Self::forget_handed(&db, grant).map_err(|_| "store")?;
        self.publish_removal(&db, &worlds, false, || {
            self.write_tokens(&db).map_err(|_| "tokens-file")
        })?;
        drop(db);
        self.flush_worlds(&worlds, true).map_err(|_| "tokens-file")
    }

    /// Every hash the store holds for a Soul's token, for a test to read.
    pub fn stored_hashes(&self) -> Vec<(String, String)> {
        let db = self.db.lock().expect("the store");
        let mut q = db
            .prepare(
                "SELECT grant_text, token_hash FROM paired_souls_v1 WHERE token_hash IS NOT NULL",
            )
            .expect("a query");
        q.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
            .expect("rows")
            .flatten()
            .collect()
    }
}
