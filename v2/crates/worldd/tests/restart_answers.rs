//! #5611: what a world's restart does to the acts running in it, on a served world, with Souls' ordinary intents through
//! a real gateway that stays up (as it does when only its world restarts). A crew's front walk, the other carrier's own
//! walk, a plain walk, a dance, and a plain walk whose client reconnects late are each running when the world is killed
//! and started again on its socket: when each answer comes, what it says, and whether the Soul can start something else
//! at once. They measure, and check only that the setup was the one stated; a restart is the thing tested, never a fix.
//!
//! Ignored by default: each run takes minutes and prints its measures (`--ignored --nocapture`). Each needs a new folder
//! of its own under `$RESTART_OUT`, and keeps it: these tests delete nothing.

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
use replica::effects::{Actor, Body, Change, Event, Part};
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Hello, Intent, PROTOCOL, Target};
use replica::pose::Vec3;
use replica::rules::json;
use replica::world_model::plain;
use sim::activity::carry::Load;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use worldd::answers;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BUILD: [u8; 4] = [0x12, 0x20, 0xc4, 0x01];
const M: i64 = 1_000_000;
const CARRY: &str = "mars:carry_activity";
const WHO: [&str; 5] = [
    "front",
    "other carrier",
    "plain walk",
    "dance",
    "late client",
];
const LATE: usize = 4;
/// How long after the restart the late client connects again, and how long an old answer is waited for.
const LATE_S: u64 = 20;
const WAIT_S: u64 = 75;
/// How long after the restarted world listens a late gateway reaches it.
const LINK_S: u64 = 3;
/// Started at once: the body has gone at least this, µm, the new walk's way within this many seconds of it. The new
/// walks go north or south and the old ones east, so a body an old walk still carries is not counted.
const MOVED: i64 = 300_000;
const START_S: u64 = 5;

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

fn point(p: Vec3) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, Value::Array(vec![int(p.x), int(0), int(p.z)]))])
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
        .spawn()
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
/// five Souls: its facts, its folder and the Souls.
fn seed(d: &Path) -> (String, PathBuf, Vec<Id>) {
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
        .args(["--souls", "5", "--at", "0,-18", "--entries"])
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
    let souls = (1..=5).map(|c| Id::new(Scope(scope), c).unwrap()).collect();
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

/// Every part of the log, those with no effects too, and every record not an input must read.
fn parts(dir: &Path) -> Vec<Part> {
    sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(r).unwrap())
        .collect()
}

/// Where `body` last stood by every body row of the log (#5612's reader).
fn last_row(dir: &Path, body: Id) -> Vec3 {
    let mut at = None;
    for p in parts(dir) {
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

/// Each of `bodies` as the running world holds it, by a whole sync over its socket (#5612's reader): where it is, and
/// whether it moves.
fn live(socket: &Path, bodies: &[Id]) -> BTreeMap<Id, (Vec3, bool)> {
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
    let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut copy = Copy::default();
    let mut d = copy.compare(&ids, hashes);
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
            .and_then(|v| replica::effects::read_id(v).ok())
            .filter(|i| bodies.contains(i))
        else {
            continue;
        };
        if let Some(p) = m
            .get(&7)
            .and_then(|v| replica::pose::Pose::from_value(v).ok())
        {
            out.insert(id, (p.position, false));
        }
        if let Some(h) = m
            .get(&8)
            .and_then(|v| replica::pose::HandOff::from_value(v).ok())
        {
            out.insert(id, (h.pose.position, h.linear != Vec3::ZERO));
        }
    }
    out
}

/// Where `body` stands at rest: two live syncs 0.6 s apart are the same, neither moving, and its last logged row says
/// the same. `None` after `secs` seconds without that, never a moving body's row.
fn rest(dir: &Path, socket: &Path, body: Id, secs: u64) -> Option<Vec3> {
    let end = Instant::now() + Duration::from_secs(secs);
    let mut last = None;
    while Instant::now() < end {
        let seen = live(socket, &[body])
            .get(&body)
            .filter(|(_, moves)| !moves)
            .map(|(p, _)| *p);
        let good = seen.filter(|p| *p == last_row(dir, body));
        if good.is_some() && good == last {
            return good;
        }
        last = good;
        std::thread::sleep(Duration::from_millis(600));
    }
    None
}

/// The log's words from part `from` on about `body`: its walks' starts and ends, and the world's own moves and
/// placings of it.
fn words(dir: &Path, from: usize, body: Id) -> Vec<String> {
    let id = body.to_value();
    let about = |e: &Event| match e.name.as_str() {
        // Field 1 is the walker it was done for; field 3 is the body moved.
        "souls:step-aside" => e.fields.get(&3) == Some(&id),
        "souls:move-started" | "souls:move-ended" | "souls:restarted" => {
            e.fields.get(&1) == Some(&id)
        }
        _ => false,
    };
    parts(dir)
        .iter()
        .skip(from)
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| about(ev))
        .map(|ev| format!("{} {:?}", ev.name.as_str(), ev.fields))
        .collect()
}

/// The first id `find` picks from the log's changes, within 20 s.
fn in_log(dir: &Path, find: impl Fn(&Change) -> Option<Id>) -> Id {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let found = parts(dir)
            .iter()
            .flat_map(|p| &p.effects)
            .filter_map(|e| match &e.body {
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

/// What a Soul's client was sent: when, the intent's sequence, and the answer (`progress`, `done` or a refusal's reason
/// and words).
type Got = (Instant, u64, String);

/// One Soul on its own connection through the gateway, and all it was sent. Its cursor is kept as a client keeps it.
struct Soul {
    ws: Ws,
    url: String,
    id: Id,
    lineage: Scope,
    token: String,
    sequence: u64,
    got: Vec<Got>,
    cursor: Option<(Value, u64)>,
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

/// A connection signed in with `token`, from `cursor` when there is one, and what the gateway said of it.
async fn sign_in(url: &str, token: &str, cursor: Option<&(Value, u64)>) -> (Ws, String) {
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
    let mut m = BTreeMap::from([(1, Value::Text(Name::new(token).unwrap()))]);
    if let Some((at, seen)) = cursor {
        m.insert(2, at.clone());
        m.insert(3, Value::Uint(*seen));
    }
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
        let token = token.reveal().to_owned();
        let (ws, said) = sign_in(url, &token, None).await;
        assert_eq!(said, resume::STARTED);
        Soul {
            ws,
            url: url.to_owned(),
            id,
            lineage,
            token,
            sequence: 0,
            got: Vec::new(),
            cursor: None,
        }
    }

    /// The same Soul's client connecting again from its cursor, its sequence going on: what the gateway said.
    async fn again(&mut self) -> String {
        let (ws, said) = sign_in(&self.url, &self.token, self.cursor.as_ref()).await;
        self.ws = ws;
        said
    }

    /// Sends an ordinary intent (no crew named): its sequence.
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
        let bytes = encode(&i.to_value()).unwrap();
        self.ws.send(Message::Binary(bytes.into())).await.unwrap();
        self.sequence
    }

    /// Reads one frame, if one comes within `within`, and keeps it when it answers one of this Soul's intents.
    async fn read(&mut self, within: Duration) -> bool {
        let Some(v) = frame(&mut self.ws, within).await else {
            return false;
        };
        let Value::Map(f) = v else { return true };
        if let Some(at) = f.get(&1) {
            let same = self.cursor.as_ref().filter(|(c, _)| c == at);
            let seen = same.map_or(1, |(_, n)| n + 1);
            self.cursor = Some((at.clone(), seen));
        }
        let Some(Value::Map(a)) = f.get(&2) else {
            return true;
        };
        if let (Some(Value::Uint(seq)), Some(Value::Uint(kind))) = (a.get(&2), a.get(&3)) {
            let what = match kind {
                1 => format!("done, entries {:?}", a.get(&5)),
                2 => format!("refused {:?}, {:?}", a.get(&4), a.get(&8)),
                3 => format!("progress, left {:?} µs", a.get(&answers::LEFT)),
                k => format!("kind {k}: {a:?}"),
            };
            self.got.push((Instant::now(), *seq, what));
        }
        true
    }

    /// Reads all that comes until `seq` has a final answer, for at most `secs`: that answer.
    async fn answer(&mut self, seq: u64, secs: u64) -> Option<(Instant, String)> {
        let end = Instant::now() + Duration::from_secs(secs);
        loop {
            let found = self
                .got
                .iter()
                .find(|(_, s, w)| *s == seq && !w.starts_with("progress"));
            if let Some((t, _, w)) = found {
                return Some((*t, w.clone()));
            }
            let left = end.checked_duration_since(Instant::now())?;
            self.read(left).await;
        }
    }

    async fn act(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) -> String {
        let seq = self.send(verb, target, parameters).await;
        self.answer(seq, 90).await.expect("an answer").1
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

// --- The runs ------------------------------------------------------------------------------------------------------------

/// What one new walk did.
struct New {
    sent: Instant,
    seq: u64,
    from: Vec3,
    to: Vec3,
    /// How long after it was sent the body had gone [`MOVED`] its way, if it had within [`START_S`].
    moved: Option<Duration>,
}

/// Sends a walk 3 m from where the body now is by its last row, then watches its rows and the answers for [`START_S`].
async fn try_walk(s: &mut Soul, dir: &Path, body: Id, ground: Id, by: i64) -> New {
    let from = last_row(dir, body);
    let to = Vec3::new(from.x, 0, from.z + by);
    let sent = Instant::now();
    let seq = s.send("eden:walk", ground, point(to)).await;
    let mut moved = None;
    while sent.elapsed() < Duration::from_secs(START_S) {
        s.read(Duration::from_millis(100)).await;
        // Refused: what its words say to do next is tried straight away.
        if s.got
            .iter()
            .any(|g| g.1 == seq && g.2.starts_with("refused"))
        {
            break;
        }
        if moved.is_none() && (last_row(dir, body).z - from.z) * by.signum() >= MOVED {
            moved = Some(sent.elapsed());
        }
    }
    New {
        sent,
        seq,
        from,
        to,
        moved,
    }
}

/// One run: `starts` tries something new at once; else each waits for its old answer. `every` sets how often the world
/// takes a checkpoint (`None`: as it does by default, so none comes in a run this short).
/// `late_link`: the gateway reaches the restarted world [`LINK_S`] after it listens, so after its first ticks, when it
/// has set a carried load down; the acts it holds reach the world only then.
async fn run(tag: &str, starts: bool, every: Option<&str>, late_link: bool) {
    let out = PathBuf::from(std::env::var("RESTART_OUT").expect("RESTART_OUT, a folder"));
    let d = out.join(tag);
    std::fs::create_dir(&d).expect("a new folder of this run's own");
    // #7515: a Unix socket's path is short, so it is in a short folder of its own in the system's temporary folder.
    let sock_dir = std::env::temp_dir().join(format!("souls-{tag}-{}", std::process::id()));
    std::fs::create_dir_all(&sock_dir).expect("a folder for the run's sockets");
    let sock = sock_dir.join("s");
    let (facts, dir, ids) = seed(&d);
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

    // Born, each at its own spot. The readers' known answer: the body is at rest within 0.3 m of the point it was sent
    // to, both readers saying the same.
    for (k, s) in souls.iter_mut().enumerate() {
        let to = Vec3::new((k as i64 - 2) * 3 * M, 0, -18 * M);
        let a = s.act("eden:walk", ground, point(to)).await;
        assert!(a.starts_with("done"), "{tag}: {} born: {a}", WHO[k]);
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    for (k, b) in bodies.iter().enumerate() {
        let to = Vec3::new((k as i64 - 2) * 3 * M, 0, -18 * M);
        let at = rest(&dir, &sock, *b, 30).expect("at rest, both readers the same");
        println!("[{tag}] {}: known answer {} µm off", WHO[k], plan(at, to));
        assert!(plan(at, to) < 300_000, "{tag}: the readers' known answer");
    }

    // The crew: two at the yard's fourth beam lift it.
    let beam = im.nodes["yard-beam-4"];
    let x = testworld::YARD_X + 2_000 + 3 * testworld::BEAM_PITCH;
    let mid = Vec3::new(x * 1000, 0, testworld::YARD_Z * 1000);
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let entry =
        json::parse(&std::fs::read_to_string(kinds.join("rack_beam.json")).unwrap()).unwrap();
    let [back, front] = Load::of(&entry).unwrap().places();
    let places = [front, back].map(|z| Vec3::new(mid.x, 0, mid.z + z));
    for k in 0..2 {
        let a = souls[k].act("eden:walk", ground, point(places[k])).await;
        assert!(a.starts_with("done"), "{tag}: {} to its place: {a}", WHO[k]);
        let at = rest(&dir, &sock, bodies[k], 30).expect("at rest");
        assert!(plan(at, places[k]) < 300_000, "{tag}: at its place");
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
        (3, Value::Array(vec![bodies[1].to_value()])),
    ]);
    let a = souls[0].act("activity:offer", ground, offer).await;
    assert!(a.starts_with("done"), "{tag}: offered: {a}");
    let carry = in_log(&dir, |c| match c {
        Change::Create { node, kind, .. } if plain(kind.as_str()) == CARRY => Some(*node),
        _ => None,
    });
    let a = souls[1]
        .act("activity:accept", carry, BTreeMap::new())
        .await;
    assert!(a.starts_with("done"), "{tag}: accepted: {a}");
    let load = BTreeMap::from([(1, beam.to_value())]);
    let a = souls[0].act("carry:lift", carry, load).await;
    assert!(a.starts_with("done"), "{tag}: lifted: {a}");

    // Each starts its act. The front and the other carrier name their crew, as the client's `carry to` does.
    let mut old = [0; 5];
    let crew_walk = |p: Vec3| {
        let mut m = point(Vec3::new(p.x + 25 * M, 0, p.z));
        m.insert(4, carry.to_value());
        m
    };
    let mut dance = BTreeMap::new();
    let arg = Value::Array(vec![Value::Bytes(b"for".to_vec()), Value::Uint(120)]);
    dance.insert(1, Value::Array(vec![arg]));
    for k in [2, LATE] {
        let z = if k == 2 { -18 } else { -15 };
        let to = Vec3::new(40 * M, 0, z * M);
        old[k] = souls[k].send("eden:walk", ground, point(to)).await;
    }
    old[3] = souls[3].send("eden:dance", bodies[3], dance).await;
    old[0] = souls[0]
        .send("eden:walk", ground, crew_walk(places[0]))
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    old[1] = souls[1]
        .send("eden:walk", ground, crew_walk(places[1]))
        .await;
    // All five have begun by now, or never do. A checkpoint restart counts only with a checkpoint taken after this.
    tokio::time::sleep(Duration::from_secs(1)).await;
    let begun = checkpoints(&dir);
    let newer = || checkpoints(&dir).difference(&begun).count() > 0;
    let end = Instant::now() + Duration::from_secs(5);
    while every.is_some() && !newer() && Instant::now() < end {
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    let mut running = [false; 5];
    for (k, s) in souls.iter_mut().enumerate() {
        s.listen(0.1).await;
        let mine: Vec<&Got> = s.got.iter().filter(|g| g.1 == old[k]).collect();
        running[k] = mine.iter().all(|g| g.2.starts_with("progress"));
        println!(
            "[{tag}] {}: before the kill, sequence {}: {:?}; running {}",
            WHO[k],
            old[k],
            mine.iter().map(|g| &g.2).collect::<Vec<_>>(),
            running[k]
        );
    }
    let cursor = souls[LATE].cursor.clone();
    println!("[{tag}] the late client's cursor: {cursor:?}");
    souls[LATE].ws.close(None).await.unwrap();
    let before = checkpoints(&dir);
    drop(served);
    let killed = Instant::now();
    let logged = parts(&dir).len();
    let at: Vec<Vec3> = bodies.iter().map(|b| last_row(&dir, *b)).collect();
    println!(
        "[{tag}] killed with {logged} parts logged; checkpoints {begun:?} as the last act began, {before:?} at the kill"
    );
    let newer = before.difference(&begun).count() > 0;
    assert_eq!(every.is_some(), newer, "{tag}: the restart type stated");
    link_up(&gw, false).await;
    if late_link {
        link.abort();
    }
    let served = serve(&dir, &sock, every);
    println!("[{tag}] {}", served.line("worldd: started at tick ", 180));
    if late_link {
        served.line("listening ", 180);
        tokio::time::sleep(Duration::from_secs(LINK_S)).await;
        assert!(
            !gw.link.up(),
            "{tag}: the gateway has not reached the world"
        );
        tokio::spawn(world_link::run(gw.clone(), sock.clone()));
    }
    link_up(&gw, true).await;
    let t0 = Instant::now();
    println!(
        "[{tag}] the gateway reached the restarted world {:.2} s after the kill",
        (t0 - killed).as_secs_f64()
    );

    // Each Soul on its own task: all of them at once, as agents are.
    let mut tasks = Vec::new();
    for (k, s) in souls.into_iter().enumerate() {
        let (dir, sock, body) = (dir.clone(), sock.clone(), bodies[k]);
        let (tag, old, start) = (tag.to_owned(), old[k], at[k]);
        tasks.push(tokio::spawn(async move {
            one(
                &tag, starts, k, s, &dir, &sock, body, ground, carry, old, t0, start, logged,
            )
            .await;
        }));
    }
    for t in tasks {
        t.await.expect("a Soul's task ends");
    }
    println!("[{tag}] running at the kill, in order: {running:?}");
    let first = parts(&dir)
        .iter()
        .skip(logged)
        .flat_map(|p| &p.effects)
        .map(|e| e.envelope.at)
        .next();
    for e in parts(&dir).iter().skip(logged).flat_map(|p| &p.effects) {
        for ev in e.events.iter().flatten() {
            let n = ev.name.as_str();
            if n.starts_with("souls:carry") || n.starts_with("souls:activity") {
                println!(
                    "[{tag}] the log after the kill: {n} {:?} ms after its first entry",
                    first.map(|f| (e.envelope.at - f) / 1000)
                );
            }
        }
    }
    drop(served);
}

#[allow(clippy::too_many_arguments)]
async fn one(
    tag: &str,
    starts: bool,
    k: usize,
    mut s: Soul,
    dir: &Path,
    sock: &Path,
    body: Id,
    ground: Id,
    carry: Id,
    old: u64,
    t0: Instant,
    at_kill: Vec3,
    logged: usize,
) {
    let who = WHO[k];
    let since = |t: Instant| t.saturating_duration_since(t0).as_secs_f64();
    let mut again = t0;
    if k == LATE {
        tokio::time::sleep(Duration::from_secs(LATE_S)).await;
        let said = s.again().await;
        again = Instant::now();
        println!(
            "[{tag}] {who}: connected again at {:.2} s: {said}",
            since(again)
        );
    }
    // Away from the beam and its other carrier, and 3 m south for the rest.
    let by = if k == 0 { 3 * M } else { -3 * M };
    let mut news = Vec::new();
    if !starts {
        let a = s.answer(old, WAIT_S).await;
        println!(
            "[{tag}] {who}: the old act (sequence {old}) answered: {:?}",
            a.map(|(t, w)| format!("at {:.2} s: {w}", since(t)))
        );
    }
    let had_old = |s: &Soul| {
        s.got
            .iter()
            .any(|g| g.1 == old && !g.2.starts_with("progress"))
    };
    for attempt in ["a plain walk", "a leave, then a plain walk"] {
        if attempt.starts_with("a leave") {
            let refused = news.last().is_some_and(|n: &New| {
                s.got
                    .iter()
                    .any(|g| g.1 == n.seq && g.2.starts_with("refused"))
            });
            if k > 1 || !refused {
                break;
            }
            let seq = s.send("activity:leave", carry, BTreeMap::new()).await;
            let left = s.answer(seq, START_S).await;
            println!(
                "[{tag}] {who}: leave (sequence {seq}): {:?}",
                left.map(|(t, w)| format!("at {:.2} s: {w}", since(t)))
            );
        }
        let open = !had_old(&s);
        let n = try_walk(&mut s, dir, body, ground, by).await;
        let said = s.answer(n.seq, 0).await;
        println!(
            "[{tag}] {who}: {attempt} (sequence {}) sent at {:.2} s, the old act {}: {}; answer in {START_S} s: {:?}",
            n.seq,
            since(n.sent),
            if open { "not answered" } else { "answered" },
            n.moved
                .map_or("MOVED LESS THAN 300 mm".to_owned(), |m| format!(
                    "moved 300 mm after {:.2} s",
                    m.as_secs_f64()
                )),
            said.map(|(t, w)| format!("at {:.2} s: {w}", since(t)))
        );
        news.push(n);
    }
    // Every answer that comes, to the end of the wait: one answered twice, or never, shows here.
    let left = (WAIT_S as f64 + 15.0 - since(Instant::now())).max(1.0);
    s.listen(left).await;
    let mut count: BTreeMap<u64, usize> = BTreeMap::new();
    for (t, seq, what) in s.got.iter().filter(|g| g.1 >= old) {
        println!(
            "[{tag}] {who}: sequence {seq} got at {:.2} s ({:.2} s after it connected): {what}",
            t.checked_duration_since(t0)
                .map_or(-(t0 - *t).as_secs_f64(), |d| d.as_secs_f64()),
            t.saturating_duration_since(again).as_secs_f64()
        );
        if !what.starts_with("progress") {
            *count.entry(*seq).or_default() += 1;
        }
    }
    println!("[{tag}] {who}: final answers for each sequence: {count:?}");
    let (dir2, sock2) = (dir.to_owned(), sock.to_owned());
    let end = tokio::task::spawn_blocking(move || rest(&dir2, &sock2, body, 30))
        .await
        .unwrap();
    println!(
        "[{tag}] {who}: last row at the kill {at_kill:?}; at rest {end:?}, {:?} µm from there",
        end.map(|e| plan(e, at_kill))
    );
    let n = news.last().expect("a new walk");
    println!(
        "[{tag}] {who}: its last new walk was from {:?} to {:?}; at rest {:?} µm from its start, {:?} µm from its point",
        n.from,
        n.to,
        end.map(|e| plan(e, n.from)),
        end.map(|e| plan(e, n.to))
    );
    for w in words(dir, logged, body) {
        println!("[{tag}] {who}: the log after the kill: {w}");
    }
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn after_a_log_restart_each_waits_for_its_old_answer() {
    run("log-wait", false, None, false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn after_a_log_restart_each_starts_something_else_at_once() {
    run("log-start", true, None, false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn after_a_checkpoint_restart_each_waits_for_its_old_answer() {
    run("ckpt-wait", false, Some("2048"), false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn after_a_checkpoint_restart_each_starts_something_else_at_once() {
    run("ckpt-start", true, Some("2048"), false).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn late_link_after_a_log_restart_each_waits_for_its_old_answer() {
    run("late-log-wait", false, None, true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn late_link_after_a_log_restart_each_starts_something_else_at_once() {
    run("late-log-start", true, None, true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn late_link_after_a_checkpoint_restart_each_waits_for_its_old_answer() {
    run("late-ckpt-wait", false, Some("2048"), true).await;
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure of minutes; needs RESTART_OUT"]
async fn late_link_after_a_checkpoint_restart_each_starts_something_else_at_once() {
    run("late-ckpt-start", true, Some("2048"), true).await;
}
