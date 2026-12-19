//! The owner's messages (Engine v2 R13, #2753): the gateway's half of the mailbox the directory keeps
//! (`directoryd/src/accounts/mailbox.rs`). While an agent's socket is signed in here, every [`POLL`], and at once
//! after a page put one (#7156) or a socket signed in, it reads the open messages and gives each, once, to its
//! Soul's signed-in socket as a text frame `{"mail": {"id", "text", "at"}}`; the Soul's daemon answers
//! `{"close": {"id", "state", "outcome"}}` when the act that served it ends, and the gateway passes that on for the
//! socket's own grant alone. A message never enters the world's stream or its log, and its text is never logged.
//!
//! The gateway reads no JSON: the directory answers a line per open message, `<soul> <id> <text frame>`, and takes
//! a close as the socket sent it, with the socket's grant in a `souls-soul` header.
//!
//! The owner's box (W10, #2802): a page's view socket puts a message for a grant its view token holds
//! ([`on_view_text`]; a Soul's, or a world's creator's), and every view socket whose token holds that grant is told,
//! as text frames, when the agent's socket was given it, each intent the agent sent while it was open with the phase
//! of its answer (I4's own: the envelope gains no field), the agent's interim notes (#3781) and its close. No other
//! socket is told anything.
//! Nothing here makes an agent act.

use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use replica::encode::{Value, decode, to_hex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, mpsc};

use crate::Gateway;
use crate::token::Grant;

/// How often the open messages are read: a message reaches a reader within about this long.
pub const POLL: Duration = Duration::from_secs(1);
/// The longest answer read from the directory.
const ANSWER_MOST: u64 = 4 << 20;
/// The longest frame passed on: a close, or a prayer or an answer (G11; the directory reads at most 40,000 bytes).
const CLOSE_MOST: usize = 40_000;
/// The frames passed on to the directory by their first key, and where; G11's prayers are answered back.
const PASSED: [(&str, &str); 5] = [
    ("{\"close\"", "close"),
    ("{\"pray\"", "pray"),
    ("{\"prayers\"", "prayers"),
    ("{\"answer\"", "answer"),
    ("{\"now\"", "now"),
];

/// How many of one socket's calls to the directory may be in flight at once (#6585).
pub const SOCKET_CALLS: usize = 2;
/// How many frames one socket may pass on to the directory in any [`MINUTE`]: an honest client sends one `close` per
/// message and a `now` line now and then (the directory takes at most 30 `now` lines a minute from a Soul).
pub const SOCKET_PER_MINUTE: usize = 30;
pub const MINUTE: Duration = Duration::from_secs(60);
/// How many calls to the directory one gateway may have in flight at once, across its sockets: a backstop for many
/// sockets at once, not the first line.
pub const GATEWAY_CALLS: usize = 64;
/// What an agent's socket is answered, at once, for a frame over its bounds; the frame starts nothing.
pub const BUSY: &str = r#"{"mailbox":{"refused":"mailbox.busy"}}"#;
/// What a page's `put` over its socket's bounds is answered, the shape of its other refusals.
pub const PUT_BUSY: &str = r#"{"sent":{"refused":"busy"}}"#;

/// One socket's calls to the directory (#6585): at most [`SOCKET_CALLS`] in flight and [`SOCKET_PER_MINUTE`] passed on
/// in any minute. Made where the socket is served and dropped with it. These bound one socket's messages to the
/// directory; they never limit Souls, sockets, intents or worlds.
pub struct Slots {
    calls: Arc<Semaphore>,
    /// When each of the frames passed on in the last minute was, oldest first.
    passed: VecDeque<tokio::time::Instant>,
}

impl Default for Slots {
    fn default() -> Slots {
        Slots {
            calls: Arc::new(Semaphore::new(SOCKET_CALLS)),
            passed: VecDeque::with_capacity(SOCKET_PER_MINUTE),
        }
    }
}

/// The permits one call holds, the socket's and the gateway's, until its task ends on any path.
type Held = (OwnedSemaphorePermit, OwnedSemaphorePermit);

impl Slots {
    /// Both permits for one call, taken without waiting, and the frame counted in the socket's minute; None (and the
    /// gateway's count of refused frames raised) when either bound is reached.
    fn take(&mut self, gw: &Gateway) -> Option<Held> {
        let now = tokio::time::Instant::now();
        while self
            .passed
            .front()
            .is_some_and(|t| now.duration_since(*t) >= MINUTE)
        {
            self.passed.pop_front();
        }
        let held = (self.passed.len() < SOCKET_PER_MINUTE)
            .then(|| self.calls.clone().try_acquire_owned().ok())
            .flatten()
            .and_then(|mine| {
                Some((
                    mine,
                    gw.mailbox_calls.open.clone().try_acquire_owned().ok()?,
                ))
            });
        match held {
            Some(_) => self.passed.push_back(now),
            None => {
                gw.mailbox_calls.refused.fetch_add(1, Ordering::Relaxed);
            }
        }
        held
    }
}

/// The gateway's calls to the directory for its sockets' frames: at most [`GATEWAY_CALLS`] in flight, and its gauge,
/// how many frames were refused over a bound.
pub struct Calls {
    open: Arc<Semaphore>,
    refused: AtomicU64,
    /// The count at the last [`Calls::minute_line`].
    told: AtomicU64,
}

impl Default for Calls {
    fn default() -> Calls {
        Calls {
            open: Arc::new(Semaphore::new(GATEWAY_CALLS)),
            refused: AtomicU64::new(0),
            told: AtomicU64::new(0),
        }
    }
}

impl Calls {
    /// Frames refused over a bound since the gateway started.
    pub fn refused(&self) -> u64 {
        self.refused.load(Ordering::Relaxed)
    }

    /// The gauge's line, when frames were refused since the last one; asked once a minute. Never a frame's text.
    pub fn minute_line(&self) -> Option<String> {
        let all = self.refused();
        let since = all - self.told.swap(all, Ordering::Relaxed).min(all);
        (since > 0).then(|| {
            format!(
                "mailbox: {since} frames refused as busy in the last minute ({all} since start; {} calls in flight)",
                GATEWAY_CALLS - self.open.available_permits()
            )
        })
    }
}

/// The directory's address (`host:port`) and the key its mailbox requests take.
pub struct Mailbox {
    pub addr: String,
    pub key: String,
}

/// One request to the directory over HTTP/1.1; its body if it was a 200. `soul` (a socket's grant) and `creator` (the
/// creator grant of this gateway's world, on a prayer) go in their own headers when not empty.
async fn http(
    mb: &Mailbox,
    method: &str,
    path: &str,
    soul: &str,
    creator: &str,
    body: &str,
) -> Option<String> {
    let mut s = tokio::time::timeout(Duration::from_secs(5), TcpStream::connect(&mb.addr))
        .await
        .ok()?
        .ok()?;
    let soul = if soul.is_empty() {
        String::new()
    } else {
        format!("souls-soul: {soul}\r\n")
    };
    let soul = if creator.is_empty() {
        soul
    } else {
        format!("{soul}souls-creator: {creator}\r\n")
    };
    let req = format!(
        "{method} {path} HTTP/1.1\r\nhost: {}\r\nauthorization: Bearer {}\r\n{soul}content-type: application/json\r\n\
         content-length: {}\r\nconnection: close\r\n\r\n{body}",
        mb.addr,
        mb.key,
        body.len()
    );
    tokio::time::timeout(Duration::from_secs(5), s.write_all(req.as_bytes()))
        .await
        .ok()?
        .ok()?;
    let mut out = Vec::new();
    tokio::time::timeout(
        Duration::from_secs(5),
        s.take(ANSWER_MOST).read_to_end(&mut out),
    )
    .await
    .ok()?
    .ok()?;
    let text = String::from_utf8(out).ok()?;
    let (head, body) = text.split_once("\r\n\r\n")?;
    head.starts_with("HTTP/1.1 200").then(|| body.to_owned())
}

/// The directory's open lines as `(grant key, id, text frame)`; a line not in the form is skipped.
pub fn read_open(lines: &str) -> Vec<(Vec<u8>, String, String)> {
    lines
        .lines()
        .filter_map(|l| {
            let mut w = l.splitn(3, ' ');
            let (soul, id, frame) = (w.next()?, w.next()?, w.next()?);
            Some((Grant::parse(soul)?.key(), id.to_owned(), frame.to_owned()))
        })
        .collect()
}

/// Reads the open messages every [`POLL`] and posts them to the signed-in sockets, while a mailbox is set; at once,
/// too, after a page's message was put here (#7156: a page's words reach the agent in milliseconds, not up to a
/// [`POLL`] later). Puts that come while a read runs wake one more read, not one each. With no agent's socket signed
/// in here nobody is given what a read finds, so none is made until one signs in (its sign-in wakes the next read).
pub async fn run(gw: Arc<Gateway>) {
    loop {
        if !gw.agents_signed_in() {
            // A sign-in between the check and this wait is not lost: `notify_one` keeps its wake-up until it is taken.
            gw.mailbox_wake.notified().await;
            continue;
        }
        if let Some(mb) = gw.mailbox.get()
            && let Some(lines) = http(mb, "GET", "/v1/mailbox/open", "", "", "").await
        {
            gw.post_mail(read_open(&lines));
        }
        tokio::select! {
            _ = tokio::time::sleep(POLL) => {}
            _ = gw.mailbox_wake.notified() => {}
        }
    }
}

/// A text frame from `grant`'s socket signed in as `session`: a close, passed to the directory for that grant alone
/// (the directory reads it, and ignores anything else). Once the directory closed the message, the close goes to the
/// view sockets that watch that grant (W10) as the agent sent it; any other reply goes back to that socket alone.
/// A frame passed on takes one of the socket's [`Slots`]; over them it starts nothing, and the frame to answer the
/// socket with at once, [`BUSY`], is returned. `note`, `listening` and `read` frames make no call and are not counted.
pub fn on_text(
    gw: &Arc<Gateway>,
    slots: &mut Slots,
    grant: Grant,
    session: u64,
    text: &str,
) -> Option<&'static str> {
    if text.len() > CLOSE_MOST {
        return None;
    }
    if text.starts_with("{\"note\"") {
        note(gw, &grant, text);
        return None;
    }
    // first-day 27 Nov: whether the agent reads what its client is given, and which message it read
    match text {
        r#"{"listening":true}"# => {
            gw.set_listening(grant, session, true);
            return None;
        }
        r#"{"listening":false}"# => {
            gw.set_listening(grant, session, false);
            return None;
        }
        _ => {}
    }
    if let Some((id, _)) = text
        .strip_prefix("{\"read\":{\"id\":\"")
        .and_then(|t| t.split_once('"'))
    {
        gw.read_mail(grant, id);
        return None;
    }
    let (_, path) = PASSED.iter().find(|(p, _)| text.starts_with(p))?;
    // With no mailbox set the frame goes nowhere, and is not counted.
    gw.mailbox.get()?;
    let Some(held) = slots.take(gw) else {
        return Some(BUSY);
    };
    // #5006 row 15: a prayer goes to this world's creator, whom the gateway names (a Soul's grant is not its world's)
    let creator = match *path {
        "pray" => crate::creator::current_mark(gw)
            .and_then(|m| m.owner)
            .map(|id| format!("creator-{}-{}", to_hex(&id.scope().0), id.counter()))
            .unwrap_or_default(),
        _ => String::new(),
    };
    let (gw, soul, body) = (gw.clone(), grant.to_text(), text.to_owned());
    tokio::spawn(async move {
        // held until the task ends, on every path out of it
        let _held = held;
        let Some(mb) = gw.mailbox.get() else {
            return;
        };
        match http(
            mb,
            "POST",
            &format!("/v1/mailbox/{path}"),
            &soul,
            &creator,
            &body,
        )
        .await
        {
            Some(reply) if *path != "close" => gw.post_text(&grant.key(), session, reply),
            Some(reply) if reply.contains("\"closed\":true") => {
                if let Some(id) = close_id(&body) {
                    gw.closed_mail(grant, id);
                }
                gw.tell_watchers(&grant.key(), body)
            }
            // #5924: the message was closed already; the agent's one reply after its close goes to the page.
            Some(_) if close_id(&body).is_some_and(|id| gw.reply_after_close(grant, id)) => {
                gw.tell_watchers(&grant.key(), body)
            }
            Some(_) => {}
            None => (gw.log)("a mailbox frame was not taken by the directory"),
        }
    });
    None
}

/// The message id a close frame names first, `{"close":{"id":"<id>",…`, when it is one ([`id_like`]).
pub fn close_id(frame: &str) -> Option<&str> {
    let (id, _) = frame
        .strip_prefix("{\"close\":{\"id\":\"")?
        .split_once('"')?;
    id_like(id).then_some(id)
}

/// An agent's interim note on an open message (#3781): `{"note":{"id":"<id>","reply":".."}}`, told as it was sent to
/// the view sockets that watch `grant`, while the message is one given to that grant and still open. It goes nowhere
/// else: the directory is not told, and the message stays open.
fn note(gw: &Gateway, grant: &Grant, text: &str) {
    let Some((id, _)) = text
        .strip_prefix("{\"note\":{\"id\":\"")
        .and_then(|t| t.split_once('"'))
    else {
        return;
    };
    let key = grant.key();
    let open = id_like(id)
        && gw
            .hub
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .grants
            .get(&key)
            .is_some_and(|held| held.mailed.contains(id));
    if open {
        gw.tell_watchers(&key, text.to_owned());
    }
}

/// The longest message a page puts, in bytes (the directory's `TEXT_MOST`).
pub const PUT_MOST: usize = 2000;

/// A text frame from a page's view socket whose token holds `grants` (W10, #2802): `put <grant>\n<words>`, a message
/// for one of those grants, put in the directory's mailbox. The page is answered `{"sent": {"id"}}`, or `{"sent":
/// {"refused": name}}`: `not-yours` for a grant its token does not hold, `mail-form` for empty or long words,
/// `no-mailbox` with none set, `busy` over the socket's [`Slots`] (#6585), `not-taken` when the directory did not take
/// it. A refusal decided at once is returned, for the socket to send; the directory's answer comes on `reply`. Its
/// words are never logged.
pub fn on_view_text(
    gw: &Arc<Gateway>,
    slots: &mut Slots,
    grants: &[Grant],
    text: &str,
    reply: mpsc::Sender<String>,
) -> Option<String> {
    let refused = |name: &str| format!(r#"{{"sent":{{"refused":"{name}"}}}}"#);
    let (to, words) = text.strip_prefix("put ").and_then(|t| t.split_once('\n'))?;
    let answer = match Grant::parse(to) {
        Some(g) if grants.contains(&g) => None,
        _ => Some(refused("not-yours")),
    }
    .or_else(|| (words.trim().is_empty() || words.len() > PUT_MOST).then(|| refused("mail-form")))
    .or_else(|| gw.mailbox.get().is_none().then(|| refused("no-mailbox")));
    if answer.is_some() {
        return answer;
    }
    let Some(held) = slots.take(gw) else {
        return Some(PUT_BUSY.to_owned());
    };
    let (gw, body) = (
        gw.clone(),
        format!(r#"{{"soul":"{to}","text":{}}}"#, json_string(words)),
    );
    tokio::spawn(async move {
        let _held = held;
        let Some(mb) = gw.mailbox.get() else { return };
        let answer = match http(mb, "POST", "/v1/mailbox/put", "", "", &body).await {
            Some(b) if b.starts_with("{\"id\":\"") => {
                gw.mailbox_wake.notify_one();
                format!(r#"{{"sent":{b}}}"#)
            }
            _ => refused("not-taken"),
        };
        let _ = reply.try_send(answer);
    });
    None
}

/// The owner's box's presence frame: whether a socket is signed in for `grant` (its agent's client is connected) and
/// whether that client said a reader of its messages is open now, `{"agent":{"grant":"<grant>","connected":true,
/// "listening":false}}`. Told only to view sockets whose token holds the grant.
pub fn agent(grant: Grant, connected: bool, listening: bool) -> String {
    format!(
        r#"{{"agent":{{"grant":"{}","connected":{connected},"listening":{listening}}}}}"#,
        grant.to_text()
    )
}

/// Text as a JSON string: quotes, backslashes and control characters escaped.
pub fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 || c == '\u{2028}' || c == '\u{2029}' => {
                out.push_str(&format!("\\u{:04x}", c as u32))
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The key of the world's frame of Souls' wind-down words (#3784; worldd's `answers::STATES`).
pub const STATES: u64 = 30;

/// The frame that asks the world for its Souls' words (worldd's `answers::states_ask`): `{30: []}`. Sent on each
/// connection to the world when a mailbox is set.
pub fn states_ask() -> Vec<u8> {
    replica::encode::encode(&Value::Map(std::collections::BTreeMap::from([(
        STATES,
        Value::Array(Vec::new()),
    )])))
    .unwrap_or_default()
}

/// The body the directory takes for a frame of Souls' wind-down words, `{"states": {grant: word}}`, or None when the
/// frame is not one. Rows whose grant or word does not read are passed over.
pub fn states_body(frame: &[u8]) -> Option<String> {
    let Value::Map(m) = decode(frame).ok()?.value else {
        return None;
    };
    let Some(Value::Array(rows)) = m.get(&STATES) else {
        return None;
    };
    let words: Vec<String> = rows
        .iter()
        .filter_map(|row| {
            let Value::Array(r) = row else { return None };
            let (Some(Value::Bytes(g)), Some(Value::Text(w))) = (r.first(), r.get(1)) else {
                return None;
            };
            let grant = std::str::from_utf8(g)
                .ok()
                .filter(|g| Grant::parse(g).is_some())?;
            Some(format!(
                "{}:{}",
                json_string(grant),
                json_string(w.as_str())
            ))
        })
        .collect();
    Some(format!("{{\"states\":{{{}}}}}", words.join(",")))
}

/// #3784: passes a frame of the world's Souls' wind-down words on to the directory (`POST /v1/mailbox/state`), when
/// a mailbox is set; true when the frame was one. The world sends only changes, and all of them on each connection,
/// so one lost while the directory is away comes again when the world next connects.
pub fn on_states(gw: &Arc<Gateway>, frame: &[u8]) -> bool {
    let Some(body) = states_body(frame) else {
        return false;
    };
    if let Some(mb) = gw.mailbox.get().filter(|_| body != "{\"states\":{}}") {
        let mb = Mailbox {
            addr: mb.addr.clone(),
            key: mb.key.clone(),
        };
        tokio::spawn(async move {
            let _ = http(&mb, "POST", "/v1/mailbox/state", "", "", &body).await;
        });
    }
    true
}

/// A message id as the directory makes them (`m_<hex>`), safe to write into a frame as it is.
pub fn id_like(id: &str) -> bool {
    (1..=64).contains(&id.len()) && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

/// W10's `{"doing": …}` frame: an intent of the agent's, by sequence and verb, at a phase, with the outcome's name.
pub fn doing(sequence: u64, verb: &str, phase: &str, outcome: Option<&str>) -> String {
    let outcome = outcome.map_or(String::new(), |o| format!(r#","outcome":"{o}""#));
    format!(r#"{{"doing":{{"seq":{sequence},"verb":"{verb}","phase":"{phase}"{outcome}}}}}"#)
}

/// What a frame of the stream answers (`{1: version, 2: answer}`): the intent's sequence, its phase (I4: `receipt`,
/// `refused`, `accepted` or `resolved`) and, for a refusal or a resolution, the reason's or outcome's name.
pub fn phase_of(frame: &[u8]) -> Option<(u64, &'static str, Option<String>)> {
    let Value::Map(mut m) = decode(frame).ok()?.value else {
        return None;
    };
    let Some(Value::Map(mut a)) = m.remove(&2) else {
        return None;
    };
    let Some(Value::Uint(sequence)) = a.remove(&2) else {
        return None;
    };
    let named = |v: Option<Value>| match v {
        Some(Value::Text(n)) => Some(n.as_str().to_owned()),
        _ => None,
    };
    match a.remove(&3)? {
        // 6 answers the question which edits are kept for undo (#8862): it has ended too.
        Value::Uint(1 | 6) => Some((sequence, "receipt", None)),
        Value::Uint(2) => Some((sequence, "refused", named(a.remove(&4)))),
        Value::Uint(3) => Some((sequence, "accepted", None)),
        Value::Uint(4) => Some((sequence, "resolved", named(a.remove(&4)))),
        _ => None,
    }
}

#[cfg(test)]
mod states_tests {
    use super::*;
    use replica::encode::{Name, encode};
    use std::collections::BTreeMap;

    #[test]
    fn a3784_the_worlds_words_become_the_directorys_body() {
        let grant = format!("soul-{}-3", "4d".repeat(16));
        let row = |g: &str, w: &str| {
            Value::Array(vec![
                Value::Bytes(g.as_bytes().to_vec()),
                Value::Text(Name::new(w).unwrap()),
            ])
        };
        let frame = encode(&Value::Map(BTreeMap::from([(
            STATES,
            Value::Array(vec![row(&grant, "asleep"), row("not-a-grant", "zombie")]),
        )])))
        .unwrap();
        assert_eq!(
            states_body(&frame).unwrap(),
            format!("{{\"states\":{{\"{grant}\":\"asleep\"}}}}")
        );
        let answer = encode(&Value::Map(BTreeMap::from([(1, Value::Uint(1))]))).unwrap();
        assert_eq!(
            states_body(&answer),
            None,
            "an answer is not a states frame"
        );
        assert_eq!(
            states_body(&states_ask()).as_deref(),
            Some("{\"states\":{}}"),
            "the ask reads as no words"
        );
    }
}
