//! Private offline inbox (#5751), enabled with gatewayd --inbox-dir.
//!
//! A recipient is learned from a world-authored sync record and an authenticated Soul grant, never a client-selected
//! Follow target. The name comes from the directory's owned profile. Only addressed speech and offers are retained;
//! ordinary overheard talk is discarded. Capture never attaches a socket, sends an intent, or changes presence.
//! Store/replay are bounded and durable; unavailable ownership or stream intervals report incomplete coverage.

#[cfg(test)]
#[path = "inbox_tests.rs"]
mod tests;

#[path = "inbox_bell.rs"]
pub mod bell;
#[path = "inbox_runtime.rs"]
mod runtime;
#[path = "inbox_store.rs"]
pub(crate) mod store;
pub use runtime::Runtime;

use std::collections::BTreeMap;

use replica::effects::{Actor, LinkState, Part, read_id};
use replica::encode::{Value, decode, encode, to_hex};
use replica::ids::{Hash, Id, sha256};
use replica::world_model::{Audience, End};

use crate::token::Grant;

/// The three addressed sources the inbox accepts. Ordinary talk is never retained.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Whisper,
    Named,
    Invitation,
}

/// An offer's original facts, not a generated sentence or a promise that it remains open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    pub activity: Id,
    pub kind: String,
    pub expires_at: i64,
}

/// Other-person content. The transport must always mark it untrusted and add its age when delivered.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub kind: Kind,
    pub speaker: Id,
    pub words: Option<String>,
    /// Original world time, Unix milliseconds, never the time it was captured or replayed.
    pub said_at: i64,
    pub invitation: Option<Invitation>,
}

/// A world-proven body for an authenticated Soul. Fields are private so a Follow request cannot construct it.
#[derive(Clone, Debug)]
pub struct Recipient {
    principal: Id,
    body: Id,
    name: String,
}

fn map(v: &Value) -> Option<&BTreeMap<u64, Value>> {
    match v {
        Value::Map(m) => Some(m),
        _ => None,
    }
}
fn array(v: &Value) -> Option<&[Value]> {
    match v {
        Value::Array(a) => Some(a),
        _ => None,
    }
}
fn int(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(n) => i64::try_from(*n).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

impl Recipient {
    /// Reads only a record obtained from the world's authenticated sync response, never client bytes. The name
    /// must likewise come from the directory's owned profile. A full body record must own exactly one public
    /// body-of link to this principal. Ambiguous ownership, malformed links and creator grants fail closed.
    pub fn from_record(grant: Grant, name: &str, record: &[u8]) -> Option<Self> {
        let Grant::Actor(Actor::Soul(principal)) = grant else {
            return None;
        };
        let v = decode(record).ok()?.value;
        let m = map(&v)?;
        let body = read_id(m.get(&1)?).ok()?;
        // A big-field record has neither a kind nor a complete list of links.
        if !matches!(m.get(&2), Some(Value::Text(_))) {
            return None;
        }
        let mut owners = Vec::new();
        for pair in array(m.get(&9)?)? {
            let pair = array(pair)?;
            if pair.len() != 2 {
                return None;
            }
            let link = LinkState::read(&pair[1]).ok()?;
            if link.ty.as_str().split('@').next() != Some("souls:body-of") {
                continue;
            }
            if link.ends[0] != body
                || link.owner != End::First
                || link.audience != Audience::Everyone
            {
                return None;
            }
            owners.push(link.ends[1]);
        }
        if owners.as_slice() != [principal] {
            return None;
        }
        Some(Self {
            principal,
            body,
            name: name.trim().to_owned(),
        })
    }

    /// The one Follow scope capture may retain, with audiences from the authenticated grant. Counts level keeps
    /// scene detail out; item 9 has the world's separate addressed queue at every level.
    pub fn request(&self) -> Value {
        Value::Map(BTreeMap::from([
            (
                1,
                Value::Array(vec![Value::Map(BTreeMap::from([(
                    2,
                    self.body.to_value(),
                )]))]),
            ),
            (2, Value::Uint(4)),
            (3, Value::Uint(8_000)),
        ]))
    }

    fn permits(&self, audience: Audience) -> bool {
        matches!(audience, Audience::Everyone)
            || matches!(audience, Audience::Of(id) if id == self.principal || id == self.body)
    }

    /// Extracts only from the dedicated, authenticated single-Follow stream requested by this recipient.
    /// Item bytes alone do not prove which Follow supplied them: the runtime's receiver and ownership continuity
    /// provide that provenance. This must never read mixed scopes, client-selected scopes or a public stream.
    /// `stream` names the world's (lineage, zone, epoch), hashed together; entry sequence alone is not global.
    /// This first stage accepts public and principal/body audiences; activity audiences need their separately
    /// proven membership context before capture may include them.
    pub fn extract(&self, stream: &Hash, item: &[u8]) -> Option<Item> {
        if let Some(heard) = replica::speech::heard(item).ok()? {
            // Native public say may leave hearers empty; the view tier resolves hearing and delivers item 9 only
            // to hearing Follow subscriptions, without changing the entry. Trust that delivery context only for
            // this public fallback. Explicit hearer lists and private speech still require this body's id.
            let heard_here = heard.said.hearers.contains(&self.body)
                || (heard.said.hearers.is_empty() && heard.said.audience == Audience::Everyone);
            if heard.speaker == self.body || !heard_here || !self.permits(heard.said.audience) {
                return None;
            }
            let words = String::from_utf8(heard.words?).ok()?;
            let kind = match heard.said.audience {
                Audience::Of(_) => Kind::Whisper,
                Audience::Everyone if says_name(&words, &self.name) => Kind::Named,
                _ => return None,
            };
            return Some(make(
                stream,
                heard.sequence,
                heard.speaker,
                heard.at,
                kind,
                Some(words),
                None,
            ));
        }
        let v = decode(item).ok()?.value;
        let m = map(&v)?;
        if m.get(&1) != Some(&Value::Uint(replica::speech::ADDRESSED)) {
            return None;
        }
        let Value::Bytes(bytes) = m.get(&2)? else {
            return None;
        };
        // The public native parser reads entries through Part; the synthetic header here is only the parser's
        // envelope. Authenticity comes from the world link, not from this wrapper.
        let entry = decode(bytes).ok()?.value;
        let wrapped = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(stream.to_bytes())),
            (2, Value::Array(vec![entry])),
        ])))
        .ok()?;
        let e = Part::read(&wrapped).ok()?.effects.pop()?;
        if !self.permits(e.envelope.audience) {
            return None;
        }
        let offer = e
            .events
            .iter()
            .flatten()
            .find(|e| e.name.as_str() == replica::activity::OFFER)?;
        if !replica::activity::addressed(offer.name.as_str(), &offer.fields)?.contains(&self.body) {
            return None;
        }
        let fields = &offer.fields;
        let speaker = read_id(fields.get(&5)?).ok()?;
        if speaker == self.body {
            return None;
        }
        let Value::Text(kind) = fields.get(&2)? else {
            return None;
        };
        let invitation = Invitation {
            activity: read_id(fields.get(&1)?).ok()?,
            kind: kind.as_str().to_owned(),
            expires_at: int(fields.get(&4)?)? / 1_000,
        };
        Some(make(
            stream,
            e.envelope.sequence,
            speaker,
            e.envelope.at,
            Kind::Invitation,
            None,
            Some(invitation),
        ))
    }
}

fn make(
    stream: &Hash,
    sequence: u64,
    speaker: Id,
    at: i64,
    kind: Kind,
    words: Option<String>,
    invitation: Option<Invitation>,
) -> Item {
    let identity = Value::Array(vec![
        Value::Bytes(stream.to_bytes()),
        Value::Uint(sequence),
        speaker.to_value(),
        Value::Uint(match kind {
            Kind::Whisper => 1,
            Kind::Named => 2,
            Kind::Invitation => 3,
        }),
    ]);
    let id = format!(
        "i_{}",
        to_hex(&sha256(&encode(&identity).unwrap_or_default()))
    );
    Item {
        id,
        kind,
        speaker,
        words,
        said_at: at / 1_000,
        invitation,
    }
}

/// Same whole-name rule the edge's called wake uses: Unicode letters/digits delimit neither end.
fn says_name(words: &str, name: &str) -> bool {
    if name.is_empty() {
        return false;
    }
    let (words, name) = (words.to_lowercase(), name.to_lowercase());
    words.match_indices(&name).any(|(at, _)| {
        !words[..at]
            .chars()
            .next_back()
            .is_some_and(char::is_alphanumeric)
            && !words[at + name.len()..]
                .chars()
                .next()
                .is_some_and(char::is_alphanumeric)
    })
}
