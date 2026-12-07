//! Engine v2 O8 (#2805): a client nobody trusts, through a real socket to an in-process gateway and a stand-in world
//! that takes intents and never answers. A message over the limit is closed by name; a flood past the agent's kept
//! budget is refused by name and never kept, and another agent is not held by it; so is a flood of sync requests past
//! the agent's sync budget, never sent to the world. The bench table is
//! `v2/tools/bench/hostile`. A flood of mailbox frames, an agent's or a page's, makes a bounded number of calls to the
//! directory and is answered busy for the rest (#6585).

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gatewayd::token::{Grant, Token, Tokens, ViewKey};
use gatewayd::{Gateway, Log, mailbox, socket, world_link};
use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode, to_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Hello, Intent, PROTOCOL};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixListener};
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BUILD: [u8; 2] = [0x12, 0x20];
const LINEAGE: Scope = Scope([9; 16]);

fn soul(n: u64) -> Grant {
    Grant::Actor(Actor::Soul(Id::new(Scope([2; 16]), n).unwrap()))
}

fn intent(grant: Grant, sequence: u64) -> Vec<u8> {
    let Grant::Actor(actor) = grant;
    let i = Intent {
        actor,
        verb: Name::new("eden:wave").unwrap(),
        target: None,
        parameters: BTreeMap::new(),
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: i64::MAX / 2,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// A world that takes every frame and answers none.
async fn silent_world(listener: UnixListener) {
    while let Ok((mut s, _)) = listener.accept().await {
        tokio::spawn(async move {
            let mut buf = vec![0u8; 1 << 16];
            while matches!(s.read(&mut buf).await, Ok(n) if n > 0) {}
        });
    }
}

async fn start(name: &str, tokens: Tokens) -> (Arc<Gateway>, String) {
    let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(format!("gw-o8-{name}.sock"));
    let _ = std::fs::remove_file(&path);
    tokio::spawn(silent_world(UnixListener::bind(&path).unwrap()));
    let log: Log = Arc::new(|_: &str| {});
    let gw = Gateway::new(tokens, BUILD.to_vec(), log);
    tokio::spawn(world_link::run(gw.clone(), path));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}{}", listener.local_addr().unwrap(), socket::PATH);
    tokio::spawn(axum::serve(listener, socket::router(gw.clone())).into_future());
    while !gw.link.up() {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    (gw, url)
}

fn hello() -> Message {
    let h = Hello {
        protocol: PROTOCOL,
        build: BUILD.to_vec(),
        refused: None,
        other: None,
    };
    Message::Binary(h.to_bytes().unwrap().into())
}

fn sign_in(token: &str) -> Message {
    let m = BTreeMap::from([(1, Value::Text(Name::new(token).unwrap()))]);
    Message::Binary(encode(&Value::Map(m)).unwrap().into())
}

/// Connects, exchanges first frames and signs in; the socket after the sign-in's outcome.
async fn connect(url: &str, token: &str) -> Ws {
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    ws.send(hello()).await.unwrap();
    ws.send(sign_in(token)).await.unwrap();
    for _ in 0..2 {
        assert!(matches!(ws.next().await, Some(Ok(Message::Binary(_)))));
    }
    ws
}

/// The close a socket is given, as `(code, reason)`, reading past any other frame.
async fn closed(ws: &mut Ws) -> Option<(u16, String)> {
    loop {
        match tokio::time::timeout(Duration::from_secs(5), ws.next())
            .await
            .ok()??
        {
            Ok(Message::Close(Some(c))) => {
                return Some((u16::from(c.code), c.reason.as_str().to_owned()));
            }
            Ok(Message::Close(None)) | Err(_) => return None,
            Ok(_) => {}
        }
    }
}

fn issue(tokens: &mut Tokens, grant: Grant) -> Token {
    let t = Token::issue(grant).unwrap();
    tokens.add(grant, t.hash());
    t
}

#[tokio::test]
async fn o8_a_message_over_the_limit_is_closed_by_name() {
    let mut tokens = Tokens::default();
    let t = issue(&mut tokens, soul(1));
    let (_gw, url) = start("big", tokens).await;
    let big = vec![0xA5u8; 64 << 10];
    // Signed in: its socket is closed 1009 `message.too-big`.
    let mut ws = connect(&url, t.reveal()).await;
    let _ = ws.send(Message::Binary(big.clone().into())).await;
    assert_eq!(
        closed(&mut ws).await,
        Some((socket::TOO_BIG, socket::MESSAGE_TOO_BIG.to_owned()))
    );
    // Before its first frame, too.
    let (mut ws, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let _ = ws.send(Message::Binary(big.into())).await;
    assert_eq!(
        closed(&mut ws).await,
        Some((socket::TOO_BIG, socket::MESSAGE_TOO_BIG.to_owned()))
    );
}

#[tokio::test]
async fn o8_a_flood_past_the_kept_budget_is_refused_by_name_and_never_kept() {
    let mut tokens = Tokens::default();
    let (flood, honest) = (issue(&mut tokens, soul(1)), issue(&mut tokens, soul(2)));
    let (gw, url) = start("flood", tokens).await;
    let mut f = connect(&url, flood.reveal()).await;
    // Sequences of one length (CBOR's three-byte form), so each intent is charged the same.
    let each = intent(soul(1), 1000).len() + world_link::KEPT_EACH;
    let fits = world_link::KEPT_MOST / each;
    let sent = fits + 200;
    for seq in 1000..1000 + sent as u64 {
        f.send(Message::Binary(intent(soul(1), seq).into()))
            .await
            .unwrap();
    }
    // Every intent past the budget is answered at once, by name, with plain words; none of them is kept.
    let mut slowed = 0;
    while slowed < sent - fits {
        let Ok(Some(Ok(Message::Binary(b)))) =
            tokio::time::timeout(Duration::from_secs(5), f.next()).await
        else {
            panic!("{slowed} of {} refused", sent - fits);
        };
        let Value::Map(m) = decode(&b).unwrap().value else {
            continue;
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            continue;
        };
        assert_eq!(
            a.get(&4),
            Some(&Value::Text(Name::new(world_link::SLOW_DOWN).unwrap()))
        );
        assert!(matches!(a.get(&8), Some(Value::Bytes(w)) if w.starts_with(b"Too many")));
        slowed += 1;
    }
    assert_eq!(gw.link.unanswered(), fits);
    // Another agent's intent is taken while the flooder is held.
    let mut h = connect(&url, honest.reveal()).await;
    h.send(Message::Binary(intent(soul(2), 1).into()))
        .await
        .unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(300), h.next())
            .await
            .is_err(),
        "the honest agent is told nothing: its intent is kept for the world"
    );
    let by = tokio::time::Instant::now() + Duration::from_secs(5);
    while gw.link.unanswered() < fits + 1 && tokio::time::Instant::now() < by {
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert_eq!(gw.link.unanswered(), fits + 1);
}

/// A sync request (R5b), `{20: n, 21: []}`.
fn sync_ask(n: u64) -> Vec<u8> {
    encode(&Value::Map(
        [(20, Value::Uint(n)), (21, Value::Array(Vec::new()))].into(),
    ))
    .unwrap()
}

/// A flood of sync requests (the bench's `sync` arm) against a world that answers none: past the agent's budget each is
/// refused at once, under its own number, `agent.slow-down`, and never sent; another agent's request still goes.
#[tokio::test]
async fn o8_a_sync_flood_past_its_budget_is_refused_by_name_and_never_sent() {
    let mut tokens = Tokens::default();
    let (flood, honest) = (issue(&mut tokens, soul(1)), issue(&mut tokens, soul(2)));
    let (gw, url) = start("sync", tokens).await;
    let mut f = connect(&url, flood.reveal()).await;
    let sent = 2000u64;
    for n in 0..sent {
        f.send(Message::Binary(sync_ask(n).into())).await.unwrap();
    }
    let mut slowed = 0;
    while slowed as usize + gw.link.syncs_waiting() < sent as usize {
        let Ok(Some(Ok(Message::Binary(b)))) =
            tokio::time::timeout(Duration::from_secs(5), f.next()).await
        else {
            panic!(
                "{slowed} refused, {} waiting, of {sent}",
                gw.link.syncs_waiting()
            );
        };
        let Value::Map(m) = decode(&b).unwrap().value else {
            panic!("not a map");
        };
        assert!(
            matches!(m.get(&20), Some(Value::Uint(_))),
            "under its own number"
        );
        assert_eq!(
            m.get(&24),
            Some(&Value::Text(Name::new(world_link::SLOW_DOWN).unwrap()))
        );
        slowed += 1;
    }
    let waiting = gw.link.syncs_waiting();
    assert!(
        slowed > 0 && waiting < 300,
        "bounded: {waiting} waiting, {slowed} refused"
    );
    assert_eq!(gw.link.syncs_slowed(), slowed);
    // Another agent's request goes to the world: it is told nothing here.
    let mut h = connect(&url, honest.reveal()).await;
    h.send(Message::Binary(sync_ask(1).into())).await.unwrap();
    assert!(
        tokio::time::timeout(Duration::from_millis(300), h.next())
            .await
            .is_err(),
        "the honest agent's request is sent to the world"
    );
    assert_eq!(gw.link.syncs_waiting(), waiting + 1);
}

/// #5195 triage: an agent whose sync requests the world never answers, its socket then replaced, is not stuck: its
/// requests waiting here are given up at once, those in the world's line keep their places until their deadline, and
/// then the new socket's request goes, itself given up by name (`sync.timed-out`) when the world never answers it.
#[tokio::test]
async fn o8_a_sync_the_world_never_answers_never_holds_the_agents_next() {
    let mut tokens = Tokens::default();
    let soul_token = issue(&mut tokens, soul(1));
    let (gw, url) = start("sync-never", tokens).await;
    let mut first = connect(&url, soul_token.reveal()).await;
    for n in 0..5 {
        first
            .send(Message::Binary(sync_ask(n).into()))
            .await
            .unwrap();
    }
    let wait_for = |want: usize| {
        let gw = gw.clone();
        async move {
            let by = tokio::time::Instant::now() + Duration::from_secs(5);
            while gw.link.syncs_waiting() != want && tokio::time::Instant::now() < by {
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            gw.link.syncs_waiting()
        }
    };
    assert_eq!(wait_for(5).await, 5, "the world answers none");
    // The same Soul signs in again: the three waiting here are given up; two stay in the world's line.
    let mut second = connect(&url, soul_token.reveal()).await;
    assert_eq!(wait_for(2).await, 2);
    second
        .send(Message::Binary(sync_ask(7).into()))
        .await
        .unwrap();
    // The two are given up at their deadline; the new request goes then, and is given up by name at its own,
    // counted from when the gateway took it (waiting included).
    let deadline = Duration::from_micros(world_link::SYNC_DEADLINE);
    let told = tokio::time::timeout(deadline * 2 + Duration::from_secs(3), async {
        loop {
            let Some(frame) = second.next().await else {
                panic!("the socket ended");
            };
            if let Ok(Message::Binary(b)) = frame
                && let Value::Map(m) = decode(&b).unwrap().value
                && m.get(&20) == Some(&Value::Uint(7))
            {
                return m.get(&24).cloned();
            }
        }
    })
    .await
    .expect("the new socket's request is answered");
    assert_eq!(
        told,
        Some(Value::Text(Name::new(world_link::SYNC_TIMED_OUT).unwrap()))
    );
    assert_eq!(gw.link.syncs_waiting(), 0);
    drop(first);
}

/// What the stand-in directory saw: by `souls-soul` header (empty for a put), the calls open now and the most open at
/// once; and each call's path, header and when it came.
#[derive(Default)]
struct Seen {
    open: BTreeMap<String, usize>,
    most: BTreeMap<String, usize>,
    calls: Vec<(String, String, tokio::time::Instant)>,
}

impl Seen {
    fn most(&self, soul: &str) -> usize {
        self.most.get(soul).copied().unwrap_or(0)
    }
}

/// A directory that takes each call, waits `slow` and answers 200: a put with an id, anything else a prayer's reply.
async fn slow_directory(slow: Duration) -> (String, Arc<Mutex<Seen>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let seen = Arc::new(Mutex::new(Seen::default()));
    let all = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let seen = all.clone();
            tokio::spawn(async move {
                let mut got = Vec::new();
                let mut buf = vec![0u8; 1 << 16];
                let head = loop {
                    let Ok(n) = s.read(&mut buf).await else {
                        break None;
                    };
                    if n == 0 {
                        break None;
                    }
                    got.extend_from_slice(&buf[..n]);
                    if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(String::from_utf8_lossy(&got[..end]).into_owned());
                    }
                };
                if let Some(head) = head {
                    let path = head.split(' ').nth(1).unwrap_or("").to_owned();
                    let soul = head
                        .lines()
                        .find_map(|l| l.strip_prefix("souls-soul: "))
                        .unwrap_or("")
                        .to_owned();
                    {
                        let mut seen = seen.lock().unwrap();
                        let open = *seen
                            .open
                            .entry(soul.clone())
                            .and_modify(|n| *n += 1)
                            .or_insert(1);
                        let most = seen.most.entry(soul.clone()).or_default();
                        *most = (*most).max(open);
                        seen.calls
                            .push((path.clone(), soul.clone(), tokio::time::Instant::now()));
                    }
                    tokio::time::sleep(slow).await;
                    let body = if path.ends_with("/put") {
                        r#"{"id":"m_1"}"#
                    } else {
                        r#"{"reply":{"n":1,"ok":true}}"#
                    };
                    let answer = format!(
                        "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                        body.len()
                    );
                    let _ = s.write_all(answer.as_bytes()).await;
                    *seen.lock().unwrap().open.entry(soul).or_default() -= 1;
                }
            });
        }
    });
    (addr, seen)
}

fn set_mailbox(gw: &Gateway, addr: String) {
    let _ = gw.mailbox.set(mailbox::Mailbox {
        addr,
        key: "k".into(),
    });
}

/// The text frames a socket is given within `wait`, each one counted by `count`.
async fn texts(ws: &mut Ws, wait: Duration, count: &mut impl FnMut(&str)) {
    while let Ok(Some(Ok(m))) = tokio::time::timeout(wait, ws.next()).await {
        if let Message::Text(t) = m {
            count(t.as_str());
        }
    }
}

/// #6585 A1 and A2: one socket's 1,000 mailbox frames, sent over a couple of seconds to a directory that answers each
/// call after 50 ms, make at most 30 calls and never more than 2 at once; every other frame is answered
/// `mailbox.busy` at once and starts nothing. Another Soul's close reaches the directory while the first floods.
#[tokio::test]
async fn a6585_a_sockets_mailbox_flood_makes_a_bounded_number_of_calls() {
    let mut tokens = Tokens::default();
    let (flood, honest) = (issue(&mut tokens, soul(1)), issue(&mut tokens, soul(2)));
    let (gw, url) = start("mailbox-flood", tokens).await;
    let (addr, seen) = slow_directory(Duration::from_millis(50)).await;
    set_mailbox(&gw, addr);
    let mut f = connect(&url, flood.reveal()).await;
    let mut h = connect(&url, honest.reveal()).await;
    let (mut busy, mut replied) = (0, 0);
    let mut count = |t: &str| match t {
        mailbox::BUSY => busy += 1,
        t if t.starts_with(r#"{"reply""#) => replied += 1,
        t => panic!("an unexpected frame: {t}"),
    };
    let sent = 1000;
    for n in 0..sent {
        f.send(Message::Text(
            format!(r#"{{"now":{{"n":{n},"text":"x"}}}}"#).into(),
        ))
        .await
        .unwrap();
        if n == sent / 2 {
            h.send(Message::Text(
                r#"{"close":{"id":"m_7","state":"done","outcome":"ok"}}"#.into(),
            ))
            .await
            .unwrap();
        }
        texts(&mut f, Duration::from_millis(2), &mut count).await;
    }
    let flood_ended = tokio::time::Instant::now();
    texts(&mut f, Duration::from_secs(1), &mut count).await;
    let seen = seen.lock().unwrap();
    let theirs = |soul: Grant| {
        seen.calls
            .iter()
            .filter(|(_, s, _)| *s == soul.to_text())
            .collect::<Vec<_>>()
    };
    let calls = theirs(soul(1)).len();
    assert_eq!(
        calls,
        mailbox::SOCKET_PER_MINUTE,
        "at most 30 calls in the minute"
    );
    let most = seen.most(&soul(1).to_text());
    assert!(most <= mailbox::SOCKET_CALLS, "{most} at once");
    assert_eq!(replied, calls, "each call's answer goes back to the socket");
    assert_eq!(busy, sent - calls, "the rest answered busy");
    assert_eq!(gw.mailbox_calls.refused(), (sent - calls) as u64);
    let line = gw.mailbox_calls.minute_line().unwrap();
    assert!(
        line.contains(&format!("{} frames refused", sent - calls)),
        "{line}"
    );
    assert_eq!(gw.mailbox_calls.minute_line(), None, "said once");
    let close = theirs(soul(2));
    assert!(
        close.len() == 1 && close[0].0 == "/v1/mailbox/close" && close[0].2 < flood_ended,
        "the other Soul's close is taken while the first floods"
    );
    println!(
        "#6585 A1: {sent} frames, {calls} calls, at most {most} at once, {busy} answered busy"
    );
}

/// #6585 A3: a page's 100 `put` frames within a second, to a directory that answers each after 300 ms, make at most
/// 2 calls at once; the others are answered `{"sent":{"refused":"busy"}}`.
#[tokio::test]
async fn a6585_a_pages_put_flood_makes_at_most_two_calls_at_once() {
    const KEY: [u8; 32] = [0x5a; 32];
    let (gw, url) = start("mailbox-puts", Tokens::default()).await;
    let _ = gw.view_key.set(ViewKey::new(KEY));
    let (addr, seen) = slow_directory(Duration::from_millis(300)).await;
    set_mailbox(&gw, addr);
    let body = format!("view.{}.{}", gatewayd::unix_now() + 60, soul(1).to_text());
    let token = format!("{body}.{}", to_hex(&ViewKey::new(KEY).mac(body.as_bytes())));
    let mut page = connect(&url, &token).await;
    let (mut busy, mut taken) = (0, 0);
    let mut count = |t: &str| match t {
        mailbox::PUT_BUSY => busy += 1,
        t if t.starts_with(r#"{"sent":{"id""#) => taken += 1,
        t if t.starts_with(r#"{"sent""#) => panic!("an unexpected answer: {t}"),
        _ => {}
    };
    let sent = 100;
    for _ in 0..sent {
        page.send(Message::Text(
            format!("put {}\nhello", soul(1).to_text()).into(),
        ))
        .await
        .unwrap();
        texts(&mut page, Duration::from_millis(10), &mut count).await;
    }
    texts(&mut page, Duration::from_secs(1), &mut count).await;
    let seen = seen.lock().unwrap();
    let most = seen.most("");
    assert!(most <= mailbox::SOCKET_CALLS, "{most} at once");
    assert_eq!(taken, seen.calls.len(), "each call answered");
    assert!(
        busy > 0 && busy + taken == sent,
        "{busy} busy, {taken} taken"
    );
    println!("#6585 A3: {sent} puts, {taken} calls, at most {most} at once, {busy} answered busy");
}
