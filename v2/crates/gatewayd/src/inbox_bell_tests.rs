// The away bell (#5864): register, notify, failure, removal and budget, against a real loopback endpoint.
use super::*;
use crate::inbox::{Item, Kind};
use crate::token::{Token, Tokens};
use replica::encode::to_hex;
use replica::ids::{Id, Scope};
use tokio::io::{AsyncReadExt, AsyncWriteExt};

const KEY: &str = "0707070707070707070707070707070707070707070707070707070707070707";

fn fixture(label: &str) -> (PathBuf, Arc<Runtime>, Arc<Gateway>, Grant) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../.local/inbox-5864")
        .join(label);
    let _ = std::fs::remove_dir_all(&path);
    std::fs::create_dir_all(&path).unwrap();
    let grant = Grant::Actor(Actor::Soul(Id::new(Scope([5; 16]), 1).unwrap()));
    let token = Token::issue(grant).unwrap();
    let mut tokens = Tokens::default();
    tokens.add(grant, token.hash());
    let gw = Gateway::new(tokens, vec![], Arc::new(|_| {}));
    let runtime = Runtime::open(path.join("inbox"), path.join("profiles")).unwrap();
    runtime.bell_options(true, Duration::ZERO);
    std::fs::write(
        &runtime.profiles,
        format!("words {} 416461\n", grant.to_text()),
    )
    .unwrap();
    runtime
        .store()
        .register(&grant.to_text(), token.hash(), now())
        .unwrap();
    (path, runtime, gw, grant)
}
fn keep(runtime: &Runtime, grant: Grant, id: &str) {
    runtime
        .store()
        .put(
            &grant.to_text(),
            Item {
                id: id.into(),
                kind: Kind::Whisper,
                speaker: Id::new(Scope([6; 16]), 1).unwrap(),
                words: Some("kept words".into()),
                said_at: now(),
                invitation: None,
            },
            now(),
        )
        .unwrap();
}
fn bell_of(runtime: &Runtime, gw: &Gateway, grant: Grant) -> Json {
    let frame = json::parse(&runtime.frame(gw, grant).unwrap()).unwrap();
    frame.get("inbox").unwrap().get("bell").unwrap().clone()
}
fn state(runtime: &Runtime, gw: &Gateway, grant: Grant) -> String {
    bell_of(runtime, gw, grant)
        .get("state")
        .and_then(Json::str)
        .unwrap_or("")
        .to_owned()
}
fn register(runtime: &Runtime, gw: &Gateway, grant: Grant, url: &str) {
    assert!(runtime.bell(
        gw,
        grant,
        &format!(r#"{{"bell":{{"url":"{url}","key":"{KEY}"}}}}"#)
    ));
}
/// A loopback endpoint answering every POST with `status`; it hands each request's (signature, body) back.
async fn endpoint(
    status: u16,
) -> (
    String,
    tokio::sync::mpsc::UnboundedReceiver<(String, String)>,
) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/bell", listener.local_addr().unwrap());
    let (tx, rx) = tokio::sync::mpsc::unbounded_channel();
    tokio::spawn(async move {
        while let Ok((mut s, _)) = listener.accept().await {
            let mut raw = Vec::new();
            let mut buf = [0u8; 4096];
            let (head, body) = loop {
                let n = s.read(&mut buf).await.unwrap();
                raw.extend_from_slice(&buf[..n]);
                let text = String::from_utf8_lossy(&raw).to_string();
                if let Some(at) = text.find("\r\n\r\n") {
                    let head = text[..at].to_ascii_lowercase();
                    let length: usize = head
                        .lines()
                        .find_map(|l| l.strip_prefix("content-length:"))
                        .map_or(0, |v| v.trim().parse().unwrap());
                    if text.len() >= at + 4 + length {
                        break (head, text[at + 4..at + 4 + length].to_owned());
                    }
                }
                if n == 0 {
                    break (String::new(), String::new());
                }
            };
            let signature = head
                .lines()
                .find_map(|l| l.strip_prefix("x-souls-bell:"))
                .unwrap_or("")
                .trim()
                .to_owned();
            let _ = tx.send((signature, body));
            let reply =
                format!("HTTP/1.1 {status} X\r\ncontent-length: 0\r\nconnection: close\r\n\r\n");
            let _ = s.write_all(reply.as_bytes()).await;
        }
    });
    (url, rx)
}
async fn rung(runtime: &Arc<Runtime>) {
    tokio::time::timeout(Duration::from_secs(30), async {
        while !runtime.ringing.lock().unwrap().is_empty() {
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("bell-ring-ended");
}

#[test]
fn signature_is_hmac_sha256_and_urls_are_checked() {
    let key: [u8; 32] = [7; 32];
    assert_eq!(
        to_hex(&bell::hmac(&key, b"souls")),
        "3821c6ba62f2daf6bc6da102fdd3be25c64b885caf0862f11390b9244a411bd2"
    );
    for ok in [
        "https://agent.example/bell",
        "https://agent.example:8443/x?y",
    ] {
        assert_eq!(bell::check_url(ok, false), Ok(()), "{ok}");
    }
    assert_eq!(bell::check_url("http://127.0.0.1:9/x", true), Ok(()));
    for (bad, why) in [
        ("http://agent.example/bell", "bell-url-not-https"),
        ("http://127.0.0.1:9/x", "bell-url-private"),
        ("https://10.0.0.2/x", "bell-url-private"),
        ("https://localhost/x", "bell-url-private"),
        ("https://[::1]/x", "bell-url-private"),
        ("https://user@agent.example/x", "bell-url-invalid"),
        ("ftp://agent.example/x", "bell-url-not-https"),
        ("https://agent.example/a b", "bell-url-invalid"),
    ] {
        assert_eq!(bell::check_url(bad, false), Err(why), "{bad}");
    }
    assert_eq!(
        bell::check_url("https://10.0.0.2/x", true),
        Err("bell-url-private"),
        "loopback means this machine only"
    );
}

#[tokio::test]
async fn register_shows_without_key_refuses_bad_urls_and_removal_clears() {
    let (path, runtime, gw, grant) = fixture("register");
    assert_eq!(
        bell_of(&runtime, &gw, grant),
        Json::Null,
        "nothing is registered by default"
    );
    runtime.bell_options(false, Duration::ZERO);
    register(&runtime, &gw, grant, "http://127.0.0.1:9/x");
    assert_eq!(
        bell_of(&runtime, &gw, grant)
            .get("refused")
            .and_then(Json::str),
        Some("bell-url-private")
    );
    assert_eq!(
        bell_of(&runtime, &gw, grant),
        Json::Null,
        "a refusal is told once"
    );
    register(&runtime, &gw, grant, "https://agent.example/bell");
    let shown = bell_of(&runtime, &gw, grant);
    assert_eq!(
        shown.get("url").and_then(Json::str),
        Some("https://agent.example/bell")
    );
    assert_eq!(shown.get("state").and_then(Json::str), Some("registered"));
    assert!(
        !shown.to_json().contains(KEY),
        "the key never leaves the gateway"
    );
    // It survives a restart.
    let reopened = Runtime::open(path.join("inbox"), path.join("profiles")).unwrap();
    assert_eq!(state(&reopened, &gw, grant), "registered");
    assert!(runtime.bell(&gw, grant, r#"{"bell":null}"#));
    assert_eq!(bell_of(&runtime, &gw, grant), Json::Null);
    let reopened = Runtime::open(path.join("inbox"), path.join("profiles")).unwrap();
    assert_eq!(
        bell_of(&reopened, &gw, grant),
        Json::Null,
        "removal is durable"
    );
    // Removed: a kept word rings nothing.
    keep(&runtime, grant, "w1");
    runtime.ring(&gw, grant);
    assert!(runtime.ringing.lock().unwrap().is_empty());
    std::fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn a_kept_word_rings_a_signed_notice_and_the_words_stay_kept() {
    let (path, runtime, gw, grant) = fixture("notify");
    let (url, mut got) = endpoint(200).await;
    register(&runtime, &gw, grant, &url);
    keep(&runtime, grant, "w1");
    runtime.ring(&gw, grant);
    let (signature, body) = tokio::time::timeout(Duration::from_secs(10), got.recv())
        .await
        .unwrap()
        .unwrap();
    let key: [u8; 32] = from_hex(KEY).unwrap().try_into().unwrap();
    assert_eq!(
        signature,
        format!("sha256={}", to_hex(&bell::hmac(&key, body.as_bytes())))
    );
    let notice = json::parse(&body).unwrap();
    assert_eq!(
        notice.get("soul").and_then(Json::str),
        Some(grant.to_text().as_str())
    );
    assert_eq!(notice.get("kept"), Some(&Json::Int(1)));
    assert!(!body.contains("kept words"), "the notice carries no words");
    rung(&runtime).await;
    assert_eq!(state(&runtime, &gw, grant), "ok");
    assert_eq!(
        runtime.store().kept(&grant.to_text()),
        1,
        "words stay until read"
    );
    std::fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn an_unreachable_or_refusing_endpoint_is_a_plain_result_and_words_wait() {
    let (path, runtime, gw, grant) = fixture("failure");
    let (url, mut got) = endpoint(404).await;
    register(&runtime, &gw, grant, &url);
    keep(&runtime, grant, "w1");
    runtime.ring(&gw, grant);
    rung(&runtime).await;
    assert_eq!(state(&runtime, &gw, grant), "refused 404");
    assert!(
        got.try_recv().is_ok() && got.try_recv().is_err(),
        "a refusal is not retried"
    );
    // Nothing listens: three attempts, then a plain reason. The words wait.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}/bell", closed.local_addr().unwrap());
    drop(closed);
    register(&runtime, &gw, grant, &dead);
    let started = std::time::Instant::now();
    keep(&runtime, grant, "w2");
    runtime.ring(&gw, grant);
    rung(&runtime).await;
    assert_eq!(state(&runtime, &gw, grant), "unreachable");
    assert!(
        started.elapsed() >= Duration::from_secs(10),
        "bounded retries with backoff"
    );
    assert_eq!(runtime.store().kept(&grant.to_text()), 2);
    std::fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn notices_never_exceed_the_wake_budget() {
    let (path, runtime, gw, grant) = fixture("budget");
    let (url, mut got) = endpoint(200).await;
    register(&runtime, &gw, grant, &url);
    for n in 0..bell::HOUR + 2 {
        keep(&runtime, grant, &format!("w{n}"));
        runtime.ring(&gw, grant);
        rung(&runtime).await;
    }
    let mut count = 0;
    while got.try_recv().is_ok() {
        count += 1;
    }
    assert_eq!(count, bell::HOUR, "four an hour");
    assert_eq!(state(&runtime, &gw, grant), "wake-budget-exhausted");
    let sent = bell_of(&runtime, &gw, grant).get("sent").unwrap().clone();
    assert_eq!(sent.get("hour"), Some(&Json::Int(bell::HOUR as i128)));
    // Registering again does not buy more notices.
    register(&runtime, &gw, grant, &url);
    keep(&runtime, grant, "again");
    runtime.ring(&gw, grant);
    rung(&runtime).await;
    assert!(got.try_recv().is_err());
    assert_eq!(state(&runtime, &gw, grant), "wake-budget-exhausted");
    std::fs::remove_dir_all(path).unwrap();
}
