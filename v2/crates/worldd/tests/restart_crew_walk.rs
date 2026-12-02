//! #5665: a crew's front leads its loaded walk when the world is killed and started again. The started world sets the
//! load down; the gateway still holds the front's walk, unanswered, and sends it again. On a served world, with Souls'
//! ordinary intents through a real gateway: what the old walk is answered, whether its next step works, where the load
//! and the bodies are at rest, and every move the world made. The crew tests check what #5665 asks; the ordinary
//! walk's tests check what main does today.
//!
//! On main at 462ae77de (one run on the test farm): the two "after" tests reproduced #5665's fault (the old walk
//! answered `done`, the front walking on without its load) and failed on checks A, B, C and F; the two "before" tests
//! failed only on check B, the answer's words. The fix: the crew's node says the world set its load down
//! (`sim::activity::carry::F_SET_DOWN`), and a walk that still names the crew is refused with it.
//!
//! Ignored by default but one (CI runs the checkpoint "after" test): each takes a minute or more and makes a new
//! folder of its own under `$RESTART_OUT` (else under the build's temporary folder), which it keeps. A
//! restart is the thing tested, never a fix.
//!
//! The world listens only once its first tick is done, and that tick begins the set-down, so nothing sent over its
//! socket reaches it before the set-down has begun. "Before" here is before the load is at rest
//! (`souls:carry-track`, `souls:released`); the order is read from the log's ticks, never taken from a wait.

// A real process and a real gateway on the real clock: the waits are real time.
#![allow(clippy::disallowed_methods)]

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use gatewayd::receipts::Receipts;
use gatewayd::token::{Grant, Token, Tokens};
use gatewayd::{Gateway, Log, resume, socket, world_link};
use replica::effects::{Actor, Body, Change, Effect, Event, Part, read_id};
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Hello, Intent, PROTOCOL, Target};
use replica::pose::Vec3;
use replica::rules::json;
use replica::world_model::{plain, show};
use sim::activity::carry::Load;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use worldd::answers;

mod world_child;
use world_child::SpawnWorld;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BUILD: [u8; 4] = [0x12, 0x20, 0xc4, 0x01];
const M: i64 = 1_000_000;
const CARRY: &str = "mars:carry_activity";
/// How near its point a body sent there comes to rest, and the most one that was not sent anywhere is off, µm.
const NEAR: i64 = 300_000;
/// How far the crew is sent, µm, and the least of it left at the kill for the run to count.
const FAR: i64 = 25 * M;
const LEFT: i64 = 10 * M;
/// How long an old walk's answer is waited for, s.
const WAIT_S: u64 = 75;
/// How long after the restarted world listens a late gateway reaches it, for an ordinary walk, s.
const LINK_S: u64 = 3;

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

fn point(p: Vec3) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, Value::Array(vec![int(p.x), int(0), int(p.z)]))])
}

fn text(v: Option<&Value>) -> String {
    match v {
        Some(Value::Text(t)) => t.as_str().to_owned(),
        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        _ => String::new(),
    }
}

// --- The world ------------------------------------------------------------------------------------------------------

/// A running `worldd serve`, its output lines on a channel. Its drop kills this child, by its own handle.
struct Served {
    child: Child,
    lines: Receiver<String>,
}

impl Served {
    fn line(&self, prefix: &str, secs: u64) -> String {
        let end = Instant::now() + Duration::from_secs(secs);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) if l.starts_with(prefix) => return l,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        panic!("no line {prefix:?}");
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve(dir: &Path, socket: &Path, every: Option<&str>) -> Served {
    let mut c = Command::new(env!("CARGO_BIN_EXE_worldd"));
    c.args(["serve", "--dir"]).arg(dir);
    c.arg("--socket").arg(socket);
    c.args(["--machine", "test-machine"]);
    if let Some(n) = every {
        c.args(["--checkpoint-every", n]);
    }
    let mut child = c
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_world()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let out = child.stdout.take().expect("stdout");
    let err = child.stderr.take().expect("stderr");
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    Served { child, lines }
}

/// N2's test world with the construction kinds (the carry among them) and the body, seeded in the new folder `d` with
/// `souls` Souls: its facts, its folder and the Souls.
fn seed(d: &Path, souls: u64) -> (String, PathBuf, Vec<Id>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir(&entries).unwrap();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let p = f.unwrap().path();
        std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let facts = testworld::generate(1, 0).unwrap().text;
    std::fs::write(d.join("facts.json"), &facts).unwrap();
    let dir = d.join("w");
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(d.join("facts.json"))
        .arg("--dir")
        .arg(&dir)
        .args(["--souls", &souls.to_string()])
        .args(["--at", "0,-18", "--entries"])
        .arg(&entries)
        .output()
        .expect("seed runs");
    assert!(
        out.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let meta = json::parse(&std::fs::read_to_string(dir.join("world.json")).unwrap()).unwrap();
    let scope: [u8; 16] = from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let souls = (1..=souls)
        .map(|c| Id::new(Scope(scope), c).unwrap())
        .collect();
    (facts, dir, souls)
}

/// The checkpoints on the disk, by name.
fn checkpoints(dir: &Path) -> BTreeSet<String> {
    std::fs::read_dir(dir.join("checkpoints"))
        .map(|d| {
            d.map(|f| f.unwrap().file_name().into_string().unwrap())
                .filter(|n| n.starts_with("ckpt-"))
                .collect()
        })
        .unwrap_or_default()
}

// --- What the world holds and wrote ------------------------------------------------------------------------------------

/// Every part of the log with its tick, in order, those with no effects too (never `logged()`, #5620). A record that
/// is neither an input nor a part is an error. A torn end is a record being written: it is read again, for 2 s.
fn parts(dir: &Path) -> Vec<(u64, Part)> {
    let end = Instant::now() + Duration::from_secs(2);
    loop {
        let found = sim::log::recover(&std::fs::read(dir.join("log")).unwrap()).unwrap();
        if found.torn.is_some() && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        let mut tick = 0;
        return found
            .records
            .iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| {
                let p = Part::read(r).unwrap();
                if let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) {
                    tick = *t;
                }
                (tick, p)
            })
            .collect();
    }
}

/// The entries after tick `from`, with their ticks, their numbers following on.
fn entries(dir: &Path, from: u64) -> Vec<(u64, Effect)> {
    let all: Vec<(u64, Effect)> = parts(dir)
        .into_iter()
        .flat_map(|(t, p)| p.effects.into_iter().map(move |e| (t, e)))
        .collect();
    let number = |e: &(u64, Effect)| e.1.envelope.sequence;
    assert!(
        all.windows(2).all(|w| number(&w[1]) == number(&w[0]) + 1),
        "NO RESULT: an entry of the log is missing"
    );
    all.into_iter().filter(|(t, _)| *t > from).collect()
}

/// The ticks after `from` of the entries whose event is named `name` and has `is` of it.
fn ticks_of(dir: &Path, from: u64, name: &str, is: impl Fn(&Event) -> bool) -> Vec<u64> {
    let mut out = Vec::new();
    for (t, e) in entries(dir, from) {
        for ev in e.events.iter().flatten() {
            if ev.name.as_str() == name && is(ev) {
                out.push(t);
            }
        }
    }
    out
}

/// Where `body` last stood by every body row of the log (#5612's reader).
fn last_row(dir: &Path, body: Id) -> Vec3 {
    let mut at = None;
    for (_, p) in parts(dir) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    at = Some(pose.position);
                }
            }
        }
    }
    at.expect("a body row")
}

/// What the world said of a body, and whether it moved it.
#[derive(Debug, PartialEq)]
struct Said {
    name: String,
    body: Id,
    moves: bool,
    fields: BTreeMap<u64, Value>,
}

/// Every entry of the world's own about one of `bodies` (#5612's reader). The body moved is field 3 of a step aside
/// (its field 1 is the walker it was done for) and field 1 of a walk-out or a restart. A make-way (field 3) and a
/// shoulder turn (field 1) move nobody. A move's entry that is on another body, or names none, is an error.
fn world_said<'a>(
    effects: impl Iterator<Item = &'a Effect>,
    bodies: &[Id],
) -> Result<Vec<Said>, String> {
    let mut out = Vec::new();
    for e in effects {
        for ev in e.events.iter().flatten() {
            let name = ev.name.as_str();
            let (field, moves) = match name {
                "souls:step-aside" => (3, true),
                "souls:walk-out" | "souls:walked-out" | "souls:restarted" => (1, true),
                "souls:make-way" => (3, false),
                "souls:shoulder-turn" => (1, false),
                _ => continue,
            };
            let Some(body) = ev.fields.get(&field).and_then(|v| read_id(v).ok()) else {
                return Err(format!("{name} names no body: {:?}", ev.fields));
            };
            let on = e.envelope.node;
            if moves && body != on {
                return Err(format!("{name} of {} is on {}", show(body), show(on)));
            }
            if bodies.contains(&body) {
                out.push(Said {
                    name: name.to_owned(),
                    body,
                    moves,
                    fields: ev.fields.clone(),
                });
            }
        }
    }
    Ok(out)
}

/// A node as the running world holds it: where it is in its parent's frame, its parent, and whether it moves.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Held {
    at: Vec3,
    within: Id,
    moves: bool,
}

/// Each of `ids` as the running world holds it, by a whole sync over its socket (#5612's reader).
fn live(socket: &Path, ids: &[Id]) -> BTreeMap<Id, Held> {
    use replica::sync::{self, Copy, wire};
    let mut s = UnixStream::connect(socket).expect("the world's socket");
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut ask = |m: BTreeMap<u64, Value>| -> BTreeMap<u64, Value> {
        let bytes = encode(&Value::Map(m)).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        loop {
            let mut len = [0u8; 4];
            s.read_exact(&mut len).unwrap();
            let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut out).unwrap();
            if let Value::Map(m) = decode(&out).unwrap().value
                && m.contains_key(&wire::ASK)
            {
                return m;
            }
        }
    };
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]));
    let (known, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut copy = Copy::default();
    let mut d = copy.compare(&known, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            copy.finish(d).expect("the sync finishes");
            break;
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]));
        copy.take(&mut d, &asked, sync::read_records(&a).expect("records"))
            .expect("taken");
    }
    let mut out = BTreeMap::new();
    for h in copy.reach().expect("reached") {
        let Some(Value::Map(m)) = copy
            .record(&h)
            .and_then(|b| decode(b).ok())
            .map(|d| d.value)
        else {
            continue;
        };
        let Some(id) = m
            .get(&1)
            .and_then(|v| read_id(v).ok())
            .filter(|i| ids.contains(i))
        else {
            continue;
        };
        if let Some(p) = m
            .get(&7)
            .and_then(|v| replica::pose::Pose::from_value(v).ok())
        {
            let held = Held {
                at: p.position,
                within: p.frame.node,
                moves: false,
            };
            out.insert(id, held);
        }
        if let Some(h) = m
            .get(&8)
            .and_then(|v| replica::pose::HandOff::from_value(v).ok())
        {
            let held = Held {
                at: h.pose.position,
                within: h.pose.frame.node,
                moves: h.linear != Vec3::ZERO,
            };
            out.insert(id, held);
        }
    }
    out
}

/// `id` at rest: two live syncs 0.6 s apart are the same and neither moving, and `also` holds of where it is (a body's
/// last row says the same; a load is on the ground). `None` after `secs` seconds without that.
fn still(socket: &Path, id: Id, secs: u64, also: impl Fn(Held) -> bool) -> Option<Held> {
    let end = Instant::now() + Duration::from_secs(secs);
    let mut last = None;
    while Instant::now() < end {
        let seen = live(socket, &[id]).get(&id).copied();
        let good = seen.filter(|h| !h.moves && also(*h));
        if good.is_some() && good == last {
            return good;
        }
        last = good;
        std::thread::sleep(Duration::from_millis(600));
    }
    None
}

fn rest(dir: &Path, socket: &Path, body: Id) -> Vec3 {
    still(socket, body, 30, |h| h.at == last_row(dir, body))
        .expect("NO RESULT: the body at rest, both readers the same")
        .at
}

/// The first id `find` picks from the log's changes, within 20 s.
fn in_log(dir: &Path, find: impl Fn(&Change) -> Option<Id>) -> Id {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let all = entries(dir, 0);
        let found = all
            .iter()
            .filter_map(|(_, e)| match &e.body {
                Body::Changes(cs) => Some(cs),
                _ => None,
            })
            .flatten()
            .find_map(|c| find(&c.change));
        if let Some(id) = found {
            return id;
        }
        assert!(Instant::now() < end, "not in the log");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn body_of(dir: &Path, soul: Id) -> Id {
    in_log(dir, |c| match c {
        Change::Link { ty, ends, .. } if ty.as_str() == "souls:body-of" && ends.contains(&soul) => {
            ends.iter().copied().find(|e| *e != soul)
        }
        _ => None,
    })
}

// --- The Souls ---------------------------------------------------------------------------------------------------------

/// What a Soul's client was sent for an intent: 1 a receipt (`done`), 2 a refusal (its reason and its words), 3
/// progress.
#[derive(Clone, Debug)]
struct Got {
    at: Instant,
    seq: u64,
    kind: u64,
    reason: String,
    words: String,
}

/// One Soul on its own connection through the gateway, and all it was sent.
struct Soul {
    ws: Ws,
    id: Id,
    /// What the world's answer rows know this Soul by: its intents' actor, encoded.
    key: Vec<u8>,
    lineage: Scope,
    sequence: u64,
    got: Vec<Got>,
}

async fn frame(ws: &mut Ws, within: Duration) -> Option<Value> {
    let end = tokio::time::Instant::now() + within;
    loop {
        match tokio::time::timeout_at(end, ws.next()).await {
            Err(_) => return None,
            Ok(m) => {
                if let Message::Binary(b) = m.expect("the socket is open").expect("a message") {
                    return Some(decode(&b).unwrap().value);
                }
            }
        }
    }
}

/// A connection signed in with `token`, and what the gateway said of it.
async fn sign_in(url: &str, token: &str) -> (Ws, String) {
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = Hello {
        protocol: PROTOCOL,
        build: BUILD.to_vec(),
        refused: None,
        other: None,
    };
    let put = |v: Vec<u8>| Message::Binary(v.into());
    ws.send(put(hello.to_bytes().unwrap())).await.unwrap();
    let within = Duration::from_secs(60);
    frame(&mut ws, within).await.expect("the gateway's hello");
    let m = BTreeMap::from([(1, Value::Text(Name::new(token).unwrap()))]);
    ws.send(put(encode(&Value::Map(m)).unwrap())).await.unwrap();
    let Some(Value::Map(o)) = frame(&mut ws, within).await else {
        panic!("an outcome")
    };
    let said = match o.get(&4) {
        Some(Value::Text(t)) => t.as_str().to_owned(),
        _ => format!("{o:?}"),
    };
    (ws, said)
}

impl Soul {
    async fn connect(url: &str, id: Id, lineage: Scope, token: &Token) -> Soul {
        let (ws, said) = sign_in(url, token.reveal()).await;
        assert_eq!(said, resume::STARTED);
        Soul {
            ws,
            id,
            key: Vec::new(),
            lineage,
            sequence: 0,
            got: Vec::new(),
        }
    }

    /// Sends an ordinary intent: its sequence.
    async fn send(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) -> u64 {
        self.sequence += 1;
        let i = Intent {
            actor: Actor::Soul(self.id),
            verb: Name::new(verb).unwrap(),
            target: Some(Target::Node(target)),
            parameters,
            sequence: self.sequence,
            basis: Version {
                lineage: self.lineage,
                zone: Id::new(self.lineage, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let value = i.to_value();
        if let Value::Map(m) = &value {
            self.key = encode(&m[&1]).unwrap();
        }
        let bytes = encode(&value).unwrap();
        self.ws.send(Message::Binary(bytes.into())).await.unwrap();
        self.sequence
    }

    /// Reads one frame, if one comes within `within`, and keeps it when it answers one of this Soul's intents.
    async fn read(&mut self, within: Duration) {
        let Some(Value::Map(f)) = frame(&mut self.ws, within).await else {
            return;
        };
        let Some(Value::Map(a)) = f.get(&2) else {
            return;
        };
        if let (Some(Value::Uint(seq)), Some(Value::Uint(kind))) = (a.get(&2), a.get(&3)) {
            let (reason, words) = match kind {
                2 => (text(a.get(&4)), text(a.get(&8))),
                _ => Default::default(),
            };
            self.got.push(Got {
                at: Instant::now(),
                seq: *seq,
                kind: *kind,
                reason,
                words,
            });
        }
    }

    /// The final answers `seq` has had.
    fn finals(&self, seq: u64) -> Vec<Got> {
        let is = |g: &&Got| g.seq == seq && g.kind != 3;
        self.got.iter().filter(is).cloned().collect()
    }

    /// Reads all that comes until `seq` has a final answer, for at most `secs`: that answer.
    async fn answer(&mut self, seq: u64, secs: u64) -> Option<Got> {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            if let Some(g) = self.finals(seq).first() {
                return Some(g.clone());
            }
            let left = end.checked_duration_since(Instant::now())?;
            self.read(left).await;
        }
    }

    async fn act(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) -> Got {
        let seq = self.send(verb, target, parameters).await;
        self.answer(seq, 90).await.expect("an answer")
    }

    /// [`Soul::act`], a step of the setup.
    async fn done(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) {
        let a = self.act(verb, target, parameters).await;
        assert_eq!(a.kind, 1, "SETUP: {verb}: {a:?}");
    }

    /// Reads all that comes for `secs`.
    async fn listen(&mut self, secs: f64) {
        let end = Instant::now() + Duration::from_secs_f64(secs);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            self.read(left).await;
        }
    }
}

async fn link_up(gw: &Gateway, up: bool) {
    let end = Instant::now() + Duration::from_secs(180);
    while gw.link.up() != up {
        assert!(Instant::now() < end, "the gateway's link: up is {up}");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
}

// --- A run ---------------------------------------------------------------------------------------------------------------

/// What #5665 asks, each checked whether or not one before it failed, all said at the end.
struct Checks {
    tag: String,
    failed: Vec<String>,
}

impl Checks {
    fn check(&mut self, what: &str, ok: bool, saw: &str) {
        let said = format!("{what}: {saw}");
        println!("[{}] {} {said}", self.tag, if ok { "PASS" } else { "FAIL" });
        if !ok {
            self.failed.push(said);
        }
    }

    fn end(self) {
        let n = self.failed.len();
        assert!(
            n == 0,
            "[{}] {n} failed:\n{}",
            self.tag,
            self.failed.join("\n")
        );
    }
}

/// A served world and a real gateway in front of it, with its Souls born, each at its own spot.
struct Run {
    tag: String,
    dir: PathBuf,
    sock: PathBuf,
    every: Option<&'static str>,
    served: Served,
    gw: Arc<Gateway>,
    link: tokio::task::JoinHandle<()>,
    souls: Vec<Soul>,
    bodies: Vec<Id>,
    nodes: BTreeMap<String, Id>,
    ground: Id,
}

impl Run {
    async fn new(tag: &str, every: Option<&'static str>, n: u64) -> Run {
        // Without RESTART_OUT (CI), a new folder of this process's own in the build's temporary folder, kept.
        let out = std::env::var("RESTART_OUT")
            .map(PathBuf::from)
            .unwrap_or_else(|_| {
                let d = Path::new(env!("CARGO_TARGET_TMPDIR"))
                    .join(format!("rcw-{}", std::process::id()));
                std::fs::create_dir_all(&d).expect("a folder of this process's own");
                d
            });
        let d = out.join(tag);
        std::fs::create_dir(&d).expect("a new folder of this run's own");
        // A Unix socket's path is short, so it is in the run's folder only when that fits.
        let sock = d.join("s");
        assert!(sock.as_os_str().len() < 100, "the socket's path is short");
        let (facts, dir, ids) = seed(&d, n);
        let served = serve(&dir, &sock, every);
        served.line("listening ", 180);
        let im = import_eden::load(&facts).unwrap();
        let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
        let mut tokens = Tokens::default();
        let mut issued = Vec::new();
        for &s in &ids {
            let grant = Grant::Actor(Actor::Soul(s));
            let token = Token::issue(grant).unwrap();
            tokens.add(grant, token.hash());
            issued.push(token);
        }
        let log: Log = Arc::new(|_: &str| {});
        let gw = Gateway::with_receipts(tokens, BUILD.to_vec(), log, Receipts::off());
        let link = tokio::spawn(world_link::run(gw.clone(), sock.clone()));
        let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("ws://{}{}", tcp.local_addr().unwrap(), socket::PATH);
        tokio::spawn(axum::serve(tcp, socket::router(gw.clone())).into_future());
        link_up(&gw, true).await;
        let mut souls = Vec::new();
        for (s, t) in ids.iter().zip(&issued) {
            souls.push(Soul::connect(&url, *s, lineage, t).await);
        }
        // The body readers' known answer: at rest within NEAR of the point it was sent to, both saying the same.
        let mut bodies = Vec::new();
        for (k, s) in souls.iter_mut().enumerate() {
            let to = Vec3::new((k as i64 - 1) * 3 * M, 0, -18 * M);
            s.done("eden:walk", ground, point(to)).await;
            let body = body_of(&dir, s.id);
            let off = plan(rest(&dir, &sock, body), to);
            println!("[{tag}] body {}: known answer {off} µm off", show(body));
            assert!(off < NEAR, "SETUP: the readers' known answer");
            bodies.push(body);
        }
        Run {
            tag: tag.to_owned(),
            dir,
            sock,
            every,
            served,
            gw,
            link,
            souls,
            bodies,
            nodes: im.nodes.into_iter().collect(),
            ground,
        }
    }

    fn at(&self, k: usize) -> Vec3 {
        rest(&self.dir, &self.sock, self.bodies[k])
    }

    /// Waits, at most 5 s, for a checkpoint newer than now when this run takes them; then kills the world by its own
    /// handle. Returns the last tick logged. The restart's type must be the one stated.
    async fn kill(&mut self) -> u64 {
        let begun = checkpoints(&self.dir);
        let newer = || checkpoints(&self.dir).difference(&begun).count() > 0;
        let t0 = Instant::now();
        let parts0 = parts(&self.dir).len();
        let end = Instant::now() + Duration::from_secs(5);
        while self.every.is_some() && !newer() && Instant::now() < end {
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        println!(
            "DIAG kill: checkpoints at the start {:?}, now {:?}, after {:?}; log parts {} then {}",
            begun,
            checkpoints(&self.dir),
            t0.elapsed(),
            parts0,
            parts(&self.dir).len()
        );
        for s in &mut self.souls {
            s.listen(0.1).await;
        }
        self.served.child.kill().expect("the world is killed");
        self.served.child.wait().expect("the world has ended");
        assert_eq!(self.every.is_some(), newer(), "SETUP: the restart type");
        link_up(&self.gw, false).await;
        parts(&self.dir).last().expect("a part").0
    }

    /// Stops the gateway's link to the world, so it reaches no world until [`Run::link`].
    fn unlink(&mut self) {
        self.link.abort();
    }

    /// Starts the killed world again on its socket, and waits until it listens.
    fn start(&mut self) {
        self.served = serve(&self.dir, &self.sock, self.every);
        let said = self.served.line("worldd: started at tick ", 180);
        println!("[{}] {said}", self.tag);
        self.served.line("listening ", 180);
    }

    fn link(&mut self) {
        assert!(!self.gw.link.up(), "SETUP: the gateway has not reached it");
        self.link = tokio::spawn(world_link::run(self.gw.clone(), self.sock.clone()));
    }

    /// The first tick after `from` at which the world took the walk `seq` of Soul `k`: its answer's row, or the start
    /// of a walk of its body.
    fn taken(&self, from: u64, k: usize, seq: u64) -> Option<u64> {
        let id = self.bodies[k].to_value();
        let started = ticks_of(&self.dir, from, answers::MOVE_STARTED, |ev| {
            ev.fields.get(&1) == Some(&id)
        });
        let key = Value::Bytes(self.souls[k].key.clone());
        let answered = |p: &Part| match p.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => rows.iter().any(|r| match r {
                Value::Map(m) => m.get(&1) == Some(&key) && m.get(&2) == Some(&Value::Uint(seq)),
                _ => false,
            }),
            _ => false,
        };
        let row = parts(&self.dir)
            .into_iter()
            .find(|(t, p)| *t > from && answered(p))
            .map(|(t, _)| t);
        started.first().copied().into_iter().chain(row).min()
    }

    /// Prints the log's words after tick `from` about these bodies' moves and the carry, and gives each time the
    /// world said something of one of these bodies ([`world_said`]).
    fn log_after(&self, from: u64) -> Vec<Said> {
        let all = entries(&self.dir, from);
        for (t, e) in &all {
            for ev in e.events.iter().flatten() {
                let n = ev.name.as_str();
                if n.starts_with("souls:carry")
                    || n.starts_with("souls:activity")
                    || n == "souls:move-started"
                    || n == "souls:move-ended"
                {
                    println!("[{}] log, tick {t}: {n} {:?}", self.tag, ev.fields);
                }
            }
        }
        let said = world_said(all.iter().map(|(_, e)| e), &self.bodies);
        let said = said.unwrap_or_else(|e| panic!("NO RESULT: {e}"));
        println!("[{}] the world said of these bodies: {said:?}", self.tag);
        said
    }
}

/// The last step a refusal's words name (`try: <verb> <id>` or `next: <verb> <id>`).
fn named_step(words: &str) -> Option<(String, String)> {
    let at = ["try: ", "next: "]
        .iter()
        .filter_map(|w| words.rfind(w).map(|i| i + w.len()))
        .max()?;
    let mut step = words[at..].split_whitespace();
    let clean = |w: &str| w.trim_matches(|c: char| !c.is_alphanumeric()).to_owned();
    Some((clean(step.next()?), clean(step.next()?)))
}

/// Whether a refusal says the load was set down: in its reason or its words, outside what `activity:leave`'s offer
/// says the leave would do. Set before any run.
fn says_set_down(a: &Got) -> bool {
    let words = a
        .words
        .replace("(its load is set down where it is)", "")
        .to_lowercase();
    words.contains("set down") || a.reason.contains("set-down")
}

/// The crew's old walk reaches the started world before its load is at rest (the gateway is back at once), or after
/// (the gateway is back only once two live reads agree that the load is at rest on the ground). Only "after" can
/// reproduce the `done` fault; "before" is expected to fail on main only on check B (INFERENCE until run).
/// A crew of the run's two Souls lifts the yard's beam, and its front leads it east on a walk naming the crew, as the
/// client's `carry to` does: (the load, the crew, the walk's sequence, where the front started, its goal). Returns
/// while the walk goes on, the load in its crew's hands.
async fn lead(r: &mut Run, tag: &str) -> (Id, Id, u64, Vec3, Vec3) {
    let (dir, sock, ground) = (r.dir.clone(), r.sock.clone(), r.ground);
    let (front, other) = (r.bodies[0], r.bodies[1]);
    // The load's known answers: where the test world laid it, on the ground, and then in its crew.
    let beam = r.nodes["yard-beam-4"];
    let x = testworld::YARD_X + 2_000 + 3 * testworld::BEAM_PITCH;
    let mid = Vec3::new(x * 1000, 0, testworld::YARD_Z * 1000);
    let laid = still(&sock, beam, 30, |_| true).expect("SETUP: the beam at rest");
    println!("[{tag}] the beam where it was laid: {laid:?}");
    assert!(
        laid.within == ground && plan(laid.at, mid) < 10_000,
        "SETUP: the load reader's known answer"
    );
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let entry =
        json::parse(&std::fs::read_to_string(kinds.join("rack_beam.json")).unwrap()).unwrap();
    let [back, fore] = Load::of(&entry).unwrap().places();
    for (k, z) in [fore, back].into_iter().enumerate() {
        let to = Vec3::new(mid.x, 0, mid.z + z);
        r.souls[k].done("eden:walk", ground, point(to)).await;
        assert!(plan(r.at(k), to) < NEAR, "SETUP: at its place");
    }
    let pinned = std::fs::read_to_string(dir.join("world.kinds")).expect("world.kinds");
    let full = pinned
        .lines()
        .filter_map(|l| l.strip_prefix("# souls-boot-activity "))
        .filter_map(|l| l.split_once(' ').map(|(_, a)| a))
        .find(|a| plain(a) == CARRY)
        .expect("the carry's activity is served");
    let (name, hex) = full.split_once('@').unwrap();
    let kind = Value::Array(vec![
        Value::Text(Name::new(name).unwrap()),
        Value::Bytes(from_hex(hex).unwrap()),
    ]);
    let offer = BTreeMap::from([
        (1, kind),
        (2, Value::Text(Name::new("mars:front").unwrap())),
        (3, Value::Array(vec![other.to_value()])),
    ]);
    r.souls[0].done("activity:offer", ground, offer).await;
    let carry = in_log(&dir, |c| match c {
        Change::Create { node, kind, .. } if plain(kind.as_str()) == CARRY => Some(*node),
        _ => None,
    });
    let none = BTreeMap::new;
    r.souls[1].done("activity:accept", carry, none()).await;
    let load = BTreeMap::from([(1, beam.to_value())]);
    r.souls[0].done("carry:lift", carry, load).await;

    // The front leads its crew east, naming it as the client's `carry to` does. It is killed on its way.
    let start = last_row(&dir, front);
    let goal = Vec3::new(start.x + FAR, 0, start.z);
    let mut walk = point(goal);
    walk.insert(worldd::engine::CREW_WALK, carry.to_value());
    let old = r.souls[0].send("eden:walk", ground, walk).await;
    r.souls[0].listen(4.0).await;
    let held = live(&sock, &[beam])[&beam];
    assert_eq!(held.within, carry, "SETUP: the load is in its crew's hands");
    (beam, carry, old, start, goal)
}

async fn crew(tag: &str, every: Option<&'static str>, after: bool) {
    let mut r = Run::new(tag, every, 2).await;
    let (dir, sock, ground) = (r.dir.clone(), r.sock.clone(), r.ground);
    {
        let dir = dir.clone();
        let t0 = Instant::now();
        std::thread::spawn(move || {
            let mut seen = BTreeSet::new();
            loop {
                let now = checkpoints(&dir);
                if now != seen {
                    let size = std::fs::metadata(dir.join("log"))
                        .map(|m| m.len())
                        .unwrap_or(0);
                    println!(
                        "DIAG {:?}: checkpoints {:?}, log {size} B",
                        t0.elapsed(),
                        now
                    );
                    seen = now;
                }
                std::thread::sleep(Duration::from_millis(100));
            }
        });
    }
    let (front, other) = (r.bodies[0], r.bodies[1]);
    let (beam, carry, old, start, goal) = lead(&mut r, tag).await;
    let none = BTreeMap::new;
    let from = r.kill().await;
    assert!(r.souls[0].finals(old).is_empty(), "SETUP: it was going");
    let killed = [last_row(&dir, front), last_row(&dir, other)];
    println!(
        "[{tag}] killed at tick {from}; the front had gone {} µm and had {} µm left",
        plan(killed[0], start),
        plan(killed[0], goal)
    );
    assert!(
        plan(killed[0], start) > NEAR && plan(killed[0], goal) > LEFT,
        "SETUP: killed on its way"
    );
    if after {
        r.unlink();
    }
    r.start();
    if after {
        let at = still(&sock, beam, 60, |h| h.within == ground);
        let stood = [r.at(0), r.at(1)];
        println!("[{tag}] before the gateway was back: the load {at:?}, the carriers {stood:?}");
        assert!(at.is_some(), "SETUP: the load at rest before the walk came");
        for (k, s) in stood.into_iter().enumerate() {
            println!(
                "[{tag}] carrier {k} stood {} µm from its last row",
                plan(s, killed[k])
            );
        }
        r.link();
    }
    link_up(&r.gw, true).await;
    let t0 = Instant::now();
    let answer = r.souls[0].answer(old, WAIT_S).await;
    let answer = answer.expect("NO RESULT: the old walk was not answered");
    println!(
        "[{tag}] the old walk was answered {:.2} s after the gateway was back: {answer:?}",
        (answer.at - t0).as_secs_f64()
    );

    // At rest, before any next step. The load first: while it goes down it is still in its crew.
    let down = still(&sock, beam, 60, |h| h.within == ground);
    let ends = [r.at(0), r.at(1)];
    let set_down = ticks_of(&dir, from, "souls:carry-set-down", |_| true);
    let released = ticks_of(&dir, from, "souls:carry-track", |ev| {
        text(ev.fields.get(&3)) == "souls:released"
    });
    let taken = r
        .taken(from, 0, old)
        .expect("NO RESULT: the walk was taken");
    println!(
        "[{tag}] ticks: set-down begun {set_down:?}, load at rest {released:?}, the old walk taken {taken}"
    );
    assert!(
        set_down.len() == 1 && released.len() == 1 && set_down[0] <= taken,
        "SETUP: one set-down, begun by then"
    );
    assert_eq!(taken > released[0], after, "SETUP: the order stated");
    let id = front.to_value();
    let went_on = ticks_of(&dir, from, answers::MOVE_STARTED, |ev| {
        ev.fields.get(&1) == Some(&id)
    });
    let said = r.log_after(from);
    let moved: Vec<&Said> = said.iter().filter(|s| s.moves).collect();

    let mut c = Checks {
        tag: tag.to_owned(),
        failed: Vec::new(),
    };
    c.check(
        "A the old walk is never answered `done`",
        answer.kind == 2,
        &format!("kind {}, reason {:?}", answer.kind, answer.reason),
    );
    c.check(
        "B its answer says the load was set down",
        says_set_down(&answer),
        &format!("{:?}", answer.words),
    );
    let gone = plan(ends[0], killed[0]);
    c.check(
        "C the front does not go on with it as its own walk",
        went_on.is_empty() && gone < NEAR,
        &format!("a walk started at ticks {went_on:?}; at rest {gone} µm from its last row"),
    );
    let middle = Vec3::new(
        (killed[0].x + killed[1].x) / 2,
        0,
        (killed[0].z + killed[1].z) / 2,
    );
    let off = down.map(|d| (plan(d.at, middle), plan(d.at, ends[0])));
    c.check(
        "D the load is at rest on the ground between where its carriers last stood",
        off.is_some_and(|(m, _)| m < M),
        &format!("{down:?}; (from between them, from the front now) {off:?} µm"),
    );
    let other_off = plan(ends[1], killed[1]);
    c.check(
        "E the world moved nobody, and the other carrier is where it was",
        moved.is_empty() && other_off < NEAR,
        &format!("moves {moved:?}; the other at rest {other_off} µm from its last row"),
    );

    // The named next step is run as an agent would, with the id it gives.
    let step = named_step(&answer.words);
    let (works, saw) = match &step {
        None => (false, "it names none".to_owned()),
        Some((verb, on)) if verb == "activity:leave" && *on == show(carry) => {
            let a = r.souls[0].act(verb, carry, none()).await;
            (a.kind == 1, format!("{verb} {on}: {a:?}"))
        }
        Some(s) => (false, format!("{s:?}, which this test cannot run yet")),
    };
    c.check("F its named next step works", works, &saw);
    let to = Vec3::new(ends[0].x, 0, ends[0].z + 3 * M);
    let a = r.souls[0].act("eden:walk", ground, point(to)).await;
    let at = r.at(0);
    let (off, gone) = (plan(at, to), plan(at, ends[0]));
    c.check(
        "G the front's own walk then gets it 3 m away",
        a.kind == 1 && off < NEAR && gone >= 900_000,
        &format!("{a:?}; at rest {off} µm from its point, {gone} µm from its start"),
    );
    r.souls[0].listen(5.0).await;
    let finals = r.souls[0].finals(old);
    c.check(
        "H the old walk is answered exactly once",
        finals.len() == 1,
        &format!("{finals:?}"),
    );
    let said = r.log_after(from);
    c.check(
        "I the world moved nobody to the end of the run",
        !said.iter().any(|s| s.moves),
        &format!("{said:?}"),
    );
    c.end();
}

/// #5665 after review: the crew's set-down mark survives a second restart, and the crew's own lift and set-down end
/// it. The world is killed while the front leads its crew, started with the gateway away until the load is at rest,
/// then killed and started again (two log restarts). Then the old walk is answered; the crew lifts its load again and
/// sets it down itself; a walk naming the crew is then the front's own walk, as on main.
async fn twice(tag: &str) {
    let mut r = Run::new(tag, None, 2).await;
    let (sock, ground) = (r.sock.clone(), r.ground);
    let (beam, carry, old, _, _) = lead(&mut r, tag).await;
    let killed = r.kill().await;
    assert!(r.souls[0].finals(old).is_empty(), "SETUP: it was going");
    r.unlink();
    r.start();
    let at = still(&sock, beam, 60, |h| h.within == ground);
    assert!(
        at.is_some(),
        "SETUP: the load at rest before the second kill"
    );
    r.kill().await;
    r.start();
    r.link();
    link_up(&r.gw, true).await;
    let answer = r.souls[0].answer(old, WAIT_S).await;
    let answer = answer.expect("NO RESULT: the old walk was not answered");
    println!("[{tag}] the old walk after two restarts: {answer:?}");
    let mut c = Checks {
        tag: tag.to_owned(),
        failed: Vec::new(),
    };
    c.check(
        "J after a second restart the old walk is refused, saying the load was set down",
        answer.kind == 2 && answer.reason == "crew.load-set-down" && says_set_down(&answer),
        &format!("{answer:?}"),
    );
    let none = BTreeMap::new;
    let load = BTreeMap::from([(1, beam.to_value())]);
    let lift = r.souls[0].act("carry:lift", carry, load).await;
    c.check(
        "K the crew lifts its load again",
        lift.kind == 1,
        &format!("{lift:?}"),
    );
    let down = r.souls[0].act("carry:set-down", carry, none()).await;
    c.check(
        "L and sets it down itself",
        down.kind == 1,
        &format!("{down:?}"),
    );
    let from = r.at(0);
    let to = Vec3::new(from.x, 0, from.z + 3 * M);
    let mut walk = point(to);
    walk.insert(worldd::engine::CREW_WALK, carry.to_value());
    let a = r.souls[0].act("eden:walk", ground, walk).await;
    let at = r.at(0);
    c.check(
        "M a walk naming the crew is then its own walk, as on main",
        a.kind == 1 && plan(at, to) < NEAR,
        &format!("{a:?}; at rest {} µm from its point", plan(at, to)),
    );
    let said = r.log_after(killed);
    c.check(
        "N the world moved nobody after the first kill",
        !said.iter().any(|s| s.moves),
        &format!("{said:?}"),
    );
    c.end();
}

/// An ordinary walk of a Soul in no crew, as main has it today: the gateway sends it again, the started world takes it
/// again, and it goes on to its point and is answered `done`, once.
async fn ordinary(tag: &str, every: Option<&'static str>) {
    let mut r = Run::new(tag, every, 1).await;
    let (dir, body) = (r.dir.clone(), r.bodies[0]);
    let start = r.at(0);
    let goal = Vec3::new(start.x + FAR, 0, start.z);
    let ground = r.ground;
    let old = r.souls[0].send("eden:walk", ground, point(goal)).await;
    r.souls[0].listen(4.0).await;
    let from = r.kill().await;
    assert!(r.souls[0].finals(old).is_empty(), "SETUP: it was going");
    let killed = last_row(&dir, body);
    assert!(
        plan(killed, start) > NEAR && plan(killed, goal) > LEFT,
        "SETUP: killed on its way"
    );
    r.unlink();
    r.start();
    tokio::time::sleep(Duration::from_secs(LINK_S)).await;
    r.link();
    link_up(&r.gw, true).await;
    let t0 = Instant::now();
    let answer = r.souls[0].answer(old, WAIT_S).await;
    let answer = answer.expect("NO RESULT: the old walk was not answered");
    let at = r.at(0);
    r.souls[0].listen(5.0).await;
    let id = body.to_value();
    let started = ticks_of(&dir, from, answers::MOVE_STARTED, |ev| {
        ev.fields.get(&1) == Some(&id)
    });
    let said = r.log_after(from);
    let mut c = Checks {
        tag: tag.to_owned(),
        failed: Vec::new(),
    };
    c.check(
        "the old walk is answered `done`, once",
        answer.kind == 1 && r.souls[0].finals(old).len() == 1,
        &format!(
            "{answer:?}, {:.2} s after the gateway was back",
            (answer.at - t0).as_secs_f64()
        ),
    );
    c.check(
        "it is started once after the restart",
        started.len() == 1,
        &format!("at ticks {started:?}"),
    );
    c.check(
        "at rest at its point",
        plan(at, goal) < NEAR,
        &format!(
            "{} µm from it, {} µm from its last row at the kill",
            plan(at, goal),
            plan(at, killed)
        ),
    );
    c.check(
        "the world moved nobody",
        !said.iter().any(|s| s.moves),
        &format!("{said:?}"),
    );
    c.end();
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5665; takes minutes; needs RESTART_OUT"]
async fn crew_walk_before_the_load_is_down_after_a_log_restart() {
    crew("c-log-before", None, false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5665; takes minutes; needs RESTART_OUT"]
async fn crew_walk_before_the_load_is_down_after_a_checkpoint_restart() {
    crew("c-ckpt-before", Some("2048"), false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5665; takes minutes; needs RESTART_OUT"]
async fn crew_walk_after_the_load_is_down_after_a_log_restart() {
    crew("c-log-after", None, true).await;
}

/// Not ignored: CI runs this one (#5665 review), in a folder of its own under the build's temporary folder when
/// `RESTART_OUT` is not set.
#[tokio::test(flavor = "multi_thread")]
async fn crew_walk_after_the_load_is_down_after_a_checkpoint_restart() {
    crew("c-ckpt-after", Some("2048"), true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5665; takes minutes; needs RESTART_OUT"]
async fn crew_walk_after_two_restarts_then_the_crews_own_lift() {
    twice("c-twice").await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes; needs RESTART_OUT"]
async fn ordinary_walk_after_a_log_restart() {
    ordinary("o-log", None).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "takes minutes; needs RESTART_OUT"]
async fn ordinary_walk_after_a_checkpoint_restart() {
    ordinary("o-ckpt", Some("2048")).await;
}

/// Known answers for [`world_said`], in the entries the engine itself writes (#5612): a step aside moved the body it
/// names third, never the walker it names first; its entry on another body is an error; a restart moved its body; a
/// make-way moved nobody.
#[test]
fn world_said_reads_the_body_the_world_moved() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::{entry, restarted, stepped_aside};
    let id = |n| Id::new(Scope([0x56; 16]), n).unwrap();
    let (walker, moved, ground) = (id(1), id(2), id(3));
    let (from, to) = (Vec3::new(1, 0, 2), Vec3::new(3, 0, 4));
    let of = |e: &Effect, body: Id| {
        let said = world_said([e].into_iter(), &[body])?;
        Ok::<_, String>(said.iter().map(|s| (s.body, s.moves)).collect::<Vec<_>>())
    };
    let mut aside = stepped_aside(5, walker, moved, ground, from, to);
    assert_eq!(of(&aside, moved), Ok(vec![(moved, true)]));
    assert_eq!(of(&aside, walker), Ok(vec![]));
    aside.envelope.node = walker;
    assert!(of(&aside, moved).is_err());
    let again = restarted(5, moved, "resume-placed", ground, from, to);
    assert_eq!(of(&again, moved), Ok(vec![(moved, true)]));
    let way = entry(&Record {
        at: 5,
        who: walker,
        order: ground,
        rung: Rung::MakeWay { to: moved },
    });
    assert_eq!(of(&way, moved), Ok(vec![(moved, false)]));
}

/// Known answers for the answers' readers: the step main's `in-a-crew` names, and that what its leave would do is not
/// read as the load having been set down.
#[test]
fn an_answers_words_are_read() {
    let says = |reason: &str, words: &str| {
        says_set_down(&Got {
            at: Instant::now(),
            seq: 1,
            kind: 2,
            reason: reason.to_owned(),
            words: words.to_owned(),
        })
    };
    let bound = "aa:1 carries aa:2 with crew aa:3: wait until it is held or down; try: activity:leave aa:3 (its load is \
                 set down where it is)";
    let step = Some(("activity:leave".to_owned(), "aa:3".to_owned()));
    assert_eq!(named_step(bound), step);
    assert_eq!(named_step("no step here"), None);
    assert!(!says("in-a-crew", bound));
    assert!(!says("", ""));
    assert!(says(
        "x",
        "crew aa:3's load was set down (souls:world-restarted)"
    ));
}
