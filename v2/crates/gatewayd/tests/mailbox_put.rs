//! #7156: an owner's words written on the page reach the Soul's agent at once. A page's view socket puts a message
//! (`put <grant>\n<words>`); once the directory took it, the gateway reads the open messages again then, not at its
//! next [`mailbox::POLL`], so the agent's socket is given it within milliseconds. In-process gateway, a stand-in world
//! that answers nothing, a stand-in directory that holds the one message put.
//!
//! And the open messages are read only while an agent's socket is signed in here: with none, nobody is given what a
//! read finds, so a gateway with no agent reads nothing (production ran 17 gateways, most with no agent, each reading
//! every second). An agent signing in is read for at once.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use futures_util::{SinkExt, StreamExt};
use gatewayd::token::{Grant, Token, Tokens, ViewKey};
use gatewayd::{Gateway, Log, mailbox, socket, world_link};
use replica::effects::Actor;
use replica::encode::{Name, Value, encode, to_hex};
use replica::ids::{Id, Scope};
use replica::intents::{Hello, PROTOCOL};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpStream, UnixListener};
use tokio::time::Instant;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BUILD: [u8; 2] = [0x12, 0x20];
const KEY: [u8; 32] = [0x5a; 32];

fn soul(n: u64) -> Grant {
    Grant::Actor(Actor::Soul(Id::new(Scope([2; 16]), n).unwrap()))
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

async fn start(tokens: Tokens, name: &str) -> (Arc<Gateway>, String) {
    let path = std::env::temp_dir().join(format!("gw-{name}-{}.sock", std::process::id()));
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

/// Connects, exchanges first frames and signs in with `token`; the socket after the sign-in's outcome.
async fn connect(url: &str, token: &str) -> Ws {
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = Hello {
        protocol: PROTOCOL,
        build: BUILD.to_vec(),
        refused: None,
        other: None,
    };
    ws.send(Message::Binary(hello.to_bytes().unwrap().into()))
        .await
        .unwrap();
    let sign_in = std::collections::BTreeMap::from([(1, Value::Text(Name::new(token).unwrap()))]);
    ws.send(Message::Binary(
        encode(&Value::Map(sign_in)).unwrap().into(),
    ))
    .await
    .unwrap();
    for _ in 0..2 {
        assert!(matches!(ws.next().await, Some(Ok(Message::Binary(_)))));
    }
    ws
}

/// What the stand-in directory holds and saw: the message put (none until a put), and when each open read came.
#[derive(Default)]
struct Held {
    put: Option<String>,
    reads: Vec<Instant>,
}

/// A directory that takes a put (`{"id":"m_1"}`) and then answers each open read with that message for `grant`.
async fn directory(grant: Grant) -> (String, Arc<Mutex<Held>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap().to_string();
    let held = Arc::new(Mutex::new(Held::default()));
    let all = held.clone();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let held = all.clone();
            tokio::spawn(async move {
                let mut got = Vec::new();
                let mut buf = vec![0u8; 1 << 16];
                let head = loop {
                    match s.read(&mut buf).await {
                        Ok(n) if n > 0 => got.extend_from_slice(&buf[..n]),
                        _ => break None,
                    }
                    if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                        break Some(String::from_utf8_lossy(&got[..end]).into_owned());
                    }
                };
                let Some(head) = head else { return };
                let path = head.split(' ').nth(1).unwrap_or("").to_owned();
                let body = {
                    let mut held = held.lock().unwrap();
                    if path.ends_with("/put") {
                        held.put = Some("m_1".into());
                        r#"{"id":"m_1"}"#.to_owned()
                    } else {
                        held.reads.push(Instant::now());
                        match &held.put {
                            Some(id) => {
                                format!(
                                    r#"{} {id} {{"mail":{{"id":"{id}","text":"walk to the library","at":1}}}}"#,
                                    grant.to_text()
                                ) + "\n"
                            }
                            None => String::new(),
                        }
                    }
                };
                let answer = format!(
                    "HTTP/1.1 200 OK\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(answer.as_bytes()).await;
            });
        }
    });
    (addr, held)
}

/// The first text frame `ws` is given within `wait` that `want` takes, and when it came.
async fn first_text(
    ws: &mut Ws,
    wait: Duration,
    want: impl Fn(&str) -> bool,
) -> Option<(String, Instant)> {
    let until = Instant::now() + wait;
    while let Ok(Some(Ok(m))) = tokio::time::timeout_at(until, ws.next()).await {
        if let Message::Text(t) = m
            && want(t.as_str())
        {
            return Some((t.as_str().to_owned(), Instant::now()));
        }
    }
    None
}

#[tokio::test]
async fn a7156_a_pages_message_reaches_the_agent_without_waiting_for_the_next_read() {
    let mut tokens = Tokens::default();
    let agent = Token::issue(soul(1)).unwrap();
    tokens.add(soul(1), agent.hash());
    let (gw, url) = start(tokens, "7156-put").await;
    let _ = gw.view_key.set(ViewKey::new(KEY));
    let (addr, held) = directory(soul(1)).await;
    let _ = gw.mailbox.set(mailbox::Mailbox {
        addr,
        key: "k".into(),
    });
    tokio::spawn(mailbox::run(gw.clone()));
    let mut ws = connect(&url, agent.reveal()).await;
    let body = format!("view.{}.{}", gatewayd::unix_now() + 60, soul(1).to_text());
    let view = format!("{body}.{}", to_hex(&ViewKey::new(KEY).mac(body.as_bytes())));
    let mut page = connect(&url, &view).await;

    // Just after a read, the next one is a whole POLL away.
    let seen = |held: &Arc<Mutex<Held>>| held.lock().unwrap().reads.len();
    let reads = seen(&held);
    while seen(&held) == reads {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    page.send(Message::Text(
        format!("put {}\nwalk to the library", soul(1).to_text()).into(),
    ))
    .await
    .unwrap();
    let (answer, put_at) = first_text(&mut page, Duration::from_secs(5), |t| {
        t.starts_with(r#"{"sent""#)
    })
    .await
    .expect("the put is answered");
    assert_eq!(answer, r#"{"sent":{"id":"m_1"}}"#);
    let (mail, at) = first_text(&mut ws, mailbox::POLL * 3, |t| t.starts_with(r#"{"mail""#))
        .await
        .expect("the agent is given the message");
    assert!(mail.contains(r#""id":"m_1""#), "{mail}");
    let waited = at.saturating_duration_since(put_at);
    assert!(
        waited < mailbox::POLL / 2,
        "given {waited:?} after the put was taken: the gateway waited for its next read ({:?})",
        mailbox::POLL
    );
    println!(
        "#7156: the agent was given the page's message {waited:?} after the directory took it"
    );
}

#[tokio::test]
async fn the_open_messages_are_read_only_while_an_agent_is_signed_in() {
    let mut tokens = Tokens::default();
    let agent = Token::issue(soul(2)).unwrap();
    tokens.add(soul(2), agent.hash());
    let (gw, url) = start(tokens, "mailbox-poll").await;
    let (addr, held) = directory(soul(2)).await;
    let _ = gw.mailbox.set(mailbox::Mailbox {
        addr,
        key: "k".into(),
    });
    tokio::spawn(mailbox::run(gw.clone()));
    let seen = |held: &Arc<Mutex<Held>>| held.lock().unwrap().reads.len();

    // No agent signed in: two whole POLLs pass with no read.
    tokio::time::sleep(mailbox::POLL * 2 + Duration::from_millis(200)).await;
    assert_eq!(
        seen(&held),
        0,
        "the gateway read the open messages with no agent signed in to give them to"
    );

    // An agent signs in: it is read for at once, not at the next POLL, and then every POLL.
    let signed_in = Instant::now();
    let ws = connect(&url, agent.reveal()).await;
    while seen(&held) == 0 && signed_in.elapsed() < mailbox::POLL * 3 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let first = held.lock().unwrap().reads.first().copied();
    let waited = first.map(|at| at.saturating_duration_since(signed_in));
    assert!(
        waited.is_some_and(|w| w < mailbox::POLL / 2),
        "the first read came {waited:?} after the agent signed in"
    );
    tokio::time::sleep(mailbox::POLL * 2 + Duration::from_millis(200)).await;
    assert!(seen(&held) >= 3, "reads every POLL while the agent is here");

    // The agent goes: the reads stop (at most the one already under way finishes).
    drop(ws);
    let gone = Instant::now();
    while gw.agents_signed_in() && gone.elapsed() < Duration::from_secs(5) {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    assert!(!gw.agents_signed_in(), "the agent's socket was let go");
    let after = seen(&held);
    tokio::time::sleep(mailbox::POLL * 2 + Duration::from_millis(200)).await;
    assert!(
        seen(&held) <= after + 1,
        "{} reads after the last agent went",
        seen(&held) - after
    );
}
