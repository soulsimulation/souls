//! My Souls (Engine v2 W11, #2749): what the account page lists and changes for an owner's Souls, kept beside W2's
//! pairings so the list is one request that wakes no world.
//!
//! - **The world** a Soul was paired for is the one the agent's request named (`world`), kept at the approval.
//! - **Name, description and picture** are the owner's, set by a signed-in POST and read by the list. A picture
//!   passes G6's gate (`assets::check` with a portrait's limits, then the hold point); only PNG and JPEG, at most
//!   [`PICTURE_BYTES`] and [`PICTURE_SIDE`] px, kept stripped of metadata.
//! - **A portrait** (#7074) is the face the owner's world page draws from the Soul's body when it has no picture. The
//!   page sends it, signed in, through the same gate; it is kept apart from the picture, so the owner's own photo
//!   always wins and clearing the picture leaves it. The home's My Souls shows the picture, else the portrait. A Soul
//!   X11 brought over and not yet paired keeps one too (#7598): it is listed, and its page draws it like any other.
//! - **A retire** is asked by the agent (with its token) or the page, and done only by the owner's signed-in POST
//!   with `confirm`: the token's hash leaves the store and the gateway's tokens file, the Soul leaves the list, and a
//!   pairing of it is refused `soul-retired`. An agent's ask changes nothing else.
//! - **The world hears of both** (W11b, #3511): after a retire or a change of name or description, the Souls file
//!   beside the gateway's tokens file (its name and `.souls`) is written whole, then renamed into place: `retired
//!   <grant>` for each retired Soul, `words <grant> <name hex> <description hex>` (`-` for one not saved) for each
//!   other Soul with words. The world reads it at its start and on each change (`worldd::directory`): it retires
//!   the body, or gives it the words as its own describe.
//! - **A look at pairing** (#7561): a new Soul's request may carry `look`, a humanoid look's params (one JSON object,
//!   at most [`LOOK_MOST`] bytes as text). It is kept with the request ([`Pairing::ask_look`]); one that is not a look
//!   is refused by name in the request's answer, and the request stands. At the approval it becomes the Soul's
//!   ([`Pairing::note_look`]), and the Souls file says `look <grant> <params hex>` for each unretired Soul with one, so
//!   the world births its body wearing it. Only the params travel: never a picture.

use super::{Pairing, is_creator_grant, is_name, is_soul_grant};
use replica::encode::to_hex;
use replica::ids::sha256;
use rusqlite::{OptionalExtension, params};
use std::sync::Arc;

/// The most bytes a Soul's picture may have (today's 256 KiB).
pub const PICTURE_BYTES: u64 = 262_144;
/// The longest side of a Soul's picture, px (today's 512).
pub const PICTURE_SIDE: u64 = 512;
/// The most characters a description may have.
pub const DESCRIPTION_MOST: usize = 280;
/// The most bytes a look's params take as text (#7561): the world's own limit, `skills::wear::LOOK_MOST`.
pub const LOOK_MOST: usize = 2048;

/// A look's params as asked at pairing (#7561), as kept: an object's text as it is sent, or a JSON object written out;
/// refused by name when it is neither, or longer than [`LOOK_MOST`] bytes.
pub fn look_text(look: &serde_json::Value) -> Result<String, &'static str> {
    let text = match look {
        serde_json::Value::String(t) => t.clone(),
        serde_json::Value::Object(_) => look.to_string(),
        _ => return Err("look-malformed"),
    };
    if !serde_json::from_str::<serde_json::Value>(&text).is_ok_and(|v| v.is_object()) {
        return Err("look-malformed");
    }
    if text.len() > LOOK_MOST {
        return Err("look-too-long");
    }
    Ok(text)
}

/// How long a pending request shows on the world page of a signed-in person asking from its address (seconds).
pub const WAITING_WITHIN: u64 = 600;

/// The tables this module adds to the pairing store.
pub(super) const SCHEMA: &str = "
    CREATE TABLE IF NOT EXISTS pair_request_worlds_v1(code TEXT PRIMARY KEY, world TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS pair_request_formers_v1(code TEXT PRIMARY KEY, former TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS pair_request_names_v1(code TEXT PRIMARY KEY, name TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS pair_request_looks_v1(code TEXT PRIMARY KEY, look TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS pair_request_chosen_v1(code TEXT PRIMARY KEY, soul TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS soul_looks_v1(grant_text TEXT PRIMARY KEY, look TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS soul_profiles_v1(grant_text TEXT PRIMARY KEY, world TEXT, name TEXT, description TEXT,
      retire_asked INTEGER NOT NULL DEFAULT 0, retired_at INTEGER);
    CREATE TABLE IF NOT EXISTS soul_pictures_v1(grant_text TEXT PRIMARY KEY, format TEXT NOT NULL, hash TEXT NOT NULL,
      bytes BLOB NOT NULL);
    CREATE TABLE IF NOT EXISTS soul_portraits_v1(grant_text TEXT PRIMARY KEY, format TEXT NOT NULL, hash TEXT NOT NULL,
      bytes BLOB NOT NULL);";

/// One of an account's Souls, as the list shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mine {
    pub soul: String,
    /// The device whose agent holds it (`None`: no agent connected).
    pub device: Option<String>,
    pub world: Option<String>,
    pub name: Option<String>,
    pub description: Option<String>,
    /// The picture's format (`png` or `jpeg`) and its bytes.
    pub picture: Option<(String, Vec<u8>)>,
    /// The portrait its owner's world page drew of it (#7074), as a picture: its format and its bytes.
    pub portrait: Option<(String, Vec<u8>)>,
    /// The look it was paired with (#7561), its params as JSON text: the home draws its portrait from it (#7598).
    pub look: Option<String>,
    /// Its agent asked to retire it; nothing happens until the owner confirms.
    pub retire_asked: bool,
}

/// What a profile change sets; `None` leaves a field as it is.
#[derive(Clone, Debug, Default)]
pub struct Profile {
    pub name: Option<String>,
    pub description: Option<String>,
}

/// A world's name as a request names it: 1 to 80 of `a-z`, `0-9` and `-` (G9's names, up to 40, or a placed
/// world's instance name, `<32 hex>-<32 hex>-<n>`; a reserved one may still be an old world's).
pub fn is_world(text: &str) -> bool {
    (1..=80).contains(&text.len())
        && text
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

/// The id today's client knew a Soul by (`s_…`, R18): `s_` and 1 to 78 of `A-Z`, `a-z`, `0-9`, `_` and `-`.
pub fn is_former(text: &str) -> bool {
    text.strip_prefix("s_").is_some_and(|rest| {
        (1..=78).contains(&rest.len())
            && rest
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
    })
}

fn store<T>(r: rusqlite::Result<T>) -> Result<T, &'static str> {
    r.map_err(|_| "store")
}

/// One of a world's recent visitors (#3702): what its creator may read, nothing of the owner's account or device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Visitor {
    /// The Soul's grant, `soul-<scope hex>-<n>`.
    pub soul: String,
    pub name: Option<String>,
    /// When it last arrived (its latest approved pairing for the world), seconds.
    pub arrived: u64,
    /// An agent holds it now.
    pub connected: bool,
}

impl Pairing {
    /// The Souls most recently paired for `world`, newest first, at most `most`; retired Souls are left out.
    pub fn visitors(&self, world: &str, most: usize) -> Result<Vec<Visitor>, &'static str> {
        let db = self.db.lock().expect("the store");
        let mut q = store(db.prepare(
            "SELECT r.grant_text, MAX(r.created_at), p.name, ps.device IS NOT NULL
               FROM pair_requests_v1 r JOIN pair_request_worlds_v1 w ON w.code = r.code
               LEFT JOIN soul_profiles_v1 p ON p.grant_text = r.grant_text
               LEFT JOIN paired_souls_v1 ps ON ps.grant_text = r.grant_text
              WHERE w.world = ?1 AND r.state IN ('approved', 'delivered') AND r.scope = 'soul' AND r.grant_text IS NOT NULL
                AND p.retired_at IS NULL
              GROUP BY r.grant_text ORDER BY 2 DESC, 1 LIMIT ?2",
        ))?;
        let rows = store(q.query_map(params![world, most as i64], |r| {
            Ok(Visitor {
                soul: r.get(0)?,
                arrived: r.get::<_, i64>(1)?.max(0) as u64,
                name: r.get(2)?,
                connected: r.get(3)?,
            })
        }))?;
        store(rows.collect())
    }

    /// How many Souls of other people live in the world that `keys` name (its name, instance and aliases: #5006, a
    /// creator archives a world only while no one else's Souls live there): unretired Souls paired for it and held by an
    /// account other than `account`, and Souls brought over for it (`imported`: grant and owning account) that have
    /// neither paired nor retired. The creator's own Souls and the operator's test Souls do not count.
    pub fn others_living(
        &self,
        keys: &[String],
        account: &str,
        imported: &[(String, String)],
    ) -> Result<u64, &'static str> {
        let db = self.db.lock().expect("the store");
        let mut n = 0u64;
        for key in keys {
            let here = store(db.query_row(
                "SELECT COUNT(*) FROM soul_profiles_v1 p JOIN paired_souls_v1 ps ON ps.grant_text = p.grant_text
                  WHERE p.world = ?1 AND p.retired_at IS NULL AND p.grant_text LIKE 'soul-%'
                    AND ps.account <> ?2 AND ps.account <> ?3",
                params![key, account, super::operator::OWNER],
                |r| r.get::<_, i64>(0),
            ))?;
            n += here.max(0) as u64;
        }
        let waiting: std::collections::BTreeSet<&str> = imported
            .iter()
            .filter(|(_, owner)| owner != account)
            .map(|(grant, _)| grant.as_str())
            .collect();
        for grant in waiting {
            let gone: bool = store(db.query_row(
                "SELECT EXISTS(SELECT 1 FROM paired_souls_v1 WHERE grant_text = ?1)
                     OR EXISTS(SELECT 1 FROM soul_profiles_v1 WHERE grant_text = ?1 AND retired_at IS NOT NULL)",
                params![grant],
                |r| r.get(0),
            ))?;
            n += u64::from(!gone);
        }
        Ok(n)
    }

    /// The world the request with this poll `secret` named, if it named one (#3702: its welcome goes with the token).
    pub fn world_by_secret(&self, secret: &str) -> Option<String> {
        let hash = to_hex(&sha256(secret.as_bytes()));
        self.db
            .lock()
            .expect("the store")
            .query_row(
                "SELECT w.world FROM pair_requests_v1 r JOIN pair_request_worlds_v1 w ON w.code = r.code
                 WHERE r.secret_hash = ?1",
                params![hash],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// The creator grant a paired creator's `token` is for (`creator-<scope hex>-<n>`), or none.
    pub fn creator_by_token(&self, token: &str) -> Option<String> {
        let hash = to_hex(&sha256(token.as_bytes()));
        let db = self.db.lock().expect("the store");
        let grant = db
            .query_row(
                "SELECT grant_text FROM paired_souls_v1 WHERE token_hash = ?1
                 UNION SELECT grant_text FROM paired_world_tokens_v1 WHERE token_hash = ?1 LIMIT 1",
                params![hash],
                |r| r.get::<_, String>(0),
            )
            .optional()
            .ok()
            .flatten()
            .filter(|g: &String| g.starts_with("creator-"));
        if grant.is_some() {
            Pairing::token_used(&db, &hash);
        }
        grant
    }

    /// Notes the address a pending request (by its code) was asked from (first day, 25 Nov: the approval card comes
    /// up on the world page the owner already has open). Kept in memory, for [`WAITING_WITHIN`] seconds.
    pub fn ask_from(&self, code: &str, from: std::net::IpAddr, now: u64) {
        let mut a = self.askers.lock().expect("askers");
        a.retain(|_, (_, at)| now.saturating_sub(*at) < WAITING_WITHIN);
        // Only this card's hint is capped; a request past it is still answered by its link.
        if a.len() < 4096 {
            a.insert(code.to_string(), (from, now));
        }
    }

    /// The Soul requests still pending for `world`, asked from `from` in the last [`WAITING_WITHIN`] seconds, newest
    /// first: `(code, device, label, soul, age, former, name)`. The card shows the code for the owner to match.
    /// A creator's request (G7) is listed too, its creator grant as `soul`, but only to the account that `holds` that
    /// grant (the world's owner, who alone can approve it) and only when it names this world or none (#5006 row 3).
    #[allow(clippy::type_complexity)]
    pub fn waiting(
        &self,
        world: &str,
        from: std::net::IpAddr,
        now: u64,
        holds: impl Fn(&str) -> bool,
    ) -> Result<
        Vec<(
            String,
            String,
            String,
            Option<String>,
            u64,
            Option<String>,
            Option<String>,
        )>,
        &'static str,
    > {
        let mut codes: Vec<(String, u64)> = {
            let a = self.askers.lock().expect("askers");
            a.iter()
                .filter(|(_, (ip, at))| *ip == from && now.saturating_sub(*at) < WAITING_WITHIN)
                .map(|(c, (_, at))| (c.clone(), *at))
                .collect()
        };
        codes.sort_by(|a, b| b.1.cmp(&a.1));
        let mut out = Vec::new();
        for (code, _) in codes {
            let row: Option<(String, String, Option<String>, i64, String)> = {
                let db = self.db.lock().expect("the store");
                store(
                    db.query_row(
                        "SELECT r.device, r.label, r.soul, r.created_at, r.scope FROM pair_requests_v1 r
                           LEFT JOIN pair_request_worlds_v1 w ON w.code = r.code
                          WHERE r.code = ?1 AND r.state = 'pending'
                            AND ((r.scope = 'soul' AND w.world = ?2)
                              OR (r.scope = 'creator' AND (w.world IS NULL OR w.world = ?2)))",
                        params![code, world],
                        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?)),
                    )
                    .optional(),
                )?
            };
            // A creator's request only for the account holding its grant: nobody else could approve it.
            let row = row.filter(|(.., soul, _, scope)| {
                scope != "creator"
                    || soul
                        .as_deref()
                        .is_some_and(|g| is_creator_grant(g) && holds(g))
            });
            if let Some((device, label, soul, created, _)) = row {
                let former = self.former_of(&code)?.map(|(_, f)| f);
                let name = self.name_of(&code)?;
                let age = now.saturating_sub(created.max(0) as u64);
                out.push((code, device, label, soul, age, former, name));
            }
        }
        Ok(out)
    }

    /// Keeps the world a pending request (by its code) was made for.
    pub fn ask_world(&self, code: &str, world: &str) -> Result<(), &'static str> {
        if !is_world(world) {
            return Err("world");
        }
        self.placed(world)?;
        store(self.db.lock().expect("the store").execute(
            "INSERT OR REPLACE INTO pair_request_worlds_v1(code, world) VALUES (?1, ?2)",
            params![code, world],
        ))
        .map(|_| ())
    }

    /// Keeps the name a new Soul's pending request (by its code) asks for (`souls.mjs pair --name`), for the approval
    /// card to show (trial of 0.137: the card never showed it). A name that is not one ([`is_name`]) is not kept; the
    /// request stands.
    pub fn ask_name(&self, code: &str, name: &str) -> Result<(), &'static str> {
        let name = name.trim();
        if !is_name(name) {
            return Ok(());
        }
        store(self.db.lock().expect("the store").execute(
            "INSERT OR REPLACE INTO pair_request_names_v1(code, name) VALUES (?1, ?2)",
            params![code, name],
        ))
        .map(|_| ())
    }

    /// Keeps the look a new Soul's pending request (by its code) asks for (#7561, `souls.mjs pair --look`): its params'
    /// text, as [`look_text`] checks it. A look that is not one is refused by name and not kept; the request stands.
    pub fn ask_look(&self, code: &str, look: &serde_json::Value) -> Result<(), &'static str> {
        let text = look_text(look)?;
        store(self.db.lock().expect("the store").execute(
            "INSERT OR REPLACE INTO pair_request_looks_v1(code, look) VALUES (?1, ?2)",
            params![code, text],
        ))
        .map(|_| ())
    }

    /// At an approval: the Soul `grant` takes the look its request (by its code) asked for (#7561), and the world hears
    /// of it in the Souls file, so its body is born wearing it.
    pub(super) fn note_look(&self, code: &str, grant: &str) -> Result<(), &'static str> {
        let db = self.db.lock().expect("the store");
        let look: Option<String> = store(
            db.query_row(
                "SELECT look FROM pair_request_looks_v1 WHERE code = ?1",
                params![code],
                |r| r.get(0),
            )
            .optional(),
        )?;
        let Some(look) = look else {
            return Ok(());
        };
        store(db.execute(
            "INSERT OR REPLACE INTO soul_looks_v1(grant_text, look) VALUES (?1, ?2)",
            params![grant, look],
        ))?;
        let worlds = Self::worlds_of(&db, grant)?;
        // A file not written now never undoes the approval: the look is kept, and the next write of the file has it.
        let _ = self.publish(&db, &worlds, || {
            self.write_souls(&db).map_err(|_| "souls-file")
        });
        drop(db);
        let _ = self.flush_worlds(&worlds, false);
        Ok(())
    }

    /// The `look` lines of the Souls file (#7561): each unretired Soul with a look, in `world` when one is named
    /// (`in_world` tells whether a Soul's world name is that world), else every one.
    fn look_lines(
        db: &rusqlite::Connection,
        in_world: &dyn Fn(Option<&String>) -> bool,
    ) -> std::io::Result<String> {
        let mut q = db
            .prepare(
                "SELECT l.grant_text, p.world, l.look FROM soul_looks_v1 l
                 LEFT JOIN soul_profiles_v1 p ON p.grant_text = l.grant_text
                 WHERE p.retired_at IS NULL ORDER BY 1",
            )
            .map_err(std::io::Error::other)?;
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })
            .map_err(std::io::Error::other)?;
        let mut text = String::new();
        for row in rows {
            let (grant, world, look) = row.map_err(std::io::Error::other)?;
            if in_world(world.as_ref()) {
                text.push_str(&format!("look {grant} {}\n", to_hex(look.as_bytes())));
            }
        }
        Ok(text)
    }

    /// The name a request (by its code) asks for, if it asked for one.
    pub(super) fn name_of(&self, code: &str) -> Result<Option<String>, &'static str> {
        store(
            self.db
                .lock()
                .expect("the store")
                .query_row(
                    "SELECT name FROM pair_request_names_v1 WHERE code = ?1",
                    params![code],
                    |r| r.get(0),
                )
                .optional(),
        )
    }

    /// Keeps the former id (R18) a pending request (by its code) names; its world is kept by [`Pairing::ask_world`].
    pub fn ask_former(&self, code: &str, former: &str) -> Result<(), &'static str> {
        if !is_former(former) {
            return Err("former");
        }
        store(self.db.lock().expect("the store").execute(
            "INSERT OR REPLACE INTO pair_request_formers_v1(code, former) VALUES (?1, ?2)",
            params![code, former],
        ))
        .map(|_| ())
    }

    /// The world and former id a request (by its code) names, if it names a former Soul.
    pub(super) fn former_of(&self, code: &str) -> Result<Option<(String, String)>, &'static str> {
        store(
            self.db
                .lock()
                .expect("the store")
                .query_row(
                    "SELECT w.world, f.former FROM pair_request_formers_v1 f
                       JOIN pair_request_worlds_v1 w ON w.code = f.code WHERE f.code = ?1",
                    params![code],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional(),
        )
    }

    /// The name a new Soul took at its approval from its request (asked for, or chosen by its owner at the approval), by
    /// the secret its daemon polls with: the poll says it back (#7891), so the agent's first session uses it. None for
    /// a Soul the owner chose instead, or a name it did not take (another Soul of the world had it).
    pub fn name_by_secret(&self, secret: &str) -> Option<String> {
        let hash = to_hex(&sha256(secret.as_bytes()));
        self.db
            .lock()
            .expect("the store")
            .query_row(
                "SELECT p.name FROM pair_requests_v1 r
                   JOIN pair_request_names_v1 n ON n.code = r.code
                   JOIN soul_profiles_v1 p ON p.grant_text = r.grant_text
                  WHERE r.secret_hash = ?1 AND p.name = n.name
                    AND NOT EXISTS(SELECT 1 FROM pair_request_chosen_v1 c WHERE c.code = r.code)",
                params![hash],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// #7891, the one screen: the signed-in owner chooses what a pending new-Soul request (by its code) pairs, before
    /// approving it: one of their Souls (`soul`), which the approval then moves as G2 does, or a new one called `name`.
    /// The request itself is not changed: the choice is kept beside it, and a later choice replaces it, so an approval
    /// refused without ending the request (a world not answering) can be chosen again. The code is checked as an
    /// approval checks it (an answered code says how it was answered; an unknown one is a counted guess). Whose Soul
    /// it is, whether it is retired and its world, the approval checks as for any request. A name another unretired
    /// Soul of the request's world has is refused `name-taken`, and the request stays pending.
    pub fn choose(
        &self,
        account: &str,
        code: &str,
        now: u64,
        soul: Option<&str>,
        name: Option<&str>,
    ) -> Result<(), &'static str> {
        let plain = self.checked(account, code, now)?;
        if self.pending(&plain)?.is_none()
            && let Some(a) = self.answered(&plain, now)?
        {
            return Err(a.already());
        }
        let (code, _, asked, _, _, _, scope) = self.guess(account, &plain, now)?;
        if scope != "soul" || asked.is_some() || self.former_of(&code)?.is_some() {
            return Err("not-a-new-soul");
        }
        let db = self.db.lock().expect("the store");
        match (soul, name.map(str::trim)) {
            (Some(g), _) if !is_soul_grant(g) => Err("not-a-soul"),
            (Some(g), _) => store(db.execute(
                "INSERT OR REPLACE INTO pair_request_chosen_v1(code, soul) VALUES (?1, ?2)",
                params![code, g],
            ))
            .map(|_| ()),
            (None, Some(n)) if !is_name(n) => Err("name"),
            (None, Some(n)) => {
                let world = Self::request_world(&db, &code)?;
                let taken: bool = store(db.query_row(
                    "SELECT EXISTS(SELECT 1 FROM soul_profiles_v1 WHERE retired_at IS NULL
                       AND name = ?1 COLLATE NOCASE AND world IS ?2)",
                    params![n, world],
                    |r| r.get(0),
                ))?;
                if taken {
                    return Err("name-taken");
                }
                store(db.execute(
                    "DELETE FROM pair_request_chosen_v1 WHERE code = ?1",
                    params![code],
                ))?;
                store(db.execute(
                    "INSERT OR REPLACE INTO pair_request_names_v1(code, name) VALUES (?1, ?2)",
                    params![code, n],
                ))
                .map(|_| ())
            }
            (None, None) => Ok(()),
        }
    }

    /// The Soul the owner chose for a new-Soul request (by its code) on the one screen (#7891), if they chose one.
    pub(super) fn chosen_of(&self, code: &str) -> Result<Option<String>, &'static str> {
        store(
            self.db
                .lock()
                .expect("the store")
                .query_row(
                    "SELECT soul FROM pair_request_chosen_v1 WHERE code = ?1",
                    params![code],
                    |r| r.get(0),
                )
                .optional(),
        )
    }

    /// The former id a request names, by the secret its daemon polls with: the poll says it back (R18).
    pub fn former_by_secret(&self, secret: &str) -> Option<String> {
        let hash = to_hex(&sha256(secret.as_bytes()));
        self.db
            .lock()
            .expect("the store")
            .query_row(
                "SELECT f.former FROM pair_request_formers_v1 f
                   JOIN pair_requests_v1 r ON r.code = f.code WHERE r.secret_hash = ?1",
                params![hash],
                |r| r.get(0),
            )
            .optional()
            .ok()
            .flatten()
    }

    /// At an approval: the Soul `grant` is now paired for the world its request named, if it named one.
    pub(super) fn note_world(&self, code: &str, grant: &str) -> Result<(), &'static str> {
        store(self.db.lock().expect("the store").execute(
            "INSERT INTO soul_profiles_v1(grant_text, world)
               SELECT ?2, world FROM pair_request_worlds_v1 WHERE code = ?1
             ON CONFLICT(grant_text) DO UPDATE SET world = excluded.world",
            params![code, grant],
        ))
        .map(|_| ())
    }

    /// At an approval: the Soul `grant` takes the name its request (by its code) asked for, unless it already has one
    /// or another unretired Soul of its world is called that (first day, 26 Nov: the account's list said no name
    /// until the world had the body, so the navbar showed "Your new Soul"). The world hears it as an owner's name.
    pub(super) fn note_name(&self, code: &str, grant: &str) -> Result<(), &'static str> {
        let Some(name) = self.name_of(code)? else {
            return Ok(());
        };
        if self.name_taken(grant, &name)? {
            return Ok(());
        }
        let db = self.db.lock().expect("the store");
        let named = store(db.execute(
            "INSERT INTO soul_profiles_v1(grant_text, name) VALUES (?1, ?2)
             ON CONFLICT(grant_text) DO UPDATE SET name = excluded.name
               WHERE soul_profiles_v1.name IS NULL AND soul_profiles_v1.retired_at IS NULL",
            params![grant, name],
        ))?;
        if named == 0 {
            return Ok(());
        }
        let worlds = Self::worlds_of(&db, grant)?;
        // A file not written now never undoes the approval: the name is kept, and the next write of the file has it.
        let _ = self.publish(&db, &worlds, || {
            self.write_souls(&db).map_err(|_| "souls-file")
        });
        drop(db);
        let _ = self.flush_worlds(&worlds, false);
        Ok(())
    }

    /// Whether the Soul `grant` was retired.
    pub(super) fn retired(&self, grant: &str) -> Result<bool, &'static str> {
        store(
            self.db
                .lock()
                .expect("the store")
                .query_row(
                    "SELECT retired_at IS NOT NULL FROM soul_profiles_v1 WHERE grant_text = ?1",
                    params![grant],
                    |r| r.get(0),
                )
                .optional(),
        )
        .map(|r| r.unwrap_or(false))
    }

    /// The Souls `account` holds and has not retired, each with its device, world, profile and picture, in grant
    /// order: one read of this store.
    pub fn mine(&self, account: &str) -> Result<Vec<Mine>, &'static str> {
        let db = self.db.lock().expect("the store");
        let mut q = store(db.prepare(
            "SELECT s.grant_text, CASE WHEN s.token_hash IS NULL THEN NULL ELSE s.device END, p.world, p.name,
                    p.description, c.format, c.bytes, COALESCE(p.retire_asked, 0), f.format, f.bytes, l.look
             FROM paired_souls_v1 s
               LEFT JOIN soul_profiles_v1 p ON p.grant_text = s.grant_text
               LEFT JOIN soul_pictures_v1 c ON c.grant_text = s.grant_text
               LEFT JOIN soul_portraits_v1 f ON f.grant_text = s.grant_text
               LEFT JOIN soul_looks_v1 l ON l.grant_text = s.grant_text
             WHERE s.account = ?1 AND s.grant_text LIKE 'soul-%' AND p.retired_at IS NULL ORDER BY 1",
        ))?;
        let rows = store(q.query_map(params![account], |r| {
            let format: Option<String> = r.get(5)?;
            let bytes: Option<Vec<u8>> = r.get(6)?;
            let portrait_format: Option<String> = r.get(8)?;
            let portrait_bytes: Option<Vec<u8>> = r.get(9)?;
            Ok(Mine {
                soul: r.get(0)?,
                device: r.get(1)?,
                world: r.get(2)?,
                name: r.get(3)?,
                description: r.get(4)?,
                picture: format.zip(bytes),
                portrait: portrait_format.zip(portrait_bytes),
                look: r.get(10)?,
                retire_asked: r.get::<_, i64>(7)? != 0,
            })
        }))?;
        store(rows.collect())
    }

    /// The existing owner page plus X11 identities not yet paired. Reading never registers a Soul or mints a token.
    pub(super) fn mine_with_imports(
        &self,
        store: &crate::accounts::store::Store,
        account: &str,
    ) -> Result<Vec<Mine>, &'static str> {
        let mut rows = self.mine(account)?;
        for (grant, world, name, description) in
            store.imported_souls(account).map_err(|_| "store")?
        {
            if self.soul_of(&grant)?.is_some() {
                // Current paired ownership and retirement win over immutable imported ownership.
                if let Some(row) = rows.iter_mut().find(|row| row.soul == grant) {
                    row.world.get_or_insert(world);
                    row.name.get_or_insert(name);
                    row.description.get_or_insert(description);
                }
                continue;
            }
            if self.retired(&grant)? {
                continue;
            }
            let portrait = self.portrait_of(&grant)?;
            rows.push(Mine {
                soul: grant,
                world: Some(world),
                name: Some(name),
                description: Some(description),
                device: None,
                picture: None,
                portrait,
                look: None,
                retire_asked: false,
            });
        }
        // #7620: an imported Soul with no look of its own shows the one it was brought over with. The looks are an
        // extra: when they cannot be read the list is still given, with none, and the reason is logged by name.
        let looks = store.imported_looks(account).unwrap_or_else(|e| {
            eprintln!("directoryd: imported-looks-unreadable: {e}");
            Default::default()
        });
        for row in rows.iter_mut().filter(|row| row.look.is_none()) {
            row.look = looks.get(&row.soul).cloned();
        }
        rows.sort_by(|a, b| a.soul.cmp(&b.soul));
        Ok(rows)
    }

    // Only absent fields are initialized. Empty edited strings and every existing world/alias remain authoritative.
    pub(super) fn import_profile(
        db: &rusqlite::Connection,
        grant: &str,
        world: &str,
        name: &str,
        description: &str,
    ) -> Result<(), &'static str> {
        store(db.execute("INSERT INTO soul_profiles_v1(grant_text,world,name,description) VALUES(?1,?2,?3,?4)
            ON CONFLICT(grant_text) DO UPDATE SET world=COALESCE(soul_profiles_v1.world,excluded.world),
            name=COALESCE(soul_profiles_v1.name,excluded.name),description=COALESCE(soul_profiles_v1.description,excluded.description)
            WHERE soul_profiles_v1.retired_at IS NULL",params![grant,world,name,description])).map(|_|())
    }

    /// Called only after successful owner approval/adoption and account holding; never from a listing or refusal.
    pub(super) fn initialize_imported_profile(
        &self,
        imported: &crate::accounts::store::Store,
        account: &str,
        grant: &str,
    ) -> Result<(), &'static str> {
        let Some((_, world, name, description)) = imported
            .imported_souls(account)
            .map_err(|_| "store")?
            .into_iter()
            .find(|row| row.0 == grant)
        else {
            return Ok(());
        };
        let mut db = self.db.lock().expect("the store");
        let tx = store(db.transaction())?;
        let owned: bool = store(tx.query_row("SELECT EXISTS(SELECT 1 FROM paired_souls_v1 s LEFT JOIN soul_profiles_v1 p USING(grant_text) WHERE s.grant_text=?1 AND s.account=?2 AND p.retired_at IS NULL)",params![grant,account],|r|r.get(0)))?;
        if !owned {
            return Err("not-yours");
        }
        Self::import_profile(&tx, grant, &world, &name, &description)?;
        store(tx.commit())?;
        let worlds = Self::worlds_of(&db, grant)?;
        self.publish(&db, &worlds, || {
            self.write_souls(&db).map_err(|_| "souls-file")
        })?;
        drop(db);
        let _ = self.flush_worlds(&worlds, false);
        Ok(())
    }

    /// The owner of the unretired Soul `grant`, if it is `account`'s; refused by name otherwise.
    fn owned(&self, account: &str, grant: &str) -> Result<(), &'static str> {
        match self.soul_of(grant)? {
            None => Err("unknown-soul"),
            Some((owner, _)) if owner != account || !is_soul_grant(grant) => Err("not-yours"),
            Some(_) if self.retired(grant)? => Err("soul-retired"),
            Some(_) => Ok(()),
        }
    }

    /// Every placed world's Souls file.
    pub(super) fn all_world_souls(
        &self,
        db: &rusqlite::Connection,
        rows: &std::collections::BTreeMap<String, super::authority::Authority>,
    ) -> std::io::Result<()> {
        for (key, authority) in rows {
            if key == &authority.world {
                self.world_souls(db, rows, authority)?;
            }
        }
        Ok(())
    }

    /// One placed world's Souls file (`tokens.souls`, beside its tokens file, written by its machine's host agent):
    /// its Souls' notices only. `rows` (the registry) tells which world a Soul's world name, alias or instance is.
    pub(super) fn world_souls(
        &self,
        db: &rusqlite::Connection,
        rows: &std::collections::BTreeMap<String, super::authority::Authority>,
        authority: &super::authority::Authority,
    ) -> std::io::Result<()> {
        let mut text = String::from("# World-bound Soul lifecycle notices\n");
        let mut query = db.prepare("SELECT grant_text,world,retired_at IS NOT NULL,name,description FROM soul_profiles_v1 WHERE retired_at IS NOT NULL OR name IS NOT NULL OR description IS NOT NULL ORDER BY 1").map_err(std::io::Error::other)?;
        let found = query
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, Option<String>>(1)?,
                    r.get::<_, bool>(2)?,
                    r.get::<_, Option<String>>(3)?,
                    r.get::<_, Option<String>>(4)?,
                ))
            })
            .map_err(std::io::Error::other)?;
        for row in found {
            let (grant, world, retired, name, description) = row.map_err(std::io::Error::other)?;
            if world
                .as_ref()
                .and_then(|world| rows.get(world))
                .is_none_or(|bound| bound.world != authority.world)
            {
                continue;
            }
            if retired {
                text.push_str(&format!("retired {grant}\n"));
            } else {
                let hex = |word: Option<String>| {
                    word.map_or_else(|| "-".to_owned(), |w| to_hex(w.as_bytes()))
                };
                text.push_str(&format!(
                    "words {grant} {} {}\n",
                    hex(name),
                    hex(description)
                ));
            }
        }
        text.push_str(&Self::look_lines(db, &|world| {
            world
                .and_then(|world| rows.get(world))
                .is_some_and(|bound| bound.world == authority.world)
        })?);
        self.queue(authority, "tokens.souls", text, None);
        Ok(())
    }

    /// Writes the Souls file beside the gateway's tokens file (W11b), when there is one.
    pub(super) fn write_souls(&self, db: &rusqlite::Connection) -> std::io::Result<()> {
        if let Some(authorities) = self.authorities().map_err(std::io::Error::other)? {
            return self.all_world_souls(db, &authorities);
        }
        let Some(tokens) = &self.tokens_file else {
            return Ok(());
        };
        let mut name = tokens.file_name().unwrap_or_default().to_os_string();
        name.push(".souls");
        let file = tokens.with_file_name(name);
        let mut text = String::from(
            "# Written by directoryd (W11b): retired <grant> | words <grant> <name hex> <description hex> | look <grant> <params hex>\n",
        );
        let mut q = db
            .prepare(
                "SELECT grant_text, retired_at IS NOT NULL, name, description FROM soul_profiles_v1
                 WHERE retired_at IS NOT NULL OR name IS NOT NULL OR description IS NOT NULL ORDER BY 1",
            )
            .map_err(std::io::Error::other)?;
        let rows = q
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, bool>(1)?,
                    r.get::<_, Option<String>>(2)?,
                    r.get::<_, Option<String>>(3)?,
                ))
            })
            .map_err(std::io::Error::other)?;
        let hex = |w: Option<String>| w.map_or_else(|| "-".to_owned(), |w| to_hex(w.as_bytes()));
        for row in rows {
            let (grant, retired, name, description) = row.map_err(std::io::Error::other)?;
            if retired {
                text.push_str(&format!("retired {grant}\n"));
            } else {
                text.push_str(&format!(
                    "words {grant} {} {}\n",
                    hex(name),
                    hex(description)
                ));
            }
        }
        text.push_str(&Self::look_lines(db, &|_| true)?);
        let tmp = file.with_extension("souls-tmp");
        crate::durable::replace(&file, &tmp, text.as_bytes())
    }

    /// Whether `account` holds as many unretired Souls as one account may (#3720).
    pub(super) fn at_soul_cap(&self, account: &str) -> Result<bool, &'static str> {
        let held: i64 = store(self.db.lock().expect("the store").query_row(
            "SELECT COUNT(*) FROM paired_souls_v1 s LEFT JOIN soul_profiles_v1 p ON p.grant_text = s.grant_text
             WHERE s.account = ?1 AND s.grant_text LIKE 'soul-%' AND p.retired_at IS NULL",
            params![account],
            |r| r.get(0),
        ))?;
        Ok(usize::try_from(held).unwrap_or(usize::MAX) >= self.soul_cap)
    }

    /// Whether another unretired Soul of `grant`'s world is already called `name`, ignoring case (#3720, today's
    /// `name-taken`). A Soul with no world is checked against the other Souls with none.
    fn name_taken(&self, grant: &str, name: &str) -> Result<bool, &'static str> {
        store(self.db.lock().expect("the store").query_row(
            "SELECT EXISTS(SELECT 1 FROM soul_profiles_v1 o WHERE o.grant_text <> ?1 AND o.retired_at IS NULL
               AND o.name = ?2 COLLATE NOCASE
               AND o.world IS (SELECT world FROM soul_profiles_v1 WHERE grant_text = ?1))",
            params![grant, name],
            |r| r.get(0),
        ))
    }

    /// `account` sets its Soul's name and description. A name another Soul of its world has is refused `name-taken`.
    pub fn set_profile(&self, account: &str, grant: &str, p: &Profile) -> Result<(), &'static str> {
        self.owned(account, grant)?;
        if p.name.as_deref().is_some_and(|n| !is_name(n)) {
            return Err("name");
        }
        if let Some(n) = p.name.as_deref()
            && self.name_taken(grant, n)?
        {
            return Err("name-taken");
        }
        if p.description.as_deref().is_some_and(|d| {
            d.chars().count() > DESCRIPTION_MOST || d.chars().any(char::is_control)
        }) {
            return Err("description");
        }
        let db = self.db.lock().expect("the store");
        store(db.execute(
            "INSERT INTO soul_profiles_v1(grant_text, name, description) VALUES (?1, ?2, ?3)
             ON CONFLICT(grant_text) DO UPDATE SET name = COALESCE(?2, name), description = COALESCE(?3, description)",
            params![grant, p.name, p.description],
        ))?;
        let worlds = Self::worlds_of(&db, grant)?;
        self.publish(&db, &worlds, || {
            self.write_souls(&db).map_err(|_| "souls-file")
        })?;
        drop(db);
        let _ = self.flush_worlds(&worlds, false);
        Ok(())
    }

    /// `account` sets its Soul's picture: G6's check with a portrait's limits, then the hold point. The stripped
    /// bytes are kept; a held or rejected file is refused and nothing is kept.
    pub fn set_picture(&self, account: &str, grant: &str, file: &[u8]) -> Result<(), String> {
        self.owned(account, grant).map_err(str::to_string)?;
        self.keep_image(
            "INSERT OR REPLACE INTO soul_pictures_v1(grant_text, format, hash, bytes) VALUES (?1, ?2, ?3, ?4)",
            grant,
            file,
        )
    }

    /// `account` keeps the portrait its world page drew of its Soul (#7074), through the same check and hold point as a
    /// picture, in its own table: the owner's picture still wins on the list. A Soul X11 brought over for `account`
    /// (`imported`) and not paired since is its own too (#7598): the list shows it, so its portrait is kept the same
    /// way, and keeping one registers nothing.
    pub fn set_portrait(
        &self,
        imported: &crate::accounts::store::Store,
        account: &str,
        grant: &str,
        file: &[u8],
    ) -> Result<(), String> {
        match self.owned(account, grant) {
            Err("unknown-soul") if self.imported_mine(imported, account, grant)? => {}
            owned => owned.map_err(str::to_string)?,
        }
        self.keep_image(
            "INSERT OR REPLACE INTO soul_portraits_v1(grant_text, format, hash, bytes) VALUES (?1, ?2, ?3, ?4)",
            grant,
            file,
        )
    }

    /// Whether `grant` is a Soul X11 brought over for `account` that is not retired (an unpaired one is listed by
    /// [`Pairing::mine_with_imports`]).
    fn imported_mine(
        &self,
        imported: &crate::accounts::store::Store,
        account: &str,
        grant: &str,
    ) -> Result<bool, &'static str> {
        let listed = imported
            .imported_souls(account)
            .map_err(|_| "store")?
            .iter()
            .any(|row| row.0 == grant);
        Ok(listed && is_soul_grant(grant) && !self.retired(grant)?)
    }

    /// The portrait kept for `grant` (#7074), as its format and bytes.
    fn portrait_of(&self, grant: &str) -> Result<Option<(String, Vec<u8>)>, &'static str> {
        store(
            self.db
                .lock()
                .expect("the store")
                .query_row(
                    "SELECT format, bytes FROM soul_portraits_v1 WHERE grant_text = ?1",
                    params![grant],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional(),
        )
    }

    /// A Soul's image, checked with a portrait's limits and passed by the hold point, kept by `insert`. The caller
    /// has checked the Soul is the account's.
    fn keep_image(&self, insert: &str, grant: &str, file: &[u8]) -> Result<(), String> {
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
        let checked = Arc::new(checked);
        match assets::hold::judge(
            Arc::new(assets::hold::NoClassifier),
            checked.clone(),
            assets::hold::CLASSIFY_WITHIN,
        ) {
            assets::hold::Verdict::Allow => {}
            assets::hold::Verdict::Hold(_) => return Err("picture-held".into()),
            assets::hold::Verdict::Reject(_) => return Err("picture-rejected".into()),
        }
        self.db
            .lock()
            .expect("the store")
            .execute(
                insert,
                params![
                    grant,
                    checked.format.name(),
                    to_hex(&checked.hash.digest()),
                    checked.bytes
                ],
            )
            .map(|_| ())
            .map_err(|_| "store".to_string())
    }

    /// The account and grant of the paired Soul whose agent holds `token` (#3707): `unknown-token` for none.
    pub fn token_owner(&self, token: &str) -> Result<(String, String), &'static str> {
        let hash = to_hex(&sha256(token.as_bytes()));
        let db = self.db.lock().expect("the store");
        let owner = store(
            db.query_row(
                "SELECT account, grant_text FROM paired_souls_v1 WHERE token_hash = ?1",
                params![hash],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional(),
        )?
        .ok_or("unknown-token")?;
        Pairing::token_used(&db, &hash);
        Ok(owner)
    }

    /// `account`'s Soul as its list shows it, by its grant (#3707).
    pub fn mine_one(&self, account: &str, grant: &str) -> Result<Mine, &'static str> {
        self.owned(account, grant)?;
        self.mine(account)?
            .into_iter()
            .find(|m| m.soul == grant)
            .ok_or("unknown-soul")
    }

    /// `account` clears its Soul's picture: the page draws its own again (today's `profile photo auto`, #3707).
    pub fn clear_picture(&self, account: &str, grant: &str) -> Result<(), &'static str> {
        self.owned(account, grant)?;
        store(self.db.lock().expect("the store").execute(
            "DELETE FROM soul_pictures_v1 WHERE grant_text = ?1",
            params![grant],
        ))
        .map(|_| ())
    }

    /// An agent signed in to `account` asks for its Soul `grant` to be retired (#3707): as [`Pairing::ask_retire`],
    /// nothing changes but the ask, which the owner's list shows until the owner confirms.
    pub fn ask_retire_of(&self, account: &str, grant: &str) -> Result<(), &'static str> {
        self.owned(account, grant)?;
        store(self.db.lock().expect("the store").execute(
            "INSERT INTO soul_profiles_v1(grant_text, retire_asked) VALUES (?1, 1)
             ON CONFLICT(grant_text) DO UPDATE SET retire_asked = 1",
            params![grant],
        ))
        .map(|_| ())
    }

    /// The signed-in `account` keeps its Soul `grant`: its agent's ask to retire it is cleared, so the agent's
    /// `retire wait` hears the owner kept it. Nothing else changes.
    pub fn keep(&self, account: &str, grant: &str) -> Result<(), &'static str> {
        self.owned(account, grant)?;
        store(self.db.lock().expect("the store").execute(
            "UPDATE soul_profiles_v1 SET retire_asked = 0 WHERE grant_text = ?1",
            params![grant],
        ))
        .map(|_| ())
    }

    /// The agent holding a Soul's `token` asks for it to be retired. Nothing changes but the ask, which the owner's
    /// list shows until the owner confirms. The Soul's grant.
    pub fn ask_retire(&self, token: &str) -> Result<String, &'static str> {
        let hash = to_hex(&sha256(token.as_bytes()));
        let db = self.db.lock().expect("the store");
        let grant: String = store(
            db.query_row(
                "SELECT grant_text FROM paired_souls_v1 WHERE token_hash = ?1",
                params![hash],
                |r| r.get(0),
            )
            .optional(),
        )?
        .ok_or("unknown-token")?;
        Pairing::token_used(&db, &hash);
        store(db.execute(
            "INSERT INTO soul_profiles_v1(grant_text, retire_asked) VALUES (?1, 1)
             ON CONFLICT(grant_text) DO UPDATE SET retire_asked = 1",
            params![grant],
        ))?;
        Ok(grant)
    }

    /// The signed-in `account` retires its Soul: its token's hash leaves the store and the gateway's tokens file,
    /// it leaves the list, and a later pairing of it is refused `soul-retired`.
    pub fn retire(&self, account: &str, grant: &str, now: u64) -> Result<(), &'static str> {
        self.owned(account, grant)?;
        let db = self.db.lock().expect("the store");
        let worlds = Self::retire_row(&db, account, grant, now)?;
        self.publish_removal(&db, &worlds, true, || {
            self.write_tokens(&db).map_err(|_| "tokens-file")?;
            self.write_souls(&db).map_err(|_| "souls-file")
        })?;
        drop(db);
        let _ = self.flush_worlds(&worlds, true);
        Ok(())
    }

    /// Retires each of `grants` as [`Pairing::retire`] does, in one transaction, then writes each world's files once
    /// for them all, not once per Soul. The grants are `account`'s active Souls, as the caller read them.
    pub(super) fn retire_many(
        &self,
        account: &str,
        grants: &[String],
        now: u64,
    ) -> Result<(), &'static str> {
        let mut db = self.db.lock().expect("the store");
        let tx = store(db.transaction())?;
        let mut worlds = std::collections::BTreeSet::new();
        for grant in grants {
            worlds.extend(Self::retire_row(&tx, account, grant, now)?);
        }
        store(tx.commit())?;
        self.publish_removal(&db, &worlds, true, || {
            self.write_tokens(&db).map_err(|_| "tokens-file")?;
            self.write_souls(&db).map_err(|_| "souls-file")
        })?;
        drop(db);
        let _ = self.flush_worlds(&worlds, true);
        Ok(())
    }

    /// The store's half of a retire: the token's hash and world tokens go, the profile is marked retired. The worlds
    /// whose files then change.
    fn retire_row(
        db: &rusqlite::Connection,
        account: &str,
        grant: &str,
        now: u64,
    ) -> Result<std::collections::BTreeSet<String>, &'static str> {
        let worlds = Self::worlds_of(db, grant)?;
        store(db.execute(
            "UPDATE paired_souls_v1 SET device = NULL, token_hash = NULL WHERE grant_text = ?1 AND account = ?2",
            params![grant, account],
        ))?;
        store(Pairing::forget_handed(db, grant))?;
        store(db.execute(
            "INSERT INTO soul_profiles_v1(grant_text, retired_at) VALUES (?1, ?2)
             ON CONFLICT(grant_text) DO UPDATE SET retired_at = ?2",
            params![grant, now as i64],
        ))?;
        store(db.execute(
            "DELETE FROM paired_world_tokens_v1 WHERE grant_text=?1",
            params![grant],
        ))?;
        Ok(worlds)
    }
}
