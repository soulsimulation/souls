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
/// The gateway's direct answer to a registration: `{"bell": view}` or `{"refused": reason}`.
fn register(runtime: &Runtime, gw: &Gateway, grant: Grant, url: &str) -> Json {
    let answer = runtime
        .bell(
            gw,
            grant,
            &format!(r#"{{"bell":{{"url":"{url}","key":"{KEY}"}}}}"#),
        )
        .expect("a bell message is answered");
    json::parse(&answer)
        .unwrap()
        .get("bellAnswer")
        .unwrap()
        .clone()
}
fn off(runtime: &Runtime, gw: &Gateway, grant: Grant) -> Json {
    let answer = runtime.bell(gw, grant, r#"{"bell":null}"#).unwrap();
    json::parse(&answer)
        .unwrap()
        .get("bellAnswer")
        .unwrap()
        .clone()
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
    let refused = register(&runtime, &gw, grant, "http://127.0.0.1:9/x");
    assert_eq!(
        refused.get("refused").and_then(Json::str),
        Some("bell-url-private"),
        "a refusal is answered at once with its reason"
    );
    assert_eq!(bell_of(&runtime, &gw, grant), Json::Null);
    assert_eq!(
        runtime.bell(&gw, grant, r#"{"inboxAck":{"ids":[]}}"#),
        None,
        "other messages are not the bell's"
    );
    let answered = register(&runtime, &gw, grant, "https://agent.example/bell");
    assert_eq!(
        answered
            .get("bell")
            .and_then(|b| b.get("state"))
            .and_then(Json::str),
        Some("registered")
    );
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
    // It survives a restart: the next gateway opens what this one wrote once its writer is done. #7147: a folder is
    // never opened by two runtimes at once, so the restart opens a copy.
    let copy = runtime.settled_copy(&path.join("inbox"), &path.join("restarted"));
    let reopened = Runtime::open(copy, path.join("profiles")).unwrap();
    assert_eq!(state(&reopened, &gw, grant), "registered");
    reopened.settled();
    drop(reopened);
    assert_eq!(off(&runtime, &gw, grant).get("bell"), Some(&Json::Null));
    assert_eq!(bell_of(&runtime, &gw, grant), Json::Null);
    let copy = runtime.settled_copy(&path.join("inbox"), &path.join("restarted-again"));
    let reopened = Runtime::open(copy, path.join("profiles")).unwrap();
    assert_eq!(
        bell_of(&reopened, &gw, grant),
        Json::Null,
        "removal is durable"
    );
    reopened.settled();
    drop(reopened);
    // Removed: a kept word rings nothing.
    keep(&runtime, grant, "w1");
    runtime.ring(&gw, grant);
    assert!(runtime.ringing.lock().unwrap().is_empty());
    runtime.settled();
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
    runtime.settled();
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
    // An overloaded agent (503) is tried exactly three times, then the plain reason. The words wait.
    let (busy, mut tries) = endpoint(503).await;
    register(&runtime, &gw, grant, &busy);
    keep(&runtime, grant, "w2");
    runtime.ring(&gw, grant);
    rung(&runtime).await;
    assert_eq!(state(&runtime, &gw, grant), "refused 503");
    let mut attempts = 0;
    while tries.try_recv().is_ok() {
        attempts += 1;
    }
    assert_eq!(attempts, bell::ATTEMPTS, "bounded retries");
    // Nothing listens: the same bounded attempts, then a plain reason.
    let closed = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let dead = format!("http://{}/bell", closed.local_addr().unwrap());
    drop(closed);
    register(&runtime, &gw, grant, &dead);
    keep(&runtime, grant, "w3");
    runtime.ring(&gw, grant);
    rung(&runtime).await;
    assert_eq!(state(&runtime, &gw, grant), "unreachable");
    assert_eq!(runtime.store().kept(&grant.to_text()), 3);
    runtime.settled();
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
    runtime.settled();
    std::fs::remove_dir_all(path).unwrap();
}

#[tokio::test]
async fn off_then_on_keeps_the_spent_budget() {
    let (path, runtime, gw, grant) = fixture("off-on");
    let (url, mut got) = endpoint(200).await;
    register(&runtime, &gw, grant, &url);
    for n in 0..bell::HOUR {
        keep(&runtime, grant, &format!("w{n}"));
        runtime.ring(&gw, grant);
        rung(&runtime).await;
    }
    off(&runtime, &gw, grant);
    // Off, then on again, also across a restart: the four notices this hour still count.
    let copy = runtime.settled_copy(&path.join("inbox"), &path.join("restarted"));
    let reopened = Runtime::open(copy, path.join("profiles")).unwrap();
    reopened.bell_options(true, Duration::ZERO);
    let answered = register(&reopened, &gw, grant, &url);
    assert_eq!(
        answered
            .get("bell")
            .and_then(|b| b.get("sent"))
            .and_then(|s| s.get("hour")),
        Some(&Json::Int(bell::HOUR as i128))
    );
    keep(&reopened, grant, "after");
    reopened.ring(&gw, grant);
    rung(&reopened).await;
    let mut count = 0;
    while got.try_recv().is_ok() {
        count += 1;
    }
    assert_eq!(count, bell::HOUR, "off then on buys no more notices");
    assert_eq!(state(&reopened, &gw, grant), "wake-budget-exhausted");
    runtime.settled();
    reopened.settled();
    std::fs::remove_dir_all(path).unwrap();
}

#[test]
fn only_public_addresses_are_rung_however_they_are_written() {
    use std::net::IpAddr;
    for ip in [
        "127.0.0.1",
        "127.255.0.9",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.1.1",
        "169.254.169.254",
        "100.64.0.1",      // scrub-guard: allow: special-use range under test
        "100.127.255.255", // scrub-guard: allow: special-use range under test
        "0.0.0.0",
        "224.0.0.1",
        "255.255.255.255",
        "192.0.0.8",  // scrub-guard: allow: special-use range under test
        "198.18.0.1", // scrub-guard: allow: special-use range under test
        "::1",
        "::",
        "::ffff:127.0.0.1",
        "::ffff:10.0.0.1",
        "::ffff:169.254.169.254",
        "::127.0.0.1",
        "64:ff9b::7f00:1",
        "fc00::1",
        "fd12::1",
        "fe80::1",
        "ff02::1",
        "2001:db8::1",
    ] {
        assert!(
            !bell::public(ip.parse::<IpAddr>().unwrap()),
            "{ip} is not public"
        );
    }
    for ip in [
        "100.128.0.1", // scrub-guard: allow: first address past 100.64/10
        "1.1.1.1",
        "2606:4700::1111",
        "::ffff:8.8.8.8",
    ] {
        assert!(
            bell::public(ip.parse::<IpAddr>().unwrap()),
            "{ip} is public"
        );
    }
    for url in [
        "https://[::ffff:127.0.0.1]/x",
        "https://[::ffff:169.254.169.254]/x",
        "https://100.64.0.1/x", // scrub-guard: allow: special-use range under test
        "https://localhost./x",
        "https://LOCALHOST/x",
        "https://169.254.169.254/x",
    ] {
        assert_eq!(
            bell::check_url(url, false),
            Err("bell-url-private"),
            "{url}"
        );
    }
}

#[test]
fn the_resolver_refuses_names_that_reach_a_non_public_address() {
    // 127.1 and 2130706433 are names to the URL check; the resolver sees 127.0.0.1 and refuses before connecting.
    for url in [
        "https://127.1/x",
        "https://2130706433/x",
        "http://127.0.0.1:9/x",
    ] {
        assert_eq!(
            bell::post(url, "{}", "sha256=0", false),
            "address-not-public",
            "{url}"
        );
    }
    // Under --bell-loopback, loopback alone is allowed (nothing listens on port 9: unreachable, not refused).
    assert_eq!(
        bell::post("http://127.0.0.1:9/x", "{}", "sha256=0", true),
        "unreachable"
    );
    assert_eq!(
        bell::post("https://10.0.0.1/x", "{}", "sha256=0", true),
        "address-not-public"
    );
}
