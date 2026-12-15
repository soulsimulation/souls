//! Tokens (Engine v2 I1, #2683). A token is the id of what it grants and 32 random bytes, written
//! `<grant>.<64 hex digits>`. The grant is an actor today (a Soul, `soul-<scope hex>-<counter>`, or a creator,
//! `creator-<scope hex>-<counter>`); a session's set of grants (I12) is another grant form, not another token shape.
//! The gateway stores only each token's SHA-256, compares in constant time, and can revoke a token. A token is never
//! printed: [`Token`]'s `Debug` and `Display` show its grant alone.

use std::collections::BTreeMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, RwLock};

use replica::effects::Actor;
use replica::encode::{Value, encode, from_hex, to_hex};
use replica::ids::{Id, Scope, sha256};
use subtle::ConstantTimeEq;

/// What a token grants.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Grant {
    /// One actor: a Soul or a creator. Its intents must name it as their actor.
    Actor(Actor),
}

impl Grant {
    /// The grant as text, the part of a token before its secret.
    pub fn to_text(self) -> String {
        let Grant::Actor(a) = self;
        let (kind, id) = match a {
            Actor::Soul(id) => ("soul", id),
            Actor::Creator(id) => ("creator", id),
            Actor::World => return "world".to_owned(),
        };
        format!("{kind}-{}-{}", to_hex(&id.scope().0), id.counter())
    }

    /// Reads a grant's text; `None` if it is not one.
    pub fn parse(text: &str) -> Option<Grant> {
        let mut parts = text.split('-');
        let (kind, scope, counter) = (parts.next()?, parts.next()?, parts.next()?);
        if parts.next().is_some() {
            return None;
        }
        let scope: [u8; 16] = from_hex(scope).ok()?.try_into().ok()?;
        let id = Id::new(Scope(scope), counter.parse().ok()?)?;
        match kind {
            "soul" => Some(Grant::Actor(Actor::Soul(id))),
            "creator" => Some(Grant::Actor(Actor::Creator(id))),
            _ => None,
        }
    }

    /// The actor's bytes as an intent names it (T10 field 1), the key answers are routed by.
    pub fn key(self) -> Vec<u8> {
        let Grant::Actor(a) = self;
        actor_key(a)
    }
}

/// An actor's bytes as an intent and an answer carry it (`{1: 1 Soul or 2 creator, 2: id}`).
pub fn actor_key(a: Actor) -> Vec<u8> {
    let v = match a {
        Actor::Soul(id) => Value::Map([(1, Value::Uint(1)), (2, id.to_value())].into()),
        Actor::Creator(id) => Value::Map([(1, Value::Uint(2)), (2, id.to_value())].into()),
        Actor::World => Value::Map([(1, Value::Uint(3))].into()),
    };
    encode(&v).unwrap_or_default()
}

/// A token as presented. Its text is private to this module and never formatted.
pub struct Token {
    grant: Grant,
    text: String,
}

impl Token {
    /// Reads a presented token; `None` if it is not `<grant>.<64 hex digits>`.
    pub fn parse(text: &str) -> Option<Token> {
        let (grant, secret) = text.trim().rsplit_once('.')?;
        if secret.len() != 64 || from_hex(secret).is_err() {
            return None;
        }
        Some(Token {
            grant: Grant::parse(grant)?,
            text: text.trim().to_owned(),
        })
    }

    /// A new token for `grant`, its 32 bytes from the operating system's random source.
    pub fn issue(grant: Grant) -> Result<Token, getrandom::Error> {
        let mut secret = [0u8; 32];
        getrandom::fill(&mut secret)?;
        Ok(Token {
            grant,
            text: format!("{}.{}", grant.to_text(), to_hex(&secret)),
        })
    }

    pub fn grant(&self) -> Grant {
        self.grant
    }

    /// The token's text, to hand to its holder once. The gateway never keeps it.
    pub fn reveal(&self) -> &str {
        &self.text
    }

    /// The SHA-256 of the token's text: what the gateway stores.
    pub fn hash(&self) -> [u8; 32] {
        sha256(self.text.as_bytes())
    }
}

impl fmt::Debug for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Token({}, secret withheld)", self.grant.to_text())
    }
}

impl fmt::Display for Token {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.<withheld>", self.grant.to_text())
    }
}

/// Why a token was refused. One name for every case, so a caller learns nothing about which part was wrong.
pub const REFUSED: &str = "token.refused";

/// The stored tokens: per grant (by its text), the SHA-256 of each live token, and the account that owns the grant if
/// the file names one (for the receipts file; never part of a check).
/// The exact world's authority generation, including an explicit no-creator fence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreatorMark {
    pub generation: u64,
    pub owner: Option<Id>,
}

#[derive(Default)]
pub struct Tokens {
    by_grant: BTreeMap<String, (Grant, Vec<[u8; 32]>)>,
    accounts: BTreeMap<String, String>,
    creator: Option<CreatorMark>,
    browser: BTreeMap<[u8; 32], Short>,
}

/// A short token held in memory alone: its grant, and whether a page was given it by the session exchange (a helper's
/// is not).
#[derive(Clone, Copy)]
struct Short {
    grant: Grant,
    page: bool,
}

impl Tokens {
    /// Stores a token's hash, never the token.
    pub fn add(&mut self, grant: Grant, hash: [u8; 32]) {
        self.by_grant
            .entry(grant.to_text())
            .or_insert_with(|| (grant, Vec::new()))
            .1
            .push(hash);
    }

    /// A short browser token belongs to the authority generation that issued it.
    pub fn add_browser(
        &mut self,
        grant: Grant,
        hash: [u8; 32],
        expected: CreatorMark,
        fallback: Option<CreatorMark>,
    ) -> bool {
        if self.creator.or(fallback) != Some(expected) {
            return false;
        }
        self.add(grant, hash);
        self.browser.insert(hash, Short { grant, page: true });
        true
    }

    /// A helper's token (#3727): kept, as a browser token is, while the tokens file names the same authority.
    pub fn add_helper(&mut self, grant: Grant, hash: [u8; 32]) {
        self.add(grant, hash);
        self.browser.insert(hash, Short { grant, page: false });
    }

    /// Names the account that owns `grant`.
    pub fn set_account(&mut self, grant: Grant, account: &str) {
        self.accounts.insert(grant.to_text(), account.to_owned());
    }

    /// The account that owns `grant`, if one is named.
    pub fn account(&self, grant: Grant) -> Option<&str> {
        self.accounts.get(&grant.to_text()).map(String::as_str)
    }

    /// Revokes the token with this hash. True if it was stored.
    pub fn revoke(&mut self, hash: &[u8; 32]) -> bool {
        let mut found = self.browser.remove(hash).is_some();
        for (_, hashes) in self.by_grant.values_mut() {
            hashes.retain(|h| {
                let same = bool::from(h.ct_eq(hash));
                found |= same;
                !same
            });
        }
        found
    }

    /// What a presented token grants, or `None`. The hash is compared in constant time against every hash stored
    /// for the grant it names.
    pub fn check(&self, presented: &Token) -> Option<Grant> {
        let hash = presented.hash();
        let (_, hashes) = self.by_grant.get(&presented.grant.to_text())?;
        let mut ok = subtle::Choice::from(0);
        for h in hashes {
            ok |= h.ct_eq(&hash);
        }
        bool::from(ok).then_some(presented.grant)
    }

    /// Whether a page holds this token, from the session exchange ([`Tokens::add_browser`]): a socket signed in with it
    /// is the page's own, never its owner's agent (#8335). The agent's own token is the pairing's, in the tokens file.
    pub fn of_page(&self, presented: &Token) -> bool {
        self.browser.get(&presented.hash()).is_some_and(|s| s.page)
    }

    /// The hashes stored, as `(grant, hash)`: what a test reads to see that nothing else is kept.
    pub fn stored(&self) -> impl Iterator<Item = (Grant, &[u8; 32])> {
        self.by_grant
            .values()
            .flat_map(|(g, hs)| hs.iter().map(move |h| (*g, h)))
    }

    /// Reads a file of `<grant> <sha-256 hex> [<account>]` lines.
    pub fn read(text: &str) -> Result<Tokens, String> {
        let mut t = Tokens::default();
        for (n, line) in text.lines().enumerate() {
            let line = line.trim();
            if let Some(marker) = line.strip_prefix("# souls-creator/1 ") {
                if t.creator.is_some() {
                    return Err("creator-authority-invalid".into());
                }
                let mut words = marker.split_whitespace();
                let generation = words
                    .next()
                    .and_then(|v| v.parse::<u64>().ok())
                    .ok_or("creator-authority-invalid")?;
                let owner = match words.next().ok_or("creator-authority-invalid")? {
                    "none" => None,
                    text => {
                        let (scope, n) = text.split_once(':').ok_or("creator-authority-invalid")?;
                        let bytes: [u8; 16] = from_hex(scope)
                            .map_err(|_| "creator-authority-invalid")?
                            .try_into()
                            .map_err(|_| "creator-authority-invalid")?;
                        Some(
                            Id::new(
                                Scope(bytes),
                                n.parse().map_err(|_| "creator-authority-invalid")?,
                            )
                            .ok_or("creator-authority-invalid")?,
                        )
                    }
                };
                if words.next().is_some() {
                    return Err("creator-authority-invalid".into());
                }
                t.creator = Some(CreatorMark { generation, owner });
                continue;
            }
            if line.starts_with("# souls-creator/") {
                return Err("creator-authority-invalid".into());
            }
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let bad = || {
                format!(
                    "tokens line {}: want `<grant> <sha-256 hex> [<account>]`",
                    n + 1
                )
            };
            let mut words = line.split_whitespace();
            let (Some(g), Some(h), account, None) =
                (words.next(), words.next(), words.next(), words.next())
            else {
                return Err(bad());
            };
            let grant = Grant::parse(g).ok_or_else(bad)?;
            let hash: [u8; 32] = from_hex(h)
                .ok()
                .and_then(|b| b.try_into().ok())
                .ok_or_else(bad)?;
            t.add(grant, hash);
            if let Some(a) = account {
                t.set_account(grant, a);
            }
        }
        Ok(t)
    }

    /// One line of the file [`Tokens::read`] reads.
    pub fn line(grant: Grant, hash: &[u8; 32]) -> String {
        format!("{} {}\n", grant.to_text(), to_hex(hash))
    }
}

/// What tells a tokens file's versions apart: its modification time, length and inode (a file written whole and
/// renamed into place, as the directory writes it, is a new inode).
type Stamp = (Option<std::time::SystemTime>, u64, u64);

fn stamp(path: &Path) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let m = std::fs::metadata(path).ok()?;
    Some((m.modified().ok(), m.len(), m.ino()))
}

fn read_file(path: &Path) -> Result<Tokens, String> {
    std::fs::read_to_string(path)
        .map_err(|e| e.to_string())
        .and_then(|t| Tokens::read(&t))
}

/// The tokens file, read again whenever it changed (Engine v2 C3, #3367): a token the directory pairs while the
/// gateway runs works at its first sign-in, with no restart. A file that no longer reads leaves the tokens as they
/// were.
pub struct Source {
    path: PathBuf,
    /// The stamp [`Source::refresh`] last read the tokens at.
    seen: Mutex<Option<Stamp>>,
    /// The creator's marker with the stamp it was read at (#6379), so a god's frame reads the file only when it
    /// changed. Its own lock, never held across a read, so a frame never waits on [`Source::refresh`]'s read; taken
    /// after `seen` when both are held.
    held: Mutex<(Option<Stamp>, Option<CreatorMark>)>,
    reads: AtomicU64,
}

/// How many times [`Source::creator`] reads the file when its stamp moves: a read that lands in the middle of a
/// replace is tried again, and after this many it answers the mark it last held.
const STEADY_READS: usize = 3;

impl Source {
    /// Reads the file at `path`, remembering which version it read.
    pub fn open(path: &Path) -> Result<(Source, Tokens), String> {
        let seen = stamp(path);
        let tokens = read_file(path)?;
        let source = Source {
            path: path.to_owned(),
            seen: Mutex::new(seen),
            held: Mutex::new((seen, tokens.creator)),
            reads: AtomicU64::new(0),
        };
        Ok((source, tokens))
    }

    /// How many times the file was read after [`Source::open`] (for tests).
    pub fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }

    fn read_bytes(&self) -> std::io::Result<Vec<u8>> {
        self.reads.fetch_add(1, Ordering::Relaxed);
        std::fs::read(&self.path)
    }

    fn read(&self) -> Result<Tokens, String> {
        self.read_bytes()
            .map_err(|e| e.to_string())
            .and_then(|b| String::from_utf8(b).map_err(|e| e.to_string()))
            .and_then(|t| Tokens::read(&t))
    }

    /// Revalidate creator authority on a creator frame. Unrelated Soul-file churn keeps browser credentials.
    ///
    /// The file is read only when its stamp moved since the mark was last read (#6379); an unchanged file answers the
    /// kept mark with no read and no lock on the tokens. A read in the middle of a replace is tried again; one that
    /// still cannot settle, or a file that cannot be read, answers the mark last held, so a pairing elsewhere never
    /// refuses a god. A steady file that does not parse, or lacks a required marker, still refuses. The tokens are
    /// written only when the creator's marker really changed.
    pub fn creator(
        &self,
        tokens: &RwLock<Tokens>,
        fallback: Id,
        required: bool,
    ) -> Result<CreatorMark, String> {
        let answer = |marker: Option<CreatorMark>| -> Result<CreatorMark, String> {
            if marker.is_none() && required {
                return Err("creator-authority-required".into());
            }
            Ok(marker.unwrap_or(CreatorMark {
                generation: 0,
                owner: Some(fallback),
            }))
        };
        let (at, last) = *self.held.lock().unwrap_or_else(|e| e.into_inner());
        for _ in 0..STEADY_READS {
            let now = stamp(&self.path);
            if now.is_some() && now == at {
                return answer(last);
            }
            let Ok(bytes) = self.read_bytes() else {
                return answer(last);
            };
            if now.is_none() || now != stamp(&self.path) {
                continue;
            }
            // A whole, steady file that does not parse is damaged, not mid-replace: it refuses, as before.
            let read = String::from_utf8(bytes)
                .ok()
                .and_then(|t| Tokens::read(&t).ok())
                .ok_or("creator-authority-unavailable")?;
            let marker = read.creator;
            if marker.is_none() && required {
                return Err("creator-authority-required".into());
            }
            let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
            let changed = tokens.read().unwrap_or_else(|e| e.into_inner()).creator != marker;
            if changed {
                let mut current = tokens.write().unwrap_or_else(|e| e.into_inner());
                if current.creator != marker {
                    // Generation changes revoke old in-memory browser tokens as well as persisted agents.
                    *current = read;
                    *seen = now;
                }
            }
            *self.held.lock().unwrap_or_else(|e| e.into_inner()) = (now, marker);
            return answer(marker);
        }
        answer(last)
    }

    /// Reads the file again into `tokens` if it changed since it was last read; true when it did.
    pub fn refresh(&self, tokens: &RwLock<Tokens>) -> bool {
        let now = stamp(&self.path);
        let mut seen = self.seen.lock().unwrap_or_else(|e| e.into_inner());
        if now.is_none() || *seen == now {
            return false;
        }
        let Ok(mut read) = self.read() else {
            return false;
        };
        let mut current = tokens.write().unwrap_or_else(|e| e.into_inner());
        if current.creator == read.creator {
            for (hash, short) in &current.browser {
                read.add(short.grant, *hash);
            }
            read.browser = std::mem::take(&mut current.browser);
        }
        *current = read;
        *seen = now;
        true
    }
}

/// The key the directory signs view tokens with, shared with the gateways (V13b, #3407). Never formatted.
pub struct ViewKey([u8; 32]);

impl ViewKey {
    pub fn new(bytes: [u8; 32]) -> ViewKey {
        ViewKey(bytes)
    }

    /// Reads a key file: 64 hex digits.
    pub fn read(text: &str) -> Option<ViewKey> {
        Some(ViewKey(from_hex(text.trim()).ok()?.try_into().ok()?))
    }

    /// HMAC-SHA256 (RFC 2104) of `message` under this key.
    pub fn mac(&self, message: &[u8]) -> [u8; 32] {
        let pad = |b: u8| -> Vec<u8> {
            let mut k = [b; 64];
            for (k, x) in k.iter_mut().zip(self.0) {
                *k ^= x;
            }
            k.to_vec()
        };
        let mut inner = pad(0x36);
        inner.extend_from_slice(message);
        let mut outer = pad(0x5c);
        outer.extend_from_slice(&sha256(&inner));
        sha256(&outer)
    }
}

/// A view token as presented (V13b): `view.<expires>.<grant>/<grant>….<HMAC hex>`, minted by the directory from a
/// signed-in web session (`directoryd::accounts::view`). It lets its holder subscribe to views for its grants, never
/// send an intent, until it expires. Its text is private to this module and never formatted.
pub struct ViewToken {
    text: String,
}

/// What a checked view token grants: the Souls and worlds whose views it may watch, and until when (seconds since
/// 1970).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct View {
    pub grants: Vec<Grant>,
    pub expires: u64,
}

impl ViewToken {
    /// Reads a presented view token's shape; `None` if it is not one.
    pub fn parse(text: &str) -> Option<ViewToken> {
        let text = text.trim();
        text.starts_with("view.").then(|| ViewToken {
            text: text.to_owned(),
        })
    }

    /// What it grants at `now` (seconds since 1970), or `None`: a wrong MAC, an expired token or a grant that is not
    /// one. The MAC is compared in constant time.
    pub fn check(&self, key: &ViewKey, now: u64) -> Option<View> {
        let (body, mac) = self.text.rsplit_once('.')?;
        let mac: [u8; 32] = from_hex(mac).ok()?.try_into().ok()?;
        if !bool::from(key.mac(body.as_bytes()).ct_eq(&mac)) {
            return None;
        }
        let mut parts = body.splitn(3, '.');
        let (_, expires, grants) = (parts.next()?, parts.next()?, parts.next()?);
        let expires: u64 = expires.parse().ok()?;
        let grants = grants
            .split('/')
            .map(Grant::parse)
            .collect::<Option<Vec<_>>>()?;
        (now < expires && !grants.is_empty()).then_some(View { grants, expires })
    }
}

impl fmt::Debug for ViewToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "ViewToken(secret withheld)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn token(counter: u64) -> (Grant, String) {
        let id =
            Id::new(Scope([0x3c; 16]), counter).unwrap_or_else(|| unreachable!("a small counter"));
        let grant = Grant::Actor(Actor::Soul(id));
        (grant, format!("{}.{}", grant.to_text(), "ab".repeat(32)))
    }

    /// #8335: a page's token is told from its owner's agent's and a helper's, also after the file is read again (any
    /// pairing rewrites it), and no longer once it lapsed.
    #[test]
    fn a_pages_token_is_told_from_the_agents_after_the_file_is_read_again() {
        let id = Id::new(Scope([0x4d; 16]), 1).unwrap();
        let grant = Grant::Actor(Actor::Creator(id));
        let (page, agent, helper) = (
            Token::issue(grant).unwrap(),
            Token::issue(grant).unwrap(),
            Token::issue(grant).unwrap(),
        );
        let path = std::env::temp_dir().join(format!("gw-page-tokens-{}", std::process::id()));
        let text = format!(
            "# souls-creator/1 1 {}:1\n{}",
            to_hex(&id.scope().0),
            Tokens::line(grant, &agent.hash())
        );
        std::fs::write(&path, &text).unwrap();
        let (file, read) = Source::open(&path).unwrap();
        let tokens = RwLock::new(read);
        let mark = tokens.read().unwrap().creator.unwrap();
        {
            let mut t = tokens.write().unwrap();
            assert!(t.add_browser(grant, page.hash(), mark, None));
            t.add_helper(grant, helper.hash());
        }
        let told = || {
            let t = tokens.read().unwrap();
            [&page, &agent, &helper].map(|k| (t.check(k).is_some(), t.of_page(k)))
        };
        let all = [(true, true), (true, false), (true, false)];
        assert_eq!(told(), all);
        let (soul, soul_token) = token(9);
        let soul_hash = Token::parse(&soul_token).unwrap().hash();
        std::fs::write(&path, format!("{text}{}", Tokens::line(soul, &soul_hash))).unwrap();
        assert!(file.refresh(&tokens), "another's pairing rewrote the file");
        assert_eq!(told(), all);
        assert!(tokens.write().unwrap().revoke(&page.hash()));
        assert_eq!(told()[0], (false, false));
        let _ = std::fs::remove_file(&path);
    }

    /// C3 A3: a token added to the file while the gateway runs is taken at the next check, with no restart.
    #[test]
    fn a3_a_rewritten_tokens_file_is_read_again() {
        let dir = std::env::temp_dir().join(format!("gatewayd-c3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("tokens");
        let (a, ta) = token(1);
        let (b, tb) = token(2);
        let line = |g: Grant, t: &str| Tokens::line(g, &sha256(t.as_bytes()));
        std::fs::write(&path, line(a, &ta)).unwrap();
        let (source, read) = Source::open(&path).unwrap();
        let tokens = RwLock::new(read);
        let check = |t: &str| tokens.read().unwrap().check(&Token::parse(t).unwrap());
        assert_eq!(check(&ta), Some(a));
        assert_eq!(check(&tb), None, "not paired yet");
        assert!(!source.refresh(&tokens), "unchanged: not read again");
        // The directory writes the file whole and renames it into place.
        let next = dir.join("tokens.next");
        std::fs::write(&next, line(a, &ta) + &line(b, &tb)).unwrap();
        std::fs::rename(&next, &path).unwrap();
        assert!(source.refresh(&tokens));
        assert_eq!(check(&tb), Some(b), "the new token works at once");
        assert_eq!(check(&ta), Some(a));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A tokens file naming creator `owner` at `generation`, with `souls` Soul tokens, written whole and renamed into
    /// place as the directory writes it.
    fn write_creator_file(dir: &Path, generation: u64, owner: Id, souls: u64) {
        let mut text = format!(
            "# souls-creator/1 {generation} {}:{}\n",
            to_hex(&owner.scope().0),
            owner.counter()
        );
        for n in 1..=souls {
            let (g, t) = token(n);
            text += &Tokens::line(g, &sha256(t.as_bytes()));
        }
        let next = dir.join(format!("tokens.next.{generation}.{souls}"));
        std::fs::write(&next, text).unwrap();
        std::fs::rename(&next, dir.join("tokens")).unwrap();
    }

    fn creator_dir(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gatewayd-6379-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn god(n: u64) -> Id {
        Id::new(Scope([0x9a; 16]), n).unwrap()
    }

    /// #6379 A1: an unchanged file is not read again on a god's frames.
    #[test]
    fn a1_an_unchanged_tokens_file_is_not_read_per_frame() {
        let dir = creator_dir("a1");
        write_creator_file(&dir, 4, god(1), 2);
        let (source, read) = Source::open(&dir.join("tokens")).unwrap();
        let tokens = RwLock::new(read);
        let mark = CreatorMark {
            generation: 4,
            owner: Some(god(1)),
        };
        for _ in 0..1000 {
            assert_eq!(source.creator(&tokens, god(7), true), Ok(mark));
        }
        assert_eq!(
            source.reads(),
            0,
            "no read after open while the file is unchanged"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #6379 A2: someone else's pairing (the file replaced, same marker) never refuses the god.
    ///
    /// The god's calls run until they have overlapped `REPLACES` whole replaces as well as `CALLS` calls (#7037): on a
    /// loaded machine the calls alone can finish before the writer's first replace lands, which proved nothing.
    #[test]
    fn a2_a_file_replaced_in_a_loop_never_refuses_the_god() {
        const CALLS: u64 = 10_000;
        const REPLACES: u64 = 1_000;
        let dir = creator_dir("a2");
        write_creator_file(&dir, 4, god(1), 1);
        let (source, read) = Source::open(&dir.join("tokens")).unwrap();
        let tokens = RwLock::new(read);
        let mark = CreatorMark {
            generation: 4,
            owner: Some(god(1)),
        };
        let stop = std::sync::atomic::AtomicBool::new(false);
        let replaces = AtomicU64::new(0);
        std::thread::scope(|s| {
            let writer = s.spawn(|| {
                let mut n = 0;
                while !stop.load(Ordering::Relaxed) {
                    n = n % 50 + 1;
                    write_creator_file(&dir, 4, god(1), n);
                    replaces.fetch_add(1, Ordering::Relaxed);
                }
            });
            let start = replaces.load(Ordering::Relaxed);
            let mut calls = 0;
            let bad = loop {
                // Counted before the call, so the last call starts after `REPLACES` replaces have landed.
                let replaced = replaces.load(Ordering::Relaxed) - start;
                let got = source.creator(&tokens, god(7), true);
                calls += 1;
                if got != Ok(mark) {
                    break Some(got);
                }
                // A writer that stopped on its own panicked; its panic fails the test when the scope joins it.
                if writer.is_finished() || (calls >= CALLS && replaced >= REPLACES) {
                    break None;
                }
            };
            stop.store(true, Ordering::Relaxed);
            assert_eq!(bad, None, "a replace in progress never refuses");
        });
        assert!(source.reads() > 0, "the replaces were seen");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #6379: a real handoff (a new marker) is read at the next call, and the tokens are replaced.
    #[test]
    fn a_new_marker_is_answered_at_the_next_call_and_replaces_the_tokens() {
        let dir = creator_dir("handoff");
        write_creator_file(&dir, 4, god(1), 1);
        let (source, read) = Source::open(&dir.join("tokens")).unwrap();
        let tokens = RwLock::new(read);
        let old = CreatorMark {
            generation: 4,
            owner: Some(god(1)),
        };
        assert_eq!(source.creator(&tokens, god(7), true), Ok(old));
        write_creator_file(&dir, 5, god(2), 2);
        let new = CreatorMark {
            generation: 5,
            owner: Some(god(2)),
        };
        assert_eq!(source.creator(&tokens, god(7), true), Ok(new));
        assert_eq!(tokens.read().unwrap().creator, Some(new), "tokens replaced");
        assert_eq!(tokens.read().unwrap().stored().count(), 2);
        assert_eq!(source.reads(), 1);
        assert_eq!(source.creator(&tokens, god(7), true), Ok(new));
        assert_eq!(source.reads(), 1, "kept after the read");
        // The file gone: the mark last held stands, as refresh leaves the tokens as they were.
        std::fs::remove_file(dir.join("tokens")).unwrap();
        assert_eq!(source.creator(&tokens, god(7), true), Ok(new));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// #6379 A4: a replaced file with the same marker takes no write lock on the tokens.
    #[test]
    fn a4_an_unchanged_marker_takes_no_write_lock() {
        let dir = creator_dir("a4");
        write_creator_file(&dir, 4, god(1), 1);
        let (source, read) = Source::open(&dir.join("tokens")).unwrap();
        let shared = std::sync::Arc::new((source, RwLock::new(read)));
        write_creator_file(&dir, 4, god(1), 3);
        let held = shared.1.read().unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let call = std::sync::Arc::clone(&shared);
        let worker = std::thread::spawn(move || {
            let got = call.0.creator(&call.1, god(7), true);
            let _ = tx.send((got, call.0.reads()));
        });
        let answered = rx.recv_timeout(std::time::Duration::from_secs(10));
        drop(held);
        worker.join().unwrap();
        let (got, reads) =
            answered.expect("answered while a read lock is held: no write lock taken");
        assert_eq!(
            got,
            Ok(CreatorMark {
                generation: 4,
                owner: Some(god(1)),
            })
        );
        assert_eq!(reads, 1, "the replaced file was read");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn hmac_sha256_matches_rfc_4231_case_2() {
        // RFC 4231 test case 2 ("Jefe"); a key shorter than the block is padded with zeros, as here.
        let mut k = [0u8; 32];
        k[..4].copy_from_slice(b"Jefe");
        assert_eq!(
            to_hex(&ViewKey::new(k).mac(b"what do ya want for nothing?")),
            "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843"
        );
    }

    #[test]
    fn a_view_token_holds_until_it_expires_and_only_under_its_key() {
        let key = ViewKey::new([7; 32]);
        let g = Grant::Actor(Actor::Soul(Id::new(Scope([0xab; 16]), 3).unwrap()));
        let body = format!("view.1000.{}", g.to_text());
        let text = format!("{body}.{}", to_hex(&key.mac(body.as_bytes())));
        let t = ViewToken::parse(&text).unwrap();
        let view = View {
            grants: vec![g],
            expires: 1000,
        };
        assert_eq!(t.check(&key, 999), Some(view));
        assert_eq!(t.check(&key, 1000), None, "expired");
        assert_eq!(t.check(&ViewKey::new([8; 32]), 999), None, "another key");
        let forged = text.replace("view.1000.", "view.9000.");
        assert_eq!(ViewToken::parse(&forged).unwrap().check(&key, 999), None);
        assert!(!format!("{t:?}").contains(&text[text.len() - 64..]));
    }
}
