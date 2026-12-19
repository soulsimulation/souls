//! Engine v2 G1e (#3532): a world served by `worldd serve` is edited by its one creator, as its record in the directory
//! names it, through a real gateway; and BUILDSAFE refuses, by name, an edit that would bury a Soul.
//!
//! - **A1** (N2's test world): the store's list row and name record name the creator; `serve` prints it at the start.
//!   Another creator's edit is refused `edit.not-the-creator`; the named creator's commits.
//! - **A2, A3** (seeded Eden, `--ignored`: needs the exported Eden facts file): 21 Souls in a row on the open
//!   ground, 20 of them walking; the 21st walks to its place first, since no Soul stands until it acts (C3). A wall where the 21st stands is refused `edit.would-bury`; once it has walked away,
//!   the same wall commits. Each edit's answer is timed through the gateway, beside the 20 walkers.
//! - **#3923** (N2's test world, in CI): the same refusal for a Soul that has acted, standing where its walk ended.
//! - **G1f A1, K18d** (N2's test world with one Eden chair, in CI; Eden with `EDEN_FACTS`, `--release`): a creator's
//!   chair, and building, rooms, door and chair, are sat in; an occupied seat or the door to it is not removed, and
//!   a wall over the seated Soul is refused.

// A real process and a real gateway on the real clock: the waits and the times are real time.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use directoryd::accounts::principal_text;
use directoryd::directory::store::{Store, When};
use directoryd::worlds::create::NameRecord;
use futures_util::{SinkExt, StreamExt};
use gatewayd::receipts::Receipts;
use gatewayd::token::{Grant, Token, Tokens};
use gatewayd::{Gateway, Log, resume, socket, world_link};
use replica::edit::wire::{Asked, VERB, parameters, parameters_of};
use replica::edit::{Op, Ref, Spot};
use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Hello, Intent, PROTOCOL, Target};
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json;
use replica::world_model::Audience;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};
use worldd::answers;

mod body_steps;
mod world_child;
use world_child::SpawnWorld;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BUILD: [u8; 4] = [0x12, 0x20, 0xab, 0xcd];
const M: i64 = 1_000_000;

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

/// #6999: a served world on the test clock. `worldd serve` with `WORLDD_TEST_CLOCK=1` runs its ticks only when the
/// test asks (on `<socket>.clock`), each after every intent the test has sent has reached it, so every act lands on a
/// named tick and the same test gives the same world, tick for tick, on any machine and under any load.
///
/// **Writing a test on it.** Serve with [`serve_clocked`] instead of [`serve_with`]; the rest is as on the wall clock,
/// with every wait one of these, never a sleep:
/// - [`GwSoul`]'s `send` counts each intent and waits until the world has it (in the order sent, running no tick);
///   its `act` and `end` run the world tick by tick until the intent is answered, so a walk's end comes on the tick
///   it ended;
/// - [`pass`] (and [`pass_async`] in an async test) runs the world on by that much world time instead of sleeping:
///   a poll loop that waits for bodies to settle passes the same ticks between its reads every run.
///
/// An intent the gateway answers itself or holds back (its own refusal, more than its turn allows) never reaches the
/// world: the world waits five seconds for it, says so on its output and runs on, so such a test still passes but
/// that step is not on a named tick; a test that sends one waits on its answer (`end`) before it sends the next.
///
/// Bounds measured on [`Instant`] stay failure bounds only: on the test clock the world runs as fast as the machine
/// allows, and nothing it does depends on them. A world served on the wall clock ([`serve_with`]) makes [`pass`] a
/// sleep and `GwSoul` wait on the socket, as before.
struct TestClock {
    path: PathBuf,
    s: Option<UnixStream>,
    /// The tick the world stands at.
    tick: i64,
    /// The intents the test has sent the world, through any connection.
    sent: u64,
    /// The intents answered, final (a receipt or a refusal): (the actor's id, encoded; its sequence).
    answered: std::collections::BTreeSet<(Vec<u8>, u64)>,
}

/// The sockets of the worlds served on the test clock ([`serve_clocked`]): a gateway linked to one keeps no wall-clock
/// deadlines ([`gateway`]).
static CLOCKED: std::sync::Mutex<std::collections::BTreeSet<PathBuf>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// The test clocks of the worlds served on one ([`serve_clocked`]), by their folder.
static CLOCKS: std::sync::Mutex<BTreeMap<PathBuf, Arc<std::sync::Mutex<TestClock>>>> =
    std::sync::Mutex::new(BTreeMap::new());

/// #7013: what each connection to the world's socket on a test clock waits on: the last intent sent on it (its clock,
/// actor and sequence) and the socket it went to, by the connection's descriptor. [`socket_answer`] runs the clock until
/// the world has answered it, so a raw connection's answer comes on a named tick as [`GwSoul`]'s does.
#[allow(clippy::type_complexity)]
static WAITS: std::sync::Mutex<
    BTreeMap<i32, (Arc<std::sync::Mutex<TestClock>>, Id, u64, PathBuf)>,
> = std::sync::Mutex::new(BTreeMap::new());

/// The socket `s` is connected to.
fn peer_of(s: &UnixStream) -> Option<PathBuf> {
    s.peer_addr().ok()?.as_pathname().map(Path::to_path_buf)
}

/// One intent of `who`'s (sequence `seq`) sent on `s` to a world on `clock`: counted and waited for, and its answer
/// waited on by [`socket_answer`]. Nothing on the wall clock.
fn clock_sent(s: &UnixStream, clock: Option<&Arc<std::sync::Mutex<TestClock>>>, who: Id, seq: u64) {
    use std::os::fd::AsRawFd;
    let (Some(c), Some(at)) = (clock, peer_of(s)) else {
        return;
    };
    c.lock().unwrap().sent_one();
    WAITS
        .lock()
        .unwrap()
        .insert(s.as_raw_fd(), (Arc::clone(c), who, seq, at));
}

/// The world's tick, µs (`answers::Config`'s default).
const TICK_US: i64 = 50_000;

/// The most world time a wait for an answer runs the world on before it fails: ten minutes.
const ANSWER_MOST_TICKS: i64 = 600_000_000 / TICK_US;

/// The test clock of the world served from `dir`, when it is served on one.
fn clock_of(dir: &Path) -> Option<Arc<std::sync::Mutex<TestClock>>> {
    CLOCKS.lock().unwrap().get(dir).cloned()
}

impl TestClock {
    /// Runs the world `ticks` ticks on, once every intent sent has reached it; notes the intents those ticks answered.
    fn run(&mut self, ticks: i64) {
        if self.s.is_none() {
            // Connected, it first asks where the world stands (a run to a tick already run runs none).
            let s = UnixStream::connect(&self.path).expect("the test clock's socket");
            // A run that never comes back fails the test by name rather than hanging it.
            s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
            self.s = Some(s);
            self.ask(i64::MIN);
        }
        self.ask(self.tick + ticks);
    }

    /// Runs the world to tick `to` (none when it stands there or past it), as [`TestClock::run`] says.
    fn ask(&mut self, to: i64) {
        let s = self.s.as_mut().expect("connected");
        let mut ask = to.to_be_bytes().to_vec();
        ask.extend(self.sent.to_be_bytes());
        s.write_all(&ask).expect("the test clock asked");
        let mut b8 = [0u8; 8];
        s.read_exact(&mut b8).expect("the test clock's tick");
        self.tick = i64::from_be_bytes(b8);
        let mut state = [0u8; 32];
        s.read_exact(&mut state)
            .expect("the test clock's state hash");
        if std::env::var_os("SERVED_CLOCK_TRACE").is_some() {
            let hex: String = state[..6].iter().map(|b| format!("{b:02x}")).collect();
            eprintln!("clock tick {} sent {} state {hex}", self.tick, self.sent);
        }
        s.read_exact(&mut b8)
            .expect("the test clock's count of intents");
        // Fewer reached the world than were sent: the gateway answered or held the rest (the world said so).
        self.sent = self.sent.min(u64::from_be_bytes(b8));
        let mut b4 = [0u8; 4];
        s.read_exact(&mut b4).expect("the test clock's answers");
        for _ in 0..u32::from_be_bytes(b4) {
            s.read_exact(&mut b4).expect("an answer's length");
            let mut f = vec![0u8; u32::from_be_bytes(b4) as usize];
            s.read_exact(&mut f).expect("an answer");
            let Ok(v) = decode(&f) else { continue };
            let Value::Map(f) = v.value else { continue };
            let Some(Value::Map(a)) = f.get(&2) else {
                continue;
            };
            let (Some(Value::Map(who)), Some(Value::Uint(seq)), Some(Value::Uint(1 | 2))) =
                (a.get(&1), a.get(&2), a.get(&3))
            else {
                continue;
            };
            if let Some(id) = who.get(&2) {
                self.answered.insert((encode(id).unwrap(), *seq));
            }
        }
    }

    /// One more intent sent: it is counted, and the world is waited for until it has it, running no tick, so intents
    /// sent one after another on several connections reach the world in the order sent, every run.
    fn sent_one(&mut self) {
        self.sent += 1;
        if self.s.is_none() {
            self.run(0);
        } else {
            self.ask(self.tick);
        }
    }

    /// Runs the world on tick by tick until `soul`'s intent `seq` is answered, receipt or refusal.
    fn until_answered(&mut self, soul: Id, seq: u64) {
        let key = (encode(&soul.to_value()).unwrap(), seq);
        let from = self.tick;
        while !self.answered.contains(&key) {
            assert!(
                self.tick - from < ANSWER_MOST_TICKS,
                "intent {seq} of {soul:?} unanswered after {} ticks",
                self.tick - from
            );
            self.run(1);
        }
    }
}

/// [`serve_with`] (no store) on the test clock (#6999, [`TestClock`]).
fn serve_clocked(w: &Seeded, socket: &Path) -> Served {
    serve_clocked_env(w, socket, &[])
}

/// [`serve_clocked`] with `envs` too.
fn serve_clocked_env(w: &Seeded, socket: &Path, envs: &[(&str, &str)]) -> Served {
    let mut all = envs.to_vec();
    all.push(("WORLDD_TEST_CLOCK", "1"));
    let s = serve_env(w, socket, None, &all);
    CLOCKED.lock().unwrap().insert(socket.to_owned());
    CLOCKS.lock().unwrap().insert(
        w.dir.clone(),
        Arc::new(std::sync::Mutex::new(TestClock {
            path: socket.with_extension("clock"),
            s: None,
            tick: 0,
            sent: 0,
            answered: Default::default(),
        })),
    );
    s
}

/// `d` of world time: on the test clock the world runs that many ticks on; on the wall clock, a sleep.
fn pass(w: &Seeded, d: Duration) {
    match clock_of(&w.dir) {
        Some(c) => c
            .lock()
            .unwrap()
            .run((d.as_micros() as i64 / TICK_US).max(1)),
        None => std::thread::sleep(d),
    }
}

/// The world's own time since tick `from` ([`world_tick`]) on the test clock: what a wait on a world served on it is
/// bounded by, never the wall clock, which a busy machine stretches (#8007).
fn world_since(w: &Seeded, from: i64) -> Duration {
    Duration::from_micros(u64::try_from((world_tick(w) - from) * TICK_US).unwrap_or(0))
}

/// The tick the world on the test clock stands at (0 for a world on the wall clock).
fn world_tick(w: &Seeded) -> i64 {
    clock_of(&w.dir).map_or(0, |c| c.lock().unwrap().tick)
}

/// [`pass`] in an async test.
async fn pass_async(w: &Seeded, d: Duration) {
    match clock_of(&w.dir) {
        Some(c) => c
            .lock()
            .unwrap()
            .run((d.as_micros() as i64 / TICK_US).max(1)),
        None => tokio::time::sleep(d).await,
    }
}

/// A running `worldd serve`, its output lines on a channel.
struct Served {
    child: Child,
    lines: Receiver<String>,
}

impl Served {
    /// The first line starting with `prefix`, within `secs`.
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

/// What a seeded world gives the test.
struct Seeded {
    dir: PathBuf,
    /// The Souls' bodies, in `world.json`'s order.
    souls: Vec<Id>,
    root: Id,
    zone: Id,
    ground: Id,
    /// A kind the open ground admits, with solids: the walls' kind.
    wall: Name,
}

/// `worldd seed` from the facts `text`, with `souls` Souls 2 m apart along x from (x m, z m).
fn seed(d: &Path, text: &str, souls: u64, at: (i64, i64)) -> Seeded {
    seed_entries(d, text, souls, at, None)
}

fn seed_entries(
    d: &Path,
    text: &str,
    souls: u64,
    at: (i64, i64),
    entries: Option<&Path>,
) -> Seeded {
    let facts = d.join("facts.json");
    std::fs::write(&facts, text).expect("facts");
    let im = import_eden::load(text).expect("loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let zone = import_eden::header(root, &im.rules).expect("a header").zone;
    let t = &im.tree;
    let gh = t.handle(ground).expect("the ground");
    let wall = t
        .children(gh)
        .unwrap_or_default()
        .iter()
        .filter_map(|&c| t.node(c))
        .find(|n| n.fields().contains_key(&import_eden::F_SOLIDS))
        .map(|n| n.kind().clone())
        .expect("a thing with solids on the open ground");
    let dir = d.join("w");
    let mut command = Command::new(env!("CARGO_BIN_EXE_worldd"));
    command
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .args([
            "--souls",
            &souls.to_string(),
            "--at",
            &format!("{},{}", at.0, at.1),
        ]);
    if let Some(entries) = entries {
        command.arg("--entries").arg(entries);
    }
    let out = command.output().expect("seed runs");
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
    Seeded {
        dir,
        souls: (1..=souls)
            .map(|c| Id::new(Scope(scope), c).unwrap())
            .collect(),
        root,
        zone,
        ground,
        wall,
    }
}

/// The directory's record of the world, in the folder store `bucket`: its row in the list and its name record, which
/// names `creator`.
fn record(bucket: &Path, w: &Seeded, creator: Id) {
    let store = directoryd::directory::folder::Folder::new(bucket.to_owned());
    record_in(&store, w, creator);
}

/// [`record`], in any store.
fn record_in(store: &dyn Store, w: &Seeded, creator: Id) {
    let lineage = w.root.scope().0;
    let row = format!(
        "{{\"worlds\": [{{\"name\": \"g1e\", \"label\": \"G1e\", \"template\": \"eden\", \"lineage\": \"{}\", \
         \"zone\": \"{}\", \"creator\": \"{}\", \"made\": 0}}]}}",
        replica::encode::to_hex(&lineage),
        principal_text(w.zone),
        principal_text(creator)
    );
    store
        .put("world-list", row.as_bytes(), When::Absent)
        .expect("the list");
    let name = NameRecord {
        name: "g1e".into(),
        lineage,
        zone: w.zone,
        creator,
        source: [0; 16],
    };
    store
        .put(
            &NameRecord::key("g1e"),
            &name.to_bytes().unwrap(),
            When::Absent,
        )
        .expect("the name record");
}

fn serve(w: &Seeded, socket: &Path, bucket: &Path) -> Served {
    serve_with(w, socket, Some(bucket))
}

fn static_creator(w: &Seeded, creator: Id) {
    let path = w.dir.join("world.json");
    let text = std::fs::read_to_string(&path).unwrap();
    let (fields, trailing) = text.rsplit_once('}').unwrap();
    assert!(trailing.trim().is_empty());
    std::fs::write(
        path,
        format!(
            "{fields}, \"creator\": \"{}-{}\"}}",
            replica::encode::to_hex(&creator.scope().0),
            creator.counter()
        ),
    )
    .unwrap();
}

fn serve_with(w: &Seeded, socket: &Path, bucket: Option<&Path>) -> Served {
    serve_env(w, socket, bucket, &[])
}

/// [`serve_with`], the served world given `envs` (a test world's shortened clocks).
fn serve_env(w: &Seeded, socket: &Path, bucket: Option<&Path>, envs: &[(&str, &str)]) -> Served {
    let store = bucket.map(|b| format!("folder:{}", b.display()));
    serve_store(w, socket, store.as_deref(), envs)
}

/// [`serve_env`], with the store as `worldd serve` is told it.
fn serve_store(w: &Seeded, socket: &Path, store: Option<&str>, envs: &[(&str, &str)]) -> Served {
    let mut command = Command::new(env!("CARGO_BIN_EXE_worldd"));
    command.envs(envs.iter().copied());
    command
        .args(["serve", "--dir"])
        .arg(&w.dir)
        .arg("--socket")
        .arg(socket);
    if let Some(store) = store {
        command.args(["--store", store]);
    }
    let mut child = command
        .args(["--machine", "test-machine"])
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
                // #6502: each turn's farthest hand from its feet as it begins, measured.
                if l.contains("farthest hand from its feet") {
                    println!("served: {l}");
                }
                // `SERVED_ECHO=1` shows everything the served world prints (with `--nocapture`), to read a failure.
                if l.starts_with("worldd: k18d-edit-stage ")
                    || std::env::var_os("SERVED_ECHO").is_some()
                {
                    eprintln!("{l}");
                }
                let _ = tx.send(l);
            }
        });
    }
    Served { child, lines }
}

fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

fn basis(lineage: Scope, sequence: u64) -> Value {
    Version {
        lineage,
        zone: Id::new(lineage, 0).unwrap(),
        epoch: 1,
        sequence,
    }
    .to_value()
}

/// A wall 1 m long and 0.2 m thick, 2.5 m tall, on the open ground at (x, z) µm.
fn wall(w: &Seeded, x: i64, z: i64) -> Op {
    let solid = Value::Array(
        [0, 0, 500, 100, 0, 0, 2_500, 5, 0]
            .iter()
            .map(|&v| int(v))
            .collect(),
    );
    Op::Place {
        name: 1,
        kind: w.wall.clone(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(import_eden::F_SOLIDS, Value::Array(vec![solid]))]),
    }
}

fn edit_intent(w: &Seeded, actor: Actor, sequence: u64, planned: u64, op: Op) -> Vec<u8> {
    edit_batch_intent(w, actor, sequence, planned, vec![op])
}

fn edit_batch_intent(
    w: &Seeded,
    actor: Actor,
    sequence: u64,
    planned: u64,
    ops: Vec<Op>,
) -> Vec<u8> {
    let i = Intent {
        actor,
        verb: Name::new(VERB).unwrap(),
        target: None,
        parameters: parameters(&ops),
        sequence,
        basis: basis(w.root.scope(), planned),
        expiry: i64::MAX,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// Replay the actual served log, including its genesis, with the exact served kind catalog.
/// The entries a test seeded its world with (`<scratch>/entries`), by kind: none when it gave none.
fn seeded_entries(w: &Seeded) -> Vec<(String, json::Value)> {
    let dir = w.dir.parent().unwrap().join("entries");
    let Ok(files) = std::fs::read_dir(dir) else {
        return Vec::new();
    };
    files
        .filter_map(|f| {
            let e = json::parse(&std::fs::read_to_string(f.ok()?.path()).ok()?).ok()?;
            Some((e.get("kind")?.str()?.to_owned(), e))
        })
        .collect()
}

/// The slots of activity `name`'s entry that admit a thing, numbered as the entry orders them: what a running world
/// gives an activity kind (`serve.rs` `thing_slots`, 0.135 C4).
fn thing_slots(
    entries: &[(String, json::Value)],
    name: &str,
) -> BTreeMap<u64, std::collections::BTreeSet<String>> {
    let plain = name.split('@').next().unwrap_or(name);
    let slots = entries
        .iter()
        .find(|(k, _)| format!("{k}_activity") == plain)
        .and_then(|(_, e)| e.get("slots"))
        .and_then(json::Value::obj);
    (1..)
        .zip(slots.unwrap_or(&[]))
        .filter(|(_, (_, s))| s.get("admits").and_then(json::Value::str) == Some("thing"))
        .map(|(n, _)| (n, ["thing".to_owned()].into()))
        .collect()
}

fn served_copy(w: &Seeded) -> (replica::apply::Replica, replica::tree::Rules) {
    let mut rules = replica::tree::Rules::default();
    let text = std::fs::read_to_string(w.dir.join("world.kinds")).unwrap();
    for line in text.lines() {
        if line.trim_start().starts_with('#') {
            continue;
        }
        rules
            .kinds
            .extend(replica::world_model::parse_kinds(line).unwrap());
    }
    // Mirror the strict creator catalog projection: boot annotations preserve the raw pinned definitions,
    // while reconstructing the body's admission and the exact runtime activity keys used by serve::build.
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("# souls-boot-body"))
    {
        let target = line
            .strip_prefix("# souls-boot-body ")
            .filter(|s| !s.is_empty() && s.split_whitespace().count() == 1 && *s == s.trim())
            .expect("well-formed boot-body admission");
        rules
            .kinds
            .get_mut(target)
            .filter(|kind| kind.owner == "place")
            .expect("boot-body target is an existing full place kind")
            .children
            .insert("body".into());
    }
    for line in text
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("# souls-boot-activity"))
    {
        let fields: Vec<_> = line
            .strip_prefix("# souls-boot-activity ")
            .expect("well-formed boot-activity projection")
            .split_whitespace()
            .collect();
        let [target, activity] = fields.as_slice() else {
            panic!("well-formed boot-activity projection");
        };
        let (base, hash) = activity
            .split_once('@')
            .expect("a full runtime activity pin");
        assert!(
            !base.is_empty()
                && Name::new(base).is_some()
                && hash.len() == 68
                && hash.starts_with("1220")
                && hash
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)),
            "a canonical full runtime activity pin"
        );
        assert!(
            rules
                .kinds
                .get(*target)
                .is_some_and(|kind| kind.owner == "place"),
            "boot-activity target is an existing full place kind"
        );
        // Its slots as the running world gives them: its entry's thing slots (0.135 C4), from the entries the world
        // was seeded with, when the test gave it some.
        let runtime = replica::world_model::Kind {
            owner: "activity".into(),
            children: Default::default(),
            slots: thing_slots(&seeded_entries(w), activity),
            hands: None,
            fields: Default::default(),
        };
        assert!(
            rules
                .kinds
                .get(*activity)
                .is_none_or(|kind| kind == &runtime),
            "boot-activity does not collide with another kind"
        );
        rules.kinds.insert((*activity).to_owned(), runtime);
        rules
            .kinds
            .get_mut(*target)
            .expect("validated place")
            .children
            .insert(base.to_owned());
    }
    let prefix = import_eden::header(w.root, &rules).unwrap();
    // The served world writes its log first and its views (the header file) a moment later, on its own thread, so
    // under load a copy asked for right after an answer can find a log with no view yet. Wait for what the copy
    // needs to exist, the log's first part and the header file it names, rather than for a time.
    let end = Instant::now() + Duration::from_secs(300);
    let (records, first, path, header) = loop {
        let records = sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
            .unwrap()
            .records;
        let found = records
            .iter()
            .find(|record| !sim::recorder::is_input(record))
            .map(|first| {
                replica::effects::Part::read(first).expect("a non-input log record is a part")
            })
            .and_then(|first| {
                let path = PathBuf::from(replica::stream::header_path(&prefix))
                    .with_file_name(replica::encode::to_hex(&first.header));
                let bytes = std::fs::read(w.dir.join("views").join(&path)).ok()?;
                let header = replica::effects::Header::read(&bytes).ok()?;
                Some((first, path, header))
            });
        if let Some((first, path, header)) = found {
            break (records, first, path, header);
        }
        assert!(
            Instant::now() < end,
            "the served log has a part, and its served header arrives"
        );
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(
        header.hash().to_bytes(),
        first.header,
        "the header named by the part"
    );
    assert_eq!(
        replica::stream::header_path(&header),
        path.to_str().unwrap()
    );
    let mut copy = replica::apply::Replica::start(header.stored()).unwrap();
    for record in records {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let part = replica::effects::Part::read(&record).expect("a non-input log record is a part");
        if !part.effects.is_empty() {
            copy.apply(&part).unwrap();
        }
    }
    (copy, rules)
}

fn committed_town(
    copy: &replica::apply::Replica,
    rules: replica::tree::Rules,
    ground: Id,
) -> sim::walk::town::Town {
    let next = copy.tree().to_state().next;
    sim::walk::town::Town::new(
        copy.tree().frozen(),
        ground,
        sim::links::Doors::new(copy.header().clone(), rules, next),
    )
    .unwrap()
}

/// The fixture's original leaf is building-local; its new creator parent is the owning room.
fn g1f_leaf_in_room(tree: &replica::tree::Tree, leaf: Id, room: Id) -> Spot {
    let leaf = tree.node(tree.handle(leaf).unwrap()).unwrap();
    let building = leaf.parent().unwrap();
    let pose = leaf.place().unwrap();
    assert_eq!(leaf.slot(), None);
    assert_eq!(
        pose.support,
        Support::Surface {
            surface: building,
            height: 0
        }
    );
    let room_to_building = sim::ground::scene::xform_to(
        tree,
        tree.handle(room).unwrap(),
        tree.handle(building).unwrap(),
    )
    .unwrap();
    // This authored room has no turn relative to its building; preserve the original leaf orientation exactly.
    assert_eq!(room_to_building.rot, Quat::IDENTITY);
    let position = sim::links::back(&room_to_building, pose.position).unwrap();
    assert_eq!(room_to_building.point(position).unwrap(), pose.position);
    assert_eq!(
        room_to_building.rot.then(pose.orientation).unwrap(),
        pose.orientation
    );
    Spot {
        slot: None,
        position,
        orientation: pose.orientation,
        support: Support::Surface {
            surface: room,
            height: 0,
        },
    }
}

#[test]
fn g1f_leaf_frame_roundtrip_matches_the_original_authored_aperture() {
    let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let leaf = im.nodes["door-building-to-b"];
    let room = im.nodes["building/corridor"];
    let local = g1f_leaf_in_room(&im.tree, leaf, room);
    assert_eq!(local.position, Vec3::new(-100_000, 0, -550_000));
    assert_eq!(local.orientation, Quat::IDENTITY);
    assert_eq!(
        local.support,
        Support::Surface {
            surface: room,
            height: 0
        }
    );
    assert_eq!(local.slot, None);
    println!(
        "G1f canonical frame round-trip PASS: room-local [-100,0,-550] mm -> authored building-local [1000,3000,-550] mm; yaw 0; frame room/none; support Surface(room,0)"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn g1f_a2_doorway_commits_owned_metadata_and_removal_guards_the_last_way_out() {
    use replica::edit::{Edit, World};
    use replica::pose::{Frame, Pose};
    use sim::ground::scene::{F_DOORWAYS, F_OPEN_DOOR_LINK, F_SOLIDS};
    let d = scratch("g1f-door");
    let facts = testworld::generate(1, 0).unwrap().text;
    let im = import_eden::load(&facts).unwrap();
    let original = im.nodes["door-building-to-b"];
    let leaf = im.tree.node(im.tree.handle(original).unwrap()).unwrap();
    let old_link = replica::effects::read_id(&leaf.fields()[&F_OPEN_DOOR_LINK]).unwrap();
    let (_, [from, to], ..) = im.tree.link(old_link).unwrap();
    let owner = im.tree.node(im.tree.handle(from).unwrap()).unwrap();
    let Value::Array(rows) = &owner.fields()[&F_DOORWAYS] else {
        panic!("door rows")
    };
    let row = rows
        .iter()
        .find_map(|r| match r {
            Value::Array(r) if r.first() == Some(&old_link.to_value()) => Some(r.clone()),
            _ => None,
        })
        .unwrap();
    let number = |n| match row[n] {
        Value::Uint(v) => v as i64,
        Value::Nint(v) => -1 - v as i64,
        _ => panic!("door geometry"),
    };
    // Exact authored wall from testworld::building: (floor 1, [split,-cz-w], [cx1+w,-cz-w]).
    // Restore that complete original wall span, rather than inventing a blocker in the aperture.
    let wall = im.nodes["building"];
    let (left, right) = (
        -2_000,
        -2_000 + testworld::WALL + testworld::CORRIDOR_LENGTH,
    );
    let solid = |a: i64, b: i64| {
        Value::Array(
            [
                (a + b) / 2,
                number(3),
                (b - a) / 2,
                testworld::WALL / 2,
                0,
                testworld::STOREY,
                2 * testworld::STOREY,
                1,
                0,
            ]
            .into_iter()
            .map(int)
            .collect(),
        )
    };
    let closed_rows = vec![solid(left, right)];
    let open_rows = vec![
        solid(left, number(2) - number(5) / 2),
        solid(number(2) + number(5) / 2, right),
    ];
    let wall_node = im.tree.node(im.tree.handle(wall).unwrap()).unwrap();
    let restored =
        replica::edit::doorway_solids(&wall_node.fields()[&F_SOLIDS], &open_rows, &closed_rows)
            .expect("exact authored open wall rows");
    let w = seed(&d, &facts, 1, (-40, 30));
    let (c, actor) = creator(0xd1);
    static_creator(&w, c);
    let socket = d.join("w.sock");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[actor]).await;
    let mut creator = sign_in(&url, &tokens[0]).await;
    let (initial, _) = served_copy(&w);
    assert!(initial.tree().handle(original).is_some());
    assert_eq!(initial.tree().link(old_link).unwrap().1, [from, to]);
    let (removed, _) = send(
        &mut creator,
        edit_batch_intent(
            &w,
            actor,
            1,
            initial.version(),
            vec![
                Op::Remove {
                    node: Ref::Node(original),
                },
                Op::Set {
                    node: Ref::Node(wall),
                    field: F_SOLIDS,
                    to: restored.clone(),
                },
            ],
        ),
    )
    .await;
    assert_eq!(removed.kind, 1, "original door removal: {removed:?}");
    let (closed, rules) = served_copy(&w);
    assert!(
        closed.tree().link(old_link).is_none(),
        "removing the leaf retires its owned passage"
    );
    let floor = im.nodes["building/floor-1"];
    let who = Id::new(Scope([0xdd; 16]), 1).unwrap();
    let start = Vec3::new(5 * M, 3 * M, -3 * M);
    let goal = Vec3::new(-5 * M, 3 * M, 3 * M);
    let mut town = committed_town(&closed, rules.clone(), w.ground);
    let body = town.surfaces[&floor]
        .place(
            who,
            Frame {
                node: floor,
                slot: None,
            },
            start,
            Quat::IDENTITY,
        )
        .unwrap();
    assert!(
        town.view().plan(&body, floor, goal).is_err(),
        "the missing door closes the actual committed map"
    );
    let mut fields = leaf.fields().clone();
    fields.remove(&F_OPEN_DOOR_LINK);
    let pose = leaf.place().unwrap();
    let leaf_at = g1f_leaf_in_room(&im.tree, original, from);
    let ops = vec![
        Op::Place {
            name: 1,
            kind: leaf.kind().clone(),
            parent: Ref::Node(from),
            at: leaf_at,
            audience: Audience::Everyone,
            fields,
        },
        Op::Doorway {
            name: 2,
            door: Ref::New(1),
            from: Ref::Node(from),
            to: Ref::Node(to),
            at: [number(2), number(3)],
            yaw: number(4),
            width: number(5),
            height: number(6),
            wall: Ref::Node(wall),
            closed: closed_rows.clone(),
            open: open_rows.clone(),
        },
    ];
    let bytes = edit_batch_intent(&w, actor, 2, removed.version, ops);
    replica::intent_decode::decode(&bytes)
        .expect("the actual strict gateway I2 decoder admits the doorway frame");
    let (placed, _) = send(&mut creator, bytes).await;
    assert_eq!(
        placed.kind, 1,
        "door placement and link are one accepted batch: {placed:?}"
    );
    let (door, link) = (placed.names[&1], placed.names[&2]);
    let (mut open, rules) = served_copy(&w);
    assert_eq!(open.tree().link(link).unwrap().1, [from, to]);
    let new_leaf = open.tree().node(open.tree().handle(door).unwrap()).unwrap();
    assert_eq!(new_leaf.fields()[&F_OPEN_DOOR_LINK], link.to_value());
    assert_eq!(new_leaf.parent(), Some(from));
    assert_eq!(new_leaf.slot(), None);
    assert_eq!(new_leaf.place().unwrap().support, leaf_at.support);
    let committed_pose = sim::ground::scene::xform_to(
        open.tree(),
        open.tree().handle(door).unwrap(),
        open.tree().handle(wall).unwrap(),
    )
    .unwrap();
    assert_eq!(
        committed_pose.point(Vec3::ZERO).unwrap(),
        pose.position,
        "the committed leaf occupies the exact original authored wall aperture"
    );
    assert_eq!(committed_pose.rot, pose.orientation);
    println!(
        "G1f committed physical leaf matches building-local [1000,3000,-550] mm, yaw 0; room-local [-100,0,-550] mm, frame room/none, support Surface(room,0)"
    );
    let mut town = committed_town(&open, rules.clone(), w.ground);
    let legs = town
        .view()
        .plan(&body, floor, goal)
        .expect("a walk can use the committed doorway");
    assert!(
        legs.iter().any(|leg| leg.link == Some(link)),
        "the route crosses this exact new passage"
    );
    let edit = Edit {
        claim: None,
        intent: Id::new(Scope([0xde; 16]), 1).unwrap(),
        actor,
        planned: open.version(),
        ops: vec![Op::Remove {
            node: Ref::Node(door),
        }],
    };
    let checked = replica::edit::check(
        edit,
        &open,
        &World {
            creator: c,
            kinds: rules.kinds.clone(),
        },
    )
    .unwrap();
    let plan = sim::edit::plan(checked, &open, Some(w.ground)).unwrap();
    // A standing body fixture in the upper room, judged against the actual committed replica. No live body is moved.
    let inside = sim::edit::safety::Who {
        soul: who,
        body: who,
        pose: Pose {
            frame: Frame {
                node: floor,
                slot: None,
            },
            position: start,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: floor,
                height: 0,
            },
        },
        has: sim::routes::HANDS | sim::routes::CLIMB,
        crossing: None,
        rise: None,
    };
    let before = open.version();
    let refusal = sim::edit::commit(
        &mut open,
        &mut replica::ids::Minter::new(Scope([0xdf; 16])),
        &plan,
        &[inside],
        0,
    )
    .unwrap_err();
    assert_eq!(refusal.name, "edit.would-cut-off");
    assert_eq!(open.version(), before, "cutoff refusal is atomic");
    // A separately committed wall change must not be overwritten by a previously prepared removal or its inverse.
    let open_wall = open
        .tree()
        .node(open.tree().handle(wall).unwrap())
        .unwrap()
        .fields()[&F_SOLIDS]
        .clone();
    let Value::Array(mut changed_wall) = open_wall.clone() else {
        panic!("wall rows")
    };
    let row = changed_wall
        .iter_mut()
        .find(|row| **row == open_rows[0])
        .unwrap();
    let Value::Array(row) = row else {
        panic!("solid row")
    };
    let x = match row[0] {
        Value::Uint(x) => x as i64,
        Value::Nint(x) => -1 - x as i64,
        _ => panic!("x"),
    };
    row[0] = int(x + 1);
    let (changed, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            3,
            placed.version,
            Op::Set {
                node: Ref::Node(wall),
                field: F_SOLIDS,
                to: Value::Array(changed_wall),
            },
        ),
    )
    .await;
    assert_eq!(
        changed.kind, 1,
        "a separate legal wall edit commits: {changed:?}"
    );
    let (mut changed_copy, _) = served_copy(&w);
    let before_stale = changed_copy.version();
    let stale = sim::edit::commit(
        &mut changed_copy,
        &mut replica::ids::Minter::new(Scope([0xdf; 16])),
        &plan,
        &[],
        0,
    )
    .unwrap_err();
    assert_eq!(stale.name, "edit.stale");
    assert_eq!(changed_copy.version(), before_stale);
    let (incompatible, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            4,
            changed.version,
            Op::Remove {
                node: Ref::Node(door),
            },
        ),
    )
    .await;
    assert_eq!(
        (incompatible.kind, incompatible.reason.as_str()),
        (2, "edit.doorway-wall-changed")
    );
    let (fixed, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            5,
            incompatible.version,
            Op::Set {
                node: Ref::Node(wall),
                field: F_SOLIDS,
                to: open_wall,
            },
        ),
    )
    .await;
    assert_eq!(fixed.kind, 1);
    let (retired, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            6,
            fixed.version,
            Op::Remove {
                node: Ref::Node(door),
            },
        ),
    )
    .await;
    assert_eq!(
        retired.kind, 1,
        "nobody upstairs in the live world: {retired:?}"
    );
    let (closed, rules) = served_copy(&w);
    assert!(closed.tree().link(link).is_none());
    assert!(closed.tree().handle(door).is_none());
    let wall_after = closed
        .tree()
        .node(closed.tree().handle(wall).unwrap())
        .unwrap();
    assert_eq!(
        wall_after.fields()[&F_SOLIDS],
        restored,
        "only the owned patch is restored; all unrelated solids remain byte-identical"
    );
    for other in ["door-building-narrow", "door-building-to-c"] {
        let leaf = closed
            .tree()
            .node(closed.tree().handle(im.nodes[other]).unwrap())
            .unwrap();
        let link = replica::effects::read_id(&leaf.fields()[&F_OPEN_DOOR_LINK]).unwrap();
        assert!(
            closed.tree().link(link).is_some(),
            "another door's passage remains intact"
        );
    }
    let owner = closed
        .tree()
        .node(closed.tree().handle(from).unwrap())
        .unwrap();
    assert!(
        !matches!(&owner.fields()[&F_DOORWAYS], Value::Array(rows) if rows.iter().any(|r| matches!(r, Value::Array(row) if row.first() == Some(&link.to_value()))))
    );
    let mut town = committed_town(&closed, rules, w.ground);
    assert!(town.view().plan(&body, floor, goal).is_err());
    println!(
        "G1f A2 original removal {:?}; new doorway receipt {:?}; exact new passage used by committed-map route; cutoff {}; cleanup receipt {:?}",
        removed.entries, placed.entries, refusal.name, retired.entries
    );
}

/// A Soul's walk to (x, z) µm, on the world's socket (I1's framing).
fn walk(s: &mut UnixStream, w: &Seeded, body: Id, sequence: u64, x: i64, z: i64) {
    let i = Intent {
        actor: Actor::Soul(body),
        verb: Name::new("eden:walk").unwrap(),
        target: Some(Target::Node(w.ground)),
        parameters: BTreeMap::from([(1, Value::Array(vec![int(x), int(0), int(z)]))]),
        sequence,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
}

/// An answer: its kind (1 a receipt, 2 a refusal), reason and the world's version.
#[derive(Debug)]
struct Got {
    kind: u64,
    reason: String,
    /// A refusal's detail (the answer's field 8), empty when it has none.
    detail: String,
    version: u64,
    names: BTreeMap<u64, Id>,
    entries: Vec<u64>,
}

fn read_answer(v: &Value) -> Got {
    let Value::Map(f) = v else { panic!("a frame") };
    let Some(Value::Map(a)) = f.get(&2) else {
        panic!("an answer")
    };
    let version = match f.get(&1) {
        Some(Value::Array(a)) => match a.get(3) {
            Some(Value::Uint(s)) => *s,
            _ => panic!("a version"),
        },
        _ => panic!(
            "versionless answer: kind {:?}, reason {:?}",
            a.get(&3),
            a.get(&4)
        ),
    };
    Got {
        kind: match a.get(&3) {
            Some(Value::Uint(n)) => *n,
            _ => panic!("a kind"),
        },
        reason: match a.get(&4) {
            Some(Value::Text(t)) => t.as_str().to_owned(),
            _ => String::new(),
        },
        detail: match a.get(&8) {
            Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
            _ => String::new(),
        },
        version,
        names: match a.get(&6) {
            Some(Value::Map(names)) => names
                .iter()
                .map(|(n, id)| (*n, replica::effects::read_id(id).unwrap()))
                .collect(),
            _ => BTreeMap::new(),
        },
        entries: match a.get(&5) {
            Some(Value::Array(rows)) => rows
                .iter()
                .filter_map(|v| match v {
                    Value::Uint(n) => Some(*n),
                    _ => None,
                })
                .collect(),
            _ => Vec::new(),
        },
    }
}

/// The next answer on the world's socket.
fn socket_answer(s: &mut UnixStream) -> Got {
    use std::os::fd::AsRawFd;
    let fd = s.as_raw_fd();
    let wait = WAITS.lock().unwrap().get(&fd).cloned();
    if let Some((c, who, seq, at)) = &wait
        && peer_of(s).as_ref() == Some(at)
    {
        c.lock().unwrap().until_answered(*who, *seq);
    }
    let got = socket_read(s);
    if wait.is_some() && got.kind != 3 {
        WAITS.lock().unwrap().remove(&fd);
    }
    got
}

/// The next answer on the world's socket, as it comes.
fn socket_read(s: &mut UnixStream) -> Got {
    let mut len = [0u8; 4];
    s.read_exact(&mut len).expect("an answer");
    let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
    s.read_exact(&mut frame).expect("an answer");
    read_answer(&decode(&frame).expect("a frame").value)
}

/// The next answer on the world's socket that ends an intent: a walk long enough to run past its tick is first
/// answered accepted (kind 3), then at its end.
fn socket_end(s: &mut UnixStream) -> Got {
    loop {
        let got = socket_answer(s);
        if got.kind != 3 {
            return got;
        }
    }
}

fn connect_socket(socket: &Path) -> UnixStream {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        match UnixStream::connect(socket) {
            Ok(s) => return s,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the socket: {e}"),
        }
    }
}

async fn next(ws: &mut Ws) -> Value {
    loop {
        let m = tokio::time::timeout(Duration::from_secs(30), ws.next())
            .await
            .expect("an answer within 30 s")
            .expect("the socket is open")
            .expect("a message");
        if let Message::Binary(b) = m {
            return decode(&b).unwrap().value;
        }
    }
}

async fn put(ws: &mut Ws, bytes: Vec<u8>) {
    ws.send(Message::Binary(bytes.into())).await.unwrap();
}

/// A gateway in this process, linked to the world's socket, with a token for each creator: its socket's URL and the
/// tokens.
async fn gateway(socket: &Path, creators: &[Actor]) -> (String, Vec<Token>) {
    let mut tokens = Tokens::default();
    let mut out = Vec::new();
    for &c in creators {
        let token = Token::issue(Grant::Actor(c)).unwrap();
        tokens.add(Grant::Actor(c), token.hash());
        out.push(token);
    }
    let log: Log = Arc::new(|_: &str| {});
    let gw = Gateway::with_receipts(tokens, BUILD.to_vec(), log, Receipts::off());
    // A world on the test clock runs a tick only when the test asks, so the gateway's deadlines, on the wall clock, say
    // nothing of it: on a busy machine they ran out before the world's ticks did, and the gateway answered an act
    // still running in the world `act.timed-out` itself (#8007). Its link alone, then; the test clock bounds an answer
    // in ticks (`ANSWER_MOST_TICKS`).
    if CLOCKED.lock().unwrap().contains(socket) {
        tokio::spawn(world_link::link(gw.clone(), socket.to_owned()));
    } else {
        tokio::spawn(world_link::run(gw.clone(), socket.to_owned()));
    }
    let tcp = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}{}", tcp.local_addr().unwrap(), socket::PATH);
    tokio::spawn(axum::serve(tcp, socket::router(gw.clone())).into_future());
    let end = Instant::now() + Duration::from_secs(60);
    while !gw.link.up() {
        assert!(Instant::now() < end, "the gateway links to the world");
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    (url, out)
}

async fn sign_in(url: &str, token: &Token) -> Ws {
    let (mut ws, _) = tokio_tungstenite::connect_async(url).await.unwrap();
    let hello = Hello {
        protocol: PROTOCOL,
        build: BUILD.to_vec(),
        refused: None,
        other: None,
    };
    put(&mut ws, hello.to_bytes().unwrap()).await;
    next(&mut ws).await;
    let sign_in = BTreeMap::from([(1, Value::Text(Name::new(token.reveal()).unwrap()))]);
    put(&mut ws, encode(&Value::Map(sign_in)).unwrap()).await;
    let Value::Map(o) = next(&mut ws).await else {
        panic!("an outcome")
    };
    assert_eq!(
        o.get(&4),
        Some(&Value::Text(Name::new(resume::STARTED).unwrap()))
    );
    ws
}

/// Sends one edit through the gateway: its answer and how long it took.
async fn send(ws: &mut Ws, bytes: Vec<u8>) -> (Got, Duration) {
    let t = Instant::now();
    put(ws, bytes).await;
    let got = read_answer(&next(ws).await);
    (got, t.elapsed())
}

/// `bytes` sent, and its act's own answer: a Soul's act that starts a form or a move is first answered in progress
/// (kind 3, C20) in the tick it starts (#4133, W11 #4087), and its receipt or refusal follows.
async fn send_ended(ws: &mut Ws, bytes: Vec<u8>) -> Got {
    put(ws, bytes).await;
    loop {
        let got = read_answer(&next(ws).await);
        if got.kind != 3 {
            return got;
        }
    }
}

fn creator(n: u8) -> (Id, Actor) {
    let id = Id::new(Scope([n; 16]), 1).unwrap();
    (id, Actor::Creator(id))
}

/// R17 (0.133): a world whose store does not answer at the start listens with no creator known. The record's own
/// creator's edit is refused `edit.not-the-creator` meanwhile (closed, never open), and accepted once the store
/// answers, with no restart.
#[tokio::test(flavor = "multi_thread")]
async fn r17_an_edit_while_the_creator_waits_for_the_store_is_refused_then_accepted() {
    let d = scratch("r17-creator");
    let w = seed(
        &d,
        &testworld::generate(1, 0).expect("the test world").text,
        1,
        (-40, 30),
    );
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    // Out of reach: a file where the folder store's folder was.
    let away = d.join("bucket.away");
    std::fs::rename(&bucket, &away).unwrap();
    std::fs::write(&bucket, b"").unwrap();
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    assert_eq!(s.line("creator: ", 60), "creator: none");
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, 0, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    println!("R17: the creator's edit while its record waits: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.not-the-creator"));
    // #8862: the question which edits are kept is refused as one to ask again, not as another's.
    let ask = |sequence| asked_intent(&w, creator, sequence, got.version, &Asked::Kept(0));
    let (early, _) = send(&mut ws, ask(2)).await;
    let reason = (early.kind, early.reason.as_str());
    assert_eq!(reason, (2, "edit.creator-not-read-yet"));
    // The store answers: the creator's thread reads the record, and the same edit commits.
    std::fs::remove_file(&bucket).unwrap();
    std::fs::rename(&away, &bucket).unwrap();
    assert_eq!(
        s.line("creator: ", 120),
        format!("creator: {}", principal_text(c))
    );
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 3, got.version, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    println!("R17: the creator's edit once the store answers: {got:?}");
    assert_eq!(got.kind, 1, "the creator's wall commits: {got:?}");
    let (told, _) = send(&mut ws, ask(4)).await;
    assert_eq!(told.kind, 6, "the kept edits: {told:?}");
}

/// #8862: the clock thread never waits for the directory's store to know the creator: with a store that has stopped
/// answering, the creator is told its kept edits, and a Soul's question is answered, as fast as with a quick one.
#[tokio::test(flavor = "multi_thread")]
async fn a_question_of_the_kept_edits_never_waits_for_the_store() {
    use directoryd::directory::s3::S3;
    use directoryd::directory::stand_in::{KEY_ID, StandIn};
    const SECRET: &str = "stand-in-secret";
    let d = scratch("kept-stalled");
    let text = testworld::generate(1, 0).expect("the test world").text;
    let w = seed(&d, &text, 1, (-40, 30));
    let (c, creator) = creator(0xc7);
    let store = StandIn::start(1000).expect("a stand-in");
    let spec = format!("{}/directory", store.url("souls"));
    let var = |k: &str| match k {
        "AWS_ACCESS_KEY_ID" => KEY_ID.to_owned(),
        "AWS_SECRET_ACCESS_KEY" => SECRET.to_owned(),
        _ => String::new(),
    };
    record_in(&S3::from_url(&spec, var).unwrap(), &w, c);
    let socket = d.join("s");
    let env = [
        ("AWS_ACCESS_KEY_ID", KEY_ID),
        ("AWS_SECRET_ACCESS_KEY", SECRET),
    ];
    let s = serve_store(&w, &socket, Some(&spec), &env);
    let named = s.line("creator: ", 60);
    assert_eq!(named, format!("creator: {}", principal_text(c)));
    s.line("listening ", 60);
    let soul = Actor::Soul(w.souls[0]);
    let (url, tokens) = gateway(&socket, &[creator, soul]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let mut theirs = sign_in(&url, &tokens[1]).await;
    let ask = |actor, sequence| asked_intent(&w, actor, sequence, 0, &Asked::Kept(0));
    let mut took = Vec::new();
    for sequence in [1, 2] {
        if sequence == 2 {
            store.stall_calls(usize::MAX, Duration::from_secs(60), "");
        }
        let begun = Instant::now();
        put(&mut ws, ask(creator, sequence)).await;
        let (got, _) = send(&mut theirs, ask(soul, sequence)).await;
        took.push(begun.elapsed());
        let reason = (got.kind, got.reason.as_str());
        assert_eq!(
            reason,
            (2, "edit.not-the-creator"),
            "a Soul is told nothing"
        );
        let told = read_answer(&next(&mut ws).await);
        assert_eq!(told.kind, 6, "the creator is told: {told:?}");
        took.push(begun.elapsed());
    }
    println!(
        "#8862: answered with a quick store {:?}, a stalled one {:?}",
        &took[..2],
        &took[2..]
    );
    // A store read on the way would take the client's whole 5 s at least.
    let most = took[1] + Duration::from_secs(2);
    assert!(
        took[2] < most && took[3] < most,
        "no wait for the store: {took:?}"
    );
}

#[tokio::test(flavor = "multi_thread")]
async fn g1e_a1_the_worlds_record_names_its_one_creator() {
    let d = scratch("g1e");
    let w = seed(
        &d,
        &testworld::generate(1, 0).expect("the test world").text,
        1,
        (-40, 30),
    );
    let bucket = d.join("bucket");
    let ((c, creator), (stale, other)) = (creator(0xc0), creator(0xc1));
    static_creator(&w, stale); // Directory authority must override this stale standalone metadata.
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    let named = s.line("creator: ", 60);
    println!("A1: {named}");
    assert_eq!(named, format!("creator: {}", principal_text(c)));
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator, other]).await;
    let mut theirs = sign_in(&url, &tokens[1]).await;
    let (got, _) = send(
        &mut theirs,
        edit_intent(&w, other, 1, 0, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    println!("A1: another creator's edit: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.not-the-creator"));
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, got.version, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    println!("A1: the record's creator's edit: {got:?}");
    assert_eq!(got.kind, 1, "the creator's wall commits: {got:?}");
    std::fs::remove_file(bucket.join(NameRecord::key("g1e")))
        .expect("revoke the test world's creator");
    assert_eq!(
        s.line("creator: ", 60),
        "creator: none",
        "the live directory reader observes revocation"
    );
    for (socket, actor) in [(&mut ws, creator), (&mut theirs, other)] {
        let (refused, _) = send(
            socket,
            edit_intent(&w, actor, 2, got.version, wall(&w, -25 * M, 30 * M)),
        )
        .await;
        assert_eq!(
            (refused.kind, refused.reason.as_str()),
            (2, "edit.not-the-creator"),
            "neither the revoked creator nor stale metadata may edit"
        );
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn g7b_standalone_metadata_creator_still_edits_without_a_directory() {
    let d = scratch("g7b-standalone");
    let w = seed(&d, &testworld::generate(1, 0).unwrap().text, 1, (-40, 30));
    let (id, actor) = creator(0xc2);
    static_creator(&w, id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[actor]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, actor, 1, 0, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    assert_eq!(
        got.kind, 1,
        "the explicit standalone creator's wall commits: {got:?}"
    );
}

/// The rows of the public event index in the world's history export, as its archiver thread has written them so far.
fn public_rows(w: &Seeded) -> Vec<replica::history::events::Row> {
    let mut files = Vec::new();
    let events = w.dir.join("history/history/everyone/events");
    for day in std::fs::read_dir(&events).into_iter().flatten().flatten() {
        let p = day.path();
        // A `.tmp` is an index being written (`view_out::write_whole`), renamed over its key once whole: the
        // origin never serves it, and reading it beside its key reads each row twice.
        if p.extension().is_some_and(|x| x == "tmp") {
            continue;
        }
        if p.is_dir() {
            files.extend(
                std::fs::read_dir(&p)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|h| h.path())
                    .filter(|h| h.extension().is_none_or(|x| x != "tmp")),
            );
        } else {
            files.push(p);
        }
    }
    files
        .iter()
        .filter_map(|f| replica::history::events::EventIndex::read(&std::fs::read(f).ok()?).ok())
        .flat_map(|x| x.rows)
        .collect()
}

/// #5006 row 14 (N2's test world, in CI): a creator's edit and its undo, through a real gateway, reach the world's
/// public event index as its archiver thread writes it into the history export the page reads (nothing asks the
/// world): a `souls:placed` row, the wall's own `souls:made` and a `souls:undone` row, each by the creator, the undo's after
/// the edit's.
#[tokio::test(flavor = "multi_thread")]
async fn row14_a_creators_edit_and_its_undo_reach_the_public_event_index() {
    let d = scratch("row14");
    let w = seed(
        &d,
        &testworld::generate(1, 0).expect("the test world").text,
        1,
        (-40, 30),
    );
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    assert_eq!(
        s.line("creator: ", 60),
        format!("creator: {}", principal_text(c))
    );
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, 0, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    assert_eq!(got.kind, 1, "the creator's wall commits: {got:?}");
    let (got, _) = send(
        &mut ws,
        asked_intent(&w, creator, 2, got.version, &Asked::Undo),
    )
    .await;
    assert_eq!(got.kind, 1, "and is undone: {got:?}");
    // The open day's index is written at most every 5 s while parts come (`serve.rs` `VIEWS_EVERY`): read every
    // object of it in the export until the creator's two rows are there.
    let creators = || -> Vec<(i64, String)> {
        let mut rows: Vec<(i64, String)> = public_rows(&w)
            .into_iter()
            .filter(|r| r.actor == creator)
            .map(|r| (r.at, r.kind.as_str().to_owned()))
            .collect();
        rows.sort();
        rows
    };
    let end = Instant::now() + Duration::from_secs(60);
    let rows = loop {
        let rows = creators();
        if rows.iter().any(|(_, k)| k == "souls:undone") || Instant::now() > end {
            break rows;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    println!("row 14: the creator's rows in the public event index: {rows:?}");
    let kinds: Vec<&str> = rows.iter().map(|(_, k)| k.as_str()).collect();
    // The wall placed has a row of its own beside the edit's, which names the ground it was placed in (#8801).
    assert_eq!(
        kinds,
        ["souls:made", "souls:placed", "souls:undone"],
        "{rows:?}"
    );
    assert_eq!(rows[0].0, rows[1].0, "one edit: {rows:?}");
    assert!(rows[1].0 < rows[2].0, "the undo after the edit: {rows:?}");
}

/// #8837: a served world tells its archiver which kinds are closed containers, so nothing of a mug that its creator
/// puts in a chest, and takes out by an undo, is in the public event index; the same mug in the open is.
#[tokio::test(flavor = "multi_thread")]
async fn row14_what_is_put_in_a_closed_chest_stays_out_of_the_public_event_index() {
    let d = scratch("row14-chest");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for (folder, file) in [("storage", "chest.json"), ("food", "coffee_mug.json")] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../content/kinds")
                .join(folder)
                .join(file),
            entries.join(file),
        )
        .unwrap();
    }
    let facts = testworld::generate(1, 0).unwrap().text;
    let w = seed_entries(&d, &facts, 1, (-40, 30), Some(&entries));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc7);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let (_, rules) = served_copy(&w);
    let pinned = |plain: &str| {
        let full = |k: &&String| replica::world_model::plain(k) == plain;
        rules.kinds.keys().find(full).expect("pinned").clone()
    };
    let (chest, mug) = (pinned("eden:chest"), pinned("eden:coffee_mug"));
    let inside = *rules.kinds[&chest].slots.keys().next().expect("its slot");
    let place = |kind: &str, parent: Id, slot: Option<u64>, x: i64| Op::Place {
        name: 1,
        kind: Name::new(kind).unwrap(),
        parent: Ref::Node(parent),
        at: Spot {
            slot,
            position: slot.map_or(Vec3::new(x, 0, 30 * M), |_| Vec3::ZERO),
            orientation: Quat::IDENTITY,
            support: slot.map_or(
                Support::Surface {
                    surface: parent,
                    height: 0,
                },
                |_| Support::Slot,
            ),
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let op = place(&chest, w.ground, None, -30 * M);
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, op)).await;
    assert_eq!(got.kind, 1, "a chest on the ground: {got:?}");
    let chest = got.names[&1];
    let op = place(&mug, w.ground, None, -26 * M);
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 2, got.version, op)).await;
    assert_eq!(got.kind, 1, "a mug on the ground: {got:?}");
    let open = got.names[&1];
    let op = place(&mug, chest, Some(inside), 0);
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 3, got.version, op)).await;
    assert_eq!(got.kind, 1, "a mug in the chest: {got:?}");
    let hidden = got.names[&1];
    let (got, _) = send(
        &mut ws,
        asked_intent(&w, creator, 4, got.version, &Asked::Undo),
    )
    .await;
    assert_eq!(got.kind, 1, "and out of it, undone: {got:?}");
    // Last, what everyone may see: once its row is there, so are those of all that went before.
    let op = Op::Remove {
        node: Ref::Node(open),
    };
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 5, got.version, op)).await;
    assert_eq!(got.kind, 1, "the open mug is removed: {got:?}");
    let end = Instant::now() + Duration::from_secs(60);
    let rows = loop {
        let mut rows = public_rows(&w);
        rows.retain(|r| r.actor == creator);
        rows.sort_by_key(|r| r.at);
        if rows.iter().any(|r| r.kind.as_str() == "souls:removed") || Instant::now() > end {
            break rows;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    let told: Vec<(&str, Id)> = rows.iter().map(|r| (r.kind.as_str(), r.node)).collect();
    assert!(
        told.iter().all(|(_, n)| *n != hidden),
        "the hidden mug {hidden:?} is never named: {told:?}"
    );
    assert_eq!(
        told,
        [
            ("souls:placed", w.ground),
            ("souls:made", chest),
            ("souls:placed", w.ground),
            ("souls:made", open),
            ("souls:removed", open),
        ],
        "the open ground's edits, and nothing at the chest"
    );
}

/// #8862: the creator is told of an edit in a closed chest, on its own signed-in connection, while the world keeps it
/// for undo, with what the undo took back; another creator and a Soul are refused, a connection that signs in as nobody
/// is given no answer, and the question leaves nothing behind: the world's version, the public index and the whole
/// public history stay as they were without it.
#[tokio::test(flavor = "multi_thread")]
async fn a_hidden_edit_is_told_to_its_creator_alone() {
    use replica::edit::kept::{Did, Edit, State};
    let d = scratch("own-edits");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for (folder, file) in [("storage", "chest.json"), ("food", "coffee_mug.json")] {
        std::fs::copy(
            Path::new(env!("CARGO_MANIFEST_DIR"))
                .join("../../../content/kinds")
                .join(folder)
                .join(file),
            entries.join(file),
        )
        .unwrap();
    }
    let facts = testworld::generate(1, 0).unwrap().text;
    let w = seed_entries(&d, &facts, 1, (-40, 30), Some(&entries));
    let bucket = d.join("bucket");
    let ((c, creator), (_, other)) = (creator(0xc8), creator(0xc9));
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let (_, rules) = served_copy(&w);
    let pinned = |plain: &str| {
        let full = |k: &&String| replica::world_model::plain(k) == plain;
        Name::new(rules.kinds.keys().find(full).expect("pinned")).unwrap()
    };
    let (chest, mug) = (pinned("eden:chest"), pinned("eden:coffee_mug"));
    let inside = *rules.kinds[chest.as_str()]
        .slots
        .keys()
        .next()
        .expect("its slot");
    let soul = Actor::Soul(w.souls[0]);
    let (url, tokens) = gateway(&socket, &[creator, other, soul]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let op = |kind: &Name, parent: Id, at: Spot| Op::Place {
        name: 1,
        kind: kind.clone(),
        parent: Ref::Node(parent),
        at,
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let on_the_ground = Spot {
        slot: None,
        position: Vec3::new(-30 * M, 0, 30 * M),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: w.ground,
            height: 0,
        },
    };
    let in_the_slot = Spot {
        slot: Some(inside),
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Slot,
    };
    let placed = op(&chest, w.ground, on_the_ground);
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, placed)).await;
    assert_eq!(got.kind, 1, "a chest on the ground: {got:?}");
    let chest = got.names[&1];
    let placed = op(&mug, chest, in_the_slot);
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 2, got.version, placed)).await;
    assert_eq!(got.kind, 1, "a mug in the chest: {got:?}");
    let hidden = got.names[&1];

    let ask = |actor: Actor, sequence: u64| {
        asked_intent(&w, actor, sequence, got.version, &Asked::Kept(0))
    };
    let told = |v: &Value| -> (Vec<Edit>, Got) {
        let Value::Map(f) = v else { panic!("a frame") };
        let Some(Value::Map(a)) = f.get(&2) else {
            panic!("an answer")
        };
        let Some(Value::Array(edits)) = a.get(&4) else {
            panic!("the kept edits, not {a:?}")
        };
        assert_eq!(a.get(&5), Some(&Value::Uint(0)), "none older");
        let edits = edits.iter().map(|e| Edit::read(e).expect("an edit"));
        (edits.collect(), read_answer(v))
    };
    put(&mut ws, ask(creator, 3)).await;
    let (edits, answer) = told(&next(&mut ws).await);
    assert_eq!((answer.kind, edits.len()), (6, 2));
    let thing = &edits[0].things[0];
    assert_eq!(
        (thing.did, thing.node, thing.closed),
        (Did::Placed, hidden, true)
    );
    assert_eq!(thing.kind.as_str(), "eden:coffee_mug");
    assert_eq!(thing.parent.as_ref().expect("in the chest").0, chest);
    let open = &edits[1].things[0];
    assert_eq!((open.node, open.closed), (chest, false));

    // Nobody else is told: not another creator, not a Soul, and not one who signs in as nobody.
    for (actor, token) in [(other, &tokens[1]), (soul, &tokens[2])] {
        let mut theirs = sign_in(&url, token).await;
        for sequence in [1, 2] {
            let (got, _) = send(&mut theirs, ask(actor, sequence)).await;
            assert_eq!(
                (got.kind, got.reason.as_str()),
                (2, "edit.not-the-creator"),
                "{actor:?}"
            );
        }
        // Nor under the creator's name on its own connection.
        let (got, _) = send(&mut theirs, ask(creator, 9)).await;
        assert_eq!((got.kind, got.reason.as_str()), (2, "intent-not-granted"));
    }
    let (mut nobody, _) = tokio_tungstenite::connect_async(&url).await.unwrap();
    let hello = Hello {
        protocol: PROTOCOL,
        build: BUILD.to_vec(),
        refused: None,
        other: None,
    };
    put(&mut nobody, hello.to_bytes().unwrap()).await;
    next(&mut nobody).await;
    let empty = encode(&Value::Map(BTreeMap::new())).unwrap();
    put(&mut nobody, empty).await;
    let _ = nobody.send(Message::Binary(ask(creator, 10).into())).await;
    while let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_secs(5), nobody.next()).await {
        if let Message::Binary(b) = m {
            let Value::Map(f) = decode(&b).unwrap().value else {
                panic!("a frame")
            };
            assert!(!f.contains_key(&2), "nobody is answered: {f:?}");
        }
    }

    // The undo, and what it took back: its receipt lists its own entries, to its asker alone.
    let mut theirs = sign_in(&url, &tokens[2]).await;
    let undo = asked_intent(&w, creator, 11, got.version, &Asked::Undo);
    let (undone, _) = send(&mut ws, undo.clone()).await;
    assert_eq!(undone.kind, 1, "undone: {undone:?}");
    while let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_secs(2), theirs.next()).await {
        if let Message::Binary(b) = m {
            let heard = decode(&b).unwrap().value;
            let answer = matches!(&heard, Value::Map(f) if f.contains_key(&2));
            assert!(!answer, "a Soul hears nothing of the undo: {heard:?}");
        }
    }
    put(&mut ws, ask(creator, 12)).await;
    let (now, answer) = told(&next(&mut ws).await);
    assert_eq!(
        (now[0].state, &now[0].things),
        (State::Undone, &edits[0].things)
    );
    assert_eq!(
        undone.entries,
        [now[0].first],
        "the receipt says which edit"
    );
    assert_eq!((now[0].by, now[0].turned_by), (Some(c), Some(c)));
    assert_eq!(answer.version, undone.version, "a question writes nothing");

    // The public history, once the last edit's row is there: no word of the mug in any file it serves.
    let gone = Op::Remove {
        node: Ref::Node(chest),
    };
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 13, undone.version, gone)).await;
    assert_eq!(got.kind, 1, "the chest is removed: {got:?}");
    let end = Instant::now() + Duration::from_secs(60);
    let rows = loop {
        let mut rows = public_rows(&w);
        rows.retain(|r| r.actor == creator);
        rows.sort_by_key(|r| r.at);
        if rows.iter().any(|r| r.kind.as_str() == "souls:removed") || Instant::now() > end {
            break rows;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    };
    let public: Vec<(&str, Id)> = rows.iter().map(|r| (r.kind.as_str(), r.node)).collect();
    assert_eq!(
        public,
        [
            ("souls:placed", w.ground),
            ("souls:made", chest),
            ("souls:removed", chest),
        ],
        "the public history learns nothing of the mug {hidden:?}, its undo or the questions"
    );

    // The undo sent again is answered by its kept receipt, the same bytes after a restart; the edits kept are gone.
    let again = |bytes: &[u8]| {
        let mut s = connect_socket(&socket);
        s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(bytes).unwrap();
        let mut len = [0u8; 4];
        s.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).expect("an answer");
        let Value::Map(mut f) = decode(&frame).unwrap().value else {
            panic!("a frame")
        };
        f.remove(&3); // when this sending of it passed each stage
        Value::Map(f)
    };
    let first = again(&undo);
    let read = read_answer(&first);
    assert_eq!(
        (read.kind, read.version, &read.entries),
        (1, undone.version, &undone.entries)
    );
    drop(s);
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    assert_eq!(again(&undo), first, "the same receipt after a restart");
    let none = again(&ask(creator, 14));
    assert!(told(&none).0.is_empty(), "a start keeps no edits for undo");
}

/// #3923: BUILDSAFE on a served world, in CI (N2's test world, no Eden facts): a wall where a Soul stands, once its
/// first act has born it, is refused `edit.would-bury` by the record's creator, and the same wall beside it commits.
#[tokio::test(flavor = "multi_thread")]
async fn g1e_buildsafe_refuses_a_wall_on_a_standing_soul_on_the_test_world() {
    let d = scratch("g1e-buildsafe");
    let w = seed(&d, &testworld::generate(1, 0).unwrap().text, 1, (-40, 30));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    // No Soul stands in a world until it acts (C3): the Soul's walk births its body and ends where it stands.
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (sx, sz) = (-37 * M, 30 * M);
    walk(&mut souls, &w, w.souls[0], 1, sx, sz);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul's walk ends: {got:?}");
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, wall(&w, sx, sz))).await;
    println!("a wall where the Soul stands: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 2, got.version, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    assert_eq!(got.kind, 1, "a wall where no Soul stands commits: {got:?}");
}

/// BUILDSAFE for a thing placed new: a creator places a bench (a boot kind, `eden:bench`, with no fields, as the old
/// page and `souls-god place` send it), so it has no solids of its own at edit time. Its footprint is its kind's
/// bounds (`geometry.bounds_mm`), judged before it commits: on a standing Soul it is refused `edit.would-bury`
/// naming the Soul; beside the Soul it commits, standing as its bounds say.
#[tokio::test(flavor = "multi_thread")]
async fn a_placed_bench_on_a_standing_soul_is_refused_and_beside_it_commits() {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(a)) = (k.as_str(), v) {
            a.push(
                json::parse(&format!(
                    r#"{{"ref": "core-bench@1", "hash": "{}", "name": "core:bench", "form": "point", "layer": "solid",
                        "door": false, "mesh": false, "slots": 2}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-bench@1"))
                ))
                .unwrap(),
            );
        }
    }
    let d = scratch("bury-placed");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/seating/bench.json"),
        entries.join("bench.json"),
    )
    .unwrap();
    let w = seed_entries(&d, &f.to_json(), 1, (-40, 30), Some(&entries));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc1);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (sx, sz) = (-37 * M, 30 * M);
    walk(&mut souls, &w, w.souls[0], 1, sx, sz);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul's walk ends: {got:?}");
    let (_, rules) = served_copy(&w);
    let bench = rules
        .kinds
        .keys()
        .find(|k| replica::world_model::plain(k) == "eden:bench")
        .expect("the world pins eden:bench")
        .clone();
    let place = |x: i64, z: i64| Op::Place {
        name: 1,
        kind: Name::new(&bench).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, place(sx, sz))).await;
    println!("a bench placed where the Soul stands: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 2, got.version, place(-30 * M, 30 * M)),
    )
    .await;
    assert_eq!(got.kind, 1, "a bench beside the Soul commits: {got:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let placed = t.node(t.handle(got.names[&1]).unwrap()).unwrap();
    assert!(
        placed.fields().contains_key(&import_eden::F_SOLIDS),
        "the placed bench stands as its kind's bounds say"
    );
    // Its outline leaves its seats usable: the Soul walks to the bench (7 m), sits on it and rises.
    let bench = got.names[&1];
    let act = |s: &mut UnixStream, sequence: u64, verb: &str, target: Option<Id>| {
        let i = Intent {
            actor: Actor::Soul(w.souls[0]),
            verb: Name::new(verb).unwrap(),
            target: target.map(Target::Node),
            parameters: BTreeMap::new(),
            sequence,
            basis: basis(w.root.scope(), 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        socket_end(s)
    };
    walk(&mut souls, &w, w.souls[0], 2, -30 * M, 31_500_000);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul walks to the bench: {got:?}");
    let sat = act(&mut souls, 3, "eden:sit", Some(bench));
    println!("the Soul sits on the placed bench: {sat:?}");
    assert_eq!(sat.kind, 1, "the Soul sits on the placed bench: {sat:?}");
    let rose = act(&mut souls, 4, "eden:rise", None);
    assert_eq!(rose.kind, 1, "the Soul rises from it: {rose:?}");
}

/// #8726 case 3: a creator moves a bench 9 m, undoes the move and redoes it; after each, a Soul sits on the bench where
/// it then stands and rises. No step of the body is over [`body_steps::STEP`].
#[tokio::test(flavor = "multi_thread")]
async fn i8726_a_bench_moved_undone_and_redone_is_sat_on_where_it_stands() {
    let d = scratch("undo-seat");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/seating/bench.json"),
        entries.join("bench.json"),
    )
    .unwrap();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(a)) = (k.as_str(), v) {
            a.push(json::parse(r#"{"ref":"core-bench@1","hash":"8989898989898989898989898989898989898989898989898989898989898989","name":"core:bench","form":"point"}"#).unwrap());
        }
    }
    let w = seed_entries(&d, &f.to_json(), 1, (-40, 30), Some(&entries));
    let (id, creator) = creator(0xc9);
    static_creator(&w, id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -37 * M, 34 * M);
    assert_eq!(socket_end(&mut souls).kind, 1, "the Soul is born and walks");
    let (_, rules) = served_copy(&w);
    let kind = rules
        .kinds
        .keys()
        .find(|k| replica::world_model::plain(k) == "eden:bench")
        .expect("the world pins eden:bench")
        .clone();
    let at = |x: i64| Spot {
        slot: None,
        position: Vec3::new(x, 0, 30 * M),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: w.ground,
            height: 0,
        },
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    // The world's version as last told: a sit changes the bench too, so the next edit names the one after it.
    let version = std::cell::Cell::new(0);
    let mut sequence = 0;
    let mut go = async |ws: &mut Ws, what: &str, asked: Asked| {
        sequence += 1;
        let got = send(
            ws,
            asked_intent(&w, creator, sequence, version.get(), &asked),
        )
        .await
        .0;
        assert_eq!(got.kind, 1, "{what}: {got:?}");
        version.set(got.version);
        got
    };
    let place = Op::Place {
        name: 1,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: at(-30 * M),
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let got = go(&mut ws, "placed", Asked::Batch(vec![place], None)).await;
    let bench = got.names[&1];
    let mut asked = 1;
    let mut sit_and_rise = |souls: &mut UnixStream, when: &str| {
        for (verb, target) in [("eden:sit", Some(bench)), ("eden:rise", None)] {
            asked += 1;
            let i = Intent {
                actor: Actor::Soul(w.souls[0]),
                verb: Name::new(verb).unwrap(),
                target: target.map(Target::Node),
                parameters: BTreeMap::new(),
                sequence: asked,
                basis: basis(w.root.scope(), 0),
                expiry: answers::now() + 120_000_000,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            };
            let bytes = encode(&i.to_value()).unwrap();
            souls
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            souls.write_all(&bytes).unwrap();
            let got = socket_end(souls);
            assert_eq!(got.kind, 1, "{when}, {verb}: {got:?}");
            version.set(got.version);
        }
    };
    sit_and_rise(&mut souls, "placed");
    let shift = Op::Move {
        node: Ref::Node(bench),
        at: at(-21 * M),
    };
    go(&mut ws, "moved", Asked::Batch(vec![shift], None)).await;
    sit_and_rise(&mut souls, "moved");
    go(&mut ws, "undone", Asked::Undo).await;
    sit_and_rise(&mut souls, "undone");
    go(&mut ws, "redone", Asked::Redo).await;
    sit_and_rise(&mut souls, "redone");
    drop(s);

    let (copy, _) = served_copy(&w);
    let body = births(&w)[0].0;
    let rows = body_steps::rows(&w.dir, copy.tree(), &[bench], body);
    let (found, longest) = body_steps::jumps(&rows);
    println!(
        "{} rows; longest step {longest} µm; jumps {}",
        rows.len(),
        found.len()
    );
    assert!(found.is_empty(), "{}", found.join("\n"));
    assert!(rows.iter().filter(|r| r.seat == Some(bench)).count() >= 4);
}

/// #6371 (A1, A3): a creator's place of a thing whose kind has timed fields writes them at the commit's tick. World
/// time is real time (µs from the Unix epoch), so a world's clock is decades past time zero: on main a potted plant
/// placed now read `water` 0 at once (its entry's default counted from time zero). Here the served log holds the
/// placed plant's `water` (field 28) as `[4000000, -15, t]` with `t` the commit's time, so it reads full at once and
/// 3,910,000 a hundred minutes later; every reader of the stream (needs, effects, the page) reads that stored field.
#[tokio::test(flavor = "multi_thread")]
async fn a_placed_thing_reads_its_timed_fields_from_its_place_not_from_time_zero() {
    use replica::timed::{Bounds, Timed};
    let f = testworld::generate(1, 0).unwrap().text;
    let d = scratch("timed-place");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/garden/potted_plant.json"),
        entries.join("potted_plant.json"),
    )
    .unwrap();
    let w = seed_entries(&d, &f, 1, (-40, 30), Some(&entries));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc6);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let (_, rules) = served_copy(&w);
    let plant = rules
        .kinds
        .keys()
        .find(|k| replica::world_model::plain(k) == "eden:potted_plant")
        .expect("the world pins eden:potted_plant")
        .clone();
    let place = Op::Place {
        name: 1,
        kind: Name::new(&plant).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(-30 * M, 0, 30 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let before = answers::now();
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, place)).await;
    let after = answers::now();
    assert_eq!(got.kind, 1, "the plant's place commits: {got:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let placed = t.node(t.handle(got.names[&1]).unwrap()).unwrap();
    let water = Timed::from_value(placed.fields().get(&28).expect("water is stored"))
        .expect("three numbers");
    let ripening = Timed::from_value(placed.fields().get(&30).expect("ripening is stored"))
        .expect("three numbers");
    println!("the placed plant's water {water:?}, ripening {ripening:?}");
    assert_eq!((water.value, water.per_s), (4_000_000, -15));
    assert_eq!((ripening.value, ripening.per_s), (0, 1));
    // The commit's tick, by the world's clock (real time carried on by the monotonic clock): within a second's slack.
    assert!(
        (before - 1_000_000..=after).contains(&water.set_us),
        "set at the commit's tick, {} not in {before}..{after}",
        water.set_us
    );
    assert_eq!(ripening.set_us, water.set_us);
    let bounds = Bounds {
        min: Some(0),
        max: Some(4_000_000),
    };
    assert_eq!(
        water.at(bounds, water.set_us),
        Ok(4_000_000),
        "full at once"
    );
    assert_eq!(
        water.at(bounds, water.set_us + 6_000_000_000),
        Ok(3_910_000),
        "a hundred minutes later"
    );
    // The entry's default as written (set at time zero), as main read an unwritten field: dry.
    let zero = Timed { set_us: 0, ..water };
    assert_eq!(zero.at(bounds, water.set_us), Ok(0), "main's reading");
}

/// #6780: the same rule for a kind the creator defines (a `souls:kind` node the world holds, in no entry). A creator
/// defines a fountain whose `level` (field 28) holds 2,000,000 and runs down 10 a second, then places one: the served
/// log holds its `level` as `[2000000, -10, t]` with `t` the commit's tick, so it reads full at once and 1,940,000 a
/// hundred minutes later, not empty as if made at world time zero.
#[tokio::test(flavor = "multi_thread")]
async fn a_creators_kind_reads_its_timed_fields_from_its_place_not_from_time_zero() {
    use replica::kinds::defined;
    use replica::timed::{Bounds, Timed};
    let f = testworld::generate(1, 0).unwrap().text;
    let d = scratch("timed-defined");
    let w = seed_entries(&d, &f, 1, (-40, 30), None);
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc7);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let record = r#"{"format":"souls-entry/1","kind":"garden:fountain","owner":"thing","state":{"level":{"n":28,"type":"timed","unit":"mg","default":{"value":2000000,"per_s":-10,"set_us":0},"min":0,"max":2000000,"audience":{"rule":"everyone"}}},"geometry":{"bounds_mm":[800,900,800]},"text":{"name":"fountain"}}"#;
    let full = defined::read(record.as_bytes(), &|_| false).unwrap().full;
    let define = Op::Place {
        name: 1,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: Spot {
            slot: None,
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(record.as_bytes().to_vec()))]),
    };
    let place = Op::Place {
        name: 1,
        kind: Name::new(&full).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(-30 * M, 0, 30 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, define)).await;
    assert_eq!(got.kind, 1, "the fountain's definition commits: {got:?}");
    let before = answers::now();
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 2, got.version, place)).await;
    let after = answers::now();
    assert_eq!(got.kind, 1, "the fountain's place commits: {got:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let placed = t.node(t.handle(got.names[&1]).unwrap()).unwrap();
    assert_eq!(
        placed.kind().as_str(),
        full,
        "a thing of the creator's kind"
    );
    let level = Timed::from_value(placed.fields().get(&28).expect("level is stored"))
        .expect("three numbers");
    println!("the placed fountain's level {level:?}");
    assert_eq!((level.value, level.per_s), (2_000_000, -10));
    assert!(
        (before - 1_000_000..=after).contains(&level.set_us),
        "set at the commit's tick, {} not in {before}..{after}",
        level.set_us
    );
    let bounds = Bounds {
        min: Some(0),
        max: Some(2_000_000),
    };
    assert_eq!(
        level.at(bounds, level.set_us),
        Ok(2_000_000),
        "full at once"
    );
    assert_eq!(
        level.at(bounds, level.set_us + 6_000_000_000),
        Ok(1_940_000),
        "a hundred minutes later"
    );
}

/// #6732: a thing placed along a line (`god place <kind> --path …`) sits at the open ground's origin with its line and
/// outline in the world's frame, and is judged where that shape runs, not by its kind's bounds about the origin. With
/// the only Soul at the origin, one placed 30 m away commits. One placed along a line through the Soul is refused
/// `edit.would-bury`: a line alone, at its width, where the Soul stands 20 m from the origin; and a line and its
/// outline through a bench the Soul sits on.
#[tokio::test(flavor = "multi_thread")]
async fn a_thing_placed_along_a_line_is_judged_where_the_line_runs() {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(a)) = (k.as_str(), v) {
            a.push(
                json::parse(&format!(
                    r#"{{"ref": "core-bench@1", "hash": "{}", "name": "core:bench", "form": "point", "layer": "solid",
                        "door": false, "mesh": false, "slots": 2}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-bench@1"))
                ))
                .unwrap(),
            );
        }
    }
    let d = scratch("bury-line");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/seating/bench.json"),
        entries.join("bench.json"),
    )
    .unwrap();
    let w = seed_entries(&d, &f.to_json(), 1, (4, 4), Some(&entries));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc2);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (_, rules) = served_copy(&w);
    let kind = rules
        .kinds
        .keys()
        .find(|k| replica::world_model::plain(k) == "eden:bench")
        .expect("the world pins the kind")
        .clone();
    let pts = |p: &[[i64; 2]]| {
        Value::Array(
            p.iter()
                .map(|q| Value::Array(q.iter().map(|&v| int(v)).collect()))
                .collect(),
        )
    };
    let place = |at: Vec3, fields: BTreeMap<u64, Value>| Op::Place {
        name: 1,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields,
    };
    // Along z = `z` m from x = `x0` m to `x1` m, 1 m wide, as the creator client sends `--path … --width 1` (mm): its
    // line, and its outline when `outline`.
    let along = |x0: i64, x1: i64, z: i64, outline: bool| {
        let (x0, x1, z) = (x0 * 1000, x1 * 1000, z * 1000);
        let mut fields = BTreeMap::from([
            (import_eden::F_LINE, pts(&[[x0, z], [x1, z]])),
            (import_eden::F_LINE_WIDTH, int(1_000)),
        ]);
        if outline {
            fields.insert(
                import_eden::F_OUTLINE,
                pts(&[[x0, z - 500], [x1, z - 500], [x1, z + 500], [x0, z + 500]]),
            );
        }
        place(Vec3::new(0, 0, 0), fields)
    };
    let act = |s: &mut UnixStream, sequence: u64, verb: &str, target: Option<Id>| {
        let i = Intent {
            actor: Actor::Soul(w.souls[0]),
            verb: Name::new(verb).unwrap(),
            target: target.map(Target::Node),
            parameters: BTreeMap::new(),
            sequence,
            basis: basis(w.root.scope(), 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        socket_end(s)
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    // The Soul at the origin, where the shaped thing's node stands: a line 30 m away commits.
    walk(&mut souls, &w, w.souls[0], 1, 0, 0);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul walks to the origin: {got:?}");
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, 0, along(-25, -20, 30, true)),
    )
    .await;
    assert_eq!(
        got.kind, 1,
        "placed along a line 30 m from the Soul: {got:?}"
    );
    // The Soul at (20, 0) m: a line alone through it, at its width, is refused.
    walk(&mut souls, &w, w.souls[0], 2, 20 * M, 0);
    let got_walk = socket_end(&mut souls);
    assert_eq!(got_walk.kind, 1, "the Soul walks to (20, 0): {got_walk:?}");
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 2, got.version, along(15, 25, 0, false)),
    )
    .await;
    println!("placed along a line alone through the Soul: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));
    // The Soul seated on a bench at (20, 6) m: a line and its outline through the bench are refused.
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            3,
            got.version,
            place(Vec3::new(20 * M, 0, 6 * M), BTreeMap::new()),
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "a bench beside the Soul commits: {got:?}");
    let bench = got.names[&1];
    walk(&mut souls, &w, w.souls[0], 3, 20 * M, 7_500_000);
    let got_walk = socket_end(&mut souls);
    assert_eq!(
        got_walk.kind, 1,
        "the Soul walks to the bench: {got_walk:?}"
    );
    let sat = act(&mut souls, 4, "eden:sit", Some(bench));
    assert_eq!(sat.kind, 1, "the Soul sits on the bench: {sat:?}");
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 4, got.version, along(15, 25, 6, true)),
    )
    .await;
    println!("placed along a line through the seated Soul's bench: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));
}

/// A thing on the open ground at the origin whose solids are `boxes`, each `[cx, cz, hx, hz]` mm (its middle and half
/// sizes), 2.5 m tall: a wall, a pen or a block.
fn solids(w: &Seeded, boxes: &[[i64; 4]]) -> Op {
    let mut op = wall(w, 0, 0);
    if let Op::Place { fields, .. } = &mut op {
        let boxes = boxes
            .iter()
            .map(|&[cx, cz, hx, hz]| {
                Value::Array(
                    [cx, cz, hx, hz, 0, 0, 2_500, 5, 0]
                        .iter()
                        .map(|&v| int(v))
                        .collect(),
                )
            })
            .collect();
        fields.insert(import_eden::F_SOLIDS, Value::Array(boxes));
    }
    op
}

/// Each body born in the world's log, with its spot on the open ground (µm), in the order born.
fn births(w: &Seeded) -> Vec<(Id, Vec3)> {
    let bytes = std::fs::read(w.dir.join("log")).unwrap();
    let mut out = Vec::new();
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        for e in replica::effects::Part::read(&r).unwrap().effects {
            if let replica::effects::Body::Changes(changes) = e.body {
                for c in changes {
                    if let replica::effects::Change::Create {
                        node, kind, pose, ..
                    } = c.change
                        && kind.as_str().contains("body")
                    {
                        out.push((node, pose.position));
                    }
                }
            }
        }
    }
    out
}

/// #5006 (god-mode audit row 37): the creator names where new Souls arrive, on a served world, with no restart. Set to
/// N2's build site, a joining Soul is born round its middle; an unknown place is refused `edit.arrival-unknown`; the
/// first set is undone and redone; cleared, the next is born round the world's entry. A newcomer is always born where it
/// can walk from: named the square and then walled in round its middle, a Soul is born at the entry, and naming it now
/// is refused `edit.arrival-cut-off`; with no ground within 16 m of its middle, a Soul is born at the entry, and naming
/// it is refused `edit.arrival-no-ground`.
#[tokio::test(flavor = "multi_thread")]
async fn the_creators_arrival_place_holds_for_the_next_birth_and_clears_to_the_entry() {
    let text = testworld::generate(1, 0).unwrap().text;
    let im = import_eden::load(&text).unwrap();
    let place = |id: &str| {
        let t = &im.tree;
        let n = t.node(t.handle(im.nodes[id]).unwrap()).unwrap();
        (
            n.fields()[&import_eden::F_ORIGIN].clone(),
            replica::arrival::middle(n.fields()).expect("the place has an outline"),
        )
    };
    let ((origin, middle), (square_origin, square_middle)) = (place("site"), place("square.area"));
    assert_eq!(square_middle, (0, 0), "the square is round the origin");
    let d = scratch("arrival");
    let w = seed(&d, &text, 4, (-40, 30));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc3);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    // The build site and the square as the served world holds them (each node by the facts' id of it).
    let (site, square) = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let ground = t.handle(w.ground).unwrap();
        let by = |origin: &Value| {
            t.children(ground)
                .unwrap_or_default()
                .iter()
                .filter_map(|&c| t.node(c))
                .find(|n| n.fields().get(&import_eden::F_ORIGIN) == Some(origin))
                .expect("the served world holds the place")
                .id()
        };
        (by(&origin), by(&square_origin))
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let arrival = |to: Value| Op::Set {
        node: Ref::Node(w.root),
        field: replica::arrival::F_ARRIVAL,
        to,
    };
    let nowhere = Id::new(Scope([9; 16]), 1).unwrap();
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, 0, arrival(nowhere.to_value())),
    )
    .await;
    println!("an arrival at no place: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, replica::arrival::UNKNOWN)
    );
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 2, got.version, arrival(w.ground.to_value())),
    )
    .await;
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, replica::arrival::UNKNOWN),
        "the open ground itself is not a place: {got:?}"
    );
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 3, got.version, arrival(site.to_value())),
    )
    .await;
    assert_eq!(got.kind, 1, "the build site is named: {got:?}");
    // The first set added the root's field: its undo sets it back to none (the empty list), and the redo names it again.
    let got = send(
        &mut ws,
        asked_intent(&w, creator, 4, got.version, &Asked::Undo),
    )
    .await
    .0;
    println!("undo of the first arrival: {got:?}");
    assert_eq!(got.kind, 1, "the first arrival is undone: {got:?}");
    let got = send(
        &mut ws,
        asked_intent(&w, creator, 5, got.version, &Asked::Redo),
    )
    .await
    .0;
    assert_eq!(got.kind, 1, "and redone: {got:?}");
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let near = |p: Vec3, (x, z): (i64, i64)| {
        let (dx, dz) = (p.x - x, p.z - z);
        (((dx as f64).powi(2) + (dz as f64).powi(2)).sqrt()) / 1e6
    };
    // A Soul's first act births it (C3); its walk is to a spot near the build site, so it never walks far.
    walk(
        &mut souls,
        &w,
        w.souls[0],
        1,
        middle.0 * 1000 + 3 * M,
        middle.1 * 1000,
    );
    let walked = socket_end(&mut souls);
    assert_eq!(
        walked.kind, 1,
        "the first Soul is born and walks: {walked:?}"
    );
    let born = births(&w);
    assert_eq!(born.len(), 1, "one body born");
    let at_site = near(born[0].1, (middle.0 * 1000, middle.1 * 1000));
    println!(
        "born with the build site named: ({:.2}, {:.2}) m, {at_site:.2} m from its middle ({:.1}, {:.1}) m",
        born[0].1.x as f64 / 1e6,
        born[0].1.z as f64 / 1e6,
        middle.0 as f64 / 1e3,
        middle.1 as f64 / 1e3
    );
    assert!(at_site <= 9.0, "born round the build site: {at_site} m");
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            6,
            walked.version,
            arrival(Value::Array(Vec::new())),
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the arrival is cleared: {got:?}");
    // Each next Soul is born at the entry, and walks a few metres from it.
    let mut at_entry = async |n: usize, to_z: i64, why: &str| {
        walk(&mut souls, &w, w.souls[n], 1, -37 * M, to_z * M);
        let walked = socket_end(&mut souls);
        assert_eq!(
            walked.kind, 1,
            "Soul {n} is born and walks ({why}): {walked:?}"
        );
        let born = births(&w);
        assert_eq!(born.len(), n + 1, "{} bodies born", n + 1);
        let off = near(born[n].1, (-40 * M, 30 * M));
        println!(
            "born {why}: ({:.2}, {:.2}) m, {off:.2} m from the entry (-40, 30) m",
            born[n].1.x as f64 / 1e6,
            born[n].1.z as f64 / 1e6
        );
        assert!(off <= 9.0, "born round the entry ({why}): {off} m");
        walked.version
    };
    let version = at_entry(1, 30, "once cleared").await;
    // The square is named; then walled in round its middle (a pen 8 m across, no Soul in it).
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 7, version, arrival(square.to_value())),
    )
    .await;
    assert_eq!(got.kind, 1, "the square is named: {got:?}");
    let pen = solids(
        &w,
        &[
            [0, 4_000, 4_200, 100],
            [0, -4_000, 4_200, 100],
            [4_000, 0, 100, 4_200],
            [-4_000, 0, 100, 4_200],
        ],
    );
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 8, got.version, pen)).await;
    assert_eq!(got.kind, 1, "the pen is built: {got:?}");
    let penned = got.names[&1];
    let version = at_entry(2, 33, "with the square's middle walled in").await;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 9, version, arrival(square.to_value())),
    )
    .await;
    println!("the square named once walled in: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, replica::arrival::CUT_OFF),
        "{got:?}"
    );
    // The pen gives way to one solid 34 m across over the square's middle: no ground within 16 m of it.
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(
            &w,
            creator,
            10,
            got.version,
            vec![
                Op::Remove {
                    node: Ref::Node(penned),
                },
                solids(&w, &[[0, 0, 17_000, 17_000]]),
            ],
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the square's middle is covered: {got:?}");
    let version = at_entry(3, 27, "with no ground round the square's middle").await;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 11, version, arrival(square.to_value())),
    )
    .await;
    println!("the square named with no ground round its middle: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, replica::arrival::NO_GROUND),
        "{got:?}"
    );
}

/// #5006 review: a host's arrival (`worldd arrival`) walled off from the world's entry never leaves the world unjoinable,
/// and every reach is judged from the entry. The square is the host's arrival; a pen 34 m across round its middle shuts
/// in every spot births try round it (16 m): the next Soul is born round the world's entry, and the creator naming the
/// square is refused `edit.arrival-cut-off` (judged from the entry, not from the host's arrival inside the pen). The pen
/// gives way to one solid over the square's middle, no ground within 16 m of it: the next Soul is born round the entry.
#[tokio::test(flavor = "multi_thread")]
async fn a_hosts_arrival_walled_off_from_the_entry_births_at_the_entry() {
    let text = testworld::generate(1, 0).unwrap().text;
    let square_origin = {
        let im = import_eden::load(&text).unwrap();
        let t = &im.tree;
        let n = t.node(t.handle(im.nodes["square.area"]).unwrap()).unwrap();
        n.fields()[&import_eden::F_ORIGIN].clone()
    };
    let d = scratch("arrival-host");
    let w = seed(&d, &text, 2, (-40, 30));
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["arrival", "--dir"])
        .arg(&w.dir)
        .args(["--place", "square.area"])
        .output()
        .expect("worldd arrival runs");
    assert!(
        out.status.success(),
        "arrival: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc4);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    println!("{}", s.line("worldd: Souls arrive at square.area", 60));
    s.line("listening ", 60);
    let square = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let ground = t.handle(w.ground).unwrap();
        t.children(ground)
            .unwrap_or_default()
            .iter()
            .filter_map(|&c| t.node(c))
            .find(|n| n.fields().get(&import_eden::F_ORIGIN) == Some(&square_origin))
            .expect("the served world holds the square")
            .id()
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let pen = solids(
        &w,
        &[
            [0, 17_000, 17_200, 100],
            [0, -17_000, 17_200, 100],
            [17_000, 0, 100, 17_200],
            [-17_000, 0, 100, 17_200],
        ],
    );
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, pen)).await;
    assert_eq!(got.kind, 1, "the pen is built: {got:?}");
    let penned = got.names[&1];
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut at_entry = async |n: usize, to_z: i64, why: &str| {
        walk(&mut souls, &w, w.souls[n], 1, -37 * M, to_z * M);
        let walked = socket_end(&mut souls);
        assert_eq!(
            walked.kind, 1,
            "Soul {n} is born and walks ({why}): {walked:?}"
        );
        let born = births(&w);
        assert_eq!(born.len(), n + 1, "{} bodies born", n + 1);
        let (dx, dz) = (born[n].1.x + 40 * M, born[n].1.z - 30 * M);
        let off = ((dx as f64).powi(2) + (dz as f64).powi(2)).sqrt() / 1e6;
        println!(
            "born {why}: ({:.2}, {:.2}) m, {off:.2} m from the entry (-40, 30) m",
            born[n].1.x as f64 / 1e6,
            born[n].1.z as f64 / 1e6
        );
        assert!(off <= 9.0, "born round the entry ({why}): {off} m");
        walked.version
    };
    let version = at_entry(0, 30, "with the host's arrival walled off").await;
    let arrival = |to: Value| Op::Set {
        node: Ref::Node(w.root),
        field: replica::arrival::F_ARRIVAL,
        to,
    };
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 2, version, arrival(square.to_value())),
    )
    .await;
    println!("the creator names the square in the host's pen: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, replica::arrival::CUT_OFF),
        "{got:?}"
    );
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(
            &w,
            creator,
            3,
            got.version,
            vec![
                Op::Remove {
                    node: Ref::Node(penned),
                },
                solids(&w, &[[0, 0, 17_000, 17_000]]),
            ],
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the square's middle is covered: {got:?}");
    at_entry(1, 33, "with no ground round the host's arrival").await;
}

/// The Souls' row on Eden: 21 places 2 m apart along x from (x0, z0) m, each clear for 8 m to the north, and the walls'
/// places east of the row (x0 + 44 to x0 + 50 m), all on the open ground.
/// The facts the G1f and K18d served tests build on, and the id of the chair whose kind and fields a creator copies:
/// Eden's (`EDEN_FACTS`, its cabin chair; run with `--release`, as a building's whole-ground rebuild of Eden takes
/// about 15 s in a debug build, past an act's 10 s), else N2's test world with one Eden chair on the square, as the
/// export writes it (`core:chair`, loaded as `eden:chair` to find its entry), so CI runs them without Eden.
fn seat_world() -> (String, &'static str) {
    if let Ok(path) = std::env::var("EDEN_FACTS") {
        return (std::fs::read_to_string(path).unwrap(), "e_0fc49dc9");
    }
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref": "core-chair@1", "hash": "{}", "name": "core:chair", "form": "point", "layer": "solid",
                        "door": false, "mesh": false, "slots": 1}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-chair@1"))
                ))
                .unwrap(),
            ),
            ("things", json::Value::Arr(a)) => a.push(
                json::parse(
                    r#"{"id": "fixture-chair", "def": "core-chair@1", "ref": "core-chair@1", "parent": null,
                        "pose": [25000, 0, 25000, 0], "scale_ppm": 1000000, "name": "a chair on the square",
                        "solids": [[-160, -150, 22, 22, 0, 0, 430, 0, 0], [160, -150, 22, 22, 0, 0, 430, 0, 0],
                                   [-160, 150, 22, 22, 0, 0, 430, 0, 0], [160, 150, 22, 22, 0, 0, 430, 0, 0],
                                   [-200, -190, 20, 20, 0, 465, 915, 0, 0], [200, -190, 20, 20, 0, 465, 915, 0, 0]],
                        "slots": [{"n": 1, "id": "seat", "kind": "seat", "at": [0, 470, 20], "yaw": 0,
                                   "capacity": 1}]}"#,
                )
                .unwrap(),
            ),
            _ => {}
        }
    }
    (f.to_json(), "fixture-chair")
}

fn clear_row(text: &str) -> (i64, i64) {
    let im = import_eden::load(text).expect("Eden loads");
    let ground = im.nodes["ground"];
    let root = im.nodes["world"];
    let header = import_eden::header(root, &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let doors = sim::links::Doors::new(header, im.rules, next);
    let town = sim::walk::town::Town::new(im.tree, ground, doors).expect("the town");
    let surface = &town.surfaces[&ground];
    let frame = replica::pose::Frame {
        node: ground,
        slot: None,
    };
    let id = Id::new(Scope([0x77; 16]), 1).unwrap();
    let ok = |x: i64, z: i64| {
        surface
            .place(id, frame, Vec3::new(x * M, 0, z * M), Quat::IDENTITY)
            .is_ok()
    };
    for r in 0..40 {
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ] {
            let (x0, z0) = (dx * r * 10, dz * r * 10);
            if (0..=25).all(|k| (0..=8).all(|j| ok(x0 + 2 * k, z0 + j))) {
                return (x0, z0);
            }
        }
    }
    panic!("no clear row on Eden's open ground");
}

/// A Soul's wear of the body preset `preset` (B15a), on the world's socket.
fn wear(s: &mut UnixStream, w: &Seeded, body: Id, sequence: u64, preset: &str) {
    let words = BTreeMap::from([(
        worldd::words::WORDS,
        Value::Bytes(preset.as_bytes().to_vec()),
    )]);
    let i = Intent {
        actor: Actor::Soul(body),
        verb: Name::new(skills::wear::VERB).unwrap(),
        target: None,
        parameters: BTreeMap::from([(1, Value::Map(words))]),
        sequence,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
}

/// #6285 on a served Eden through a real gateway: a creator's one-op edits, timed, first with three idle Souls of
/// the standard body, then with the same three wearing a medium, a large and a giant body (the S17 reproduction:
/// each edit took 9.7 to 10.2 s, and of two sent at once one was lost); then two edits sent at the same moment, each
/// answered. `cargo test -p worldd --release --test edit_served eden_6285 -- --ignored --nocapture`.
/// A measure, not a check (#7124): its bar is a wall-clock ratio of two edits of about a tenth of a second each, the
/// three classes' kept guards against the standard's alone, so it depends on the machine. Release build, 9 Dec, a
/// workstation: 150 ms against 201 ms (1.34x) in both of two runs; a hosted runner went over twice. The defect it was
/// written for (#6285: each class's map cut whole, about 4.5 s a class on Eden) is many times over that bar on any
/// machine, and each class's kept guard is checked against the whole rebuild by `sim`'s `edit_classes`.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "a measure: needs the exported Eden facts file; a wall-clock ratio, release build, quiet machine (#7124)"]
async fn eden_6285_edits_with_every_body_class_present_answer_fast() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text =
        std::fs::read_to_string(path).expect("run v2/tools/import-eden/export/export.ts first");
    let (x0, z0) = clear_row(&text);
    let d = scratch("e6285");
    let w = seed(&d, &text, 3, (x0, z0));
    // A catalogue of one preset per class (the world prepares each class's ground at its start, as the served Eden's).
    let preset = |name: &str, size: &str, n: u8| {
        format!(
            r#"{{"preset":"{name}","hash":"{}","size":"{size}","height":1500,"hover":0}}"#,
            format!("{n:02x}").repeat(32)
        )
    };
    let catalogue = format!(
        r#"{{"format":"souls/bodies/1","bodies":[{},{},{}]}}"#,
        preset("medium", "medium", 1),
        preset("large", "large", 2),
        preset("giant", "giant", 3)
    );
    std::fs::write(w.dir.join("bodies.json"), catalogue).unwrap();
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 600);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(120)))
        .unwrap();
    // Three Souls stand 10 m apart on the row (no Soul stands until it acts, C3), idle.
    for (k, &body) in w.souls.iter().enumerate() {
        walk(&mut souls, &w, body, 1, (x0 + 10 * k as i64) * M, z0 * M);
        let got = socket_end(&mut souls);
        assert_eq!(got.kind, 1, "Soul {k} stands: {got:?}");
    }
    let (mut sequence, mut version) = (0u64, 0u64);
    let mut edits = |label: &'static str| {
        let mut out = Vec::new();
        for i in 0..5 {
            sequence += 1;
            // A 1 m wall 30 m north of the row, a new place each time.
            let (x, z) = ((x0 + 4 * i) * M, (z0 + 30 + 4 * out.len() as i64) * M);
            out.push((label, sequence, x, z));
        }
        out
    };
    let mut times = BTreeMap::new();
    for (label, list) in [("standard", edits("standard"))] {
        let mut t = Vec::new();
        for (_, sq, x, z) in list {
            let (got, took) = send(
                &mut ws,
                edit_intent(&w, creator, sq, version, wall(&w, x, z)),
            )
            .await;
            println!(
                "  {label}: {:?} in {} ms",
                (got.kind, &got.reason),
                took.as_millis()
            );
            assert_eq!(got.kind, 1, "a wall where no Soul is commits: {got:?}");
            version = got.version;
            t.push(took.as_secs_f64() * 1000.0);
        }
        times.insert(label, t);
    }
    // The same three Souls put on a medium, a large and a giant body.
    for (k, (&body, name)) in w.souls.iter().zip(["medium", "large", "giant"]).enumerate() {
        wear(&mut souls, &w, body, 2, name);
        let got = socket_end(&mut souls);
        assert_eq!(got.kind, 1, "Soul {k} wears the {name} body: {got:?}");
    }
    let mut t = Vec::new();
    for (_, sq, x, z) in edits("classes") {
        let (got, took) = send(
            &mut ws,
            edit_intent(&w, creator, sq + 100, version, wall(&w, x + 2 * M, z)),
        )
        .await;
        println!(
            "  every class: {:?} in {} ms",
            (got.kind, &got.reason),
            took.as_millis()
        );
        assert_eq!(got.kind, 1, "a wall where no Soul is commits: {got:?}");
        version = got.version;
        t.push(took.as_secs_f64() * 1000.0);
    }
    times.insert("medium, large and giant", t);
    for (label, t) in &times {
        let list: Vec<String> = t.iter().map(|ms| format!("{ms:.0}")).collect();
        println!(
            "#6285 Eden, one-op edits, {label} bodies present: {} ms",
            list.join(", ")
        );
    }
    // Two edits sent at the same moment, both planned at the same version: each is answered.
    let started = Instant::now();
    put(
        &mut ws,
        edit_intent(
            &w,
            creator,
            200,
            version,
            wall(&w, (x0 + 40) * M, (z0 + 50) * M),
        ),
    )
    .await;
    put(
        &mut ws,
        edit_intent(
            &w,
            creator,
            201,
            version,
            wall(&w, (x0 + 44) * M, (z0 + 50) * M),
        ),
    )
    .await;
    let a = read_answer(&next(&mut ws).await);
    let first = started.elapsed();
    let b = read_answer(&next(&mut ws).await);
    let second = started.elapsed();
    println!(
        "#6285 two edits at once: {:?} in {} ms, {:?} in {} ms",
        (a.kind, &a.reason),
        first.as_millis(),
        (b.kind, &b.reason),
        second.as_millis()
    );
    assert!(
        second < Duration::from_secs(8),
        "both answered inside the client's wait"
    );
    for got in [&a, &b] {
        assert!(
            got.kind == 1 || !got.reason.is_empty(),
            "committed or refused by name: {got:?}"
        );
    }
    let classes = &times["medium, large and giant"];
    let standard = &times["standard"];
    let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
    println!(
        "#6285 mean: standard {:.0} ms, every class {:.0} ms ({:.2}x)",
        mean(standard),
        mean(classes),
        mean(classes) / mean(standard)
    );
    assert!(
        mean(classes) <= 2.0 * mean(standard).max(100.0),
        "A1: no more than about twice"
    );
}

#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs the exported Eden facts file"]
async fn g1e_a2_a3_eden_buildsafe_refuses_a_wall_on_a_soul_and_answers_fast() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text =
        std::fs::read_to_string(path).expect("run v2/tools/import-eden/export/export.ts first");
    let (x0, z0) = clear_row(&text);
    println!("the Souls' row on Eden from ({x0} m, {z0} m)");
    let d = scratch("g1e-eden");
    let w = seed(&d, &text, 21, (x0, z0));
    let bucket = d.join("bucket");
    let ((c, creator), (_, other)) = (creator(0xc0), creator(0xc1));
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    println!("{}", s.line("creator: ", 120));
    s.line("listening ", 300);
    let (url, tokens) = gateway(&socket, &[creator, other]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let mut theirs = sign_in(&url, &tokens[1]).await;

    // No Soul stands in a world until it acts (C3, #3367): the 21st walks to the row's east end first, which births
    // its body there; then the 20 walkers set off north, 8 m each.
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let stander = w.souls[20];
    let (sx, sz) = ((x0 + 40) * M, z0 * M);
    walk(&mut souls, &w, stander, 1, sx, sz);
    let got = socket_end(&mut souls);
    assert_eq!(
        got.kind, 1,
        "the 21st Soul's walk to its place ends: {got:?}"
    );
    for (k, &body) in w.souls.iter().enumerate().take(20) {
        let x = (x0 + 2 * k as i64) * M;
        walk(&mut souls, &w, body, 1, x, (z0 + 8) * M);
    }
    tokio::time::sleep(Duration::from_millis(500)).await;

    // The path an edit takes without G2's guard, for comparison: another creator's edits, refused by the checker
    // before any plan.
    let mut path = Vec::new();
    for k in 0..8 {
        let (got, t) = send(
            &mut theirs,
            edit_intent(&w, other, 1 + k, 0, wall(&w, sx, sz)),
        )
        .await;
        assert_eq!(got.reason, "edit.not-the-creator");
        path.push(t);
    }
    path.sort();
    println!(
        "A3: the path alone (8 edits refused before a plan): p50 {:.1} ms",
        path[path.len() / 2].as_secs_f64() * 1000.0
    );

    // A2: a wall where the 21st Soul stands is refused by BUILDSAFE's name.
    let mut sequence = 1;
    let (got, first) = send(
        &mut ws,
        edit_intent(&w, creator, sequence, 0, wall(&w, sx, sz)),
    )
    .await;
    println!(
        "A2: a wall where a Soul stands: {got:?} in {} ms",
        first.as_millis()
    );
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));
    let mut version = got.version;

    // A3: walls east of the row, beside the walkers, each timed through the gateway, then the wall on the Soul again.
    let mut times = Vec::new();
    for i in 0..12 {
        sequence += 1;
        let (x, z) = ((x0 + 44 + 2 * (i % 4)) * M, (z0 + 2 * (i / 4)) * M);
        let (got, t) = send(
            &mut ws,
            edit_intent(&w, creator, sequence, version, wall(&w, x, z)),
        )
        .await;
        assert_eq!(got.kind, 1, "a wall where no Soul is commits: {got:?}");
        version = got.version;
        times.push(t);
        sequence += 1;
        let (got, t) = send(
            &mut ws,
            edit_intent(&w, creator, sequence, version, wall(&w, sx, sz)),
        )
        .await;
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, "edit.would-bury"),
            "{got:?}"
        );
        times.push(t);
    }
    times.sort();
    let ms = |d: &Duration| d.as_secs_f64() * 1000.0;
    let (p50, p90, most) = (
        ms(&times[times.len() / 2]),
        ms(&times[times.len() * 9 / 10]),
        ms(times.last().unwrap()),
    );
    println!(
        "A3: {} edits beside 20 walkers through the gateway: p50 {p50:.1} ms, p90 {p90:.1} ms, longest {most:.1} ms",
        times.len()
    );

    // The 21st walks away north; then the same wall commits.
    walk(&mut souls, &w, stander, 2, sx, sz + 6 * M);
    // Walks answer at their ends: all 21, the 21st's among them.
    for _ in 0..21 {
        let got = socket_end(&mut souls);
        assert_eq!(got.kind, 1, "a walk ends: {got:?}");
    }
    sequence += 1;
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, sequence, version, wall(&w, sx, sz)),
    )
    .await;
    println!("A2: the same wall, the Soul gone: {got:?}");
    assert_eq!(
        got.kind, 1,
        "the same wall commits once no Soul stands there: {got:?}"
    );
    // A3's 200 ms bar is read from the printed numbers on a quiet machine (#3157): on a loaded laptop the path alone
    // (two ticks and the log's sync) passes it before any plan.
}

/// G1f A1: an actual creator edit registers the declared seat before its receipt, and removal is safe and complete.
#[tokio::test(flavor = "multi_thread")]
async fn g1f_a1_committed_seat_is_usable_and_occupied_removal_is_refused() {
    let (text, chair) = seat_world();
    let im = import_eden::load(&text).unwrap();
    let source = im
        .tree
        .node(im.tree.handle(im.nodes[chair]).unwrap())
        .unwrap();
    let kind = source.kind().clone();
    let fields = source.fields().clone();
    let (x, z) = clear_row(&text);
    let d = scratch("g1f-seat");
    let entries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let w = seed_entries(&d, &text, 1, (x, z), Some(&entries));
    let (c, actor) = creator(0xcf);
    static_creator(&w, c);
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let (url, tokens) = gateway(&socket, &[actor, Actor::Soul(w.souls[0])]).await;
    let mut creator = sign_in(&url, &tokens[0]).await;
    let mut soul = sign_in(&url, &tokens[1]).await;
    let op = Op::Place {
        name: 1,
        kind,
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new((x + 1) * M, 0, z * M - 509_000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields,
    };
    let (placed, _) = send(&mut creator, edit_intent(&w, actor, 1, 0, op)).await;
    assert_eq!(placed.kind, 1, "new chair commits: {placed:?}");
    let chair = placed.names[&1];
    let ask = |sequence, verb: &str, target: Option<Id>| {
        encode(
            &Intent {
                actor: Actor::Soul(w.souls[0]),
                verb: Name::new(verb).unwrap(),
                target: target.map(Target::Node),
                parameters: BTreeMap::new(),
                sequence,
                basis: basis(w.root.scope(), placed.version),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            }
            .to_value(),
        )
        .unwrap()
    };
    let sat = send_ended(&mut soul, ask(1, "eden:sit", Some(chair))).await;
    println!(
        "G1f placed receipt {:?}; sat receipt {:?}",
        placed.entries, sat.entries
    );
    assert_eq!(sat.kind, 1, "new seat is usable immediately: {sat:?}");
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let seated = sim::log::recover(&log)
        .unwrap()
        .records
        .iter()
        .filter_map(|r| {
            let Value::Map(m) = decode(r).ok()?.value else {
                return None;
            };
            let Value::Array(rows) = m.get(&answers::BODIES)? else {
                return None;
            };
            rows.iter()
                .filter_map(worldd::bodies::read_row)
                .find(|(_, p, _)| {
                    p.frame.node == chair && p.frame.slot == Some(1) && p.support == Support::Slot
                })
        })
        .next_back();
    assert!(
        seated.is_some(),
        "the actual body occupies the new seat's exact slot"
    );
    let (metadata, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            2,
            sat.version,
            Op::Set {
                node: Ref::Node(w.ground),
                field: 99,
                to: Value::Uint(1),
            },
        ),
    )
    .await;
    assert_eq!(
        metadata.kind, 1,
        "safe ancestor metadata does not change the occupied seat: {metadata:?}"
    );
    let remove = || Op::Remove {
        node: Ref::Node(chair),
    };
    let (blocked, _) = send(
        &mut creator,
        edit_intent(&w, actor, 3, metadata.version, remove()),
    )
    .await;
    assert_eq!((blocked.kind, blocked.reason.as_str()), (2, "edit.in-use"));
    let rose = send_ended(&mut soul, ask(2, "eden:rise", None)).await;
    assert_eq!(rose.kind, 1, "the Soul rises: {rose:?}");
    // P4d: the rise's move ends 0.3 s before its step off lands (`sim::slots::STEP_OFF`, 0.6 s from contact), and a
    // body the world still carries is in use (`edit.body-stale`). A walk asked now waits for the landing, so its
    // receipt is the world's word that the body stands on the floor again: the removal follows it.
    let landed = send_ended(&mut soul, ask(3, "eden:walk", Some(chair))).await;
    assert_eq!(
        landed.kind, 1,
        "stood on the floor, the Soul walks: {landed:?}"
    );
    let (removed, _) = send(
        &mut creator,
        edit_intent(&w, actor, 4, landed.version, remove()),
    )
    .await;
    assert_eq!(
        removed.kind, 1,
        "unoccupied seat removal commits: {removed:?}"
    );
    let gone = send_ended(&mut soul, ask(4, "eden:sit", Some(chair))).await;
    assert_eq!(gone.kind, 2, "a retired seat cannot take a body: {gone:?}");
    println!(
        "G1f occupied removal: {}; rise receipt {:?}; removal receipt {:?}; retired seat: {}",
        blocked.reason, rose.entries, removed.entries, gone.reason
    );
}

/// #7427: a look's height is the body's reach, through the real write. A place 1.80 m up that the standard body takes
/// is refused `place-out-of-reach` once the Soul wears a 1.50 m look; while it sits, a look with a new height is
/// refused `body-change-in-use` and one at the same height is put on.
#[tokio::test(flavor = "multi_thread")]
async fn a7427_a_looks_height_is_the_reach_a_place_is_judged_by() {
    use replica::kinds::defined;
    let (text, _) = seat_world();
    let (x, z) = clear_row(&text);
    let d = scratch("a7427-look");
    let entries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let w = seed_entries(&d, &text, 1, (x, z), Some(&entries));
    let (c, actor) = creator(0xc8);
    static_creator(&w, c);
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let (url, tokens) = gateway(&socket, &[actor, Actor::Soul(w.souls[0])]).await;
    let mut creator = sign_in(&url, &tokens[0]).await;
    let mut soul = sign_in(&url, &tokens[1]).await;
    let record = |name: &str, bounds: &str, seat: &str, front: &str| {
        format!(
            r#"{{"format":"souls-entry/1","kind":"mine:{name}","owner":"thing","points":{{"front":{{"role":"stand","at_mm":{front},"yaw_mdeg":180000}}}},"slots":{{"seat":{{"admits":"body","posture":"sit","most":1,"at_mm":{seat},"stand":"front"}}}},"geometry":{{"bounds_mm":{bounds}}},"forms":{{"sit":{{"who":"anyone","starts":"act","takes":{{"seat":{{"type":"slot","select":{{"of":"free_slots","in":"this","anchor":"me","order":"nearest","rank":1}}}}}},"needs":[{{"need":"slot_free","slot":{{"arg":"seat"}}}}],"steps":[{{"step":"walk_to","point":{{"arg":"seat"}}}},{{"step":"sit","slot":{{"arg":"seat"}}}}],"effects":[{{"change":"reparent","what":"actor","into":{{"arg":"seat"}},"event":"sat_down"}}]}}}},"text":{{"name":"{name}"}}}}"#
        )
    };
    // A perch 1.80 m up: under the standard body's 2.06 m reach, over a 1.50 m body's 1.77 m.
    let perch = record("perch", "[1200,1900,1200]", "[0,1800,0]", "[0,0,900]");
    let define = |r: &str| Op::Place {
        name: 1,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: Spot {
            slot: None,
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(r.as_bytes().to_vec()))]),
    };
    let full = |r: &str| defined::read(r.as_bytes(), &|_| false).unwrap().full;
    let (got, _) = send(&mut creator, edit_intent(&w, actor, 1, 0, define(&perch))).await;
    assert_eq!(got.kind, 1, "the perch's definition commits: {got:?}");
    let (placed, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            2,
            got.version,
            Op::Place {
                name: 1,
                kind: Name::new(&full(&perch)).unwrap(),
                parent: Ref::Node(w.ground),
                at: Spot {
                    slot: None,
                    position: Vec3::new((x + 3) * M, 0, z * M - 900_000),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: w.ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        ),
    )
    .await;
    assert_eq!(placed.kind, 1, "the perch is placed: {placed:?}");
    let perch_id = placed.names[&1];
    let ask = |sequence, verb: &str, target: Option<Id>, look: Option<&str>| {
        encode(
            &Intent {
                actor: Actor::Soul(w.souls[0]),
                verb: Name::new(verb).unwrap(),
                target: target.map(Target::Node),
                parameters: look
                    .map(|l| (1, Value::Bytes(l.as_bytes().to_vec())))
                    .into_iter()
                    .collect(),
                sequence,
                basis: basis(w.root.scope(), placed.version),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            }
            .to_value(),
        )
        .unwrap()
    };
    let sat = send_ended(&mut soul, ask(1, "eden:sit", Some(perch_id), None)).await;
    assert_eq!(sat.kind, 1, "the standard body takes the perch: {sat:?}");
    let rose = send_ended(&mut soul, ask(2, "eden:rise", None, None)).await;
    assert_eq!(rose.kind, 1, "it rises: {rose:?}");
    let short = r#"{"hair":"bob","height":1.5}"#;
    // Put on once the body stands free: just risen, it may still be stepping down (`body-change-in-use`).
    let mut sequence = 3;
    let looked = loop {
        let got = send_ended(&mut soul, ask(sequence, "life:look", None, Some(short))).await;
        sequence += 1;
        if got.reason != "body-change-in-use" || sequence > 40 {
            break got;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert_eq!(looked.kind, 1, "the 1.50 m look is put on: {looked:?}");
    let high = send_ended(&mut soul, ask(sequence, "eden:sit", Some(perch_id), None)).await;
    sequence += 1;
    println!(
        "a7427 the perch for a 1.50 m look: {} {:?}",
        high.reason, high.entries
    );
    assert_eq!(
        (high.kind, high.reason.as_str()),
        (2, "place-out-of-reach"),
        "the perch is above the 1.50 m body's reach: {high:?}"
    );
    // Seated (a 1.50 m body reaches the chair-high seat of the world's own chair), a new height waits.
    let low = record("stool", "[440,900,440]", "[0,450,10]", "[0,0,500]");
    let (got, _) = send(
        &mut creator,
        edit_intent(&w, actor, 3, placed.version, define(&low)),
    )
    .await;
    assert_eq!(got.kind, 1, "the stool's definition commits: {got:?}");
    let (stool, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            4,
            got.version,
            Op::Place {
                name: 1,
                kind: Name::new(&full(&low)).unwrap(),
                parent: Ref::Node(w.ground),
                at: Spot {
                    slot: None,
                    position: Vec3::new((x + 1) * M, 0, z * M - 500_000),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: w.ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        ),
    )
    .await;
    assert_eq!(stool.kind, 1, "the stool is placed: {stool:?}");
    let sat = send_ended(
        &mut soul,
        ask(sequence, "eden:sit", Some(stool.names[&1]), None),
    )
    .await;
    assert_eq!(sat.kind, 1, "the 1.50 m body sits on the stool: {sat:?}");
    let taller = send_ended(
        &mut soul,
        ask(sequence + 1, "life:look", None, Some(r#"{"height":1.6}"#)),
    )
    .await;
    assert_eq!(
        (taller.kind, taller.reason.as_str()),
        (2, "body-change-in-use"),
        "a new height waits until the body is free: {taller:?}"
    );
    let same = send_ended(
        &mut soul,
        ask(
            sequence + 2,
            "life:look",
            None,
            Some(r#"{"hair":"bun","height":1.5}"#),
        ),
    )
    .await;
    assert_eq!(
        same.kind, 1,
        "a look at the same height is put on while seated: {same:?}"
    );
    drop(served);
}

/// #6877: a kind a creator defines whose record declares a seat (a god's adopted chair) gets its seat's place when a
/// thing of it is placed, as a boot chair does, so a Soul sits on it by the record's own `sit` form; before, the edit
/// checker read places from the boot kinds only and the form was refused `arg-missing: seat`. A seat above a body's
/// standing reach on a creator's loft is refused `place-out-of-reach`, by its height alone, as a boot seat's is.
#[tokio::test(flavor = "multi_thread")]
async fn a6877_a_soul_sits_on_a_creators_own_chair() {
    use replica::kinds::defined;
    let (text, _) = seat_world();
    let (x, z) = clear_row(&text);
    let d = scratch("a6877-seat");
    let entries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let w = seed_entries(&d, &text, 1, (x, z), Some(&entries));
    let (c, actor) = creator(0xc7);
    static_creator(&w, c);
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let (url, tokens) = gateway(&socket, &[actor, Actor::Soul(w.souls[0])]).await;
    let mut creator = sign_in(&url, &tokens[0]).await;
    let mut soul = sign_in(&url, &tokens[1]).await;
    // A chair as `god adopt --like eden:chair` defines one: the content chair's sit form, its seat 0.45 m up on the
    // model, its stand point out in front. A loft: the same form, its one place 2.6 m up, above a standing reach.
    let record = |name: &str, bounds: &str, seat: &str, front: &str| {
        format!(
            r#"{{"format":"souls-entry/1","kind":"mine:{name}","owner":"thing","points":{{"front":{{"role":"stand","at_mm":{front},"yaw_mdeg":180000}}}},"slots":{{"seat":{{"admits":"body","posture":"sit","most":1,"at_mm":{seat},"stand":"front"}}}},"geometry":{{"bounds_mm":{bounds}}},"forms":{{"sit":{{"who":"anyone","starts":"act","takes":{{"seat":{{"type":"slot","select":{{"of":"free_slots","in":"this","anchor":"me","order":"nearest","rank":1}}}}}},"needs":[{{"need":"slot_free","slot":{{"arg":"seat"}}}}],"steps":[{{"step":"walk_to","point":{{"arg":"seat"}}}},{{"step":"sit","slot":{{"arg":"seat"}}}}],"effects":[{{"change":"reparent","what":"actor","into":{{"arg":"seat"}},"event":"sat_down"}}]}}}},"text":{{"name":"{name}"}}}}"#
        )
    };
    let chair = record("chair", "[440,900,440]", "[0,450,10]", "[0,0,500]");
    let loft = record("loft", "[1200,2700,1200]", "[0,2600,0]", "[0,0,900]");
    let define = |name: u64, r: &str| Op::Place {
        name,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: Spot {
            slot: None,
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(r.as_bytes().to_vec()))]),
    };
    let full = |r: &str| defined::read(r.as_bytes(), &|_| false).unwrap().full;
    let (got, _) = send(
        &mut creator,
        edit_intent(&w, actor, 1, 0, define(1, &chair)),
    )
    .await;
    assert_eq!(got.kind, 1, "the chair's definition commits: {got:?}");
    let (got, _) = send(
        &mut creator,
        edit_intent(&w, actor, 2, got.version, define(1, &loft)),
    )
    .await;
    assert_eq!(got.kind, 1, "the loft's definition commits: {got:?}");
    let place = |kind: &str, at: Vec3| Op::Place {
        name: 1,
        kind: Name::new(kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (placed, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            3,
            got.version,
            place(&full(&chair), Vec3::new((x + 1) * M, 0, z * M - 500_000)),
        ),
    )
    .await;
    assert_eq!(placed.kind, 1, "the creator's chair is placed: {placed:?}");
    let chair_id = placed.names[&1];
    let (lofted, _) = send(
        &mut creator,
        edit_intent(
            &w,
            actor,
            4,
            placed.version,
            place(&full(&loft), Vec3::new((x + 4) * M, 0, z * M - 900_000)),
        ),
    )
    .await;
    assert_eq!(lofted.kind, 1, "the creator's loft is placed: {lofted:?}");
    let loft_id = lofted.names[&1];
    let ask = |sequence, verb: &str, target: Option<Id>| {
        encode(
            &Intent {
                actor: Actor::Soul(w.souls[0]),
                verb: Name::new(verb).unwrap(),
                target: target.map(Target::Node),
                parameters: BTreeMap::new(),
                sequence,
                basis: basis(w.root.scope(), lofted.version),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            }
            .to_value(),
        )
        .unwrap()
    };
    let sat = send_ended(&mut soul, ask(1, "eden:sit", Some(chair_id))).await;
    println!("a6877 sat on the creator's chair: {:?}", sat.entries);
    assert_eq!(sat.kind, 1, "the Soul sits on the creator's chair: {sat:?}");
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let seated = sim::log::recover(&log)
        .unwrap()
        .records
        .iter()
        .filter_map(|r| {
            let Value::Map(m) = decode(r).ok()?.value else {
                return None;
            };
            let Value::Array(rows) = m.get(&answers::BODIES)? else {
                return None;
            };
            rows.iter()
                .filter_map(worldd::bodies::read_row)
                .find(|(_, p, _)| {
                    p.frame.node == chair_id
                        && p.frame.slot == Some(1)
                        && p.support == Support::Slot
                })
        })
        .next_back();
    assert!(seated.is_some(), "the body is in the chair's seat");
    let rose = send_ended(&mut soul, ask(2, "eden:rise", None)).await;
    assert_eq!(rose.kind, 1, "the Soul rises: {rose:?}");
    let high = send_ended(&mut soul, ask(3, "eden:sit", Some(loft_id))).await;
    println!(
        "a6877 the loft's high place: {} {:?}",
        high.reason, high.entries
    );
    assert_eq!(
        (high.kind, high.reason.as_str()),
        (2, "place-out-of-reach"),
        "a place above a standing reach is refused by its height: {high:?}"
    );
    // After a restart the world reads the chair's seat from its definition again, as start-up reads a boot chair's.
    drop(soul);
    drop(creator);
    drop(served);
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let (url, tokens) = gateway(&socket, &[actor, Actor::Soul(w.souls[0])]).await;
    let mut soul = sign_in(&url, &tokens[1]).await;
    let again = send_ended(&mut soul, ask(4, "eden:sit", Some(chair_id))).await;
    println!("a6877 after a restart: {:?}", again.entries);
    assert_eq!(
        again.kind, 1,
        "after a restart the Soul sits on the creator's chair again: {again:?}"
    );
}

/// #4143 (review of #4902): a Soul seated by the gateway's `eden:sit` stretches and slumps from its seat (moves made
/// from a seat, `content/moves/stretch.json`'s `seated`), and is still refused a jump `resource-held` by the seat's
/// hold on its legs. The world states a seated body's posture (`sit`, #7274), which the jump's posture need (`stand`)
/// does not meet: that refusal is the hold's, naming the seat and the rise that frees it, not `field_differs`. The
/// body stays seated throughout.
#[tokio::test(flavor = "multi_thread")]
async fn a_seated_soul_stretches_and_slumps_from_its_seat_and_its_jump_is_refused() {
    let (text, chair) = seat_world();
    let im = import_eden::load(&text).unwrap();
    let source = im
        .tree
        .node(im.tree.handle(im.nodes[chair]).unwrap())
        .unwrap();
    let (kind, fields) = (source.kind().clone(), source.fields().clone());
    let (x, z) = clear_row(&text);
    let d = scratch("seated-moves");
    let entries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let w = seed_entries(&d, &text, 1, (x, z), Some(&entries));
    let (c, actor) = creator(0xce);
    static_creator(&w, c);
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let (url, tokens) = gateway(&socket, &[actor, Actor::Soul(w.souls[0])]).await;
    let mut creator = sign_in(&url, &tokens[0]).await;
    let mut soul = sign_in(&url, &tokens[1]).await;
    let op = Op::Place {
        name: 1,
        kind,
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new((x + 1) * M, 0, z * M - 509_000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields,
    };
    let (placed, _) = send(&mut creator, edit_intent(&w, actor, 1, 0, op)).await;
    assert_eq!(placed.kind, 1, "the chair commits: {placed:?}");
    let chair = placed.names[&1];
    let ask = |sequence, verb: &str, target: Option<Id>| {
        encode(
            &Intent {
                actor: Actor::Soul(w.souls[0]),
                verb: Name::new(verb).unwrap(),
                target: target.map(Target::Node),
                parameters: BTreeMap::new(),
                sequence,
                basis: basis(w.root.scope(), placed.version),
                expiry: i64::MAX,
                resources: Vec::new(),
                fallbacks: Vec::new(),
                replaces: None,
                body: None,
                reflex: false,
            }
            .to_value(),
        )
        .unwrap()
    };
    let sat = send_ended(&mut soul, ask(1, "eden:sit", Some(chair))).await;
    assert_eq!(sat.kind, 1, "the Soul sits by the gateway's sit: {sat:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let body = t
        .links_at(w.souls[0])
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("the Soul's body");
    let jumped = send_ended(&mut soul, ask(2, "eden:jump", Some(body))).await;
    let stretched = send_ended(&mut soul, ask(3, "eden:stretch", Some(body))).await;
    let slumped = send_ended(&mut soul, ask(4, "eden:slump", Some(body))).await;
    println!(
        "#4143 seated: jump {} {}, stretch {} {}, slump {} {}",
        jumped.kind, jumped.reason, stretched.kind, stretched.reason, slumped.kind, slumped.reason
    );
    assert_eq!(
        (jumped.kind, jumped.reason.as_str()),
        (2, "resource-held"),
        "a jump never plays through the seat"
    );
    let seat = replica::world_model::show(chair);
    assert!(
        jumped.detail.contains(&format!("held sitting by {seat}"))
            && jumped.detail.contains("a rise ends it"),
        "the refusal names the seat and the rise: {}",
        jumped.detail
    );
    assert_eq!(stretched.kind, 1, "a seated stretch is made: {stretched:?}");
    assert_eq!(slumped.kind, 1, "a seated slump is made: {slumped:?}");
    // Still seated: the Soul's rise is answered, as only a seated body's is.
    let rose = send_ended(&mut soul, ask(5, "eden:rise", None)).await;
    assert_eq!(rose.kind, 1, "still seated, so it rises: {rose:?}");
}

#[path = "edit_served/arrival_point.rs"]
mod arrival_point;
#[path = "edit_served/body_family.rs"]
mod body_family;
#[path = "edit_served/creator_timed.rs"]
mod creator_timed;
#[path = "edit_served/ground_palette.rs"]
mod ground_palette;
#[path = "edit_served/held_words.rs"]
mod held_words;

#[path = "edit_served/deck_kinds.rs"]
mod deck_kinds;

#[path = "edit_served/k18d.rs"]
mod k18d;

#[path = "edit_served/shade.rs"]
mod shade;

#[path = "edit_served/deck.rs"]
mod deck;

#[path = "edit_served/creator_bay.rs"]
mod creator_bay;

#[path = "edit_served/sit_by_kind.rs"]
mod sit_by_kind;

#[path = "edit_served/six_beam.rs"]
mod six_beam;
#[path = "edit_served/slow_edit.rs"]
mod slow_edit;

#[path = "edit_served/held_unstuck.rs"]
mod held_unstuck;
#[path = "edit_served/teardown.rs"]
mod teardown;

#[path = "edit_served/rest.rs"]
mod rest;

#[path = "edit_served/put_holders.rs"]
mod put_holders;

#[path = "edit_served/carry_blocked.rs"]
mod carry_blocked;
#[path = "edit_served/carry_round.rs"]
mod carry_round;
#[path = "edit_served/defined_assembly.rs"]
mod defined_assembly;
#[path = "edit_served/edge_walk.rs"]
mod edge_walk;
#[path = "edit_served/edit_order.rs"]
mod edit_order;
#[path = "edit_served/live_cut_off.rs"]
mod live_cut_off;
#[path = "edit_served/live_ground.rs"]
mod live_ground;
#[path = "edit_served/member_bay.rs"]
mod member_bay;
#[path = "edit_served/member_frame.rs"]
mod member_frame;
#[path = "edit_served/member_shade.rs"]
mod member_shade;
#[path = "edit_served/member_steps.rs"]
mod member_steps;
#[path = "edit_served/member_unloaded.rs"]
mod member_unloaded;
#[path = "edit_served/member_wait.rs"]
mod member_wait;
#[path = "edit_served/put_off_surface.rs"]
mod put_off_surface;
#[path = "edit_served/reopened.rs"]
mod reopened;
#[path = "edit_served/restart_overlap.rs"]
mod restart_overlap;
#[path = "edit_served/step_out.rs"]
mod step_out;
#[path = "edit_served/two_bays.rs"]
mod two_bays;

/// The kind names of the content entries (`souls-entry/1`) under `dir`, read as `worldd seed --entries` reads them.
fn entry_kinds(dir: &Path) -> std::collections::BTreeSet<String> {
    let mut out = std::collections::BTreeSet::new();
    for e in std::fs::read_dir(dir).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            out.extend(entry_kinds(&p));
        } else if p.extension().is_some_and(|x| x == "json")
            && let Ok(v) = json::parse(&std::fs::read_to_string(&p).unwrap_or_default())
            && let Some(k) = v.get("kind").and_then(json::Value::str)
        {
            out.insert(k.to_owned());
        }
    }
    out
}

/// #3697: a creator's own kind stands as its record's bounds say, through the one loader. A hedge defined by the
/// creator, placed across a Soul's way, commits; the Soul's real walk past it ends at its goal; on the served log
/// (replayed whole) the hedge holds its solids and the committed ground has no room for a body inside it. Placed where a Soul
/// stands it is refused `edit.would-bury`, as g1e's boot wall is (both need BUILDSAFE's served bury check).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "needs Eden's facts file (EDEN_FACTS)"]
async fn p3697_a_creator_kind_buries_no_soul_and_souls_walk_round_it() {
    use replica::kinds::defined;
    let text = std::fs::read_to_string(std::env::var("EDEN_FACTS").expect("EDEN_FACTS")).unwrap();
    let (x0, z0) = clear_row(&text);
    let d = scratch("k3697");
    // With today's content entries, so a boot thing's forms run beside the creator's (gap 2).
    let entries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let w = seed_entries(&d, &text, 2, (x0, z0), Some(&entries));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 300);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    // The Souls' socket, as g1e's: their bodies stand in the world, and the edit checker holds them.
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    // Since C3 a seeded Soul has a body only once it acts: each walks to where it stands, and its end is read.
    for (k, &body) in w.souls.iter().enumerate() {
        walk(&mut souls, &w, body, 1, (x0 + 2 * k as i64) * M, z0 * M);
        let got = socket_end(&mut souls);
        assert_eq!(got.kind, 1, "Soul {k} stands: {got:?}");
    }
    let at = |x: i64, z: i64, parent: Id| Spot {
        slot: None,
        position: Vec3::new(x, 0, z),
        orientation: Quat::IDENTITY,
        support: if parent == w.ground {
            Support::Surface {
                surface: w.ground,
                height: 0,
            }
        } else {
            Support::None
        },
    };

    // The creator defines a hedge: 6 m along x, 2.5 m tall, 0.4 m deep.
    let record = r#"{"format":"souls-entry/1","kind":"garden:hedge","owner":"thing","geometry":{"bounds_mm":[6000,2500,400]},"text":{"name":"hedge"}}"#;
    let full = defined::read(record.as_bytes(), &|_| false).unwrap().full;
    let define = Op::Place {
        name: 1,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: at(0, 0, w.root),
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(record.as_bytes().to_vec()))]),
    };
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 1, 0, define)).await;
    assert_eq!(got.kind, 1, "the definition commits: {got:?}");
    // The open ground is the terrain: a thing stands at the ground's height where it is put.
    let (copy, _) = served_copy(&w);
    let terrain = sim::ground::scene::Terrain::of(copy.tree(), w.ground).unwrap();
    let height = |x: i64, z: i64| {
        terrain
            .as_ref()
            .and_then(|t| t.height_at(x, z))
            .unwrap_or(0)
    };
    println!(
        "the ground's height where the Souls stand: {} mm",
        height(x0 * M, z0 * M) / 1000
    );
    let hedge = |x: i64, z: i64| Op::Place {
        name: 1,
        kind: Name::new(&full).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            position: Vec3::new(x, height(x, z), z),
            ..at(x, z, w.ground)
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };

    // Across the second Soul's way north: it commits, and the Soul's walk past it ends at its goal.
    let (wx, hz, goal) = ((x0 + 2) * M, (z0 + 3) * M, (z0 + 6) * M);
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 2, got.version, hedge(wx, hz)),
    )
    .await;
    assert_eq!(got.kind, 1, "the hedge across the way commits: {got:?}");
    let version = got.version;
    walk(&mut souls, &w, w.souls[1], 2, wx, goal);
    let got = socket_end(&mut souls);
    println!("the second Soul's walk past the hedge: {got:?}");
    assert_eq!(got.kind, 1, "the walk ends at its goal: {got:?}");

    // The served log replays whole (a replica learns the kind from it); the hedge holds its solids; the route round.
    let (copy, rules) = served_copy(&w);
    let t = copy.tree();
    let placed = t
        .children(t.handle(w.ground).unwrap())
        .unwrap()
        .iter()
        .filter_map(|h| t.node(*h))
        .find(|n| n.kind().as_str() == full)
        .expect("the hedge on the ground");
    assert!(
        placed.fields().contains_key(&import_eden::F_SOLIDS),
        "it stands as its kind's bounds say"
    );
    let town = committed_town(&copy, rules, w.ground);
    let frame = replica::pose::Frame {
        node: w.ground,
        slot: None,
    };
    let stand = |k: u64, x: i64, z: i64| {
        town.surfaces[&w.ground]
            .place(
                Id::new(Scope([0xdd; 16]), k).unwrap(),
                frame,
                Vec3::new(x, 0, z),
                Quat::IDENTITY,
            )
            .is_ok()
    };
    println!(
        "the committed ground: inside the hedge {}, a metre in front of it {}",
        stand(1, wx, hz),
        stand(2, wx, hz - M)
    );
    assert!(
        !stand(1, wx, hz),
        "no body stands inside the hedge: walkers go round it"
    );
    assert!(
        stand(2, wx, hz - M),
        "a metre in front of it is open ground"
    );
    // On the first Soul, where it stands: refused by BUILDSAFE's name, as a boot thing would be.
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 4, version, hedge(x0 * M, z0 * M)),
    )
    .await;
    println!("a creator's hedge where a Soul stands: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));

    // Gap 2: a Soul runs a form the creator's kind defines, as it runs a content entry's, through the one loader.
    let bell = r#"{"format":"souls-entry/1","kind":"garden:bell","owner":"thing","state":{"rung":{"n":28,"type":"bool","default":false,"audience":{"rule":"everyone"}}},"geometry":{"bounds_mm":[300,400,300]},"forms":{"ring":{"who":"anyone","starts":"act","needs":[{"need":"state","field":"rung","is":false}],"effects":[{"change":"set","field":"rung","to":true,"event":"rang"}]}},"text":{"name":"bell"}}"#;
    let bell_full = defined::read(bell.as_bytes(), &|_| false).unwrap().full;
    let define_bell = Op::Place {
        name: 1,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: at(0, 0, w.root),
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(bell.as_bytes().to_vec()))]),
    };
    let (got, _) = send(&mut ws, edit_intent(&w, creator, 5, version, define_bell)).await;
    assert_eq!(got.kind, 1, "the bell's definition commits: {got:?}");
    let (bx, bz) = ((x0 - 1) * M, z0 * M);
    let place_bell = Op::Place {
        name: 1,
        kind: Name::new(&bell_full).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            position: Vec3::new(bx, height(bx, bz), bz),
            ..at(bx, bz, w.ground)
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (got, _) = send(
        &mut ws,
        edit_intent(&w, creator, 6, got.version, place_bell),
    )
    .await;
    assert_eq!(
        got.kind, 1,
        "the bell is placed beside the first Soul: {got:?}"
    );
    let bell_id = got.names[&1];
    let act = |s: &mut UnixStream, sequence: u64, verb: &str, target: Id| {
        let i = Intent {
            actor: Actor::Soul(w.souls[0]),
            verb: Name::new(verb).unwrap(),
            target: Some(Target::Node(target)),
            parameters: BTreeMap::new(),
            sequence,
            basis: basis(w.root.scope(), 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
    };
    act(&mut souls, 2, "eden:ring", bell_id);
    let rang = socket_end(&mut souls);
    println!("the first Soul rings the creator's bell: {rang:?}");
    assert_eq!(rang.kind, 1, "the form runs to its receipt: {rang:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    // The bell's own field, its `n` (28: since #4090 a creator's field may not take the import's numbers, 1 to 27).
    let rung = t
        .node(t.handle(bell_id).unwrap())
        .unwrap()
        .fields()
        .get(&28)
        .cloned();
    println!("the bell's field rung on the served log: {rung:?}");
    assert!(
        matches!(rung, Some(Value::Uint(1))),
        "the form's effect set the field: {rung:?}"
    );
    // Refused by name exactly as a content kind's form is: a form the kind has not (on the bell and on a boot thing),
    // and the bell's own form whose need no longer holds.
    let kinds = entry_kinds(&entries);
    let mut todo = vec![t.root()];
    let mut boot = None;
    while let (None, Some(h)) = (boot, todo.pop()) {
        let n = t.node(h).unwrap();
        // A thing that stays put: one on a course (a punt) is refused first for where it is.
        if kinds.contains(import_eden::entry_name(n.kind().as_str(), n.fields()))
            && !n.fields().contains_key(&replica::schedule::F_COURSE)
        {
            boot = Some(n.id());
        }
        todo.extend(t.children(h).unwrap_or_default().iter().copied());
    }
    let boot = boot.expect("a boot thing with a content entry");
    act(&mut souls, 3, "eden:toll", bell_id);
    let creator_no = socket_end(&mut souls);
    act(&mut souls, 4, "eden:toll", boot);
    let boot_no = socket_end(&mut souls);
    act(&mut souls, 5, "eden:ring", bell_id);
    let again = socket_end(&mut souls);
    println!(
        "refused: toll on the bell {creator_no:?}; toll on a boot thing {boot_no:?}; ring again {again:?}"
    );
    assert_eq!(creator_no.kind, 2);
    assert_eq!(
        (creator_no.kind, creator_no.reason.as_str()),
        (boot_no.kind, boot_no.reason.as_str()),
        "an unknown form is refused by the same name"
    );
    // The world judges a creator's form's `needs` as it judges a content form's, from the kind's record as the world
    // holds it (#7662): the bell is rung, so its `ring` (`rung` is false) is refused by the need's name.
    assert_eq!(
        (again.kind, again.reason.as_str()),
        (2, "field_differs"),
        "{again:?}"
    );

    drop(s);
}

/// An undo or a redo (or a build's step), as souls-god sends it (#3694).
fn asked_intent(w: &Seeded, actor: Actor, sequence: u64, planned: u64, asked: &Asked) -> Vec<u8> {
    let i = Intent {
        actor,
        verb: Name::new(VERB).unwrap(),
        target: None,
        parameters: parameters_of(asked),
        sequence,
        basis: basis(w.root.scope(), planned),
        expiry: i64::MAX,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// #3694 A1, A3: undo and redo step the served world's edit history through a real gateway, a build's step is one
/// batch of its history, and an undo that would bring a wall back onto a Soul is refused by BUILDSAFE's name.
#[tokio::test(flavor = "multi_thread")]
async fn g4_undo_and_redo_on_the_wire_and_buildsafe_refuses_an_undo_onto_a_soul() {
    let d = scratch("g4-undo");
    let w = seed(&d, &testworld::generate(1, 0).unwrap().text, 1, (-40, 30));
    let (id, creator) = creator(0xc3);
    static_creator(&w, id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (mut sequence, mut version) = (0, 0);
    let mut go = async |ws: &mut Ws, asked: Asked| {
        sequence += 1;
        let got = send(ws, asked_intent(&w, creator, sequence, version, &asked))
            .await
            .0;
        version = got.version;
        got
    };

    // Nothing to undo or redo yet.
    let got = go(&mut ws, Asked::Undo).await;
    assert_eq!((got.kind, got.reason.as_str()), (2, "undo.nothing"));
    let got = go(&mut ws, Asked::Redo).await;
    assert_eq!((got.kind, got.reason.as_str()), (2, "undo.nothing-to-redo"));

    // A build's step: one wall, kept as step "shell" of build "hut".
    let step = Some(("hut".to_owned(), "the shell".to_owned()));
    let got = go(&mut ws, Asked::Batch(vec![wall(&w, -30 * M, 30 * M)], step)).await;
    assert_eq!(got.kind, 1, "the step commits: {got:?}");
    let placed = got.names[&1];
    let got = go(&mut ws, Asked::Undo).await;
    println!("A1: undo of the step: {got:?}");
    assert_eq!(got.kind, 1, "the step is undone: {got:?}");
    let got = go(&mut ws, Asked::Redo).await;
    println!("A1: redo: {got:?}");
    assert_eq!(got.kind, 1, "and redone: {got:?}");
    // The redo gives the wall back with its id: removing it by that id commits.
    let got = go(
        &mut ws,
        Asked::Batch(
            vec![Op::Remove {
                node: Ref::Node(placed),
            }],
            None,
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the redone wall has its first id: {got:?}");

    // A3: the Soul walks to where the wall stood; undoing its removal would bury it, and is refused by name.
    let mut souls = connect_socket(&socket);
    walk(&mut souls, &w, w.souls[0], 1, -30 * M, 30 * M);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    assert_eq!(socket_end(&mut souls).kind, 1, "the walk ends");
    let got = go(&mut ws, Asked::Undo).await;
    println!("A3: undo onto the Soul: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.would-bury"));
    // Refused, nothing changed: the Soul walks off and the same undo commits.
    walk(&mut souls, &w, w.souls[0], 2, -36 * M, 30 * M);
    assert_eq!(socket_end(&mut souls).kind, 1, "the walk ends");
    let got = go(&mut ws, Asked::Undo).await;
    assert_eq!(
        got.kind, 1,
        "the undo commits once the Soul is gone: {got:?}"
    );
}

/// #3958: a creator's move of a thing far off the open ground (100 km east), sent straight to the world with no
/// client check, is answered (refused by name or done), and the creator's next edit is answered too.
#[tokio::test(flavor = "multi_thread")]
async fn a_move_far_off_the_ground_is_answered_and_so_is_the_next_edit() {
    let d = scratch("far-move");
    let w = seed(&d, &testworld::generate(1, 0).unwrap().text, 1, (-40, 30));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    s.line("listening ", 60);
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (placed, _) = send(
        &mut ws,
        edit_intent(&w, creator, 1, 0, wall(&w, -30 * M, 30 * M)),
    )
    .await;
    assert_eq!(placed.kind, 1, "the wall commits: {placed:?}");
    let far = Op::Move {
        node: Ref::Node(placed.names[&1]),
        at: Spot {
            slot: None,
            position: Vec3::new(100_000 * 1_000 * 1_000, 0, 0),
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
    };
    let (moved, took) = send(&mut ws, edit_intent(&w, creator, 2, placed.version, far)).await;
    println!("#3958: the far move: {moved:?} in {took:?}");
    assert_eq!(
        (moved.kind, moved.reason.as_str()),
        (2, "edit.off-ground"),
        "the far move is refused by name, not timed out"
    );
    let (next, took) = send(
        &mut ws,
        edit_intent(&w, creator, 3, moved.version, wall(&w, -25 * M, 30 * M)),
    )
    .await;
    println!("#3958: the next edit: {next:?} in {took:?}");
    assert_eq!(next.kind, 1, "the next edit commits: {next:?}");
}

// --- B20 (#3356, 0.135 A1): a running world enforces joined-part building -------------------------------------------

/// N2's test world with a rack bay at its build site, its slots numbered as the bay's entry numbers them (the facts
/// give a kind its slots by the things that have them), and the folder of entries: the four construction kinds, the
/// body, and on the bay a form that stands an upright in its first upright slot, a Soul's act that would leave a part
/// hanging. Returns the facts and the bay's slot numbers, by name.
fn yard_world(d: &Path) -> (String, BTreeMap<String, u64>) {
    yard_world_raised(d, 0)
}

/// [`yard_world`] on ground raised `raise_mm` everywhere: the open ground's terrain is flat tiles at that height
/// (as import-eden reads Eden's; at 0, the yard's own), and every thing at the world's root stands on it.
fn yard_world_raised(d: &Path, raise_mm: i64) -> (String, BTreeMap<String, u64>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let mut texts = Vec::new();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let p = f.unwrap().path();
        let mut text = std::fs::read_to_string(&p).unwrap();
        if p.ends_with("rack_beam.json") {
            // A Soul may take a beam in its hand (0.135 A2's take from a hand), as a stone is taken.
            let mut e = json::parse(&text).unwrap();
            let form = json::parse(
                r#"{"take": {"who": "anyone", "starts": "act", "needs": [{"need": "hand", "free": true}],
                    "steps": [{"step": "take"}],
                    "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}}"#,
            )
            .unwrap();
            if let json::Value::Obj(o) = &mut e {
                o.push(("forms".into(), form));
            }
            text = e.to_json();
        }
        if p.ends_with("rack_bay.json") {
            let mut e = json::parse(&text).unwrap();
            let form = json::parse(
                r#"{"stand_upright": {"who": "anyone", "steps": [],
                    "effects": [{"change": "create", "kind": "mars:rack_upright", "into": "upright_a",
                                 "event": "stood"}]}}"#,
            )
            .unwrap();
            if let json::Value::Obj(o) = &mut e {
                o.push(("forms".into(), form));
            }
            text = e.to_json();
        }
        std::fs::write(entries.join(p.file_name().unwrap()), &text).unwrap();
        texts.push((p.file_name().unwrap().to_string_lossy().into_owned(), text));
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    // The bay's slots as its entry numbers them.
    let mut bay =
        json::parse(&texts.iter().find(|(n, _)| n == "rack_bay.json").unwrap().1).unwrap();
    if let json::Value::Obj(o) = &mut bay {
        o.retain(|(k, _)| k != "forms");
    }
    let kind = replica::kinds::entry::entry_to_kind(&bay.to_json()).unwrap();
    let mut kinds = replica::kinds::Kinds::default();
    kinds.load(&[("rack_bay", kind.as_str())]);
    let def = kinds
        .admits()
        .into_keys()
        .find_map(|k| {
            kinds
                .get(&k)
                .filter(|d| d.name.as_str().starts_with("mars:rack_bay@"))
        })
        .expect("the bay's kind");
    let slots: Vec<(u64, String, [i64; 3])> = def
        .slots
        .iter()
        .map(|(n, s)| {
            (
                *n,
                s.name.as_ref().unwrap().as_str().to_owned(),
                s.at_mm.unwrap_or([0, 0, 0]),
            )
        })
        .collect();
    let numbers: BTreeMap<String, u64> = slots.iter().map(|s| (s.1.clone(), s.0)).collect();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref": "testworld-rack-bay@1", "hash": "{}", "name": "mars:rack_bay", "form": "point"}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/testworld-rack-bay@1"))
                ))
                .unwrap(),
            ),
            ("things", json::Value::Arr(a)) => {
                let slots = slots
                    .iter()
                    .map(|(n, id, at)| {
                        json::Value::Obj(vec![
                            ("n".into(), num(*n as i64)),
                            ("id".into(), json::Value::s(id)),
                            ("kind".into(), json::Value::s("bay")),
                            ("at".into(), json::Value::Arr(at.iter().map(|&v| num(v)).collect())),
                            ("yaw".into(), num(0)),
                            ("capacity".into(), num(1)),
                        ])
                    })
                    .collect();
                a.push(json::Value::Obj(vec![
                    ("id".into(), json::Value::s("site-bay")),
                    ("def".into(), json::Value::s("testworld-rack-bay@1")),
                    ("ref".into(), json::Value::s("testworld-rack-bay@1")),
                    ("parent".into(), json::Value::Null),
                    (
                        "pose".into(),
                        json::Value::Arr([65_000, 0, -24_000, 0].iter().map(|&v| num(v)).collect()),
                    ),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s("the site's rack bay")),
                    ("slots".into(), json::Value::Arr(slots)),
                ]));
            }
            _ => {}
        }
    }
    if raise_mm != 0 {
        for (k, v) in top.iter_mut() {
            if let ("things", json::Value::Arr(a)) = (k.as_str(), v) {
                for t in a.iter_mut() {
                    let json::Value::Obj(o) = t else { continue };
                    let root = o
                        .iter()
                        .any(|(k, v)| k == "parent" && matches!(v, json::Value::Null));
                    for (k, v) in o.iter_mut() {
                        if let ("pose", json::Value::Arr(p)) = (k.as_str(), v)
                            && root
                            && let Some(json::Value::Int(y)) = p.get(1).cloned()
                        {
                            p[1] = json::Value::Int(y + i128::from(raise_mm));
                        }
                    }
                }
            }
        }
    }
    // #7128: the yard always has its terrain, flat at 0 unless raised. A world with no terrain has open ground only over
    // the squares its things' boxes span: a crew taking frame A at that edge took the ground from under the yard, now
    // that its take and its lift are written with the walkers' maps.
    {
        let num = |v: i64| json::Value::Int(i128::from(v));
        // Tiles 64 m a side, one cell each, flat at `raise_mm`: heights are four little-endian i32 mm, classes a byte.
        let mut bytes = Vec::new();
        for _ in 0..4 {
            bytes.extend((raise_mm as i32).to_le_bytes());
        }
        let b64 = |b: &[u8]| -> String {
            const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
            let mut out = String::new();
            for c in b.chunks(3) {
                let n = (u32::from(c[0]) << 16)
                    | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                    | u32::from(*c.get(2).unwrap_or(&0));
                for k in 0..4 {
                    if k <= c.len() {
                        out.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
                    } else {
                        out.push('=');
                    }
                }
            }
            out
        };
        let mut tiles = Vec::new();
        for tx in -6..=6 {
            for tz in -6..=6 {
                tiles.push(json::Value::Obj(vec![
                    ("tx".into(), num(tx)),
                    ("tz".into(), num(tz)),
                    ("heights".into(), json::Value::s(&b64(&bytes))),
                    ("classes".into(), json::Value::s(&b64(&[0]))),
                ]));
            }
        }
        top.push((
            "ground".into(),
            json::Value::Obj(vec![
                ("tileM".into(), num(64)),
                ("tiles".into(), json::Value::Arr(tiles)),
            ]),
        ));
    }
    (f.to_json(), numbers)
}

/// An upright, as a creator places it: into the bay's slot `slot`, or on the open ground at (x, z) µm.
fn upright(
    w: &Seeded,
    kinds: &replica::tree::Rules,
    into: Option<(Id, u64)>,
    x: i64,
    z: i64,
) -> Op {
    let kind = kinds
        .kinds
        .keys()
        .find(|k| k.starts_with("mars:rack_upright@"))
        .expect("the upright's kind")
        .clone();
    let (parent, at) = match into {
        Some((bay, slot)) => (
            bay,
            Spot {
                slot: Some(slot),
                position: Vec3::new(0, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
        ),
        None => (
            w.ground,
            Spot {
                slot: None,
                position: Vec3::new(x, 0, z),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: w.ground,
                    height: 0,
                },
            },
        ),
    };
    Op::Place {
        name: 1,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(parent),
        at,
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// A Soul's act of form `verb` on `target`, on the world's socket.
fn act(s: &mut UnixStream, w: &Seeded, body: Id, sequence: u64, verb: &str, target: Id) {
    let i = Intent {
        actor: Actor::Soul(body),
        verb: Name::new(verb).unwrap(),
        target: Some(Target::Node(target)),
        parameters: BTreeMap::new(),
        sequence,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
}

/// #5374 review (finding 1): two crews' parts for one bay, sent together, each leave the bay's waits true at their own
/// commit (`assembly::waits_at_commit`), whichever commits last: two frames put in at once, then a seating and a take
/// (frame A back into upright_a while frame B comes out of upright_b). Whether the two parts are pending at the same
/// time depends on the ticks they land in; either way the field says what the bay holds.
#[test]
fn t4_two_crews_in_one_bay_leave_its_waits_true_at_each_commit() {
    let d = scratch("t4twocrews");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 4, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), pa: Vec3, pb: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                hands[b].walk_to(g, pb);
                let y = socket_end(&mut hands[b].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            hands[a].walk_to(g, pa);
            hands[b].walk_to(g, pb);
            let x = socket_end(&mut hands[a].s);
            let y = socket_end(&mut hands[b].s);
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let crew = |hands: &mut [Hand], (a, b): (usize, usize)| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = hands[b].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
    let slot_at = |slot: &str| {
        let k = slots[slot];
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    let ends = |at: Vec3| frame_ends(v3(at.x, 0, at.z));
    // Two answers sent together: each its own crew's, both admitted.
    let together = |hands: &mut [Hand],
                    x: (usize, &str, Id, BTreeMap<u64, Value>),
                    y: (usize, &str, Id, BTreeMap<u64, Value>),
                    what: &str| {
        hands[x.0].send(x.1, x.2, x.3);
        hands[y.0].send(y.1, y.2, y.3);
        let (a, b) = (socket_end(&mut hands[x.0].s), socket_end(&mut hands[y.0].s));
        println!("{what}: {a:?} {b:?}");
        assert_eq!((a.kind, b.kind), (1, 1), "{what}: {a:?} {b:?}");
    };

    // Crews A (Souls 1, 2) and B (Souls 3, 4) each take a frame off the stand and carry it to its slot.
    let (p, q) = ends(where_is(&w, fa).2);
    both(&mut hands, (0, 1), p, q, "crew A to frame A");
    let crew_a = crew(&mut hands, (0, 1));
    assert_eq!(
        hands[0].act("part:take", crew_a, part(fa)).kind,
        1,
        "frame A taken"
    );
    let (p, q) = ends(where_is(&w, fb).2);
    both(&mut hands, (2, 3), p, q, "crew B to frame B");
    let crew_b = crew(&mut hands, (2, 3));
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken"
    );
    let (ua, ub) = (slot_at("upright_a"), slot_at("upright_b"));
    let (p, q) = ends(ua);
    both(&mut hands, (0, 1), p, q, "frame A to upright_a");
    let (p, q) = ends(ub);
    both(&mut hands, (2, 3), p, q, "frame B to upright_b");

    // Two frames put in together: the beams wait on nothing, whichever seating committed last.
    together(
        &mut hands,
        (0, "part:put", crew_a, into("upright_a")),
        (2, "part:put", crew_b, into("upright_b")),
        "both frames put in",
    );
    assert_eq!(
        (where_is(&w, fa).0, where_is(&w, fb).0),
        (Some(bay), Some(bay))
    );
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_a", "upright_b"])),
        "waits with both frames in"
    );
    // Frame A out again (crew A's unseat): each beam waits on upright_a.
    let got = hands[0].act("part:unseat", crew_a, part(fa));
    assert_eq!(got.kind, 1, "frame A out: {got:?}");
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_b"])),
        "waits with frame B alone in"
    );
    // A seating and a take together: frame A back into upright_a while frame B comes out of upright_b.
    together(
        &mut hands,
        (0, "part:put", crew_a, into("upright_a")),
        (2, "part:unseat", crew_b, part(fb)),
        "frame A in while frame B comes out",
    );
    assert_eq!(
        (where_is(&w, fa).0, where_is(&w, fb).0),
        (Some(bay), Some(crew_b))
    );
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_a"])),
        "waits with frame A alone in"
    );
}

/// #7725: a crew's kept hold is the crew's node's own field, numbered apart from the node's others, so a joined part
/// whose crews' holders all left the world (each hold kept, `souls:holder-left-structure-kept`) keeps its crews and
/// their holds across a restart: every activity is restored, and each frame still has its one kept crew. On main the
/// kept count took the node's pairs field and each crew was dropped at the restart (`not-an-activity`).
#[test]
fn a_crew_built_joined_part_keeps_its_crews_and_kept_holds_across_a_restart() {
    let d = scratch("keptrestart");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 6, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_clocked(&w, &socket);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), pa: Vec3, pb: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                hands[b].walk_to(g, pb);
                let y = socket_end(&mut hands[b].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            // The first walk births a body. Finish it before the next Soul acts so body ids and
            // approach paths do not depend on which connection the server happens to read first.
            hands[a].walk_to(g, pa);
            let x = socket_end(&mut hands[a].s);
            hands[b].walk_to(g, pb);
            let y = socket_end(&mut hands[b].s);
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let crew = |hands: &mut [Hand], (a, b): (usize, usize)| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = hands[b].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
    let slot_at = |slot: &str| {
        let k = slots[slot];
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    let ends = |at: Vec3| frame_ends(v3(at.x, 0, at.z));
    // Two answers sent together: each its own crew's, both admitted.
    let together = |hands: &mut [Hand],
                    x: (usize, &str, Id, BTreeMap<u64, Value>),
                    y: (usize, &str, Id, BTreeMap<u64, Value>),
                    what: &str| {
        hands[x.0].send(x.1, x.2, x.3);
        hands[y.0].send(y.1, y.2, y.3);
        let (a, b) = (socket_end(&mut hands[x.0].s), socket_end(&mut hands[y.0].s));
        println!("{what}: {a:?} {b:?}");
        assert_eq!((a.kind, b.kind), (1, 1), "{what}: {a:?} {b:?}");
    };

    // Crews A (Souls 1, 2) and B (Souls 3, 4) each take a frame off the stand and carry it to its slot.
    let (p, q) = ends(where_is(&w, fa).2);
    both(&mut hands, (0, 1), p, q, "crew A to frame A");
    let crew_a = crew(&mut hands, (0, 1));
    assert_eq!(
        hands[0].act("part:take", crew_a, part(fa)).kind,
        1,
        "frame A taken"
    );
    let (p, q) = ends(where_is(&w, fb).2);
    both(&mut hands, (2, 3), p, q, "crew B to frame B");
    let crew_b = crew(&mut hands, (2, 3));
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken"
    );
    let (ua, ub) = (slot_at("upright_a"), slot_at("upright_b"));
    let (p, q) = ends(ua);
    both(&mut hands, (0, 1), p, q, "frame A to upright_a");
    let (p, q) = ends(ub);
    both(&mut hands, (2, 3), p, q, "frame B to upright_b");

    // Two frames put in together: the beams wait on nothing, whichever seating committed last.
    together(
        &mut hands,
        (0, "part:put", crew_a, into("upright_a")),
        (2, "part:put", crew_b, into("upright_b")),
        "both frames put in",
    );
    assert_eq!(
        (where_is(&w, fa).0, where_is(&w, fb).0),
        (Some(bay), Some(bay))
    );
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_a", "upright_b"])),
        "waits with both frames in"
    );
    // The put's receipt precedes the holders' steps round their frame ends. The beam needs those
    // paths clear; wait for the world's final stances before bringing its crew through them.
    at_stances(&w, crew_a, fa, "frame A held");
    at_stances(&w, crew_b, fb, "frame B held");
    // Crew C (Souls 5, 6) puts beam 1 in beam_low_l, joined to both frames.
    let b1 = im.nodes["yard-beam-1"];
    let (p, q) = beam_ends(where_is(&w, b1).2);
    both(&mut hands, (4, 5), p, q, "crew C to beam 1");
    let crew_c = crew(&mut hands, (4, 5));
    assert_eq!(
        hands[4].act("part:take", crew_c, part(b1)).kind,
        1,
        "beam 1 taken"
    );
    let (p, q) = beam_ends(slot_at("beam_low_l"));
    both(&mut hands, (4, 5), p, q, "beam 1 to the bay");
    let got = hands[4].act("part:put", crew_c, into("beam_low_l"));
    assert_eq!(got.kind, 1, "beam 1 in: {got:?}");
    // Every Soul leaves the world: each frame's last holder leaves with beam 1 joined to it, so its hold is kept.
    for (k, h) in hands.iter_mut().enumerate() {
        h.send_to(answers::LEAVE, None, BTreeMap::new());
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
    }
    let kept = (crews_on(&w, fa), crews_on(&w, fb));
    assert_eq!(
        kept,
        ((1, 1), (1, 1)),
        "each frame held by one kept crew before the restart"
    );
    drop(hands);
    drop(s);
    // Recovery is observed without issuing any more commands. A restarted test clock has no
    // first tick yet, so use the normal startup path for the recovery assertions.
    let s = serve_with(&w, &socket, None);
    let mut dropped = Vec::new();
    loop {
        let l = s
            .lines
            .recv_timeout(Duration::from_secs(120))
            .expect("listening");
        if l.contains("not restored") {
            dropped.push(l.clone());
        }
        if l.starts_with("listening ") {
            break;
        }
    }
    assert_eq!(dropped, Vec::<String>::new(), "every activity restored");
    assert_eq!(
        (crews_on(&w, fa), crews_on(&w, fb), where_is(&w, b1).0),
        ((1, 1), (1, 1), Some(bay)),
        "the crews and their kept holds after the restart, beam 1 in its place"
    );
}

/// #7728: appends one record to the stopped world `w`'s log that sets `field` of each of `nodes` to `to`, unchecked by
/// this build's rules: it stands for a store written by another build, whose activity nodes this one may not read.
fn plant(w: &Seeded, nodes: &[Id], field: u64, to: Value) {
    use replica::effects::{Body, Change, ChangeRec, Effect, Envelope, Part, Rest};
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let at = logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .map(|e| e.envelope.at)
        .max()
        .unwrap();
    let effects = nodes
        .iter()
        .enumerate()
        .map(|(k, node)| Effect {
            envelope: Envelope {
                sequence: copy.version() + k as u64,
                at,
                cause: replica::effects::Cause::World,
                actor: Actor::World,
                audience: t.node(t.handle(*node).unwrap()).unwrap().audience(),
                node: *node,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Set {
                    node: *node,
                    field,
                    to: to.clone(),
                    by: None,
                },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        })
        .collect();
    let part = Part::of_effects(copy.header().hash().to_bytes().to_vec(), effects).unwrap();
    let (mut log, _) =
        sim::log::Log::open(sim::log::FileStore::open(&w.dir.join("log")).unwrap(), 1).unwrap();
    let n = log.append(part.stored().to_vec()).unwrap();
    log.wait_durable(n + 1).unwrap();
    drop(log.close());
}

/// #7728: an activity whose saved node does not read at a restart is never dropped with its members still linked to
/// it (a holder the engine no longer knows). Crews A and B hold the two frames in the bay (each stands only while held:
/// nothing braces it yet) and crew C carries beam 2; the world stops, and a store from another build leaves each crew's
/// node unreadable (its expiry bytes, where a number is read). At the restart each is named (`not-an-activity`) and its
/// members are taken out as the world takes them out of a withdrawn kind's activity: crew C's carry breaks off and
/// beam 2 is set down; in crews A and B the first holder lets go with its share kept and the last keeps holding
/// (`souls:hold-kept`), since letting go would leave its frame standing held by nobody; crew C, emptied, ends, told
/// `souls:activity-unreadable`. Nothing moves in the bay.
#[test]
fn an_unreadable_activity_at_a_restart_is_named_and_its_members_taken_out_safely() {
    crews_let_go_at_a_restart(
        "unreadable",
        &|w, crews| {
            plant(
                w,
                &crews,
                replica::activity::F_EXPIRES,
                Value::Bytes(vec![9]),
            )
        },
        "not-an-activity",
        sim::activity::ACTIVITY_UNREADABLE,
    );
}

/// #7732: an activity whose kind has no definition at a restart is never left with its members still linked to it.
/// The crews of the #7728 test above; the world stops, and the crews' kind (the carry entry's activity) is taken out
/// of the world's entries. At the restart each crew is named (`activity-kind-unknown`) and its members are taken out
/// by the kind's stand-in, which holds nobody to anybody, pairs nobody and waits on no move: crew C's carry breaks off
/// and beam 2 is set down; in crews A and B the first holder lets go with its share kept and the last keeps holding
/// (`souls:hold-kept`), since the structure says letting go would leave its frame held by nobody; crew C, emptied,
/// ends, told `souls:activity-kind-unknown`, and no body is left its member. Nothing moves in the bay.
#[test]
fn an_activity_of_a_kind_gone_at_a_restart_is_named_and_its_members_taken_out_safely() {
    crews_let_go_at_a_restart(
        "kindgone",
        &|w, _| {
            let entry = w.dir.join("entries").join("mars.carry.json");
            assert!(entry.is_file(), "the crews' kind's entry in the world");
            std::fs::remove_file(entry).unwrap();
        },
        "activity-kind-unknown",
        sim::activity::ACTIVITY_KIND_UNKNOWN,
    );
}

/// The #7728 and #7732 tests: crews A and B hold the two frames in the bay and crew C carries beam 2; the world stops,
/// `spoil` changes what the next start reads (the world, the three crews), and the world starts again. Each crew is
/// named `named` at the start; crew C ends told `why` with beam 2 set down and no member left; crews A and B keep
/// one holder each, named; nothing moves in the bay.
fn crews_let_go_at_a_restart(tag: &str, spoil: &dyn Fn(&Seeded, [Id; 3]), named: &str, why: &str) {
    let d = scratch(tag);
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 6, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), pa: Vec3, pb: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                hands[b].walk_to(g, pb);
                let y = socket_end(&mut hands[b].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            hands[a].walk_to(g, pa);
            hands[b].walk_to(g, pb);
            let x = socket_end(&mut hands[a].s);
            let y = socket_end(&mut hands[b].s);
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let crew = |hands: &mut [Hand], (a, b): (usize, usize)| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = hands[b].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
    let slot_at = |slot: &str| {
        let k = slots[slot];
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    let ends = |at: Vec3| frame_ends(v3(at.x, 0, at.z));
    // Two answers sent together: each its own crew's, both admitted.
    let together = |hands: &mut [Hand],
                    x: (usize, &str, Id, BTreeMap<u64, Value>),
                    y: (usize, &str, Id, BTreeMap<u64, Value>),
                    what: &str| {
        hands[x.0].send(x.1, x.2, x.3);
        hands[y.0].send(y.1, y.2, y.3);
        let (a, b) = (socket_end(&mut hands[x.0].s), socket_end(&mut hands[y.0].s));
        println!("{what}: {a:?} {b:?}");
        assert_eq!((a.kind, b.kind), (1, 1), "{what}: {a:?} {b:?}");
    };

    // Crews A (Souls 1, 2) and B (Souls 3, 4) each take a frame off the stand and carry it to its slot.
    let (p, q) = ends(where_is(&w, fa).2);
    both(&mut hands, (0, 1), p, q, "crew A to frame A");
    let crew_a = crew(&mut hands, (0, 1));
    assert_eq!(
        hands[0].act("part:take", crew_a, part(fa)).kind,
        1,
        "frame A taken"
    );
    let (p, q) = ends(where_is(&w, fb).2);
    both(&mut hands, (2, 3), p, q, "crew B to frame B");
    let crew_b = crew(&mut hands, (2, 3));
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken"
    );
    let (ua, ub) = (slot_at("upright_a"), slot_at("upright_b"));
    let (p, q) = ends(ua);
    both(&mut hands, (0, 1), p, q, "frame A to upright_a");
    let (p, q) = ends(ub);
    both(&mut hands, (2, 3), p, q, "frame B to upright_b");

    // Two frames put in together: the beams wait on nothing, whichever seating committed last.
    together(
        &mut hands,
        (0, "part:put", crew_a, into("upright_a")),
        (2, "part:put", crew_b, into("upright_b")),
        "both frames put in",
    );
    assert_eq!(
        (where_is(&w, fa).0, where_is(&w, fb).0),
        (Some(bay), Some(bay))
    );
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_a", "upright_b"])),
        "waits with both frames in"
    );
    let b2 = im.nodes["yard-beam-2"];
    let (p, q) = beam_ends(where_is(&w, b2).2);
    both(&mut hands, (4, 5), p, q, "crew C to beam 2");
    let crew_c = crew(&mut hands, (4, 5));
    assert_eq!(
        hands[4].act("part:take", crew_c, part(b2)).kind,
        1,
        "beam 2 taken"
    );
    assert_eq!(where_is(&w, b2).0, Some(crew_c), "beam 2 rides crew C");
    drop(hands);
    drop(s);
    let before = logged(&w).len();
    spoil(&w, [crew_a, crew_b, crew_c]);
    let s = serve_with(&w, &socket, None);
    let restart = format!("not restored: {named}");
    let mut named = 0;
    loop {
        let l = s
            .lines
            .recv_timeout(Duration::from_secs(120))
            .expect("listening");
        if l.contains(&restart) {
            named += 1;
        }
        if l.starts_with("listening ") {
            break;
        }
    }
    assert_eq!(named, 3, "each crew named at the start ({restart})");
    let events = |name: &str| -> Vec<BTreeMap<u64, Value>> {
        logged(&w)[before..]
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == name)
            .map(|ev| ev.fields.clone())
            .collect()
    };
    let told = Value::Text(Name::new(why).unwrap());
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let ended = events("souls:activity-ended")
            .iter()
            .any(|f| f.get(&1) == Some(&crew_c.to_value()) && f.get(&2) == Some(&told));
        if ended && where_is(&w, b2).0 == Some(g) {
            break;
        }
        assert!(
            Instant::now() < end,
            "crew C ended, told why, and beam 2 set down"
        );
        std::thread::sleep(Duration::from_millis(250));
    }
    let kept = events("souls:hold-kept").len();
    assert!(kept >= 2, "crews A and B keep holding, named: {kept}");
    assert_eq!(
        (crews_on(&w, fa), crews_on(&w, fb)),
        ((1, 1), (1, 1)),
        "each frame's crew stays, its first holder's share kept"
    );
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    assert!(t.handle(crew_c).is_none(), "crew C's node is gone");
    let linked = |body: Id| {
        t.links_at(body)
            .iter()
            .filter(|e| t.ty(e).as_str() == "souls:member" && e.other == crew_c)
            .count()
    };
    let left: usize = w.souls.iter().map(|s| linked(body_of(&w, *s))).sum();
    assert_eq!(left, 0, "no body is left a member of crew C");
    assert_eq!(
        (where_is(&w, fa).0, where_is(&w, fb).0),
        (Some(bay), Some(bay)),
        "nothing moved in the bay"
    );
}

/// #5374 review: the start's pass on an imported world whose bay is built (its two frames and four beams in its slots
/// as the world's facts place them). Each bay's waits are written in a part of their own: written, the built bay says
/// it is full (the empty map); refused by the joined-part rule (an imported bay holds no joints), the refusal is said,
/// the field stays absent ("not stated") and nothing else of the start goes with it: the world serves and a Soul walks.
#[test]
fn t4_the_start_pass_on_an_imported_built_bay() {
    let d = scratch("t4built");
    let (facts, slots) = yard_world(&d);
    let mut f = json::parse(&facts).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let at = |slot: &str| -> [i64; 3] {
        match slot {
            "upright_a" => [0, 0, -1_448],
            "upright_b" => [0, 0, 1_448],
            "beam_high_l" => [-572, 863, 0],
            "beam_high_r" => [572, 863, 0],
            "beam_low_l" => [-572, 254, 0],
            _ => [572, 254, 0],
        }
    };
    let built: BTreeMap<&str, &str> = BTreeMap::from([
        ("yard-frame-1", "upright_a"),
        ("yard-frame-2", "upright_b"),
        ("yard-beam-1", "beam_low_l"),
        ("yard-beam-2", "beam_low_r"),
        ("yard-beam-3", "beam_high_l"),
        ("yard-beam-4", "beam_high_r"),
    ]);
    let num = |v: i64| json::Value::Int(i128::from(v));
    for (k, v) in top.iter_mut() {
        let ("things", json::Value::Arr(a)) = (k.as_str(), v) else {
            continue;
        };
        for t in a.iter_mut() {
            let json::Value::Obj(o) = t else { continue };
            let Some(slot) = o.iter().find_map(|(k, v)| match (k.as_str(), v) {
                ("id", json::Value::Str(id)) => built.get(id.as_str()).copied(),
                _ => None,
            }) else {
                continue;
            };
            o.retain(|(k, _)| !["parent", "pose", "slot"].contains(&k.as_str()));
            let p = at(slot);
            o.push(("parent".into(), json::Value::s("site-bay")));
            o.push((
                "pose".into(),
                json::Value::Arr(vec![num(p[0]), num(p[1]), num(p[2]), num(0)]),
            ));
            o.push((
                "slot".into(),
                json::Value::Obj(vec![("n".into(), num(slots[slot] as i64))]),
            ));
        }
    }
    let facts = f.to_json();
    let w = seed_entries(&d, &facts, 1, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    // The start's first tick may come before the world says it is listening: every line is read for the refusal.
    let mut refused = None;
    let seen = |l: &str, refused: &mut Option<String>| {
        if l.starts_with("worldd: ") {
            println!("served: {l}");
        }
        if l.starts_with("worldd: a bay's waits were not written") {
            *refused = Some(l.to_owned());
        }
    };
    let end = Instant::now() + Duration::from_secs(120);
    loop {
        let l = s
            .lines
            .recv_timeout(end - Instant::now())
            .expect("listening");
        seen(&l, &mut refused);
        if l.starts_with("listening ") {
            break;
        }
    }
    let bay = import_eden::load(&facts).unwrap().nodes["site-bay"];
    let held = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let h = t.handle(bay).unwrap();
        t.children(h).unwrap_or(&[]).len()
    };
    assert_eq!(
        held, 6,
        "the imported bay holds its two frames and four beams"
    );
    // The start's pass: the field written, or its refusal said.
    let end = Instant::now() + Duration::from_secs(20);
    let waits = loop {
        if let Some(v) = waits_of(&w, bay) {
            break Some(v);
        }
        while let Ok(l) = s.lines.try_recv() {
            seen(&l, &mut refused);
        }
        if refused.is_some() || Instant::now() > end {
            break None;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    println!("the built bay's waits from the start: {waits:?}; refused: {refused:?}");
    match (&waits, &refused) {
        (Some(v), _) => assert_eq!(v, &Value::Map(BTreeMap::new()), "a full bay: the empty map"),
        (None, Some(l)) => assert!(l.contains("support"), "refused by the rule: {l}"),
        (None, None) => panic!("the start's pass neither wrote the field nor said why"),
    }
    // Nothing else of the start went with it: the world serves, and its Soul walks.
    let mut hand = Hand::new(&socket, &w, w.souls[0]);
    hand.walk_to(w.ground, v3(40 * M, 0, -22 * M));
    let got = socket_end(&mut hand.s);
    assert_eq!(got.kind, 1, "a Soul walks after the start: {got:?}");
}

/// 0.135 A2, review round seven: parts rest at the ground's height. On ground raised 1 m (terrain tiles, as Eden's),
/// a frame set down as a holder leaves the world rests on the raised ground, not 1 m under it. Under the two-holder
/// rule and the coordinator's decision of 28 Nov (N4), a frame is put in its slot by two, and when one of them
/// retires it leaves the crew and the other, who alone does not hold it up, lays it down beside the bay (frame A);
/// with no side to lay it on, the other holds it on with the retired share kept, and when it retires too the frame is
/// set down on the raised ground, laid flat or left standing on its base, with no jump (frame B).
#[test]
fn a2_parts_rest_at_the_grounds_height() {
    const RAISE: i64 = 1_000_000;
    let d = scratch("a2raised");
    let (facts, slots) = yard_world_raised(&d, RAISE / 1000);
    let w = seed_entries(&d, &facts, 6, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let g = w.ground;
    {
        let (copy, _) = served_copy(&w);
        let t = sim::ground::scene::Terrain::of(copy.tree(), g)
            .unwrap()
            .unwrap();
        assert_eq!(
            t.height_at(65_000_000, -24_000_000),
            Some(RAISE),
            "the bay's ground is raised"
        );
    }
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), pa: Vec3, pb: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place, and its own
            // walk then closes on it.
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                hands[b].walk_to(g, pb);
                let y = socket_end(&mut hands[b].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            let (x, y) = {
                hands[a].walk_to(g, pa);
                hands[b].walk_to(g, pb);
                let x = socket_end(&mut hands[a].s);
                (x, socket_end(&mut hands[b].s))
            };
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let one = |hands: &mut [Hand], k: usize, p: Vec3, what: &str| {
        hands[k].walk_to(g, p);
        let x = socket_end(&mut hands[k].s);
        assert_eq!(x.kind, 1, "{what}: {x:?}");
    };
    let crew = |hands: &mut [Hand], (a, b): (usize, usize)| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = hands[b].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let ua = {
        let k = slots["upright_a"];
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    let ends = frame_ends;
    // A crew of Souls `ab` takes frame A from where it lies, puts it in upright_a, and Soul `ab.0` retires (it leaves
    // the world): Soul `ab.1` keeps the hold alone (a seated frame's holder may not just let go).
    let seat = |hands: &mut [Hand], ab: (usize, usize), fa: Id, what: &str| {
        // A frame on its yard stand is taken from beside its edges; one left standing on the ground at its slot, or in
        // it, from behind its posts (571.5 mm either side of its middle, 0.35 m off its 38 mm back face): the world
        // keeps a walker off its edges' places there.
        let (p, q) = if [Some(bay), Some(g)].contains(&where_is(&w, fa).0) {
            let (copy, _) = served_copy(&w);
            let t = copy.tree();
            let x = sim::ground::scene::xform_to(t, t.handle(fa).unwrap(), t.handle(g).unwrap())
                .unwrap();
            let at = |dx: i64| {
                let p = x.point(v3(dx, 0, -388_000)).unwrap();
                v3(p.x, 0, p.z)
            };
            (at(571_500), at(-571_500))
        } else {
            frame_ends_of(&w, fa)
        };
        both(hands, ab, p, q, what);
        let c = crew(hands, ab);
        let got = hands[ab.0].act("part:take", c, part(fa));
        assert_eq!(got.kind, 1, "{what}: taken: {got:?}");
        let (p, q) = ends(ua);
        both(hands, ab, p, q, what);
        println!(
            "{what}: its crew stands at {:?}, its node at {:?}; the slot at {ua:?}",
            stand_now(&w, hands[ab.0].soul, hands[ab.1].soul),
            where_is(&w, c).2
        );
        let got = hands[ab.0].act(
            "part:put",
            c,
            BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots["upright_a"]))]),
        );
        assert_eq!(got.kind, 1, "{what}: put: {got:?}");
        let gone = body_of(&w, w.souls[ab.0]);
        hands[ab.0].send_to(answers::LEAVE, None, BTreeMap::new());
        let got = socket_end(&mut hands[ab.0].s);
        assert_eq!(got.kind, 1, "{what}: Soul {} retires: {got:?}", ab.0 + 1);
        // The next crew walks where it stood: the test waits on the world, for its body to have left.
        left_the_world(&w, gone, what);
        c
    };
    let on_ground = |what: &str, mid: i64| {
        println!(
            "{what}: its middle {} mm above the raised ground",
            (mid - RAISE) / 1000
        );
        assert!(
            (RAISE..=RAISE + 120_000).contains(&mid),
            "{what}: on the raised ground, not in it or over it: middle {mid} µm"
        );
    };

    // Laid down by the rest when one of its two holders retires (the coordinator's decision of 28 Nov: a retire leaves
    // the crew, then the rules of letting go): Soul 2 alone does not hold frame A up, so it lays it down beside the bay.
    let wait_on_ground = |f: Id, what: &str| {
        let end = Instant::now() + Duration::from_secs(30);
        while where_is(&w, f).0 != Some(g) {
            assert!(Instant::now() < end, "{what}: not on the ground");
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    let c = seat(&mut hands, (0, 1), fa, "frame A in");
    wait_on_ground(fa, "frame A laid down at Soul 1's retire");
    // #5374: the lay-down's commit states the bay's waits again: each beam waits on both frames, not frame B's alone.
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &[])),
        "waits after frame A was laid down"
    );
    let (_, mid, lying) = rest_of(&w, fa, 1_219);
    assert!(lying, "laid down");
    on_ground("laid down beside the bay", mid);
    assert_eq!(hands[1].act("activity:leave", c, BTreeMap::new()).kind, 1);
    // It steps away from frame A's slot, where the next crew stands.
    one(
        &mut hands,
        1,
        v3(ua.x - 4_000_000, 0, ua.z - 4_000_000),
        "Soul 2 steps away",
    );

    // Frame B, with frame A lying on one side of the bay and Soul 6 standing on the other: at Soul 4's retire Soul 5 has
    // no side to lay it on, so it holds it on in its slot with Soul 4's share kept (`souls:hold-kept`), standing on
    // its base on the raised ground. Soul 6 walks off and Soul 5 retires too: frame B, its last holder gone, is set down
    // (laid flat, or left standing where it stands), on the raised ground, with no jump.
    one(
        &mut hands,
        5,
        v3(ua.x + 2_200_000, 0, ua.z),
        "Soul 6 beside the bay",
    );
    let c = seat(&mut hands, (3, 4), fb, "frame B in");
    let end = Instant::now() + Duration::from_secs(30);
    while !logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .any(|ev| ev.name.as_str() == "souls:hold-kept" && ev.fields.get(&1) == Some(&c.to_value()))
    {
        assert!(
            Instant::now() < end,
            "frame B held on at Soul 4's retire: no souls:hold-kept"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(where_is(&w, fb).0, Some(bay), "frame B still in its slot");
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_a"])),
        "waits with frame B held on in upright_a"
    );
    let (base, _, lying) = rest_of(&w, fb, 1_219);
    assert!(
        !lying && (base - RAISE).abs() <= 1_000,
        "standing on its base: {base} µm"
    );
    one(
        &mut hands,
        5,
        v3(ua.x + 6_000_000, 0, ua.z),
        "Soul 6 walks off",
    );
    hands[4].send_to(answers::LEAVE, None, BTreeMap::new());
    let got = socket_end(&mut hands[4].s);
    assert_eq!(got.kind, 1, "Soul 5 retires: {got:?}");
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let (base, mid, lying) = rest_of(&w, fb, 1_219);
        let down = where_is(&w, fb).0 == Some(g);
        if down {
            println!(
                "frame B set down at its last holder's retire: {}, base {} mm, middle {} mm above the raised ground",
                if lying { "lying" } else { "standing" },
                (base - RAISE) / 1000,
                (mid - RAISE) / 1000
            );
            match lying {
                true => on_ground("frame B laid flat", mid),
                false => assert!(
                    (base - RAISE).abs() <= 1_000,
                    "on its base, with no jump: {base} µm"
                ),
            }
            break;
        }
        assert!(
            Instant::now() < end,
            "frame B set down at its last holder's retire"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
    // #5374: the retire's set-down states the bay's waits again, in its own commit.
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &[])),
        "waits after frame B was set down"
    );
}

/// B20 A1 and A2 (#3356): a world served from N2's test world with its yard and a bay at the site reads the
/// construction kinds' joined-part rule as it starts (it prints the bays, standing parts and bearing parts it read),
/// and refuses, `support.none`, both a creator's edit that stands an upright alone in the bay and a Soul's act that
/// does the same; the same upright placed on the open ground commits.
#[tokio::test(flavor = "multi_thread")]
async fn b20_a_running_world_refuses_a_part_left_hanging() {
    let d = scratch("b20");
    let (facts, slots) = yard_world(&d);
    let slot = slots["upright_a"];
    let w = seed_entries(&d, &facts, 1, (62, -24), Some(&d.join("entries")));
    let bucket = d.join("bucket");
    let (c, creator) = creator(0xc0);
    record(&bucket, &w, c);
    let socket = d.join("s");
    let s = serve(&w, &socket, &bucket);
    let joined = s.line("joined parts: ", 120);
    println!("{joined}");
    assert_eq!(
        joined,
        "joined parts: bays [mars:deck_bay, mars:deck_row_2, mars:deck_row_3, mars:deck_single, mars:rack_bay], standing [mars:rack_upright, mars:rack_upright_12ft], \
         bearing [mars:deck_beam, mars:plywood_sheet, mars:rack_beam, mars:stair_flight, mars:two_by_four]"
    );
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let im = import_eden::load(&facts).unwrap();
    let bay = im.nodes["site-bay"];
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            1,
            0,
            upright(&w, &rules, Some((bay, slot)), 0, 0),
        ),
    )
    .await;
    println!("a creator stands an upright alone in the bay: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "support.none"));
    let (got, _) = send(
        &mut ws,
        edit_intent(
            &w,
            creator,
            2,
            got.version,
            upright(&w, &rules, None, 60 * M, -20 * M),
        ),
    )
    .await;
    assert_eq!(
        got.kind, 1,
        "an upright on the open ground commits: {got:?}"
    );
    // No Soul stands until it acts (C3): its walk births it near the site, then its act on the bay.
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, 63 * M, -24 * M);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul's walk ends: {got:?}");
    act(&mut souls, &w, w.souls[0], 2, "mars:stand_upright", bay);
    let got = socket_end(&mut souls);
    println!("a Soul's act stands an upright alone in the bay: {got:?}");
    assert_eq!((got.kind, got.reason.as_str()), (2, "support.none"));
}

/// #3956: a batch whose fields would outgrow what one log record holds is refused by name (`edit.too-large`) before
/// it reaches the world, and the world keeps answering: the edit after it commits. The field is set to 7 MB (under
/// the bulk limit, sent on the world's socket as the gateway hands on a bulk edit); each rows operation writes the
/// whole field again, so three of them in one batch come to 21 MB, over `replica::edit::WRITTEN_MOST`.
#[test]
fn an_oversize_rows_edit_is_refused_by_name_and_the_world_keeps_answering() {
    let d = scratch("rows-big");
    let w = seed(&d, &testworld::generate(1, 0).unwrap().text, 1, (-40, 30));
    let (id, actor) = creator(0xc3);
    static_creator(&w, id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut world = connect_socket(&socket);
    const FIELD: u64 = 90;
    let row = |k: u64, len: usize| {
        Value::Array(vec![
            Value::Uint(k),
            Value::Uint(0),
            Value::Bytes(vec![k as u8; len]),
        ])
    };
    let rows = |rows: Vec<Value>| Op::Rows {
        node: Ref::Node(w.ground),
        field: FIELD,
        rows,
    };
    // Each batch planned against the newest version it has seen: the ground's own changes make an older plan stale.
    let (mut sequence, mut planned) = (0, 0);
    let mut edit = |ops: Vec<Op>| loop {
        sequence += 1;
        let bytes = edit_batch_intent(&w, actor, sequence, planned, ops.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let got = edit(vec![Op::Set {
        node: Ref::Node(w.ground),
        field: FIELD,
        to: Value::Array(vec![row(0, 7 << 20)]),
    }]);
    assert_eq!(got.kind, 1, "a 7 MB field of rows: {got:?}");
    let got = edit(vec![rows(Vec::new())]);
    assert_eq!((got.kind, got.reason.as_str()), (2, "edit.rows"), "no rows");
    let got = edit((1..4).map(|k| rows(vec![row(k, 64)])).collect());
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "edit.too-large"),
        "three writes of a 7 MB field in one batch"
    );
    let got = edit(vec![wall(&w, -30 * M, 30 * M)]);
    assert_eq!(got.kind, 1, "the world still answers and edits: {got:?}");
}

/// The 0.132 release check's gesture (#1960): a Soul's wave on its own body in a served world, three times. Its run
/// starts in the act's tick, its move (`souls:form-move`, the record the page draws the gesture from) starts in the same
/// tick, and its `done` receipt comes when the move ends, 1.2 s on (`wave`: 0.3 s to the contact, 0.9 s after): the
/// receipt never goes out before the move plays. World times from the log, the run found by its id and body; the
/// answers' wall times are printed, never asserted.
#[test]
fn a_gestures_move_starts_in_its_acts_tick_and_its_receipt_comes_when_it_ends() {
    let d = scratch("gesture");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json");
    std::fs::copy(root, entries.join("humanoid.json")).unwrap();
    let w = seed_entries(
        &d,
        &testworld::generate(1, 0).unwrap().text,
        1,
        (-40, 30),
        Some(&entries),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -37 * M, 30 * M);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul's walk births it: {got:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let body = t
        .links_at(w.souls[0])
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("the Soul's body");
    // The body's form runs from the log, by run (event field 1 the run, 2 its body): each event's first world time. A
    // wave's run is the one run not seen before it, never one picked by the machine's clock, which a loaded world's
    // ticks run behind.
    let runs = || {
        let log = std::fs::read(w.dir.join("log")).unwrap();
        let mut at: BTreeMap<u64, BTreeMap<String, i64>> = BTreeMap::new();
        for rec in sim::log::recover(&log).unwrap().records {
            if sim::recorder::is_input(&rec) {
                continue;
            }
            for e in replica::effects::Part::read(&rec).unwrap().effects {
                for v in e.events.iter().flatten() {
                    if !v.name.as_str().starts_with("souls:form-")
                        || v.fields.get(&2) != Some(&body.to_value())
                    {
                        continue;
                    }
                    let Some(Value::Uint(run)) = v.fields.get(&1) else {
                        continue;
                    };
                    at.entry(*run)
                        .or_default()
                        .entry(v.name.as_str().to_owned())
                        .or_insert(e.envelope.at);
                }
            }
        }
        at
    };
    let mut seen: std::collections::BTreeSet<u64> = runs().into_keys().collect();
    for round in 0..3u64 {
        let i = Intent {
            actor: Actor::Soul(w.souls[0]),
            verb: Name::new("eden:wave").unwrap(),
            target: Some(Target::Node(body)),
            parameters: BTreeMap::new(),
            sequence: 2 + round,
            basis: basis(w.root.scope(), 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        let sent = Instant::now();
        souls
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        souls.write_all(&bytes).unwrap();
        let mut kinds = Vec::new();
        loop {
            let got = socket_answer(&mut souls);
            kinds.push((got.kind, sent.elapsed().as_millis()));
            if got.kind != 3 {
                break;
            }
        }
        // The run's entries, in world time.
        let at = runs();
        let new: Vec<u64> = at.keys().copied().filter(|r| !seen.contains(r)).collect();
        assert_eq!(new.len(), 1, "wave {round} is one new run: {at:?}");
        seen.extend(&new);
        let run = &at[&new[0]];
        let time = |event: &str| {
            *run.get(event)
                .unwrap_or_else(|| panic!("wave {round}: no {event} in {run:?}"))
        };
        let (started, moved, ended) = (
            time("souls:form-started"),
            time("souls:form-move"),
            time("souls:form-ended"),
        );
        println!(
            "wave {round}: answers (kind, ms after the send) {kinds:?}; move +{} ms after the run started, ended +{} ms",
            (moved - started) / 1000,
            (ended - started) / 1000
        );
        assert_eq!(kinds.first().map(|k| k.0), Some(3), "accepted first");
        assert_eq!(kinds.last().map(|k| k.0), Some(1), "then done");
        assert!(
            moved - started <= 100_000,
            "the move starts within two ticks of the run"
        );
        assert_eq!(ended - moved, 1_200_000, "done when the move ends");
    }
}

/// N2's test world with chairs (as [`seat_world`]'s) at the given `(id, x, z)` mm on the open ground.
fn chairs_world(at: &[(&str, i64, i64)]) -> String {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref": "core-chair@1", "hash": "{}", "name": "core:chair", "form": "point", "layer": "solid",
                        "door": false, "mesh": false, "slots": 1}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-chair@1"))
                ))
                .unwrap(),
            ),
            ("things", json::Value::Arr(a)) => {
                for (id, x, z) in at {
                    a.push(
                        json::parse(&format!(
                            r#"{{"id": "{id}", "def": "core-chair@1", "ref": "core-chair@1", "parent": null,
                                "pose": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "a chair",
                                "solids": [[-160, -150, 22, 22, 0, 0, 430, 0, 0], [160, -150, 22, 22, 0, 0, 430, 0, 0],
                                           [-160, 150, 22, 22, 0, 0, 430, 0, 0], [160, 150, 22, 22, 0, 0, 430, 0, 0]],
                                "slots": [{{"n": 1, "id": "seat", "kind": "seat", "at": [0, 470, 20], "yaw": 0,
                                           "capacity": 1}}]}}"#
                        ))
                        .unwrap(),
                    );
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

/// Soul `soul` (body `body`) points at node `at`, as intent `sequence`, and the point ends done.
fn point_at(souls: &mut UnixStream, w: &Seeded, body: Id, sequence: u64, at: Id) {
    let i = Intent {
        actor: Actor::Soul(w.souls[0]),
        verb: Name::new("eden:point").unwrap(),
        target: Some(Target::Node(body)),
        parameters: BTreeMap::from([(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"toward".to_vec()),
                at.to_value(),
            ])]),
        )]),
        sequence,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    souls
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    souls.write_all(&bytes).unwrap();
    let got = socket_end(souls);
    assert_eq!(got.kind, 1, "the point at {at:?} ends done: {got:?}");
}

/// The hands each `souls:point` record of `body` in the log names, in order.
fn point_hands(w: &Seeded, body: Id) -> Vec<Vec<String>> {
    let text = |v: &Value| match v {
        Value::Text(n) => n.as_str().to_owned(),
        Value::Bytes(b) => String::from_utf8_lossy(b).into_owned(),
        v => panic!("not text: {v:?}"),
    };
    let mut hands = Vec::new();
    for part in logged(w) {
        for e in &part.effects {
            for v in e.events.iter().flatten() {
                if v.name.as_str() != "souls:form-move"
                    || v.fields.get(&2) != Some(&body.to_value())
                {
                    continue;
                }
                let Some(Value::Map(r)) = v.fields.get(&3) else {
                    continue;
                };
                if r.get(&2).map(text).as_deref() != Some("souls:point") || r.contains_key(&9) {
                    continue;
                }
                let Some(Value::Array(limbs)) = r.get(&4) else {
                    panic!("limbs: {r:?}")
                };
                hands.push(
                    limbs
                        .iter()
                        .map(text)
                        .filter(|l| l.starts_with("souls:hand"))
                        .collect::<Vec<_>>(),
                );
            }
        }
    }
    hands
}

/// N2's test world with the given chairs and one Soul at (-40 m, 30 m), served; the Soul walks to (-37 m, 30 m). With
/// `seats`, the chairs are seats (the chair's entry is in the world's entries), else only things to point at.
fn point_world(
    name: &str,
    chairs: &[(&str, i64, i64)],
    seats: bool,
) -> (Seeded, BTreeMap<String, Id>, UnixStream, Served) {
    let d = scratch(name);
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::copy(
        kinds.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    if seats {
        std::fs::copy(kinds.join("seating/chair.json"), entries.join("chair.json")).unwrap();
    }
    let text = chairs_world(chairs);
    let nodes = import_eden::load(&text).expect("loads").nodes;
    let w = seed_entries(&d, &text, 1, (-40, 30), Some(&entries));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -37 * M, 30 * M);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul's walk births it: {got:?}");
    (w, nodes, souls, s)
}

/// P4e R3: a Soul standing facing +x (a chair 1.5 m straight ahead is the nearest thing when its walk ends, so it
/// turns to it) points at a chair 2 m ahead and 2 m to its right (+z), then at one 2 m ahead and 2 m to its left: the
/// two `souls:point` records' limbs name the right hand, then the left. Before: the left both times.
#[test]
fn a_point_takes_the_hand_on_its_things_side() {
    let (w, nodes, mut souls, _s) = point_world(
        "point-hand",
        &[
            ("p4e-ahead", -35_500, 30_000),
            ("p4e-right", -35_000, 32_000),
            ("p4e-left", -35_000, 28_000),
        ],
        false,
    );
    let body = body_of(&w, w.souls[0]);
    point_at(&mut souls, &w, body, 2, nodes["p4e-right"]);
    point_at(&mut souls, &w, body, 3, nodes["p4e-left"]);
    let hands = point_hands(&w, body);
    println!("the points' hands: {hands:?}");
    assert_eq!(
        hands,
        vec![vec!["souls:hand-right"], vec!["souls:hand-left"]],
        "the right hand at the chair on the right, the left at the one on the left"
    );
}

/// P4e R3, review item 11: a seated Soul faces the way its seat faces, the chair's +z (`PlaceAt::sat_facing`), not its
/// pose's +x in the slot's frame. Seated in a chair 1 m ahead of it, it points at a chair 3 m to the seat's -x, its
/// right as it sits facing +z, then at one 3 m to its +x, its left: the right hand, then the left. Before (forward the
/// chair's +x): both straight ahead or behind, so the first free hand, the left, both times.
#[test]
fn a_seated_point_takes_the_hand_on_its_things_side() {
    let (w, nodes, mut souls, _s) = point_world(
        "point-hand-seated",
        &[
            ("p4e-seat", -36_000, 29_500),
            ("p4e-west", -39_000, 29_600),
            ("p4e-east", -33_000, 29_600),
        ],
        true,
    );
    let body = body_of(&w, w.souls[0]);
    act(&mut souls, &w, w.souls[0], 2, "eden:sit", nodes["p4e-seat"]);
    let got = socket_end(&mut souls);
    assert_eq!(got.kind, 1, "the Soul sits: {got:?}");
    point_at(&mut souls, &w, body, 3, nodes["p4e-west"]);
    point_at(&mut souls, &w, body, 4, nodes["p4e-east"]);
    let hands = point_hands(&w, body);
    println!("the seated points' hands: {hands:?}");
    assert_eq!(
        hands,
        vec![vec!["souls:hand-right"], vec!["souls:hand-left"]],
        "seated facing +z: the right hand at the chair to its -x, the left at the one to its +x"
    );
}

/// 0.135: a dance for a while (`act dance for=20`) in a served world is one run whose move repeats back to back. The log
/// holds a record of it for viewers (`souls:form-move`) at its first move and again 15 s on, so a viewer who comes in
/// mid-dance draws it from the next, each planned to the latest the dance can end; not one a move (25 here). The run
/// ends (`souls:form-ended`, where the page cuts it) once its 20 s have passed, at the end of its last whole move.
#[test]
fn a_dance_for_a_while_is_a_move_record_every_15_s_for_viewers_and_ends_after_its_length() {
    let d = scratch("dance-for");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json");
    std::fs::copy(root, entries.join("humanoid.json")).unwrap();
    let w = seed_entries(
        &d,
        &testworld::generate(1, 0).unwrap().text,
        1,
        (-40, 30),
        Some(&entries),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -37 * M, 30 * M);
    assert_eq!(socket_end(&mut souls).kind, 1, "the Soul's walk births it");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let body = t
        .links_at(w.souls[0])
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("the Soul's body");
    let i = Intent {
        actor: Actor::Soul(w.souls[0]),
        verb: Name::new("eden:dance").unwrap(),
        target: Some(Target::Node(body)),
        parameters: BTreeMap::from([(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"for".to_vec()),
                Value::Uint(20),
            ])]),
        )]),
        sequence: 2,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    souls
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    souls.write_all(&bytes).unwrap();
    let mut kinds = Vec::new();
    loop {
        let got = socket_answer(&mut souls);
        kinds.push(got.kind);
        if got.kind != 3 {
            break;
        }
    }
    assert_eq!(kinds.last(), Some(&1), "done: {kinds:?}");
    // The body's form events, in log order: (name, world time, the move record's planned ends).
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let mut events: Vec<(String, i64, Vec<i64>)> = Vec::new();
    for rec in sim::log::recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in replica::effects::Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                if !v.name.as_str().starts_with("souls:form-")
                    || v.fields.get(&2) != Some(&body.to_value())
                {
                    continue;
                }
                let ends = match v.fields.get(&3) {
                    Some(Value::Map(r)) => match r.get(&8) {
                        Some(Value::Array(a)) => a
                            .iter()
                            .filter_map(|x| match x {
                                Value::Uint(u) => i64::try_from(*u).ok(),
                                _ => None,
                            })
                            .collect(),
                        _ => Vec::new(),
                    },
                    _ => Vec::new(),
                };
                events.push((v.name.as_str().to_owned(), e.envelope.at, ends));
            }
        }
    }
    let moves: Vec<_> = events.iter().filter(|e| e.0 == "souls:form-move").collect();
    let ended: Vec<_> = events
        .iter()
        .filter(|e| e.0 == "souls:form-ended")
        .collect();
    println!("dance events: {events:?}");
    assert_eq!(
        moves.len(),
        2,
        "a record at the start and 15 s on, not one a move"
    );
    let (start, planned) = (moves[0].1, *moves[0].2.last().expect("planned ends"));
    let again = moves[1].1 - start;
    assert!(
        (15_000_000..15_000_000 + 900_000).contains(&again),
        "the record again at the first move 15 s on: {again}"
    );
    assert_eq!(moves[1].2.last(), Some(&planned), "planned to the same end");
    let end = ended.last().expect("the run ended").1;
    assert!(
        (start + 20_000_000..=start + 20_800_000 + 100_000).contains(&end),
        "it dances its 20 s, to its last whole move: ended {} ms in",
        (end - start) / 1000
    );
    assert!(
        planned >= end,
        "the record is planned to the latest the dance can end: {planned} < {end}"
    );
}

/// "Exercise." (`act exercise each=5`) in a served world is one run of three repeated moves back to back: the log holds
/// a record for viewers (`souls:form-move`) of each, by the move's own name (jumping_jacks, push_ups, sit_ups, the
/// names the page draws), in that order and each planned past its start, before the run ends `done`.
#[test]
fn exercise_writes_each_of_its_three_moves_for_viewers() {
    let d = scratch("exercise");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json");
    std::fs::copy(root, entries.join("humanoid.json")).unwrap();
    let w = seed_entries(
        &d,
        &testworld::generate(1, 0).unwrap().text,
        1,
        (-40, 30),
        Some(&entries),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -37 * M, 30 * M);
    assert_eq!(socket_end(&mut souls).kind, 1, "the Soul's walk births it");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let body = t
        .links_at(w.souls[0])
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("the Soul's body");
    let i = Intent {
        actor: Actor::Soul(w.souls[0]),
        verb: Name::new("eden:exercise").unwrap(),
        target: Some(Target::Node(body)),
        parameters: BTreeMap::from([(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"each".to_vec()),
                Value::Uint(5),
            ])]),
        )]),
        sequence: 2,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    souls
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    souls.write_all(&bytes).unwrap();
    let mut kinds = Vec::new();
    loop {
        let got = socket_answer(&mut souls);
        kinds.push(got.kind);
        if got.kind != 3 {
            break;
        }
    }
    assert_eq!(kinds.last(), Some(&1), "done: {kinds:?}");
    // The body's moves for viewers, in log order: (the move's name, world time, its last planned end).
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let mut moves: Vec<(String, i64, i64)> = Vec::new();
    let mut ended = None;
    for rec in sim::log::recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in replica::effects::Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                if v.fields.get(&2) != Some(&body.to_value()) {
                    continue;
                }
                if v.name.as_str() == "souls:form-ended" {
                    ended = Some(e.envelope.at);
                }
                if v.name.as_str() != "souls:form-move" {
                    continue;
                }
                let Some(Value::Map(r)) = v.fields.get(&3) else {
                    continue;
                };
                let name = match r.get(&2) {
                    Some(Value::Text(t)) => t.as_str().to_owned(),
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    other => format!("{other:?}"),
                };
                let last = match r.get(&8) {
                    Some(Value::Array(a)) => a
                        .iter()
                        .filter_map(|x| match x {
                            Value::Uint(u) => i64::try_from(*u).ok(),
                            _ => None,
                        })
                        .next_back()
                        .unwrap_or(0),
                    _ => 0,
                };
                moves.push((name, e.envelope.at, last));
            }
        }
    }
    println!("exercise moves: {moves:?}; ended {ended:?}");
    let names: Vec<&str> = moves
        .iter()
        .map(|m| m.0.rsplit(':').next().unwrap_or(""))
        .collect();
    assert_eq!(names, ["jumping_jacks", "push_ups", "sit_ups"], "{moves:?}");
    assert!(
        moves.iter().all(|m| m.2 > m.1),
        "each planned past its start"
    );
    assert!(
        ended.is_some_and(|e| e >= moves[2].1),
        "the run ends after the last"
    );
}

/// One Soul's end of the world's socket (0.135 A2): its own connection, so two Souls' walks run at once and each
/// reads its own answers.
struct Hand {
    s: UnixStream,
    soul: Id,
    lineage: Scope,
    sequence: u64,
    /// The crew this Soul last acted in ([`crew_mark`]).
    crew: Option<Id>,
    /// The world's test clock, when it is served on one ([`TestClock`], #7013).
    clock: Option<Arc<std::sync::Mutex<TestClock>>>,
}

/// #5373: a test Soul's walk names the crew it last acted in (walk parameter 4), as the client's `carry to` does, so a
/// loaded carrier's walk walks its crew; its leave forgets it.
fn crew_mark(crew: &mut Option<Id>, verb: &str, target: Option<Id>, p: &mut BTreeMap<u64, Value>) {
    match (verb, target) {
        ("activity:leave", _) => *crew = None,
        (v, Some(t))
            if v.starts_with("carry:")
                || v.starts_with("part:")
                || matches!(v, "activity:accept" | "activity:join" | "activity:start") =>
        {
            *crew = Some(t)
        }
        (v, _) if v.ends_with(":walk") => {
            if let Some(c) = *crew {
                p.entry(4).or_insert(c.to_value());
            }
        }
        _ => {}
    }
}

impl Hand {
    fn new(socket: &Path, w: &Seeded, soul: Id) -> Hand {
        let s = connect_socket(socket);
        s.set_read_timeout(Some(Duration::from_secs(90))).unwrap();
        Hand {
            s,
            soul,
            lineage: w.root.scope(),
            sequence: 0,
            crew: None,
            clock: clock_of(&w.dir),
        }
    }

    fn send(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) {
        self.send_to(verb, Some(target), parameters);
    }

    fn send_to(&mut self, verb: &str, target: Option<Id>, mut parameters: BTreeMap<u64, Value>) {
        crew_mark(&mut self.crew, verb, target, &mut parameters);
        self.sequence += 1;
        let i = Intent {
            actor: Actor::Soul(self.soul),
            verb: Name::new(verb).unwrap(),
            target: target.map(Target::Node),
            parameters,
            sequence: self.sequence,
            basis: basis(self.lineage, 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        self.s
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.s.write_all(&bytes).unwrap();
        clock_sent(&self.s, self.clock.as_ref(), self.soul, self.sequence);
    }

    fn act(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) -> Got {
        self.send(verb, target, parameters);
        socket_end(&mut self.s)
    }

    fn walk_to(&mut self, ground: Id, at: Vec3) {
        let p = BTreeMap::from([(1, Value::Array(vec![int(at.x), int(0), int(at.z)]))]);
        self.send("eden:walk", ground, p);
    }
}

/// Every part the served world has logged, in order.
fn logged(w: &Seeded) -> Vec<replica::effects::Part> {
    logged_all(w)
        .into_iter()
        .filter(|p| !p.effects.is_empty())
        .collect()
}

/// Every part of the world's log, in order, each entry with no effects among them: a tick whose only news is where its
/// bodies are writes one, and a walk's last body rows can sit there (#5620). Every reader of the body rows
/// (`answers::BODIES`) reads through this, not [`logged`].
fn logged_all(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// Crew `crew`'s last word of who holds which grip (#5067, `souls:carry-grips`) once `ok` takes it, within 10 s of world time: its
/// phase and the bodies holding, in order.
fn grips_said(w: &Seeded, crew: Id, ok: impl Fn(&str, &[Id]) -> bool) -> (String, Vec<Id>) {
    use sim::activity::carry::grips::{GRIPS, Holds};
    let c = clock_of(&w.dir).expect("grips waits use the test clock");
    let from = c.lock().unwrap().tick;
    loop {
        let last = logged(w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .map(|h| (h.phase, h.holds.iter().map(|x| x.body).collect::<Vec<_>>()))
            .next_back();
        if let Some((phase, bodies)) = last.filter(|(p, b)| ok(p, b)) {
            return (phase, bodies);
        }
        assert!(
            c.lock().unwrap().tick - from < 10_000_000 / TICK_US,
            "no grips word for {}",
            crew.counter()
        );
        pass(w, Duration::from_millis(100));
    }
}

/// The node of a kind starting `prefix` created by the entries numbered `entries`.
fn created_by(w: &Seeded, entries: &[u64], prefix: &str) -> Id {
    use replica::effects::{Body, Change};
    for p in logged(w) {
        for e in p
            .effects
            .iter()
            .filter(|e| entries.contains(&e.envelope.sequence))
        {
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Create { node, kind, .. } = &c.change
                        && kind.as_str().starts_with(prefix)
                    {
                        return *node;
                    }
                }
            }
        }
    }
    panic!("no {prefix} created by {entries:?}")
}

/// The activity kind named `plain` as the world pins it, as an intent names it: its plain name and its hash's bytes.
fn pinned_activity(w: &Seeded, plain: &str) -> Value {
    let text = std::fs::read_to_string(w.dir.join("world.kinds")).unwrap();
    let full = text
        .lines()
        .filter_map(|l| l.strip_prefix("# souls-boot-activity "))
        .filter_map(|l| l.split_whitespace().nth(1))
        .find(|f| f.starts_with(&format!("{plain}@")))
        .unwrap_or_else(|| panic!("the world pins {plain}"));
    let hex = full.split_once('@').unwrap().1;
    Value::Array(vec![
        Value::Text(Name::new(plain).unwrap()),
        Value::Bytes(from_hex(hex).unwrap()),
    ])
}

/// What the served world holds now: `id`'s parent and slot, and its place in the open ground's frame (zero in a crew's
/// slot).
/// #5374: what bay `bay`'s empty slots wait on, as the served tree holds it ([`sim::structure::F_WAITS`]).
fn waits_of(w: &Seeded, bay: Id) -> Option<Value> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.node(t.handle(bay)?)?
        .fields()
        .get(&sim::structure::F_WAITS)
        .cloned()
}

/// #5374: a rack bay's waits with the frames in `filled` seated: each empty frame slot nothing, each beam the empty
/// frame slots (a rack bay's slots by name, `slots`).
fn rack_waits(slots: &BTreeMap<String, u64>, filled: &[&str]) -> Value {
    let mut frames: Vec<u64> = ["upright_a", "upright_b"]
        .iter()
        .filter(|f| !filled.contains(*f))
        .map(|f| slots[*f])
        .collect();
    frames.sort();
    let frames: Vec<Value> = frames.into_iter().map(Value::Uint).collect();
    Value::Map(
        slots
            .iter()
            .filter(|(n, _)| !filled.contains(&n.as_str()))
            .map(|(n, k)| {
                let on = if n.starts_with("beam") {
                    frames.clone()
                } else {
                    vec![]
                };
                (*k, Value::Array(on))
            })
            .collect(),
    )
}

fn where_is(w: &Seeded, id: Id) -> (Option<Id>, Option<u64>, Vec3) {
    place_in(served_copy(w).0.tree(), w.ground, id)
}

/// [`where_is`] in `t`, a copy of the world whose ground is `ground`.
fn place_in(t: &replica::tree::Tree, ground: Id, id: Id) -> (Option<Id>, Option<u64>, Vec3) {
    let h = t.handle(id).expect("the node");
    let n = t.node(h).unwrap();
    // A part in a crew's slot has no place of its own on the ground (the crew's node has no slot points).
    let at =
        sim::ground::scene::xform_to(t, h, t.handle(ground).unwrap()).map_or(Vec3::ZERO, |x| x.pos);
    (n.parent(), n.slot(), at)
}

/// The body a Soul's first intent gave it (C3), by its `souls:body-of` link.
fn body_of(w: &Seeded, soul: Id) -> Id {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.links_at(soul)
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("a body")
}

/// Where body `body` last stood, as the log's body rows have it (bodies are not written to the tree as they walk).
fn body_at(w: &Seeded, body: Id) -> Vec3 {
    last_row_in(&logged_all(w), body).expect("a body row").0
}

/// `body`'s last body row in `parts`: its place and the tick of the part that holds it.
fn last_row_in(parts: &[replica::effects::Part], body: Id) -> Option<(Vec3, u64)> {
    let mut at = None;
    for p in parts {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    let tick = match p.rest.get(&answers::TICK) {
                        Some(Value::Uint(n)) => *n,
                        _ => 0,
                    };
                    at = Some((pose.position, tick));
                }
            }
        }
    }
    at
}

fn v3(x: i64, y: i64, z: i64) -> Vec3 {
    Vec3::new(x, y, z)
}

/// The `why` of each event named `event` written by the entries numbered `entries`, with the load it names.
fn whys(w: &Seeded, entries: &[u64], event: &str) -> Vec<(Id, String)> {
    logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter(|e| entries.contains(&e.envelope.sequence))
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == event)
        .filter_map(|ev| match (ev.fields.get(&2), ev.fields.get(&3)) {
            (Some(load), Some(Value::Text(t))) => {
                Some((replica::effects::read_id(load).ok()?, t.as_str().to_owned()))
            }
            _ => None,
        })
        .collect()
}

/// Waits (at most 60 s) until body `body` is no longer in the served world's tree (a retired Soul's body has left),
/// and fails otherwise.
fn left_the_world(w: &Seeded, body: Id, what: &str) {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let (copy, _) = served_copy(w);
        if copy.tree().handle(body).is_none() {
            return;
        }
        drop(copy);
        assert!(
            Instant::now() < end,
            "{what}: the retired body {} is still in the world, at {:?}",
            replica::world_model::show(body),
            body_at(w, body)
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// The crews on part `id` (its children of the crew's kind) and how many of them are kept holds (B18's `F_KEPT`).
fn crews_on(w: &Seeded, id: Id) -> (usize, usize) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let crews: Vec<_> = t
        .children(t.handle(id).unwrap())
        .unwrap_or(&[])
        .iter()
        .filter_map(|h| t.node(*h))
        .filter(|n| n.kind().as_str().starts_with("mars:carry_activity@"))
        .collect();
    let kept = crews
        .iter()
        .filter(
            |n| matches!(n.fields().get(&sim::structure::F_KEPT), Some(Value::Uint(k)) if *k > 0),
        )
        .count();
    (crews.len(), kept)
}

/// As [`whys`], for every entry caused by the intent that wrote the entries numbered `entries` (a retire's set-down is
/// written after its answer, through the walkers' maps): waits up to 10 s for one.
fn whys_caused(w: &Seeded, entries: &[u64], event: &str) -> Vec<(Id, String)> {
    let cause = logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .find(|e| entries.contains(&e.envelope.sequence))
        .map(|e| e.envelope.cause);
    for _ in 0..50 {
        let all: Vec<u64> = logged(w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .filter(|e| Some(e.envelope.cause) == cause)
            .map(|e| e.envelope.sequence)
            .collect();
        let found = whys(w, &all, event);
        if !found.is_empty() {
            return found;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    Vec::new()
}

/// The links of B18's joint type at `id`, as the served world holds them.
fn joints_at(w: &Seeded, id: Id) -> usize {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.links_at(id)
        .iter()
        .filter(|e| t.ty(e).as_str().contains("joint"))
        .count()
}

/// Where `id` rests in the open ground's frame: its origin's height, its middle's height (`up_mm` up its own y), and
/// whether it lies (its own y axis level).
fn rest_of(w: &Seeded, id: Id, up_mm: i64) -> (i64, i64, bool) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = sim::ground::scene::xform_to(t, t.handle(id).unwrap(), t.handle(w.ground).unwrap())
        .unwrap();
    let up = x.rot.rotate(Vec3::new(0, 1_000_000, 0)).unwrap();
    let mid = x.rot.rotate(Vec3::new(0, up_mm * 1000, 0)).unwrap();
    (x.pos.y, x.pos.y + mid.y, up.y.abs() < 100_000)
}

/// #5373 (T3.3, T3.2, T3.4) on the rack yard, by Souls' intents: crew A's opener names its goal, upright_a, on the
/// crew's node (`F_GOAL`); its back may not, a beam's slot is refused (`child-not-admitted`), the same goal again is
/// already done, and its back's walk away from the goal is refused `in-a-crew`. Once frame A is seated there the goal
/// is `[]`; crew B, holding frame B, is refused that slot as its goal (`slot.occupied`), and its goal is `[]` once it
/// sets frame B down.
#[test]
fn t3_a_crews_goal_is_its_openers_checked_by_its_slot_and_cleared_once_seated_or_set_down() {
    let d = scratch("t3goal");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 7, (36, -20), Some(&d.join("entries")));
    let (creator_id, _) = creator(0xa2);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), pa: Vec3, pb: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place (#5373: a
            // walk of the back's own would lead the crew again, and away from its goal it is refused).
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                still(&w, hands[b].soul);
                continue;
            }
            let (x, y) = {
                hands[a].walk_to(g, pa);
                hands[b].walk_to(g, pb);
                let x = socket_end(&mut hands[a].s);
                (x, socket_end(&mut hands[b].s))
            };
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let role = |r: &str| Value::Text(Name::new(r).unwrap());
    // An activity of `kind` on `place`: Soul `a` offers as `first`, Soul `b` accepts and it starts.
    let offer = |hands: &mut [Hand], (a, b): (usize, usize), kind: &str, first: &str, place: Id| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            place,
            BTreeMap::from([
                (1, pinned_activity(&w, kind)),
                (2, role(first)),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, &format!("{kind}@"));
        let got = hands[b].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let crew = |hands: &mut [Hand], ab: (usize, usize), place: Id| {
        offer(hands, ab, "mars:carry_activity", "mars:front", place)
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
    let slot_at = |slot: &str| {
        let k = slots[slot];
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    // A frame's carriers stand beside its edges ([`frame_ends`]), `dz` along z from it: they walk east in file and
    // keep their span (a carry whose carriers drift apart breaks off, C3).
    let ends = |at: Vec3, dz: i64| frame_ends(v3(at.x, 0, at.z + dz));
    let refused = |got: &Got, name: &str, what: &str| {
        println!("{what}: {got:?}");
        assert_eq!((got.kind, got.reason.as_str()), (2, name), "{what}");
    };

    // Crews A (Souls 1, 2) and B (Souls 3, 4) each take a frame off the stand and carry it to the bay.
    let (p, q) = ends(where_is(&w, fa).2, 0);
    both(&mut hands, (0, 1), p, q, "crew A to frame A");
    let crew_a = crew(&mut hands, (0, 1), g);
    let got = hands[0].act("part:take", crew_a, part(fa));
    println!("crew A takes frame A off the stand: {got:?}");
    assert_eq!(got.kind, 1, "taken");
    assert_eq!(where_is(&w, fa).0, Some(crew_a), "frame A rides its crew");
    // #5373 (T3.3): crew A's opener names its goal, upright_a, on the crew's node (`F_GOAL`); its other member may
    // not; a slot that does not admit a frame is refused, and the same goal named again is already done.
    let goal = |slot: &str| BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
    refused(
        &hands[1].act("carry:goal", crew_a, goal("upright_a")),
        "goal.not-the-opener",
        "crew A's goal from its back",
    );
    refused(
        &hands[0].act("carry:goal", crew_a, goal("beam_low_l")),
        "child-not-admitted",
        "crew A's goal a beam's slot",
    );
    let got = hands[0].act("carry:goal", crew_a, goal("upright_a"));
    assert_eq!(got.kind, 1, "crew A's goal: {got:?}");
    let goal_of = |crew: Id| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        t.node(t.handle(crew).unwrap())
            .unwrap()
            .fields()
            .get(&sim::activity::carry::F_GOAL)
            .cloned()
    };
    let named = Value::Array(vec![bay.to_value(), Value::Uint(slots["upright_a"])]);
    assert_eq!(
        goal_of(crew_a),
        Some(named.clone()),
        "F_GOAL on crew A's node"
    );
    let got = hands[0].act("carry:goal", crew_a, goal("upright_a"));
    assert_eq!(got.kind, 1, "the same goal again: already done: {got:?}");
    assert_eq!(
        whys_caused(&w, &got.entries, "souls:already-done"),
        vec![(fa, "carry:goal".to_owned())],
        "said already done, of frame A"
    );
    // A step toward the goal is any member's; one away from it, by one who did not open the crew, is refused.
    let far = v3(where_is(&w, fa).2.x - 9_000_000, 0, where_is(&w, fa).2.z);
    hands[1].walk_to(g, far);
    let got = socket_end(&mut hands[1].s);
    refused(
        &got,
        "in-a-crew",
        "crew A's back walks it away from its goal",
    );
    assert!(got.detail.contains("its goal is slot"), "{}", got.detail);
    let (p, q) = ends(where_is(&w, fb).2, 0);
    both(&mut hands, (2, 3), p, q, "crew B to frame B");
    let crew_b = crew(&mut hands, (2, 3), g);
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken"
    );
    let got = hands[2].act("carry:goal", crew_b, goal("upright_b"));
    assert_eq!(got.kind, 1, "crew B's goal: {got:?}");
    let ua = slot_at("upright_a");
    // Keep the crews on opposite sides of the slot. Both can still reach it,
    // with enough space between them for the full width of their bodies.
    let (p, q) = ends(ua, 300_000);
    both(&mut hands, (0, 1), p, q, "frame A to the bay");
    // 0.4 m short: from there each of crew B's carriers still reaches its hold where the frame would go (#5067).
    let (p, q) = ends(ua, -400_000);
    both(
        &mut hands,
        (2, 3),
        p,
        q,
        "frame B to the bay, 0.4 m short of upright_a",
    );
    let (a, b) = crew_now(&w, hands[0].soul, hands[1].soul).unwrap();
    let (c, d) = crew_now(&w, hands[2].soul, hands[3].soul).unwrap();
    let gap = a.z.min(b.z) - c.z.max(d.z);
    assert!(gap >= sim::ground::HUMAN_RADIUS * 2_000, "gap {gap} µm");
    // Both crews ask for upright_a; crew A's track is the shorter, so frame A is in when crew B's ends.
    hands[0].send("part:put", crew_a, into("upright_a"));
    hands[2].send("part:put", crew_b, into("upright_a"));
    let got = socket_end(&mut hands[0].s);
    println!("crew A puts frame A in upright_a: {got:?}");
    assert_eq!(got.kind, 1, "frame A in");
    let got = socket_end(&mut hands[2].s);
    refused(
        &got,
        "slot.occupied",
        "crew B into the same slot, at its track's end",
    );
    assert_eq!(where_is(&w, fa).0, Some(bay), "frame A in the bay");
    assert_eq!(
        goal_of(crew_a),
        Some(Value::Array(Vec::new())),
        "crew A's goal cleared once frame A is seated"
    );
    assert_eq!(
        where_is(&w, fb).0,
        Some(crew_b),
        "frame B still rides crew B"
    );
    refused(
        &hands[2].act("carry:goal", crew_b, goal("upright_a")),
        "slot.occupied",
        "crew B's goal the slot frame A fills",
    );
    std::thread::sleep(Duration::from_secs(2));
    let got = hands[2].act("carry:set-down", crew_b, BTreeMap::new());
    assert_eq!(got.kind, 1, "crew B sets frame B down: {got:?}");
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(
        goal_of(crew_b),
        Some(Value::Array(Vec::new())),
        "crew B's goal cleared once its frame is set down"
    );
    drop(s);
}

/// 0.135 A2 (#3340's B19, by intents): Souls take, put and unseat rack parts in a running world, each step its own
/// intent on its own connection, on N2's test world with a bay at the build site and the construction entries (B17).
/// A body plays in one activity at a time, and a crew of two starts it.
///
/// - Two Souls (crew A) take frame A off the stand, carry it 25 m and put it in `upright_a`, where they hold it; a walk
///   to its column ends clear of it, the ground rebuilt with the seating. Crew B, asked into the same slot while crew A's
///   frame is still on its way in, is refused `slot.occupied` at its track's end: frame B stays in its crew's slot and
///   goes back along a track to where its set-in started; its carriers having walked off meanwhile, its carry breaks
///   off there and it is set down (never pulled after them). Taken up again, from 3 m it may not be put
///   (`part.out-of-reach`); from beside `upright_b` it is. Its other carrier leaving the world (which leaves crew B
///   too), Soul 4, alone between the frames with frame B unbraced, may not let go (`support.none`) but lays it down:
///   not into the bay, not into a wall the creator put outside it, but on a side. It leaves; a crew puts frame B back.
/// - Refused before anything moves: a take by a conversation (`part.not-a-crew`), its lift (`not-a-carry`, C4), a
///   take of a frame riding another crew
///   (`part.held-by-another`), of a beam 25 m away (`part.out-of-reach`), of a beam in a Soul's hand (`part.in-a-hand`),
///   frame B into frame A's slot joined to frame A (`connectors-do-not-mate`).
/// - Crew C puts beam 1 in `beam_low_l`. With a Soul inside the bay, beam 2 into `beam_low_r` would shut it in: refused
///   `edit.would-cut-off` at its commit, the beam left in crew C's slot; once the Soul has walked out, the same put
///   commits; while it goes in, Soul 3 may not leave crew C (`crew.setting-in`). Crew C then takes beam 2 out again (an
///   unseat) and carries it off; when Soul 3 leaves the world on the way, the carry breaks off, the beam is set down
///   where it was, and Soul 1 may leave the crew.
/// - Taking frame A out from under beam 1 is refused `support.none`, and nothing changes.
#[test]
#[ignore = "E202 (#5424): passes through frame B set down beside its bay, taken up again lying from off its ends and put in upright_b; then Soul 4, its partner gone, lays frame B down alone (part:unseat) and is refused part.not-seated, not part.out-of-reach: a lone holder's unseat under the two-holder rule (#5067), not E202's"]
fn a2_souls_take_put_and_unseat_rack_parts_by_intents() {
    const H: i64 = 1_200_000;
    let d = scratch("a2seat");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 7, (36, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa2);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    // The world's creator's edits, on a connection of its own, each planned on the newest version it has seen.
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb, b1, b2) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
        im.nodes["yard-beam-1"],
        im.nodes["yard-beam-2"],
    );
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), pa: Vec3, pb: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place, and its own
            // walk then closes on it.
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                hands[b].walk_to(g, pb);
                let y = socket_end(&mut hands[b].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            let (x, y) = {
                hands[a].walk_to(g, pa);
                hands[b].walk_to(g, pb);
                let x = socket_end(&mut hands[a].s);
                (x, socket_end(&mut hands[b].s))
            };
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let one = |hands: &mut [Hand], k: usize, p: Vec3, what: &str| {
        hands[k].walk_to(g, p);
        let x = socket_end(&mut hands[k].s);
        assert_eq!(x.kind, 1, "{what}: {x:?}");
    };
    let role = |r: &str| Value::Text(Name::new(r).unwrap());
    // An activity of `kind` on `place`: Soul `a` offers as `first`, Soul `b` accepts and it starts.
    let offer = |hands: &mut [Hand], (a, b): (usize, usize), kind: &str, first: &str, place: Id| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            place,
            BTreeMap::from([
                (1, pinned_activity(&w, kind)),
                (2, role(first)),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, &format!("{kind}@"));
        let got = hands[b].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let crew = |hands: &mut [Hand], ab: (usize, usize), place: Id| {
        offer(hands, ab, "mars:carry_activity", "mars:front", place)
    };
    let leave =
        |hands: &mut [Hand], k: usize, c: Id| hands[k].act("activity:leave", c, BTreeMap::new());
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let into = |slot: &str| BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
    let slot_at = |slot: &str| {
        let k = slots[slot];
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    let across = |at: Vec3, dz: i64| (v3(at.x + H, 0, at.z + dz), v3(at.x - H, 0, at.z + dz));
    let along = beam_ends;
    // A frame's carriers stand beside its edges ([`frame_ends`]), `dz` along z from it: they walk east in file and
    // keep their span (a carry whose carriers drift apart breaks off, C3).
    let ends = |at: Vec3, dz: i64| frame_ends(v3(at.x, 0, at.z + dz));
    let refused = |got: &Got, name: &str, what: &str| {
        println!("{what}: {got:?}");
        assert_eq!((got.kind, got.reason.as_str()), (2, name), "{what}");
    };

    // Crews A (Souls 1, 2) and B (Souls 3, 4) each take a frame off the stand and carry it to the bay.
    let (p, q) = ends(where_is(&w, fa).2, 0);
    both(&mut hands, (0, 1), p, q, "crew A to frame A");
    let crew_a = crew(&mut hands, (0, 1), g);
    let got = hands[0].act("part:take", crew_a, part(fa));
    println!("crew A takes frame A off the stand: {got:?}");
    assert_eq!(got.kind, 1, "taken");
    assert_eq!(where_is(&w, fa).0, Some(crew_a), "frame A rides its crew");
    let (p, q) = ends(where_is(&w, fb).2, 0);
    both(&mut hands, (2, 3), p, q, "crew B to frame B");
    let crew_b = crew(&mut hands, (2, 3), g);
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken"
    );
    let (ua, ub) = (slot_at("upright_a"), slot_at("upright_b"));
    let (p, q) = ends(ua, 0);
    both(&mut hands, (0, 1), p, q, "frame A to the bay");
    // 0.4 m short: from there each of crew B's carriers still reaches its hold where the frame would go (#5067).
    let (p, q) = ends(ua, -400_000);
    both(
        &mut hands,
        (2, 3),
        p,
        q,
        "frame B to the bay, 0.4 m short of upright_a",
    );
    // Both crews ask for upright_a; crew A's track is the shorter, so frame A is in when crew B's ends.
    hands[0].send("part:put", crew_a, into("upright_a"));
    hands[2].send("part:put", crew_b, into("upright_a"));
    let got = socket_end(&mut hands[0].s);
    println!("crew A puts frame A in upright_a: {got:?}");
    assert_eq!(got.kind, 1, "frame A in");
    let got = socket_end(&mut hands[2].s);
    refused(
        &got,
        "slot.occupied",
        "crew B into the same slot, at its track's end",
    );
    assert_eq!(where_is(&w, fa).0, Some(bay), "frame A in the bay");
    assert_eq!(where_is(&w, crew_a).0, Some(fa), "crew A holds frame A");
    assert_eq!(
        where_is(&w, fb).0,
        Some(crew_b),
        "frame B still rides crew B"
    );
    // Its node goes back along a track to where its set-in started; there crew B sets it down (#5413: a loaded crew's
    // walks now walk it together, so walking apart no longer breaks the carry off; a set-down asked while the frame is
    // on its way back is refused until it is held again): frame B lies where its set-in started.
    for _ in 0..60 {
        let got = hands[2].act("carry:set-down", crew_b, BTreeMap::new());
        println!("crew B sets frame B down once it is back: {got:?}");
        if got.kind == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    std::thread::sleep(Duration::from_secs(3));
    let (parent, _, laid) = where_is(&w, fb);
    println!(
        "frame B, its carriers gone off: set down at ({}, {}) mm",
        laid.x / 1000,
        laid.z / 1000
    );
    assert_eq!(parent, Some(g), "frame B set down where its set-in started");
    // Crew B takes it up again; from there upright_b is too far to put it in.
    let (p, q) = frame_ends_of(&w, fb);
    both(&mut hands, (2, 3), p, q, "crew B back to frame B");
    let got = hands[2].act("part:take", crew_b, part(fb));
    assert_eq!(got.kind, 1, "frame B taken up again: {got:?}");
    let got = hands[0].act("part:take", crew_a, part(fb));
    refused(
        &got,
        "part.held-by-another",
        "crew A takes the frame riding crew B",
    );
    let got = hands[2].act("part:put", crew_b, into("upright_b"));
    refused(
        &got,
        "part.out-of-reach",
        "crew B puts frame B in upright_b from 3 m",
    );
    // The ground under frame A is rebuilt: a walk to its column ends clear of it.
    let column = v3(ua.x + 572_000, 0, ua.z);
    hands[1].walk_to(g, column);
    let got = socket_end(&mut hands[1].s);
    let at = body_at(&w, body_of(&w, w.souls[1]));
    let off = (i128::from(at.x - column.x).pow(2) + i128::from(at.z - column.z).pow(2)).isqrt();
    println!(
        "Soul 2 walks to frame A's column: {got:?}, ends {} mm from it",
        off / 1000
    );
    assert!(off > 100_000, "a walker goes round the seated frame");
    one(
        &mut hands,
        1,
        v3(ua.x + 3_000_000, 0, ua.z - 2_000_000),
        "Soul 2 stands clear",
    );
    let (p, q) = ends(ub, 0);
    both(
        &mut hands,
        (2, 3),
        p,
        q,
        "crew B round the bay to upright_b",
    );
    let mut joined = into("upright_b");
    joined.insert(4, Value::Array(vec![fa.to_value()]));
    let got = hands[2].act("part:put", crew_b, joined);
    refused(&got, "connectors-do-not-mate", "frame B joined to frame A");
    let got = hands[2].act("part:put", crew_b, into("upright_b"));
    println!("crew B, its carry going on, puts frame B in upright_b: {got:?}");
    assert_eq!(got.kind, 1, "frame B in");
    assert_eq!(where_is(&w, fb).0, Some(bay));
    // Soul 3 leaves the world, and with it crew B (a retire leaves every activity). Soul 4, alone between the two
    // frames, holds frame B unbraced: it may not let go, so it lays frame B down (a lone holder's unseat). Out of the bay
    // is blocked by a wall the creator puts there, and into the bay is never taken: it lies on a side, clear of both.
    hands[2].send_to(answers::LEAVE, None, BTreeMap::new());
    let got = socket_end(&mut hands[2].s);
    assert_eq!(got.kind, 1, "Soul 3 leaves the world: {got:?}");
    one(
        &mut hands,
        3,
        v3(ub.x, 0, ub.z - 2_000_000),
        "Soul 4 2 m from frame B",
    );
    let got = hands[3].act("part:unseat", crew_b, part(fb));
    refused(
        &got,
        "part.out-of-reach",
        "Soul 4 lays frame B down from 2 m",
    );
    one(
        &mut hands,
        3,
        v3(ub.x, 0, ub.z - 1_200_000),
        "Soul 4 between the frames",
    );
    let mut walls = Vec::new();
    for (x, z, what) in [
        (ub.x, ub.z + 2_200_000, "outside frame B"),
        (ub.x + 1_000_000, ub.z, "between frame B and its +x side"),
        (ub.x - 1_000_000, ub.z, "between frame B and its -x side"),
    ] {
        let got = creator_edit(wall(&w, x, z));
        println!("the creator puts a wall {what}: {got:?}");
        assert_eq!(got.kind, 1, "a wall");
        walls.push(got.names[&1]);
    }
    // The fifth order: Soul 4's leave is not refused. It is kept, Soul 4 holding on, and its lay-down of frame B, taken
    // under it, waits while every way out passes through a wall: the world says why on the crew, once.
    let from = logged(&w).len();
    hands[3].send("activity:leave", crew_b, BTreeMap::new());
    let waiting = |w: &Seeded| -> Vec<String> {
        logged(w)[from..]
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| {
                ev.name.as_str() == "souls:member-waiting"
                    && ev.fields.get(&1) == Some(&crew_b.to_value())
            })
            .filter_map(|ev| match ev.fields.get(&2) {
                Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
                _ => None,
            })
            .collect()
    };
    let end = Instant::now() + Duration::from_secs(20);
    while waiting(&w).is_empty() {
        assert!(
            Instant::now() < end,
            "the kept leave never said why it waits"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    pass(&w, Duration::from_millis(500));
    assert_eq!(
        waiting(&w),
        vec!["laydown.no-room".to_owned()],
        "every way out for frame B passes through a wall: said once"
    );
    assert_eq!(where_is(&w, fb).0, Some(bay), "frame B still stands, held");
    for side in walls.drain(1..) {
        let got = creator_edit(Op::Remove {
            node: Ref::Node(side),
        });
        assert_eq!(got.kind, 1, "a side wall taken away: {got:?}");
    }
    let wall_id = walls[0];
    let got = socket_end(&mut hands[3].s);
    println!("Soul 4's kept leave, frame B laid down beside the bay first: {got:?}");
    assert_eq!(got.kind, 1, "Soul 4 leaves once frame B is down");
    let (parent, _, laid) = where_is(&w, fb);
    println!(
        "frame B lies at ({}, {}) mm, its slot at ({}, {})",
        laid.x / 1000,
        laid.z / 1000,
        ub.x / 1000,
        ub.z / 1000
    );
    assert_eq!(parent, Some(g), "frame B on the ground");
    assert!(
        // Its foot is where it lies from: half its height off its middle, which is level with its slot.
        (laid.z - ub.z).abs() < 1_300_000 && (laid.x - ub.x).abs() > 1_500_000,
        "frame B on a side of its slot: not into the bay, not into the wall"
    );
    let got = creator_edit(Op::Remove {
        node: Ref::Node(wall_id),
    });
    assert_eq!(got.kind, 1, "the wall taken away: {got:?}");
    // Crew B again (Souls 3, 4) takes it up and puts it back; Soul 3 lets go, Soul 4 holds it.
    let (p, q) = frame_ends_of(&w, fb);
    both(&mut hands, (2, 3), p, q, "Souls 3 and 4 to frame B");
    let crew_b = crew(&mut hands, (2, 3), g);
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken up"
    );
    let (p, q) = ends(ub, 0);
    both(&mut hands, (2, 3), p, q, "frame B back to upright_b");
    let got = hands[2].act("part:put", crew_b, into("upright_b"));
    assert_eq!(got.kind, 1, "frame B back in: {got:?}");
    assert_eq!(
        leave(&mut hands, 2, crew_b).kind,
        1,
        "Soul 3 lets go of frame B"
    );
    one(
        &mut hands,
        2,
        v3(ub.x - 4_000_000, 0, ub.z + 4_000_000),
        "Soul 3 steps away from where frame B would be laid",
    );
    // Soul 4, frame B's last holder, leaves the world: frame B is set down as its retire's first step (laid beside
    // the bay, or where it stands when there is no room), never left hanging; a crew puts it back.
    // It stands 2 m off, out of reach for a lay-down beside the bay: frame B is laid flat where it stands.
    one(
        &mut hands,
        3,
        v3(ub.x + 2_000_000, 0, ub.z),
        "Soul 4 2 m from frame B",
    );
    hands[3].send_to(answers::LEAVE, None, BTreeMap::new());
    let got = socket_end(&mut hands[3].s);
    println!("Soul 4, frame B's last holder, leaves the world: {got:?}");
    assert_eq!(got.kind, 1, "Soul 4 leaves the world");
    let why = whys_caused(&w, &got.entries, "souls:carry-set-down")
        .into_iter()
        .find(|(l, _)| *l == fb)
        .map(|(_, why)| why);
    let (parent, _, down) = where_is(&w, fb);
    let (up, middle) = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let x =
            sim::ground::scene::xform_to(t, t.handle(fb).unwrap(), t.handle(g).unwrap()).unwrap();
        let up = x.rot.rotate(Vec3::new(0, 1_000_000, 0)).unwrap();
        let mid = x.rot.rotate(Vec3::new(0, 1_219_000, 0)).unwrap();
        (up, x.pos.y + mid.y)
    };
    println!(
        "frame B set down ({why:?}) at ({}, {}) mm, its middle {} mm up, its length {}",
        down.x / 1000,
        down.z / 1000,
        middle / 1000,
        if up.y.abs() < 100_000 {
            "lying"
        } else {
            "standing"
        }
    );
    assert_eq!(parent, Some(g), "frame B set down, not left hanging");
    assert_eq!(
        why.as_deref(),
        Some("souls:holder-left-flat"),
        "laid flat where it stood"
    );
    assert!(up.y.abs() < 100_000, "lying flat");
    assert!(
        (0..=120_000).contains(&middle),
        "on the ground, not in it: its middle {middle} µm up"
    );
    let (p, q) = frame_ends_of(&w, fb);
    both(&mut hands, (2, 3), p, q, "Souls 3 and 4 to frame B");
    let crew_b = crew(&mut hands, (2, 3), g);
    assert_eq!(
        hands[2].act("part:take", crew_b, part(fb)).kind,
        1,
        "frame B taken up"
    );
    let (p, q) = ends(ub, 0);
    both(&mut hands, (2, 3), p, q, "frame B back to upright_b");
    let got = hands[2].act("part:put", crew_b, into("upright_b"));
    assert_eq!(got.kind, 1, "frame B back in: {got:?}");
    assert_eq!(
        leave(&mut hands, 2, crew_b).kind,
        1,
        "Soul 3 lets go of frame B"
    );
    // Soul 1 lets go; Soul 2 holds frame A, Soul 4 frame B.
    assert_eq!(
        leave(&mut hands, 0, crew_a).kind,
        1,
        "Soul 1 lets go of frame A"
    );
    one(
        &mut hands,
        3,
        v3(ub.x - 3_000_000, 0, ub.z + 2_000_000),
        "Soul 4 stands clear",
    );

    // Refused before anything moves.
    let talk = offer(&mut hands, (0, 2), "souls:conversation", "souls:opener", g);
    let got = hands[0].act("part:take", talk, part(fa));
    refused(&got, "part.not-a-crew", "a conversation takes a frame");
    let got = hands[0].act("carry:lift", talk, part(b1));
    refused(&got, "not-a-carry", "a conversation lifts a beam");
    assert_eq!(leave(&mut hands, 0, talk).kind, 1);
    assert_eq!(leave(&mut hands, 2, talk).kind, 1);
    let (p, q) = across(ua, 0);
    both(&mut hands, (0, 2), p, q, "Souls 1 and 3 to frame A");
    let crew_c = crew(&mut hands, (0, 2), g);
    let got = hands[0].act("part:take", crew_c, part(b1));
    refused(&got, "part.out-of-reach", "crew C takes a beam 25 m away");
    {
        // Soul 4 takes beam 3 in its hand; crew C may not take it from there.
        let b3 = im.nodes["yard-beam-3"];
        let at = where_is(&w, b3).2;
        one(
            &mut hands,
            3,
            v3(at.x + 700_000, 0, at.z),
            "Soul 4 to beam 3",
        );
        let got = hands[3].act("mars:take", b3, BTreeMap::new());
        println!("Soul 4 takes beam 3 in its hand: {got:?}");
        assert_eq!(got.kind, 1, "a beam in a hand");
        let at = body_at(&w, body_of(&w, w.souls[3]));
        let (p, q) = (v3(at.x, 0, at.z + 900_000), v3(at.x, 0, at.z - 900_000));
        both(&mut hands, (0, 2), p, q, "crew C to Soul 4");
        let got = hands[0].act("part:take", crew_c, part(b3));
        refused(
            &got,
            "part.in-a-hand",
            "crew C takes the beam in Soul 4's hand",
        );
    }

    // Crew C puts beam 1 in beam_low_l.
    let (p, q) = along(where_is(&w, b1).2);
    both(&mut hands, (0, 2), p, q, "crew C to beam 1");
    assert_eq!(
        hands[0].act("part:take", crew_c, part(b1)).kind,
        1,
        "beam 1 taken"
    );
    let (bl, br) = (slot_at("beam_low_l"), slot_at("beam_low_r"));
    let (p, q) = along(bl);
    both(&mut hands, (0, 2), p, q, "beam 1 to the bay");
    let got = hands[0].act("part:put", crew_c, into("beam_low_l"));
    println!("crew C puts beam 1 in beam_low_l, joined to both frames: {got:?}");
    assert_eq!(got.kind, 1, "beam 1 in");
    // Beam 2, with Soul 2 inside the bay: refused at its commit; put again once Soul 2 is out.
    let (p, q) = along(where_is(&w, b2).2);
    both(&mut hands, (0, 2), p, q, "crew C to beam 2");
    assert_eq!(
        hands[0].act("part:take", crew_c, part(b2)).kind,
        1,
        "beam 2 taken"
    );
    let inside = v3((bl.x + br.x) / 2, 0, (ua.z + ub.z) / 2);
    one(&mut hands, 1, inside, "Soul 2 into the bay");
    // Round the bay to its east mouth, where `beam_low_r` is put in from ([`beam_way`]).
    for at in beam_way(where_is(&w, crew_c).2, br) {
        let (p, q) = along(at);
        both(&mut hands, (0, 2), p, q, "beam 2 to the bay");
    }
    let got = hands[0].act("part:put", crew_c, into("beam_low_r"));
    refused(
        &got,
        "edit.would-cut-off",
        "beam 2 would shut Soul 2 in the bay",
    );
    assert_eq!(
        where_is(&w, b2).0,
        Some(crew_c),
        "beam 2 still rides crew C"
    );
    one(
        &mut hands,
        1,
        v3(br.x + 3_000_000, 0, br.z),
        "Soul 2 walks out",
    );
    // The put and Soul 3's leave go on one connection, the put first: the world takes a connection's intents in order,
    // so the leave is judged once the put's set-in has started and is queued before its track (1 s at least) can
    // end, whatever the machine's load. Over two sockets nothing orders them. (A put has no accepted answer to wait
    // for: its one answer comes when the beam is in.)
    let one_connection = hands[0].s.try_clone().unwrap();
    let own = std::mem::replace(&mut hands[2].s, one_connection);
    hands[0].send("part:put", crew_c, into("beam_low_r"));
    hands[2].send("activity:leave", crew_c, BTreeMap::new());
    hands[2].s = own;
    let (a, b) = (socket_end(&mut hands[0].s), socket_end(&mut hands[0].s));
    let (left, put) = if a.kind == 1 { (b, a) } else { (a, b) };
    refused(
        &left,
        "crew.setting-in",
        "Soul 3 leaves crew C while beam 2 goes in",
    );
    println!("crew C puts beam 2 in beam_low_r: {put:?}");
    assert_eq!(put.kind, 1, "beam 2 in");
    // Beam 2 out again; crew C may not leave while it holds it; it lays it on the ground.
    let got = hands[0].act("part:unseat", crew_c, part(b2));
    println!("crew C takes beam 2 out of the bay: {got:?}");
    assert_eq!(got.kind, 1, "beam 2 out");
    assert_eq!(where_is(&w, b2).0, Some(crew_c));
    // Crew C carries beam 2 off; on the way Soul 3 leaves the world. The carry breaks off, beam 2 is set down where
    // it was, and Soul 1 may leave the crew.
    let down = v3(br.x + 2_500_000, 0, br.z);
    let (p, q) = along(down);
    hands[0].walk_to(g, p);
    hands[2].walk_to(g, q);
    std::thread::sleep(Duration::from_millis(800));
    hands[2].send_to(answers::LEAVE, None, BTreeMap::new());
    let ends_of_two = (socket_end(&mut hands[2].s), socket_end(&mut hands[2].s));
    println!("Soul 3 leaves the world mid-carry: {ends_of_two:?}");
    let _ = socket_end(&mut hands[0].s);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(
        where_is(&w, b2).0,
        Some(g),
        "beam 2 set down when its carrier left"
    );
    let got = leave(&mut hands, 0, crew_c);
    println!("Soul 1 leaves crew C: {got:?}");
    assert_eq!(got.kind, 1, "Soul 1 may leave the crew");

    // Frame A out from under beam 1: crew D holds it (Soul 2 then goes), and its take is refused.
    let (p, q) = across(ua, -800_000);
    both(&mut hands, (0, 2), p, q, "Souls 1 and 3 to frame A");
    let crew_d = crew(&mut hands, (0, 2), fa);
    assert_eq!(
        leave(&mut hands, 1, crew_a).kind,
        1,
        "Soul 2 lets go; crew D holds frame A"
    );
    let (frame_before, beam_before) = (where_is(&w, fa), where_is(&w, b1));
    let got = hands[0].act("part:unseat", crew_d, part(fa));
    refused(
        &got,
        "support.none",
        "crew D takes frame A out from under beam 1",
    );
    assert_eq!(
        (where_is(&w, fa), where_is(&w, b1)),
        (frame_before, beam_before),
        "nothing changed"
    );

    // Frame B's last holder, Soul 4, leaves the world with beam 1 joined to frame B and walls round beam 1 (review
    // round eight): beam 1 would hang by frame B and has no room to be laid down, so nothing moves. The structure is
    // kept as it stands, its hold still counting for B18 (`souls:holder-left-structure-kept`), never frozen: a new
    // crew (Souls 2 and 5) takes the hold over.
    assert!(joints_at(&w, b1) > 0, "beam 1 joined");
    let mut walls = Vec::new();
    for (x, z, what) in [
        (bl.x - 1_500_000, bl.z, "out of the bay from beam 1"),
        (bl.x, bl.z + 2_000_000, "past frame B from beam 1"),
        (bl.x + 400_000, bl.z - 2_000_000, "past frame A from beam 1"),
    ] {
        let got = creator_edit(wall(&w, x, z));
        println!("the creator puts a wall {what}: {got:?}");
        assert_eq!(got.kind, 1, "a wall");
        walls.push(got.names[&1]);
    }
    hands[3].send_to(answers::LEAVE, None, BTreeMap::new());
    let got = socket_end(&mut hands[3].s);
    println!("Soul 4, frame B's last holder, leaves with beam 1 boxed in: {got:?}");
    assert_eq!(
        got.kind, 1,
        "Soul 4 leaves the world: the retire is never refused"
    );
    let kept = whys(&w, &got.entries, "souls:hold-kept");
    println!("kept: {kept:?}");
    assert_eq!(
        kept,
        vec![(fb, "souls:holder-left-structure-kept".to_owned())],
        "the structure kept, named"
    );
    assert_eq!(
        (where_is(&w, fb).0, where_is(&w, b1).0),
        (Some(bay), Some(bay)),
        "nothing moved"
    );
    // A kept hold ends when another crew holds the frame: crew E (Souls 2 and 5) holds it, and frame B has one crew.
    let (p, q) = across(ub, 800_000);
    both(&mut hands, (1, 4), p, q, "Souls 2 and 5 to frame B");
    let crew_e = crew(&mut hands, (1, 4), fb);
    assert_eq!(
        crews_on(&w, fb),
        (1, 0),
        "crew E holds frame B; the kept hold is gone"
    );
    assert_eq!(
        leave(&mut hands, 4, crew_e).kind,
        1,
        "Soul 5 lets go; Soul 2 holds frame B"
    );
    // A second retire with the hold kept; a new crew (Souls 5 and 6) may still hold frame B (no `crew.over-most`).
    let retire_kept = |hands: &mut [Hand], k: usize, what: &str| {
        hands[k].send_to(answers::LEAVE, None, BTreeMap::new());
        let got = socket_end(&mut hands[k].s);
        println!("{what}: {got:?}");
        assert_eq!(got.kind, 1, "{what}");
        assert_eq!(
            whys(&w, &got.entries, "souls:hold-kept"),
            vec![(fb, "souls:holder-left-structure-kept".to_owned())],
            "{what}: kept"
        );
    };
    retire_kept(
        &mut hands,
        1,
        "Soul 2, frame B's last holder, leaves with beam 1 boxed in",
    );
    let (p, q) = across(ub, 800_000);
    both(&mut hands, (4, 5), p, q, "Souls 5 and 6 to frame B");
    let crew_f = crew(&mut hands, (4, 5), fb);
    assert_eq!(
        crews_on(&w, fb),
        (1, 0),
        "crew F holds frame B, after two kept holds"
    );
    assert_eq!(leave(&mut hands, 5, crew_f).kind, 1, "Soul 6 lets go");
    retire_kept(
        &mut hands,
        4,
        "Soul 5, frame B's last holder, leaves with beam 1 boxed in",
    );
    for wall_id in walls {
        let got = creator_edit(Op::Remove {
            node: Ref::Node(wall_id),
        });
        assert_eq!(got.kind, 1, "a wall taken away: {got:?}");
    }
    // The kept hold counts for B18: crew H (Souls 1 and 6) takes beam 1 out and sets it down.
    assert_eq!(
        leave(&mut hands, 0, crew_d).kind,
        1,
        "Soul 1 lets go of frame A; Soul 3 holds it"
    );
    let (p, q) = along(bl);
    both(&mut hands, (0, 5), p, q, "Souls 1 and 6 to beam 1");
    let crew_h = crew(&mut hands, (0, 5), g);
    let got = hands[0].act("part:unseat", crew_h, part(b1));
    println!("crew H takes beam 1 out from frame B's kept hold: {got:?}");
    assert_eq!(got.kind, 1, "beam 1 out");
    assert_eq!(
        leave(&mut hands, 0, crew_h).kind,
        1,
        "Soul 1 lets go: beam 1 set down"
    );
    assert_eq!(leave(&mut hands, 5, crew_h).kind, 1, "Soul 6 leaves crew H");
    assert_eq!(where_is(&w, b1).0, Some(g), "beam 1 on the ground");
    // A new crew takes the kept frame out: the kept hold ends with it, so no phantom holder rides along, and once frame
    // B is back in its slot, its last holder may not let go (`support.none`).
    let (p, q) = ends(ub, 0);
    both(&mut hands, (0, 5), p, q, "Souls 1 and 6 to frame B");
    let crew_i = crew(&mut hands, (0, 5), g);
    let got = hands[0].act("part:unseat", crew_i, part(fb));
    println!("crew I takes the kept frame B out (an unseat): {got:?}");
    assert_eq!(got.kind, 1, "frame B taken");
    assert_eq!(where_is(&w, fb).0, Some(crew_i), "frame B rides crew I");
    assert_eq!(crews_on(&w, fb), (0, 0), "no kept hold rides along");
    let got = hands[0].act("part:put", crew_i, into("upright_b"));
    assert_eq!(got.kind, 1, "frame B back in: {got:?}");
    assert_eq!(leave(&mut hands, 0, crew_i).kind, 1, "Soul 1 lets go");
    // Soul 6 holds frame B alone, unbraced. (Its leave would be kept and frame B laid down first: the fifth order,
    // above.)
    // Crew J (Souls 1 and 7) puts beam 1 back, joined to both frames.
    let (p, q) = along(where_is(&w, b1).2);
    both(&mut hands, (0, 6), p, q, "Souls 1 and 7 to beam 1");
    let crew_j = crew(&mut hands, (0, 6), g);
    assert_eq!(
        hands[0].act("part:take", crew_j, part(b1)).kind,
        1,
        "beam 1 taken"
    );
    let (p, q) = along(bl);
    both(&mut hands, (0, 6), p, q, "beam 1 to the bay");
    let got = hands[0].act("part:put", crew_j, into("beam_low_l"));
    assert_eq!(got.kind, 1, "beam 1 back in: {got:?}");
    assert!(joints_at(&w, b1) > 0, "beam 1 joined again");
    assert_eq!(leave(&mut hands, 0, crew_j).kind, 1);
    assert_eq!(leave(&mut hands, 6, crew_j).kind, 1);

    // Soul 6, frame B's last holder, leaves the world, no walls now: beam 1 would hang by frame B's one end, so it is
    // laid down first, then frame B, and B18 judges both together. Frame A stays, held by Soul 3; no part is left
    // hanging.
    hands[5].send_to(answers::LEAVE, None, BTreeMap::new());
    let got = socket_end(&mut hands[5].s);
    println!("Soul 6, frame B's last holder, leaves with beam 1 joined to frame B: {got:?}");
    assert_eq!(got.kind, 1, "Soul 6 leaves the world");
    let set_down = whys_caused(&w, &got.entries, "souls:carry-set-down");
    println!("its set-downs: {set_down:?}");
    assert!(
        whys(&w, &got.entries, "souls:hold-kept").is_empty(),
        "room for both: nothing kept"
    );
    assert_eq!(
        where_is(&w, b1).0,
        Some(g),
        "beam 1 laid down, not left hanging"
    );
    assert_eq!(joints_at(&w, b1), 0, "beam 1's joints undone");
    assert_eq!(where_is(&w, fb).0, Some(g), "frame B set down");
    assert!(
        set_down
            .iter()
            .any(|(l, why)| *l == fb && why.starts_with("souls:holder-left")),
        "frame B's set-down named"
    );
    assert_eq!(
        where_is(&w, fa).0,
        Some(bay),
        "frame A stays, held by Soul 3"
    );
    let (beam_y, _, _) = rest_of(&w, b1, 0);
    assert!(
        (0..=120_000).contains(&beam_y),
        "beam 1 rests on the ground: {beam_y} µm"
    );
    // The retire's set-down went through the walkers' maps: Soul 7 walks to beam 1's slot, which it held, and gets
    // there (a stale map would still have the beam across it, and the walk would end a body's radius off).
    one(
        &mut hands,
        6,
        v3(bl.x, 0, bl.z),
        "Soul 7 to beam 1's empty slot",
    );
    let at = body_at(&w, body_of(&w, w.souls[6]));
    let off = (i128::from(at.x - bl.x).pow(2) + i128::from(at.z - bl.z).pow(2)).isqrt();
    println!("Soul 7 ends {} mm from beam 1's empty slot", off / 1000);
    // Beam 1 still in its slot would keep the body's middle a body's radius and half the beam's width off.
    assert!(
        off < i128::from(sim::ground::HUMAN_RADIUS * 1000),
        "the walkers' map has beam 1 out of its slot"
    );
}

/// One Soul on its own gateway connection, signed in with its own token (0.135 A3).
struct GwSoul {
    ws: Ws,
    soul: Id,
    lineage: Scope,
    sequence: u64,
    /// The crew this Soul last acted in ([`crew_mark`]).
    crew: Option<Id>,
    /// The world's test clock, when it is served on one ([`TestClock`]).
    clock: Option<Arc<std::sync::Mutex<TestClock>>>,
}

impl GwSoul {
    async fn new(url: &str, token: &Token, w: &Seeded, soul: Id) -> GwSoul {
        GwSoul {
            ws: sign_in(url, token).await,
            soul,
            lineage: w.root.scope(),
            sequence: 0,
            crew: None,
            clock: clock_of(&w.dir),
        }
    }

    async fn send(&mut self, verb: &str, target: Id, mut parameters: BTreeMap<u64, Value>) {
        crew_mark(&mut self.crew, verb, Some(target), &mut parameters);
        self.sequence += 1;
        let i = Intent {
            actor: Actor::Soul(self.soul),
            verb: Name::new(verb).unwrap(),
            target: Some(Target::Node(target)),
            parameters,
            sequence: self.sequence,
            basis: basis(self.lineage, 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        put(&mut self.ws, encode(&i.to_value()).unwrap()).await;
        if let Some(c) = &self.clock {
            c.lock().unwrap().sent_one();
        }
    }

    /// The end of this Soul's last intent: a receipt (kind 1) or a refusal (kind 2); progress is read past. On the test
    /// clock the world runs on until the world has answered it.
    async fn end(&mut self) -> Got {
        if let Some(c) = &self.clock {
            c.lock().unwrap().until_answered(self.soul, self.sequence);
        }
        loop {
            let v = next(&mut self.ws).await;
            let Value::Map(f) = &v else { continue };
            let Some(Value::Map(a)) = f.get(&2) else {
                continue;
            };
            if a.get(&2) != Some(&Value::Uint(self.sequence)) {
                continue;
            }
            if matches!(a.get(&3), Some(Value::Uint(1 | 2))) {
                return read_answer(&v);
            }
        }
    }

    async fn act(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) -> Got {
        self.send(verb, target, parameters).await;
        self.end().await
    }
}

/// A stand and a bay a creator places live hold parts at their kind's slot points, as ones seeded from a world's facts
/// do: the creator places a frame stand with a frame in each slot and a rack bay on the open ground, and a crew of two
/// takes a frame off the stand (not `part-pose`) and seats it in the bay's `upright_a` (not `slot.unknown`).
#[test]
fn a_crew_takes_a_frame_off_a_live_placed_stand_and_seats_it_in_a_live_placed_bay() {
    let d = scratch("liveseat");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa7);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let on_ground = |prefix: &str, x: i64, z: i64| Op::Place {
        name: 1,
        kind: Name::new(
            rules
                .kinds
                .keys()
                .find(|k| k.starts_with(prefix))
                .unwrap_or_else(|| panic!("the world's {prefix}")),
        )
        .unwrap(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let placed = |got: Got, what: &str| {
        println!("the creator places {what}: {got:?}");
        assert_eq!(got.kind, 1, "{what} commits: {got:?}");
        got.names[&1]
    };
    let stand = placed(
        creator_edit(on_ground("mars:frame_stand@", 48 * M, -24 * M)),
        "a frame stand",
    );
    let frames: Vec<Id> = (1..=2)
        .map(|k| {
            placed(
                creator_edit(upright(&w, &rules, Some((stand, k)), 0, 0)),
                &format!("a frame in the stand's slot {k}"),
            )
        })
        .collect();
    let bay = placed(
        creator_edit(on_ground("mars:rack_bay@", 56 * M, -24 * M)),
        "a rack bay",
    );
    // The stand's slot points are its kind's: a frame stands 100 mm up, 150 mm either side of the stand's middle.
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let (sh, gh) = (t.handle(stand).unwrap(), t.handle(g).unwrap());
    assert_eq!(
        sim::ground::scene::slot_points(t, sh, gh).unwrap(),
        vec![
            (1, v3(48 * M, 100_000, -24 * M - 150_000)),
            (2, v3(48 * M, 100_000, -24 * M + 150_000))
        ]
    );
    let ua = sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), gh)
        .unwrap()
        .into_iter()
        .find(|(n, _)| *n == slots["upright_a"])
        .expect("the bay's upright_a has its point")
        .1;
    drop(copy);

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], at: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[0].soul, hands[1].soul), frame_ends(at));
        let led = legs.len() > 1;
        for (p, q) in legs {
            // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place, and its own
            // walk then closes on it.
            if led {
                hands[0].send("eden:walk", g, heading_walk(p, q));
                let x = socket_end(&mut hands[0].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[1].soul, q, what);
                hands[1].walk_to(g, q);
                let y = socket_end(&mut hands[1].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            let (x, y) = {
                hands[0].walk_to(g, p);
                hands[1].walk_to(g, q);
                let x = socket_end(&mut hands[0].s);
                (x, socket_end(&mut hands[1].s))
            };
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let fa = frames[0];
    both(&mut hands, where_is(&w, fa).2, "the crew to frame A");
    let body = body_of(&w, w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, fa.to_value())]));
    println!("the crew takes frame A off the live-placed stand: {got:?}");
    assert_eq!(got.kind, 1, "taken: {got:?}");
    assert_eq!(where_is(&w, fa).0, Some(crew), "frame A rides its crew");
    both(&mut hands, ua, "frame A to the bay");
    let got = hands[0].act(
        "part:put",
        crew,
        BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots["upright_a"]))]),
    );
    println!("the crew seats frame A in the live-placed bay's upright_a: {got:?}");
    assert_eq!(got.kind, 1, "seated: {got:?}");
    assert_eq!(
        where_is(&w, fa).0,
        Some(bay),
        "frame A in the bay: {:?}",
        where_is(&w, fa)
    );
}

/// #5441: a served world with a frame stand holding two frames, and a crew of two that has taken frame A from it, its
/// front east of the stand and its back west of it, past the stand's end.
struct StandCrew {
    w: Seeded,
    _s: Served,
    hands: Vec<Hand>,
    g: Id,
    stand: Id,
    fa: Id,
    crew: Id,
    fb: Id,
    bb: Id,
    /// #5528: a rack bay placed with the stand, and the yard's slot numbers by name.
    bay: Option<Id>,
    slots: BTreeMap<String, u64>,
}

/// A post 20 mm square and 1 m high, a kind of this test's own (not a rack's): what holds a crew's back up (#7128).
const POST: &str = r#"{"format": "souls-entry/1", "kind": "yard:post", "owner": "thing",
  "geometry": {"bounds_mm": [20, 1000, 20], "solids_mm": [[0, 0, 10, 10, 0, 0, 1000]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// #7128: [`stand_crew_in`] with a post ([`POST`]) in the back's way east: just west of frame A's west column, so the
/// frame never comes to it, and 0.12 m to the frame's outer side, clear of the frame as it is lifted. North of the
/// back's line is frame B's column. A take is on the walkers' map now, so frame A's old place no longer holds the back
/// up (before, its stale box did, named as the stand); the post does. The crew and the post.
fn stand_crew_held(tag: &str, souls: u64, bay_at: Option<(i64, i64)>) -> (StandCrew, Id) {
    let mut post = None;
    let c = stand_crew_by(
        tag,
        souls,
        bay_at,
        &|d| std::fs::write(d.join("yard_post.json"), POST).unwrap(),
        &mut |edit, y| {
            post = Some(
                edit(vec![on_ground(
                    y.w,
                    y.rules,
                    "yard:post",
                    (47_380_000, -24_270_000),
                )])[&1],
            );
            None
        },
    );
    (c, post.unwrap())
}

/// A creator's place of a thing of the kind `kind` on the ground at (x, z) µm.
fn on_ground(w: &Seeded, rules: &replica::tree::Rules, kind: &str, (x, z): (i64, i64)) -> Op {
    let kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"))
        .clone();
    Op::Place {
        name: 1,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// [`stand_crew`] with `souls` Souls (the crew is the first two), and a rack bay placed at `bay_at` (x, z m) if given.
fn stand_crew_in(tag: &str, souls: u64, bay_at: Option<(i64, i64)>) -> StandCrew {
    stand_crew_by(tag, souls, bay_at, &|_| {}, &mut |_, _| None)
}

/// A creator's batch of edits, the names it gave: what [`stand_crew_by`]'s `build` places with.
type PlaceEdit<'a> = dyn FnMut(Vec<Op>) -> BTreeMap<u64, Id> + 'a;

/// What [`stand_crew_by`] runs before the crew is made: it places with the creator's batch, and may name another load
/// and where its front and back stand to take it.
type BuildYard<'a> = dyn FnMut(&mut PlaceEdit<'_>, Yard<'_>) -> Option<(Id, Vec3, Vec3)> + 'a;

/// What [`stand_crew_by`]'s `build` is given besides the creator's place: the served rules, the world, the bay (if
/// placed) and the yard's slot numbers by name.
struct Yard<'a> {
    rules: &'a replica::tree::Rules,
    w: &'a Seeded,
    bay: Option<Id>,
    slots: &'a BTreeMap<String, u64>,
}

/// [`stand_crew_in`] with `entries` run on the entries folder before the world is seeded (more kinds), and `build` run
/// with the creator's place and the [`Yard`], before the crew is made (#5571: parts seated in the bay, an assembly of
/// other kinds). When `build` names a load and where its front and back stand to take it, the crew takes that instead
/// of frame A (its `fa`).
fn stand_crew_by(
    tag: &str,
    souls: u64,
    bay_at: Option<(i64, i64)>,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
) -> StandCrew {
    stand_crew_env(tag, souls, bay_at, entries, build, &[], [None; 2])
}

/// The presets a world offers when its crew wears one ([`stand_crew_env`]): a body of the Small class's radius, and one
/// of the Large class's, each of a standard height, so it reaches a frame's grips as a standard body does.
const SMALL: &str = "small";
const LARGE: &str = "large";

/// The Soul of `hand`, standing, puts on the world's body `preset` ([`SMALL`], [`LARGE`]), asked again while its last
/// change is stale.
fn wear_preset(hand: &mut Hand, preset: &str) {
    let words = BTreeMap::from([(
        worldd::words::WORDS,
        Value::Bytes(preset.as_bytes().to_vec()),
    )]);
    let worn = (0..10)
        .map(|_| {
            hand.send_to(
                skills::wear::VERB,
                None,
                BTreeMap::from([(1, Value::Map(words.clone()))]),
            );
            socket_end(&mut hand.s)
        })
        .find(|got| got.reason != "body-change-stale")
        .unwrap();
    assert_eq!(worn.kind, 1, "SETUP: in a {preset} body: {worn:?}");
}

/// [`stand_crew_by`], the served world given `envs` (a test world's shortened clocks). Each of the crew's two named in
/// `worn` puts on that preset ([`SMALL`], [`LARGE`]) at the frame's edges, before the crew is made (#7221, #7566): a
/// walker stops at its own class's cut, and a put judges each carrier by its own class's cut too.
fn stand_crew_env(
    tag: &str,
    souls: u64,
    bay_at: Option<(i64, i64)>,
    entries: &dyn Fn(&Path),
    build: &mut BuildYard<'_>,
    envs: &[(&str, &str)],
    worn: [Option<&str>; 2],
) -> StandCrew {
    let d = scratch(tag);
    let (facts, slots) = yard_world(&d);
    entries(&d.join("entries"));
    let w = seed_entries(&d, &facts, souls, (52, -20), Some(&d.join("entries")));
    if worn.iter().any(Option::is_some) {
        // A catalogue of the presets (the world prepares each class's ground at its start).
        std::fs::write(
            w.dir.join("bodies.json"),
            format!(
                r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"{SMALL}","hash":"{}","size":"small","height":1750,"hover":0}},{{"preset":"{LARGE}","hash":"{}","size":"large","height":1750,"hover":0}}]}}"#,
                "53".repeat(32),
                "54".repeat(32)
            ),
        )
        .unwrap();
    }
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    // #7013: on the test clock, so each act lands on a named tick and a run repeats.
    let s = serve_clocked_env(&w, &socket, envs);
    let clock = clock_of(&w.dir);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        clock_sent(&world, clock.as_ref(), creator_id, edits);
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "placed: {got:?}");
            return got.names[&1];
        }
    };
    let g = w.ground;
    let stand_kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with("mars:frame_stand@"))
        .unwrap();
    let stand = creator_edit(Op::Place {
        name: 1,
        kind: Name::new(stand_kind).unwrap(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: Vec3::new(48 * M, 0, -24 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    });
    let fa = creator_edit(upright(&w, &rules, Some((stand, 1)), 0, 0));
    creator_edit(upright(&w, &rules, Some((stand, 2)), 0, 0));
    let bay = bay_at.map(|(x, z)| {
        let kind = rules
            .kinds
            .keys()
            .find(|k| k.starts_with("mars:rack_bay@"))
            .unwrap();
        creator_edit(Op::Place {
            name: 1,
            kind: Name::new(kind).unwrap(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: Vec3::new(x * M, 0, z * M),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        })
    });
    let mut batch = |ops: Vec<Op>| loop {
        edits += 1;
        let bytes = edit_batch_intent(&w, creator_actor, edits, planned, ops.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        clock_sent(&world, clock.as_ref(), creator_id, edits);
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "placed: {got:?}");
            return got.names;
        }
    };
    let other = build(
        &mut batch,
        Yard {
            rules: &rules,
            w: &w,
            bay,
            slots: &slots,
        },
    );

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // A large body is put on where it was made, on open ground: beside the stand it would not fit.
    for (hand, preset) in hands.iter_mut().zip(worn) {
        if preset == Some(LARGE) {
            wear_preset(hand, LARGE);
        }
    }
    let (fa, (front, back)) = match other {
        Some((load, f, b)) => (load, (f, b)),
        None => (fa, frame_ends(where_is(&w, fa).2)),
    };
    hands[0].walk_to(g, front);
    hands[1].walk_to(g, back);
    let (x, y) = (socket_end(&mut hands[0].s), socket_end(&mut hands[1].s));
    assert_eq!((x.kind, y.kind), (1, 1), "to frame A's edges: {x:?} {y:?}");
    for (hand, preset) in hands.iter_mut().zip(worn) {
        if let Some(preset) = preset.filter(|p| *p != LARGE) {
            wear_preset(hand, preset);
        }
    }
    let (fb, bb) = (body_of(&w, w.souls[0]), body_of(&w, w.souls[1]));
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![bb.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, fa.to_value())]));
    assert_eq!(got.kind, 1, "taken: {got:?}");
    assert_eq!(where_is(&w, fa).0, Some(crew), "frame A rides its crew");
    still(&w, w.souls[1]);
    StandCrew {
        g,
        stand,
        fa,
        crew,
        fb,
        bb,
        bay,
        slots,
        hands,
        _s: s,
        w,
    }
}

impl StandCrew {
    /// Both carriers each tick from `mark` in the log (its part count, and where the two stood then): (front, back), as
    /// the log's body rows have them.
    fn rows(&self, (from, mut f, mut b): (usize, Vec3, Vec3)) -> Vec<(Vec3, Vec3)> {
        let mut out = Vec::new();
        for p in &logged_all(&self.w)[from..] {
            if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
                for (id, pose, _) in r.iter().filter_map(worldd::bodies::read_row) {
                    match id {
                        id if id == self.fb => f = pose.position,
                        id if id == self.bb => b = pose.position,
                        _ => continue,
                    }
                    out.push((f, b));
                }
            }
        }
        out
    }

    /// The front's crew walk to `to`, the load's heading east, its back `span` behind: its end and its mark ([`Self::rows`]).
    fn led(&mut self, to: Vec3, span: i64) -> (Got, (usize, Vec3, Vec3)) {
        let mark = (
            logged_all(&self.w).len(),
            body_at(&self.w, self.fb),
            body_at(&self.w, self.bb),
        );
        self.hands[0].send(
            "eden:walk",
            self.g,
            heading_walk(to, v3(to.x - span, 0, to.z)),
        );
        (socket_end(&mut self.hands[0].s), mark)
    }

    /// The crew's `souls:carry-set-down` words, each one's fields, a second of world time on: a break-off's load goes
    /// down once its landing is judged (#7408), a few ticks after the walk it stopped is answered.
    fn set_downs(&self) -> Vec<BTreeMap<u64, Value>> {
        pass(&self.w, Duration::from_secs(1));
        logged(&self.w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| {
                ev.name.as_str() == "souls:carry-set-down"
                    && ev.fields.get(&1) == Some(&self.crew.to_value())
            })
            .map(|ev| ev.fields.clone())
            .collect()
    }
}

/// #5441 E311.5 (the strangers' stop, PR #5494): a crew of two takes a frame from its stand, the front east of it and
/// the back west of it, past the stand's end, with no step out of the frame's plane ([`frame_legs`]' `FRAME_OUT`).
/// The front's crew walk goes 3 m straight east along the frame's line: the back's way to its place is shut by a post
/// and frame B's column in the stand, so it is held. Half a metre off its place the walk stops, refused
/// `souls:crew-held-up` naming the back and the stand or the post, and the crew keeps holding the frame (before,
/// the front walked on and 1 m over its span the carry broke off `souls:carriers-apart`, the frame set down). The front
/// then walks the crew a metre square to the frame on its outer side and 3 m east: both done, the frame held, the
/// back within 0.3 m of its span from the end of the step aside on.
#[test]
fn a_crew_held_up_by_a_post_and_a_column_keeps_holding_and_goes_on_from_a_step_aside() {
    // #7128: held up by a post in the back's way ([`stand_crew_held`]), not by frame A's old place in the stand: a take
    // is on the walkers' map now, so that place no longer holds anyone up. The post and frame B's column in the stand
    // hold it together, so the refusal may name either.
    let (mut c, post) = stand_crew_held("e311st", 2, None);
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    // The front's crew walk, 3 m straight east along the frame's line, the load's heading east.
    let (end, mark) = c.led(v3(f0.x + 3 * M, 0, f0.z), span);
    println!("the front's crew walk east: {end:?}");
    let ticks = c.rows(mark);
    for (f, b) in &ticks {
        println!(
            "front x={} z={}  back x={} z={}  apart {} mm",
            f.x,
            f.z,
            b.x,
            b.z,
            apart_mm(*f, *b)
        );
    }
    assert_eq!(
        (end.kind, end.reason.as_str()),
        (2, "souls:crew-held-up"),
        "{end:?}"
    );
    // Held up within a second of world time: 20 ticks of 50 ms, each with a row for the front.
    assert!(ticks.len() <= 40, "held up at once: {} rows", ticks.len());
    let who = replica::world_model::show(c.bb);
    let (stand, post) = (
        replica::world_model::show(c.stand),
        replica::world_model::show(post),
    );
    assert!(
        end.detail.starts_with(&who)
            && (end.detail.contains(&format!("in its way: {stand}"))
                || end.detail.contains(&format!("in its way: {post}"))),
        "the refusal names the back ({who}) and the stand or the post: {}",
        end.detail
    );
    let most = ticks
        .iter()
        .map(|(f, b)| (apart_mm(*f, *b) * 1000 - span).abs())
        .max()
        .unwrap_or(0);
    println!("most off its span: {most} µm");
    assert!(most <= 700_000, "within 0.7 m of its span: {most} µm");
    assert!(c.set_downs().is_empty(), "nothing set down");
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(c.crew),
        "the crew still holds frame A"
    );

    // A metre square to the frame on its outer side (away from the stand's middle), then 3 m east.
    let f1 = body_at(&c.w, c.fb);
    let (end, _) = c.led(v3(f1.x, 0, f1.z - M), span);
    assert_eq!(end.kind, 1, "the step aside: {end:?}");
    still(&c.w, c.w.souls[1]);
    let (f2, b2) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let closed = (apart_mm(f2, b2) * 1000 - span).abs();
    println!("after the step aside: {closed} µm off its span");
    assert!(closed <= 300_000, "closed up: {closed} µm");
    let (end, mark) = c.led(v3(f2.x + 3 * M, 0, f2.z), span);
    assert_eq!(end.kind, 1, "3 m east: {end:?}");
    let most = c
        .rows(mark)
        .iter()
        .map(|(f, b)| (apart_mm(*f, *b) * 1000 - span).abs())
        .max()
        .unwrap_or(0);
    println!("3 m east: most {most} µm off its span");
    assert!(most <= 300_000, "within 0.3 m of its span: {most} µm");
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(c.crew),
        "the crew still holds frame A"
    );
}

/// #5441: the same crew held up by the post and frame B's column, its front's walk sent again and again: each walk is held up
/// [`worldd::engine::HELD_SLACK`] further off than the last began, so a few walks on the back is 1 m off its span and
/// the carry breaks off `souls:carriers-apart` (the backstop), the frame set down. The refusal names the back, how far
/// off its place, the stand or the post in its way, where the frame was set down and the next step; the
/// `souls:carry-set-down` says the back (field 4), how far (5) and the stand or the post (6).
#[test]
fn a_crew_pushed_on_past_a_hold_up_breaks_off_naming_the_back_and_the_stand_or_the_post() {
    // #7128: held up by a post in the back's way ([`stand_crew_held`]), not by frame A's old place in the stand, which a
    // take now clears from the walkers' map. The refusal and the set-down (field 6) name the stand or the post, which
    // hold it together.
    let (mut c, post) = stand_crew_held("e311ap", 2, None);
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let mut ends = Vec::new();
    for _ in 0..10 {
        let f = body_at(&c.w, c.fb);
        let (end, _) = c.led(v3(f.x + 3 * M, 0, f.z), span);
        println!("the front's crew walk east again: {end:?}");
        let apart = end.reason == "souls:carriers-apart";
        ends.push(end);
        if apart {
            break;
        }
    }
    let end = ends.last().unwrap();
    assert_eq!(
        end.reason, "souls:carriers-apart",
        "pushed on, the carry breaks off: {ends:?}"
    );
    assert!(
        ends[..ends.len() - 1]
            .iter()
            .all(|e| e.reason == "souls:crew-held-up"),
        "held up till then: {ends:?}"
    );
    let (who, stand, by) = (
        replica::world_model::show(c.bb),
        replica::world_model::show(c.stand),
        replica::world_model::show(post),
    );
    assert!(
        end.detail.starts_with(&who)
            && (end.detail.contains(&format!("in its way: {stand}"))
                || end.detail.contains(&format!("in its way: {by}")))
            && end.detail.contains("set down at ")
            && end.detail.contains(&format!(
                "next: part take {} {}",
                replica::world_model::show(c.crew),
                replica::world_model::show(c.fa)
            )),
        "the refusal names the back, the stand or the post, the set-down and the next step: {}",
        end.detail
    );
    let downs = c.set_downs();
    assert_eq!(downs.len(), 1, "set down once: {downs:?}");
    let over = match downs[0].get(&5) {
        Some(Value::Uint(u)) => *u,
        other => panic!("field 5: {other:?}"),
    };
    assert_eq!(
        (downs[0].get(&3), downs[0].get(&4)),
        (
            Some(&Value::Text(Name::new("souls:carriers-apart").unwrap())),
            Some(&c.bb.to_value()),
        ),
        "{:?}",
        downs[0]
    );
    assert!(
        [c.stand.to_value(), post.to_value()]
            .iter()
            .any(|v| downs[0].get(&6) == Some(v)),
        "field 6 names the stand or the post: {:?}",
        downs[0]
    );
    assert!(over > 1_000_000, "over 1 m off its span: {over} µm");
}

/// #5067 (raise into a slot): a creator places a rack bay and a rack frame lying with its foot 80 mm from the bay's
/// `upright_a`, its length outward. Raised with no slot named it would stand on the ground; raised into `upright_a` it
/// stands, slides the 80 mm into the slot a sample a tick, and is seated there, held by both: its holders' hands on its
/// two ends at 1.05 and 1.35 m, in its plane, and they walk round to stand 0.35 m beyond its ends (E209). A raise into `upright_b`, 2.9 m off, is refused `raise.not-at-slot` before anything moves.
#[test]
fn a_frame_is_raised_into_its_bays_upright_slot_and_held_from_outside_the_bay() {
    use replica::effects::{Body, Change};
    use sim::activity::carry::grips::{GRIPS, HELD, HOLD_HANDS, Holds};
    use sim::activity::carry::raise::{SIDE, Spec};
    let d = scratch("raiseinto");
    let (facts, slots) = yard_world(&d);
    // Two raise it; two more walk past the bay all through the raise and its end (the camp's walkers: its standing
    // commit was refused `edit.body-stale` while bodies moved, #5067).
    let w = seed_entries(&d, &facts, 4, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let kind = |prefix: &str| {
        Name::new(rules.kinds.keys().find(|k| k.starts_with(prefix)).unwrap()).unwrap()
    };
    let place = |prefix: &str, at: Vec3, q: Quat| Op::Place {
        name: 1,
        kind: kind(prefix),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: at,
            orientation: q,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let got = creator_edit(place(
        "mars:rack_bay@",
        Vec3::new(56 * M, 0, -24 * M),
        Quat::IDENTITY,
    ));
    assert_eq!(got.kind, 1, "a bay: {got:?}");
    let bay = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let points =
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap()).unwrap();
    let at = |k: u64| points.iter().find(|(n, _)| *n == k).unwrap().1;
    let (ua, ub) = (at(slots["upright_a"]), at(slots["upright_b"]));
    drop(copy);
    // Lying on its face, its length along -z from its foot (outward from the bay), 80 mm east of upright_a.
    let spec = Spec::of(
        &json::parse(&std::fs::read_to_string(d.join("entries/rack_upright.json")).unwrap())
            .unwrap(),
    )
    .unwrap();
    let half = 759_250_125;
    let lie = Quat::new(half, -half, 0, 0).unwrap();
    let foot = Vec3::new(ua.x + 80_000, spec.half_thick, ua.z);
    let got = creator_edit(place("mars:rack_upright@", foot, lie));
    assert_eq!(got.kind, 1, "a frame lying: {got:?}");
    let frame = got.names[&1];

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // The lifter beside its top end, the footer beside its base on the other side.
    let beside = spec.half_width + SIDE;
    let stations = [
        v3(foot.x + beside, 0, foot.z - spec.height),
        v3(foot.x - beside, 0, foot.z),
    ];
    for (k, p) in stations.iter().enumerate() {
        hands[k].walk_to(g, *p);
    }
    for h in hands[..2].iter_mut() {
        let e = socket_end(&mut h.s);
        assert_eq!(e.kind, 1, "to its raise station: {e:?}");
    }
    // The two bystanders to their lanes' starts, 3 m west of the bay.
    let lanes = [
        (v3(53 * M, 0, -20 * M), v3(53 * M, 0, -30 * M)),
        (v3(52 * M, 0, -30 * M), v3(52 * M, 0, -20 * M)),
    ];
    for (k, (a, _)) in lanes.iter().enumerate() {
        hands[2 + k].walk_to(g, *a);
    }
    for h in hands[2..].iter_mut() {
        let e = socket_end(&mut h.s);
        assert_eq!(e.kind, 1, "a bystander to its lane: {e:?}");
    }
    let body = body_of(&w, w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    assert_eq!(
        hands[1].act("activity:accept", crew, BTreeMap::new()).kind,
        1
    );
    let into = |k: u64| {
        BTreeMap::from([
            (1, frame.to_value()),
            (4, bay.to_value()),
            (5, Value::Uint(k)),
        ])
    };
    // Its foot 2.9 m from upright_b: refused by name, nothing moves.
    let far = hands[0].act("part:raise", crew, into(slots["upright_b"]));
    println!(
        "raised into upright_b, {} mm off: {far:?}",
        apart_mm(foot, ub)
    );
    assert_eq!(
        (far.kind, far.reason.as_str()),
        (2, "raise.not-at-slot"),
        "{far:?}"
    );
    let got = hands[0].act("part:raise", crew, into(slots["upright_a"]));
    println!("raised into upright_a: {got:?}");
    assert_eq!(got.kind, 1, "the raise begins: {got:?}");
    // The two walk to and fro 3 m west of the bay while it is raised, slid and seated (each was born at its lane's
    // start before the raise).
    let mut leg = [0usize; 2];
    for (k, (_, z)) in lanes.iter().enumerate() {
        hands[2 + k].walk_to(g, *z);
        leg[k] = 1;
    }
    // Raised, slid and seated, held by both.
    let t0 = std::time::Instant::now();
    let held = loop {
        let h = logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .next_back();
        if let Some(h) = h.filter(|h| h.phase == HELD) {
            break h;
        }
        // A bystander whose walk has ended sets off along its lane the other way.
        for k in 0..2 {
            let b = body_at(&w, body_of(&w, w.souls[2 + k]));
            let (a, z) = lanes[k];
            let goal = if leg[k] % 2 == 0 { a } else { z };
            if apart_mm(b, goal) < 400 {
                leg[k] += 1;
                let _ = socket_end(&mut hands[2 + k].s);
                hands[2 + k].walk_to(g, if leg[k] % 2 == 0 { a } else { z });
            }
        }
        if t0.elapsed() > Duration::from_secs(40) {
            while let Ok(l) = s.lines.try_recv() {
                if l.contains("worldd:") {
                    println!("served: {l}");
                }
            }
            let words: Vec<String> = logged(&w)
                .iter()
                .flat_map(|p| p.effects.iter())
                .flat_map(|e| e.events.iter().flatten())
                .filter(|ev| ev.fields.get(&1) == Some(&crew.to_value()))
                .map(|ev| format!("{} {:?}", ev.name.as_str(), ev.fields.get(&3)))
                .collect();
            panic!(
                "never held: {:?}; the crew's words {words:?}",
                where_is(&w, frame)
            );
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let (parent, slot, pos) = where_is(&w, frame);
    println!(
        "seated: {parent:?} slot {slot:?} at {pos:?}, the bystanders walking {leg:?} legs; held {:?}",
        held.holds
    );
    assert_eq!(
        (parent, slot),
        (Some(bay), Some(slots["upright_a"])),
        "in upright_a"
    );
    // #5374: the seating's commit states what each empty slot waits on: upright_b nothing (a frame's crew holds it),
    // each beam upright_b. The seeded site bay, empty, had its own written at the start: each beam both frames.
    assert_eq!(
        waits_of(&w, bay),
        Some(rack_waits(&slots, &["upright_a"])),
        "the bay's waits"
    );
    let site = import_eden::load(&facts).unwrap().nodes["site-bay"];
    assert_eq!(
        waits_of(&w, site),
        Some(rack_waits(&slots, &[])),
        "the seeded bay's waits, from the start"
    );
    assert!(apart_mm(pos, ua) <= 2, "where the slot is: {pos:?} {ua:?}");
    // E209: held at its two ends, in its own plane.
    assert_eq!(held.holds.len(), 2);
    for h in &held.holds {
        assert_eq!([h.hands[0].y, h.hands[1].y], HOLD_HANDS, "{h:?}");
        assert_eq!(h.hands[0].z, 0, "in its plane: {h:?}");
    }
    assert!(
        held.holds[0].hands[0].x == -held.holds[1].hands[0].x,
        "one on each end"
    );
    // The track: no sample of the crew's node more than 0.1 m from the last, the slide included.
    let samples: Vec<Vec3> = logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter_map(|e| match &e.body {
            Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                Change::Motion(h) if h.node == crew => Some(h.pose.position),
                _ => None,
            }),
            _ => None,
        })
        .collect();
    let jump = samples
        .windows(2)
        .map(|p| apart_mm(p[0], p[1]))
        .max()
        .unwrap_or(0);
    println!(
        "{} samples of the crew's node, at most {jump} mm apart",
        samples.len()
    );
    assert!(jump <= 100, "no jump: {jump} mm");
    // The holders walk round beside its ends: each 0.35 m beyond its end, in its plane.
    at_stances(&w, crew, frame, "upright_a's holders");
    hands_on_the_end_held_from(&w, crew, frame);
    // #5803: seating is checked off the clock while bystanders keep publishing Motion. Its checked effects
    // must enter the canonical journal at commit time, without rewriting the historical Motion samples.
    let parts = logged(&w);
    let effects: Vec<_> = parts.iter().flat_map(|p| &p.effects).collect();
    let history: Vec<_> = effects
        .iter()
        .map(|e| (e.envelope.sequence, e.envelope.at))
        .collect();
    assert!(
        history.windows(2).all(|p| p[0].0 < p[1].0),
        "canonical sequence order: {history:?}"
    );
    let earlier_samples = effects
        .iter()
        .filter_map(|e| match &e.body {
            Body::Changes(cs) => Some((e, cs)),
            _ => None,
        })
        .flat_map(|(e, cs)| cs.iter().map(move |c| (e, c)))
        .filter(|(e, c)| matches!(&c.change, Change::Motion(h) if h.at < e.envelope.at))
        .count();
    assert!(earlier_samples > 0, "historical Motion sample times remain");
    let reversal = history.windows(2).find(|p| p[0].1 > p[1].1);
    assert!(
        reversal.is_none(),
        "delayed seating must not reverse canonical effect time: {reversal:?}"
    );
}

/// FOR-FABLE 15 (#5067, `edit.body-stale`): a raise into a slot waits out another crew's, and neither is turned back.
/// Crew A raises a rack frame into the bay's `upright_a`; 4 s into it (the world's word), crew B, in the same square of
/// the ground 7 m west, asks to raise a 12 ft frame on the open ground. B's take is written through the walkers' maps,
/// so it waits while A's part moves and is written once A's part is at rest: A is seated in its slot, held, then B's
/// raise begins, and no word of crew A says it was turned back (`souls:raise-refused`).
#[test]
fn a_raise_into_a_slot_waits_out_another_crews_walk_and_is_never_turned_back() {
    raise_beside_a_walking_crew(false);
}

/// FOR-FABLE 15 with the world's seat wait shortened to 3 s (`WORLDD_SEAT_WAIT_S`): B's raise waits for A's, so no
/// body walks through A's seating and A is seated on its way, never stopped held (`souls:raise-held`). The seat wait's
/// own end (`souls:map-busy`) is not reached this way (#7436); a crew turning its load through A's seating reaches it
/// ([`a_raise_stopped_held_past_the_seat_wait_is_refused_by_name_and_seated_when_asked_again`]).
#[test]
fn a_raise_with_a_short_seat_wait_is_seated_before_another_crews_raise_begins() {
    raise_beside_a_walking_crew(true);
}

/// #7467: the world's seat wait run out on purpose (FOR-FABLE 15), on the test clock, the seat wait 1 s
/// (`WORLDD_SEAT_WAIT_S`). A seating is written through the walkers' maps, and is stale while a body on the ground it
/// rebuilds is walked along a track by the world (`edit.body-stale`): here crew B's carriers, turning the frame they
/// hold (`carry:turn`, a published word with its start and end) in the bay's square. B lifts its frame before A's raise
/// begins, so neither waits for the other's part; B turns it half round as A's frame nears its slot. A stops held
/// where it stands, its crew holding it (`souls:raise-held`, why `souls:map-busy`), never turned back. Asked again while
/// B still turns, A's lifter is refused `raise.map-busy` by name. Once B's turn has ended, A's lifter asks again and
/// the frame is seated in `upright_a`, held. B's crew is never refused.
#[test]
fn a_raise_stopped_held_past_the_seat_wait_is_refused_by_name_and_seated_when_asked_again() {
    use sim::activity::carry::grips::{GRIPS, HELD, Holds};
    use sim::activity::carry::raise::{SIDE, Spec};
    let d = scratch("seatwait");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 4, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xac);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_clocked_env(&w, &socket, &[("WORLDD_SEAT_WAIT_S", "1")]);
    let clock = clock_of(&w.dir);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        clock_sent(&world, clock.as_ref(), creator_id, edits);
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let kind = |prefix: &str| {
        Name::new(rules.kinds.keys().find(|k| k.starts_with(prefix)).unwrap()).unwrap()
    };
    let place = |prefix: &str, at: Vec3, q: Quat| Op::Place {
        name: 1,
        kind: kind(prefix),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: at,
            orientation: q,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    // The bay in the open ground's square x 48..64 m, z -32..-16 m.
    let got = creator_edit(place(
        "mars:rack_bay@",
        Vec3::new(56 * M, 0, -24 * M),
        Quat::IDENTITY,
    ));
    assert_eq!(got.kind, 1, "a bay: {got:?}");
    let bay = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let points =
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap()).unwrap();
    let ua = points
        .iter()
        .find(|(n, _)| *n == slots["upright_a"])
        .unwrap()
        .1;
    drop(copy);
    let spec = Spec::of(
        &json::parse(&std::fs::read_to_string(d.join("entries/rack_upright.json")).unwrap())
            .unwrap(),
    )
    .unwrap();
    // Frame A lying on its face, its length along -z from its foot at upright_a. Frame B lying on its face in the same
    // square, its length along -x from its foot at (51, -20.5) m: its carriers' way round its middle (1.3 m from it)
    // stays in the square and clear of A's crew.
    let half = 759_250_125;
    let face_up = Quat::new(half, -half, 0, 0).unwrap();
    let foot = Vec3::new(ua.x + 80_000, spec.half_thick, ua.z);
    let got = creator_edit(place("mars:rack_upright@", foot, face_up));
    assert_eq!(got.kind, 1, "frame A lying: {got:?}");
    let frame = got.names[&1];
    let along_x = Quat::from_yaw_mdeg(90_000).unwrap().then(face_up).unwrap();
    let foot_b = Vec3::new(51 * M, spec.half_thick, -20_500_000);
    let got = creator_edit(place("mars:rack_upright@", foot_b, along_x));
    assert_eq!(got.kind, 1, "frame B lying: {got:?}");
    let frame_b = got.names[&1];
    let len_b = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let x = sim::ground::scene::xform_to(t, t.handle(frame_b).unwrap(), t.handle(g).unwrap())
            .unwrap();
        x.rot.rotate(Vec3::new(0, M, 0)).unwrap()
    };
    assert!(len_b.x < -990_000, "frame B's length along -x: {len_b:?}");
    let mid_b = v3(foot_b.x - spec.height / 2, 0, foot_b.z);
    let reach = 1_300_000;
    assert!(mid_b.x - reach > 48 * M, "B's carriers in the bay's square");

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let stations = [
        v3(foot.x + spec.half_width + SIDE, 0, foot.z - spec.height),
        v3(foot.x - spec.half_width - SIDE, 0, foot.z),
        v3(mid_b.x + reach, 0, mid_b.z),
        v3(mid_b.x - reach, 0, mid_b.z),
    ];
    for (k, p) in stations.iter().enumerate() {
        hands[k].walk_to(g, *p);
    }
    for h in hands.iter_mut() {
        let e = socket_end(&mut h.s);
        assert_eq!(e.kind, 1, "to its station: {e:?}");
    }
    let mut crews = Vec::new();
    for (lead, other) in [(0usize, 1usize), (2, 3)] {
        let body = body_of(&w, w.souls[other]);
        let got = hands[lead].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let crew = created_by(&w, &got.entries, "mars:carry_activity@");
        assert_eq!(
            hands[other]
                .act("activity:accept", crew, BTreeMap::new())
                .kind,
            1
        );
        crews.push(crew);
    }
    let (crew, crew_b) = (crews[0], crews[1]);
    let words = |crew: Id| -> Vec<String> {
        logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten().map(move |ev| (e.envelope.at, ev)))
            .filter(|(_, ev)| ev.fields.get(&1) == Some(&crew.to_value()))
            .map(|(at, ev)| {
                format!(
                    "{} {:?} {:?} @{at}",
                    ev.name.as_str(),
                    ev.fields.get(&3),
                    ev.fields.get(&6)
                )
            })
            .collect()
    };
    let track_word = |said: &[String], word: &str| {
        said.iter()
            .find(|s| s.starts_with("souls:carry-track") && s.contains(word))
            .and_then(|s| s.rsplit_once(" @"))
            .map(|(_, at)| at.parse::<i64>().unwrap())
    };
    let world_now = || {
        logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .map(|e| e.envelope.at)
            .max()
            .unwrap_or(0)
    };
    // The world runs only when the test runs it on, a step at a time: every bound below is world time.
    let step = Duration::from_millis(50);
    // B lifts its frame first: its take is written before any body of A's moves.
    let got = hands[2].act(
        "carry:lift",
        crew_b,
        BTreeMap::from([(1, frame_b.to_value())]),
    );
    assert_eq!(got.kind, 1, "frame B lifted: {got:?}");
    pass(&w, Duration::from_secs(3));
    let into = BTreeMap::from([
        (1, frame.to_value()),
        (4, bay.to_value()),
        (5, Value::Uint(slots["upright_a"])),
    ]);
    let got = hands[0].act("part:raise", crew, into.clone());
    println!("frame A raised into upright_a: {got:?}");
    assert_eq!(got.kind, 1, "the raise begins: {got:?}");
    // 5.5 s into A's raise (about 6.8 s long), B turns its frame half round in its carriers' hands: about 6 s of their
    // walk round it, through A's seating and its seat wait.
    let mut ran = Duration::ZERO;
    while track_word(&words(crew), "\"souls:raise\"").is_none_or(|at| world_now() < at + 5_500_000)
    {
        assert!(
            ran < Duration::from_secs(60),
            "A's raise never began: {:?}",
            words(crew)
        );
        pass(&w, step);
        ran += step;
    }
    assert!(
        track_word(&words(crew), "\"souls:raised\"").is_none(),
        "A not yet seated: {:?}",
        words(crew)
    );
    let mut ran = Duration::ZERO;
    let got = loop {
        // The turn waits for the crew to stand (`carry-turn-walking`).
        let got = hands[3].act(
            "carry:turn",
            crew_b,
            BTreeMap::from([(3, Value::Array(vec![int(-1_000_000), int(0), int(20_000)]))]),
        );
        if got.reason != "carry-turn-walking" || ran > Duration::from_secs(5) {
            break got;
        }
        pass(&w, step);
        ran += step;
    };
    println!("frame B turned: {got:?}");
    assert_eq!(got.kind, 1, "B's turn: {got:?}");
    let turned_at = track_word(&words(crew_b), "\"souls:turn\"").expect("B's turn said");
    let mut ran = Duration::ZERO;
    while !words(crew).iter().any(|s| s.contains("souls:map-busy")) {
        let said = words(crew);
        assert!(
            ran < Duration::from_secs(60) && !said.iter().any(|s| s.contains("\"souls:raised\"")),
            "frame A never stopped held: {:?}; crew A's words {said:?}; crew B's {:?}",
            where_is(&w, frame),
            words(crew_b)
        );
        pass(&w, step);
        ran += step;
    }
    let (said, said_b) = (words(crew), words(crew_b));
    println!(
        "frame A stopped held at {}: {:?}; crew A's words {said:?}; crew B's {said_b:?}",
        world_now(),
        where_is(&w, frame)
    );
    assert!(
        said.iter()
            .any(|s| s.contains("\"souls:raise-held\"") && s.contains("souls:map-busy")),
        "said stopped held, the map busy: {said:?}"
    );
    assert!(
        said.last()
            .is_some_and(|s| s.starts_with(GRIPS) && s.contains("\"souls:held\"")),
        "its crew holds it: {said:?}"
    );
    assert!(
        !said
            .iter()
            .any(|s| s.contains("raise-refused") || s.contains("souls:lower")),
        "never turned back: {said:?}"
    );
    assert_ne!(where_is(&w, frame).0, Some(bay), "not seated");
    // Asked again while B still turns: its seating stale again past the seat wait, refused by name to A's lifter,
    // whose intent is open this time.
    let again = hands[0].act("part:raise", crew, into.clone());
    println!("asked again while B turns, at {}: {again:?}", world_now());
    assert_eq!(
        (again.kind, again.reason.as_str()),
        (2, "raise.map-busy"),
        "{again:?}"
    );
    assert!(
        world_now() < turned_at + 6_000_000,
        "refused while B turned: {} {turned_at}",
        world_now()
    );
    assert_ne!(where_is(&w, frame).0, Some(bay), "not seated");
    // Once B's turn has ended (its word's start and its 6 s at 30 degrees a second), asked again, A is seated.
    while world_now() < turned_at + 7_000_000 {
        pass(&w, step);
    }
    let got = hands[0].act("part:raise", crew, into);
    println!("asked again, B's turn ended: {got:?}");
    assert_eq!(got.kind, 1, "seated when asked again: {got:?}");
    let (parent, slot, pos) = where_is(&w, frame);
    assert_eq!(
        (parent, slot),
        (Some(bay), Some(slots["upright_a"])),
        "in upright_a"
    );
    assert!(apart_mm(pos, ua) <= 2, "where the slot is: {pos:?} {ua:?}");
    let held = logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
        .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
        .next_back();
    assert!(held.is_some_and(|h| h.phase == HELD), "held by its crew");
    let said_b = words(crew_b);
    assert!(
        !said_b
            .iter()
            .any(|s| s.contains("refused") || s.contains("map-busy")),
        "B never refused: {said_b:?}"
    );
}

/// The two crews of the FOR-FABLE 15 cases, on the test clock; `short_wait`: the seat wait shortened to 3 s.
fn raise_beside_a_walking_crew(short_wait: bool) {
    use sim::activity::carry::grips::{GRIPS, HELD, Holds};
    use sim::activity::carry::raise::{SIDE, Spec};
    let d = scratch(if short_wait {
        "raisebusy"
    } else {
        "raisestale"
    });
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 4, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xab);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let envs: &[(&str, &str)] = if short_wait {
        &[("WORLDD_SEAT_WAIT_S", "3")]
    } else {
        &[]
    };
    // #7436: on the test clock, so B's raise is taken at the tick after the one it is sent at and every wait below is
    // on a fact the world publishes; on the wall clock which of A's seating and B's take landed first varied by run.
    let s = serve_clocked_env(&w, &socket, envs);
    let clock = clock_of(&w.dir);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        clock_sent(&world, clock.as_ref(), creator_id, edits);
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let kind = |prefix: &str| {
        Name::new(rules.kinds.keys().find(|k| k.starts_with(prefix)).unwrap()).unwrap()
    };
    let place = |prefix: &str, at: Vec3, q: Quat| Op::Place {
        name: 1,
        kind: kind(prefix),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: at,
            orientation: q,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let got = creator_edit(place(
        "mars:rack_bay@",
        Vec3::new(56 * M, 0, -24 * M),
        Quat::IDENTITY,
    ));
    assert_eq!(got.kind, 1, "a bay: {got:?}");
    let bay = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let points =
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap()).unwrap();
    let ua = points
        .iter()
        .find(|(n, _)| *n == slots["upright_a"])
        .unwrap()
        .1;
    drop(copy);
    let spec_of = |file: &str| {
        Spec::of(
            &json::parse(&std::fs::read_to_string(d.join("entries").join(file)).unwrap()).unwrap(),
        )
        .unwrap()
    };
    let (spec, long) = (
        spec_of("rack_upright.json"),
        spec_of("rack_upright_12ft.json"),
    );
    // Both lying on their faces, their lengths along -z from their feet.
    let half = 759_250_125;
    let lie = Quat::new(half, -half, 0, 0).unwrap();
    let foot = Vec3::new(ua.x + 80_000, spec.half_thick, ua.z);
    let got = creator_edit(place("mars:rack_upright@", foot, lie));
    assert_eq!(got.kind, 1, "frame A lying: {got:?}");
    let frame = got.names[&1];
    let foot_b = Vec3::new(49 * M, long.half_thick, -21 * M);
    let got = creator_edit(place("mars:rack_upright_12ft@", foot_b, lie));
    assert_eq!(got.kind, 1, "the long frame lying: {got:?}");
    let frame_b = got.names[&1];

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let stations = [
        v3(foot.x + spec.half_width + SIDE, 0, foot.z - spec.height),
        v3(foot.x - spec.half_width - SIDE, 0, foot.z),
        v3(foot_b.x + long.half_width + SIDE, 0, foot_b.z - long.height),
        v3(foot_b.x - long.half_width - SIDE, 0, foot_b.z),
    ];
    for (k, p) in stations.iter().enumerate() {
        hands[k].walk_to(g, *p);
    }
    for h in hands.iter_mut() {
        let e = socket_end(&mut h.s);
        assert_eq!(e.kind, 1, "to its raise station: {e:?}");
    }
    let mut crews = Vec::new();
    for (lifter, footer) in [(0usize, 1usize), (2, 3)] {
        let body = body_of(&w, w.souls[footer]);
        let got = hands[lifter].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let crew = created_by(&w, &got.entries, "mars:carry_activity@");
        assert_eq!(
            hands[footer]
                .act("activity:accept", crew, BTreeMap::new())
                .kind,
            1
        );
        crews.push(crew);
    }
    let (crew, crew_b) = (crews[0], crews[1]);
    let got = hands[0].act(
        "part:raise",
        crew,
        BTreeMap::from([
            (1, frame.to_value()),
            (4, bay.to_value()),
            (5, Value::Uint(slots["upright_a"])),
        ]),
    );
    println!("frame A raised into upright_a: {got:?}");
    assert_eq!(got.kind, 1, "the raise begins: {got:?}");
    let words = |crew: Id| -> Vec<String> {
        logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten().map(move |ev| (e.envelope.at, ev)))
            .filter(|(_, ev)| ev.fields.get(&1) == Some(&crew.to_value()))
            .map(|(at, ev)| {
                // Each word with its world time, µs, last: the order the test waits on is the world's.
                format!(
                    "{} {:?} {:?} @{at}",
                    ev.name.as_str(),
                    ev.fields.get(&3),
                    ev.fields.get(&6)
                )
            })
            .collect()
    };
    // The long frame once the log says 4 s of A's raise have passed (its track, `souls:carry-track` `souls:raise`):
    // A's lifter is walking beside its part then, and A's part moving.
    let raise_began = |said: &[String]| {
        said.iter()
            .find(|s| s.starts_with("souls:carry-track") && s.contains("\"souls:raise\""))
            .and_then(|s| s.rsplit_once(" @"))
            .map(|(_, at)| at.parse::<i64>().unwrap())
    };
    let world_now = || {
        logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .map(|e| e.envelope.at)
            .max()
            .unwrap_or(0)
    };
    // The world runs only when the test runs it on, a step at a time: the bound is world time.
    let step = Duration::from_millis(50);
    let mut ran = Duration::ZERO;
    while raise_began(&words(crew)).is_none_or(|at| world_now() < at + 4_000_000) {
        assert!(
            ran < Duration::from_secs(60),
            "A's raise never began: {:?}",
            words(crew)
        );
        pass(&w, step);
        ran += step;
    }
    // B's raise waits out A's crew: its take is committed through the walkers' maps, prepared again while A's part
    // moves (`Engine::retry`), and written once A's part is at rest in its slot. `act` runs the world on until B's
    // raise is answered; an answer that never comes fails by name after ten minutes of world time
    // (`TestClock::until_answered`), and a refusal fails here.
    let got = hands[2].act(
        "part:raise",
        crew_b,
        BTreeMap::from([(1, frame_b.to_value())]),
    );
    println!("the 12 ft frame raised: {got:?}");
    assert_eq!(got.kind, 1, "the long raise begins: {got:?}");
    let grips_of = |crew: Id| {
        logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .next_back()
    };
    // The facts, in the world's order: A seated in its slot (its track's end, `souls:raised`), then B's raise begun.
    let (said, said_b) = (words(crew), words(crew_b));
    let seated_at = said
        .iter()
        .find(|s| s.starts_with("souls:carry-track") && s.contains("\"souls:raised\""))
        .and_then(|s| s.rsplit_once(" @"))
        .map(|(_, at)| at.parse::<i64>().unwrap());
    let (parent, slot, pos) = where_is(&w, frame);
    println!(
        "frame A seated: {parent:?} slot {slot:?} at {pos:?}; crew A's words {said:?}; crew B's {said_b:?}"
    );
    assert!(
        seated_at.is_some_and(|a| raise_began(&said_b).is_some_and(|b| a <= b)),
        "A seated before B's raise began: {seated_at:?} {:?}",
        raise_began(&said_b)
    );
    // Seated on its way, the seat wait never reached (3 s in the short case): no body walked through its seating.
    assert!(
        !said
            .iter()
            .any(|s| s.contains("souls:map-busy") || s.contains("souls:raise-held")),
        "seated without stopping held: {said:?}"
    );
    assert_eq!(
        (parent, slot),
        (Some(bay), Some(slots["upright_a"])),
        "in upright_a"
    );
    assert!(apart_mm(pos, ua) <= 2, "where the slot is: {pos:?} {ua:?}");
    // #7757: its crew's hands go on from where the raise ended to where a standing part is held, sampled for a second
    // of world time (`raise::CONTACT_SETTLE`): held once they are there. The world runs on until then, at most 5 s.
    let mut ran = Duration::ZERO;
    while grips_of(crew).is_none_or(|h| h.phase != HELD) && ran < Duration::from_secs(5) {
        pass(&w, step);
        ran += step;
    }
    assert!(
        grips_of(crew).is_some_and(|h| h.phase == HELD),
        "held by its crew"
    );
    assert!(
        !words(crew).iter().any(|s| s.contains("raise-refused")),
        "never turned back"
    );
}

/// #5067 (a part the same either way, `symmetry` `front_back`): a creator places a deck bay and a 12 ft frame lying at
/// its `upright_b`, its top away from the bay and turned so that, stood up, it faces opposite to the slot. Raised into
/// `upright_b` it is admitted (the slot's turn or a half turn from it, the nearer), slides in, and is seated there,
/// held by both from outside the bay.
#[test]
fn a_frame_turned_a_half_turn_is_raised_into_upright_b_the_same_either_way() {
    use replica::effects::{Body, Change};
    use sim::activity::carry::grips::{GRIPS, HELD, HOLD_HANDS, Holds};
    use sim::activity::carry::raise::{SIDE, Spec};
    let d = scratch("raiseintob");
    let (facts, _) = yard_world(&d);
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xaa);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let kind = |prefix: &str| {
        Name::new(rules.kinds.keys().find(|k| k.starts_with(prefix)).unwrap()).unwrap()
    };
    let place = |prefix: &str, at: Vec3, q: Quat| Op::Place {
        name: 1,
        kind: kind(prefix),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: at,
            orientation: q,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let got = creator_edit(place(
        "mars:deck_bay@",
        Vec3::new(56 * M, 0, -24 * M),
        Quat::IDENTITY,
    ));
    assert_eq!(got.kind, 1, "a deck bay: {got:?}");
    // Its slots by number, in its entry's order.
    let deck: BTreeMap<String, u64> =
        match json::parse(&std::fs::read_to_string(d.join("entries/deck_bay.json")).unwrap())
            .unwrap()
            .get("slots")
        {
            Some(json::Value::Obj(o)) => o
                .iter()
                .enumerate()
                .map(|(k, (n, _))| (n.clone(), k as u64 + 1))
                .collect(),
            _ => panic!("its slots"),
        };
    let slots = deck;
    let bay = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let points =
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap()).unwrap();
    let at = |k: u64| points.iter().find(|(n, _)| *n == k).unwrap().1;
    let ub = at(slots["upright_b"]);
    drop(copy);
    // Lying on its face at upright_b, its length along +z from its foot (outward from the bay), turned so its own x runs
    // along -x: stood up, it faces opposite to the slot (#5067: the 12 ft frame raised with its top away from the bay).
    let spec = Spec::of(
        &json::parse(&std::fs::read_to_string(d.join("entries/rack_upright_12ft.json")).unwrap())
            .unwrap(),
    )
    .unwrap();
    let half = 759_250_125;
    let lie = Quat::from_yaw_mdeg(180_000)
        .unwrap()
        .then(Quat::new(half, -half, 0, 0).unwrap())
        .unwrap();
    let foot = Vec3::new(ub.x + 80_000, spec.half_thick, ub.z);
    let got = creator_edit(place("mars:rack_upright_12ft@", foot, lie));
    assert_eq!(got.kind, 1, "a frame lying: {got:?}");
    let frame = got.names[&1];

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // The lifter beside its top end, the footer beside its base on the other side.
    let beside = spec.half_width + SIDE;
    let stations = [
        v3(foot.x - beside, 0, foot.z + spec.height),
        v3(foot.x + beside, 0, foot.z),
    ];
    for (k, p) in stations.iter().enumerate() {
        hands[k].walk_to(g, *p);
    }
    for h in hands.iter_mut() {
        let e = socket_end(&mut h.s);
        assert_eq!(e.kind, 1, "to its raise station: {e:?}");
    }
    let body = body_of(&w, w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    assert_eq!(
        hands[1].act("activity:accept", crew, BTreeMap::new()).kind,
        1
    );
    let into = |k: u64| {
        BTreeMap::from([
            (1, frame.to_value()),
            (4, bay.to_value()),
            (5, Value::Uint(k)),
        ])
    };
    let got = hands[0].act("part:raise", crew, into(slots["upright_b"]));
    println!("raised into upright_b, turned a half turn from it: {got:?}");
    assert_eq!(got.kind, 1, "the raise begins: {got:?}");
    // Raised, slid and seated, held by both.
    let t0 = std::time::Instant::now();
    let held = loop {
        let h = logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .next_back();
        if let Some(h) = h.filter(|h| h.phase == HELD) {
            break h;
        }
        if t0.elapsed() > Duration::from_secs(40) {
            while let Ok(l) = s.lines.try_recv() {
                if l.contains("worldd:") {
                    println!("served: {l}");
                }
            }
            let words: Vec<String> = logged(&w)
                .iter()
                .flat_map(|p| p.effects.iter())
                .flat_map(|e| e.events.iter().flatten())
                .filter(|ev| ev.fields.get(&1) == Some(&crew.to_value()))
                .map(|ev| format!("{} {:?}", ev.name.as_str(), ev.fields.get(&3)))
                .collect();
            panic!(
                "never held: {:?}; the crew's words {words:?}",
                where_is(&w, frame)
            );
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    let (parent, slot, pos) = where_is(&w, frame);
    println!(
        "seated: {parent:?} slot {slot:?} at {pos:?}; held {:?}",
        held.holds
    );
    assert_eq!(
        (parent, slot),
        (Some(bay), Some(slots["upright_b"])),
        "in upright_b"
    );
    assert!(apart_mm(pos, ub) <= 2, "where the slot is: {pos:?} {ub:?}");
    assert_eq!(held.holds.len(), 2);
    for h in &held.holds {
        assert_eq!([h.hands[0].y, h.hands[1].y], HOLD_HANDS, "{h:?}");
        assert_eq!(h.hands[0].z, 0, "in its plane: {h:?}");
    }
    assert!(
        held.holds[0].hands[0].x == -held.holds[1].hands[0].x,
        "one on each end"
    );
    // The track: no sample of the crew's node more than 0.1 m from the last, the slide included.
    let samples: Vec<Vec3> = logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter_map(|e| match &e.body {
            Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                Change::Motion(h) if h.node == crew => Some(h.pose.position),
                _ => None,
            }),
            _ => None,
        })
        .collect();
    let jump = samples
        .windows(2)
        .map(|p| apart_mm(p[0], p[1]))
        .max()
        .unwrap_or(0);
    println!(
        "{} samples of the crew's node, at most {jump} mm apart",
        samples.len()
    );
    assert!(jump <= 100, "no jump: {jump} mm");
    // The holders walk round beside its ends: each 0.35 m beyond its end, in its plane.
    at_stances(&w, crew, frame, "upright_b's holders");
    hands_on_the_end_held_from(&w, crew, frame);
}

/// #5067 (orienting, the first third of the build): a rack frame lies on the pile 6 m east of a placed bay, its length
/// along x. Two Souls lift it, turn it a quarter turn in their hands (`carry:turn`), carry it to the bay and set it down
/// with its foot at `upright_a` and its length outward, its base line along the bay's x; then raise it into the slot.
#[test]
fn a_frame_carried_from_the_pile_is_turned_set_down_at_its_slot_and_raised_into_it() {
    use sim::activity::carry::grips::{GRIPS, HELD, Holds};
    use sim::activity::carry::raise::{SIDE, Spec};
    let d = scratch("turninto");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa9);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let kind = |prefix: &str| {
        Name::new(rules.kinds.keys().find(|k| k.starts_with(prefix)).unwrap()).unwrap()
    };
    let place = |prefix: &str, at: Vec3, q: Quat| Op::Place {
        name: 1,
        kind: kind(prefix),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: at,
            orientation: q,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    // 2 m north of the pile's line: the frame's middle, set down south of upright_a, stays on the test world's ground
    // (cut only in its 16 m squares that hold something: it ends at z -32 m).
    let got = creator_edit(place(
        "mars:rack_bay@",
        Vec3::new(56 * M, 0, -28 * M),
        Quat::IDENTITY,
    ));
    assert_eq!(got.kind, 1, "a bay: {got:?}");
    let bay = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let ua = sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
        .unwrap()
        .into_iter()
        .find(|(n, _)| *n == slots["upright_a"])
        .unwrap()
        .1;
    drop(copy);
    let spec = Spec::of(
        &json::parse(&std::fs::read_to_string(d.join("entries/rack_upright.json")).unwrap())
            .unwrap(),
    )
    .unwrap();
    // On the pile: lying on its face, its length along +x (its own y turned to +x), 6 m east of the bay.
    let half = 759_250_125;
    let face_up = Quat::new(half, -half, 0, 0).unwrap();
    let lie = Quat::from_yaw_mdeg(90_000).unwrap().then(face_up).unwrap();
    let pile = Vec3::new(62 * M, spec.half_thick, -30 * M);
    let got = creator_edit(place("mars:rack_upright@", pile, lie));
    assert_eq!(got.kind, 1, "a frame on the pile: {got:?}");
    let frame = got.names[&1];
    let (pos, rot) = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let x = sim::ground::scene::xform_to(t, t.handle(frame).unwrap(), t.handle(g).unwrap())
            .unwrap();
        (x.pos, x.rot)
    };
    let len = rot.rotate(Vec3::new(0, M, 0)).unwrap();
    println!("on the pile: its foot at {pos:?}, its length {len:?}");

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], ps: [Vec3; 2], what: &str| {
        for (k, p) in ps.iter().enumerate() {
            hands[k].walk_to(g, *p);
        }
        for h in hands.iter_mut() {
            let e = socket_end(&mut h.s);
            assert_eq!(e.kind, 1, "{what}: {e:?}");
        }
    };
    // Lifted from beside its ends, along its length.
    let mid = Vec3::new(
        pos.x + len.x * spec.height / 2 / M,
        0,
        pos.z + len.z * spec.height / 2 / M,
    );
    // Beyond its ends (its grips 0.78 m from its middle), off the ground it lay on.
    let reach = 1_300_000;
    both(
        &mut hands,
        [v3(mid.x + reach, 0, mid.z), v3(mid.x - reach, 0, mid.z)],
        "to its ends",
    );
    let body = body_of(&w, w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    assert_eq!(
        hands[1].act("activity:accept", crew, BTreeMap::new()).kind,
        1
    );
    let got = hands[0].act("carry:lift", crew, BTreeMap::from([(1, frame.to_value())]));
    assert_eq!(got.kind, 1, "lifted: {got:?}");
    std::thread::sleep(Duration::from_secs(2));
    let pose_of = |id: Id| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let h = t.handle(id).unwrap();
        if let Ok(x) = sim::ground::scene::xform_to(t, h, t.handle(g).unwrap()) {
            return (x.pos, x.rot);
        }
        // Riding the crew's slot (no slot of its fields): the crew's node's pose times its place there.
        let n = t.node(h).unwrap();
        let place = n.place().unwrap();
        let ph = t.handle(n.parent().unwrap()).unwrap();
        let x = sim::ground::scene::xform_to(t, ph, t.handle(g).unwrap()).unwrap();
        let o = x.rot.rotate(place.position).unwrap();
        (
            Vec3::new(x.pos.x + o.x, x.pos.y + o.y, x.pos.z + o.z),
            x.rot.then(place.orientation).unwrap(),
        )
    };
    // Carried along its length to the bay, led by its front, its heading kept ([`heading_walk`]: the world keeps the
    // back in its place), its middle to where it is to turn: its foot will come down at upright_a once its length
    // points outward (-z), half its length south of there. Again for what a walk's end leaves.
    let target = v3(ua.x, 0, ua.z - spec.height / 2);
    for leg in 0..3 {
        let (n, _) = pose_of(crew);
        let (dx, dz) = (target.x - n.x, target.z - n.z);
        if leg > 0 && (dx.abs() + dz.abs()) <= 60_000 {
            break;
        }
        let feet: Vec<Vec3> = w
            .souls
            .iter()
            .map(|s| body_at(&w, body_of(&w, *s)))
            .collect();
        let (f1, b1) = (
            v3(feet[0].x + dx, 0, feet[0].z + dz),
            v3(feet[1].x + dx, 0, feet[1].z + dz),
        );
        hands[0].send("eden:walk", g, heading_walk(f1, b1));
        let e = socket_end(&mut hands[0].s);
        assert_eq!(e.kind, 1, "the front to the bay: {e:?}");
        // #5373: the world keeps the back in its place; a walk of its own would lead the crew again.
        settled(&w, hands[1].soul, b1, "to the bay");
        std::thread::sleep(Duration::from_millis(500));
        println!(
            "leg {leg}: its middle {} mm from where it turns",
            apart_mm(pose_of(crew).0, target)
        );
    }
    // Turned in their hands so its length points outward from the bay (-z): a quarter turn.
    let (_, rot) = pose_of(frame);
    let len = rot.rotate(Vec3::new(0, M, 0)).unwrap();
    let (n0, nq) = pose_of(crew);
    let h0 = nq.rotate(Vec3::new(M, 0, 0)).unwrap();
    // The turn that takes its length to -z, applied to the carry's heading, the shorter way round.
    let a = (-(len.z as f64)).atan2(len.x as f64);
    let want = std::f64::consts::FRAC_PI_2;
    let turn =
        (want - a + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI;
    let (c, sn) = (turn.cos(), turn.sin());
    let heading = [
        (h0.x as f64 * c + h0.z as f64 * sn) as i64,
        (-(h0.x as f64) * sn + h0.z as f64 * c) as i64,
    ];
    // The turn waits for the crew to stand (`carry-turn-walking`): its back, walked in its place by the world
    // (#5373), may still be closing the last centimetres.
    let mut got;
    let t0 = std::time::Instant::now();
    loop {
        got = hands[1].act(
            "carry:turn",
            crew,
            BTreeMap::from([(
                3,
                Value::Array(vec![int(heading[0]), int(0), int(heading[1])]),
            )]),
        );
        if got.reason != "carry-turn-walking" || t0.elapsed() > Duration::from_secs(10) {
            break;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    println!("turned {} degrees: {got:?}", (turn.to_degrees()).round());
    assert_eq!(got.kind, 1, "the turn: {got:?}");
    std::thread::sleep(Duration::from_secs(5));
    let (_, rot) = pose_of(frame);
    let len = rot.rotate(Vec3::new(0, M, 0)).unwrap();
    let (n1, _) = pose_of(crew);
    println!("turned: its length {len:?}, the crew's node from {n0:?} to {n1:?}");
    assert!(len.z < -990_000, "its length outward, along -z: {len:?}");
    let got = hands[0].act("carry:set-down", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "set down: {got:?}");
    std::thread::sleep(Duration::from_secs(2));
    let (foot, rot) = pose_of(frame);
    println!(
        "set down: its foot at {foot:?}, {} mm from upright_a",
        apart_mm(foot, ua)
    );
    assert!(
        apart_mm(foot, ua) <= 150,
        "its foot at upright_a: {} mm",
        apart_mm(foot, ua)
    );
    let base = rot.rotate(Vec3::new(M, 0, 0)).unwrap();
    assert!(base.x.abs() > 990_000, "its base line along x: {base:?}");
    // Raised into upright_a from its raise stations.
    let beside = spec.half_width + SIDE;
    let side = if base.x > 0 { 1 } else { -1 };
    both(
        &mut hands,
        [
            v3(foot.x + side * beside, 0, foot.z - spec.height),
            v3(foot.x - side * beside, 0, foot.z),
        ],
        "to the raise stations",
    );
    let got = hands[0].act(
        "part:raise",
        crew,
        BTreeMap::from([
            (1, frame.to_value()),
            (4, bay.to_value()),
            (5, Value::Uint(slots["upright_a"])),
        ]),
    );
    println!("raised into upright_a: {got:?}");
    assert_eq!(got.kind, 1, "the raise begins: {got:?}");
    let t0 = std::time::Instant::now();
    loop {
        let held = logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .next_back()
            .is_some_and(|h| h.phase == HELD);
        if held {
            break;
        }
        if t0.elapsed() > Duration::from_secs(40) {
            while let Ok(l) = s.lines.try_recv() {
                if l.contains("worldd:") {
                    println!("served: {l}");
                }
            }
            panic!("never held: {:?}", where_is(&w, frame));
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let (parent, slot, _) = where_is(&w, frame);
    assert_eq!(
        (parent, slot),
        (Some(bay), Some(slots["upright_a"])),
        "raised into upright_a"
    );
}

/// #5067, E209: each holder of crew `crew`'s standing `part` holds it at the end it stands beside: its hands in the
/// part's own plane (its own z 0, as it is seated), at the end on the side of its own x its feet are on, and its feet
/// beyond that end.
fn hands_on_the_end_held_from(w: &Seeded, crew: Id, part: Id) {
    use sim::activity::carry::grips::{GRIPS, Holds};
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = sim::ground::scene::xform_to(t, t.handle(part).unwrap(), t.handle(w.ground).unwrap())
        .unwrap();
    drop(copy);
    let h = logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
        .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
        .next_back()
        .expect("its holds");
    let n = x.rot.rotate(Vec3::new(M, 0, 0)).unwrap();
    let along = |p: Vec3| {
        (i128::from(p.x - x.pos.x) * i128::from(n.x) + i128::from(p.z - x.pos.z) * i128::from(n.z))
            / i128::from(M)
    };
    for hold in &h.holds {
        let hand = x.point(hold.hands[0]).unwrap();
        let feet = body_at(w, hold.body);
        println!(
            "{} holds at {hand:?} ({} µm along it), stands at {feet:?} ({} µm along it)",
            hold.grip,
            along(hand),
            along(feet)
        );
        assert!(
            hold.hands.iter().all(|p| p.z == 0),
            "{}'s hands in the part's plane: {hold:?}",
            hold.grip
        );
        assert_ne!(along(hand), 0, "at an end, not its middle");
        assert_eq!(
            along(hand).signum(),
            along(feet).signum(),
            "{}'s hands on the end it stands beside: {hold:?}",
            hold.grip
        );
        assert!(
            along(feet).abs() > along(hand).abs(),
            "{} stands beyond its end: {hold:?}",
            hold.grip
        );
    }
}

/// Waits (at most 60 s) until each holder of crew `crew`'s standing `part` has come to its stance beyond its end
/// (`grips::stance`): within 100 mm of it on the plan, and standing still there across two reads of the world. Fails
/// otherwise, naming how far.
fn at_stances(w: &Seeded, crew: Id, part: Id, what: &str) {
    use sim::activity::carry::grips::{GRIPS, Holds, stance};
    let mut elapsed = Duration::ZERO;
    let mut last: Option<Vec<Vec3>> = None;
    loop {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let x =
            sim::ground::scene::xform_to(t, t.handle(part).unwrap(), t.handle(w.ground).unwrap())
                .unwrap();
        drop(copy);
        let h = logged(w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == GRIPS && ev.fields.get(&1) == Some(&crew.to_value()))
            .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
            .next_back()
            .expect("its holds");
        let feet: Vec<Vec3> = h.holds.iter().map(|hold| body_at(w, hold.body)).collect();
        let offs: Vec<i64> = h
            .holds
            .iter()
            .zip(&feet)
            .map(|(hold, f)| apart_mm(*f, x.point(stance(hold).0).unwrap()))
            .collect();
        if offs.iter().all(|o| *o <= 100) && last.as_ref() == Some(&feet) {
            return;
        }
        assert!(
            elapsed < Duration::from_secs(60),
            "{what}: the holders not at their stances, mm off {offs:?}"
        );
        last = Some(feet);
        pass(w, Duration::from_millis(300));
        elapsed += Duration::from_millis(300);
    }
}

fn apart_mm(a: Vec3, b: Vec3) -> i64 {
    ((i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() / 1000) as i64
}

/// A frame a creator places live stands on its two posts, as a seeded one does (its import's solids, one box a post),
/// not on one box its whole width: a Soul walks through it, between the posts, to its middle and out the other side.
#[test]
fn a_soul_walks_between_the_posts_of_a_live_placed_frame() {
    let d = scratch("liveposts");
    let (facts, _) = yard_world(&d);
    let w = seed_entries(&d, &facts, 1, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa9);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let (x, z) = (48 * M, -24 * M);
    let got = creator_edit(upright(&w, &rules, None, x, z));
    assert_eq!(got.kind, 1, "the frame commits: {got:?}");
    let frame = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let solids = t
        .node(t.handle(frame).unwrap())
        .unwrap()
        .fields()
        .get(&12)
        .cloned();
    drop(copy);
    println!("the live-placed frame's solids: {solids:?}");
    let mut hand = Hand::new(&socket, &w, w.souls[0]);
    // To 3 m in front of the frame, then straight through it to 3 m behind: its way crosses the frame's line between
    // the posts (572 mm either side of its middle, 38 mm thick), not round an end of one box 1219 mm wide.
    for (at, what) in [
        (v3(x, 0, z - 3_000_000), "in front of the frame"),
        (v3(x, 0, z + 3_000_000), "through it, out behind"),
    ] {
        hand.walk_to(w.ground, at);
        let end = socket_end(&mut hand.s);
        assert_eq!(end.kind, 1, "the walk {what} ends done: {end:?}");
    }
    let body = body_of(&w, w.souls[0]);
    let mut way = Vec::new();
    for p in logged_all(&w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            way.extend(
                rows.iter()
                    .filter_map(worldd::bodies::read_row)
                    .filter(|(b, _, _)| *b == body)
                    .map(|(_, pose, _)| pose.position),
            );
        }
    }
    let crossed = way
        .windows(2)
        .rev()
        .find(|p| p[0].z < z && p[1].z >= z)
        .map(|p| p[0].x + (p[1].x - p[0].x) * (z - p[0].z) / (p[1].z - p[0].z).max(1))
        .expect("the Soul's way crosses the frame's line");
    println!(
        "the Soul crosses the frame's line {} mm from its middle",
        (crossed - x) / 1000
    );
    assert!(
        (crossed - x).abs() < 572_000 - 38_000,
        "between the posts: {} mm from the middle",
        (crossed - x) / 1000
    );
    let p = body_at(&w, body);
    assert!(p.z > z + 2_500_000, "out behind the frame: {p:?}");
}

/// A frame goes back into a frame stand a creator placed live, as into one seeded from a world's facts: a crew of two
/// takes frame A off the live-placed stand, carries it 4 m off and back, and puts it again in the stand's slot 1. The
/// stand is the frames' rest (a seeded one is walked over); its walk box would stop the carry where the frame comes
/// down into the stand, and the put would be refused `part.not-held` (the rack-bay run of 24 Nov 2026, staged live).
#[test]
fn a_crew_puts_a_frame_back_into_a_live_placed_stand() {
    let d = scratch("livestand");
    let (facts, _) = yard_world(&d);
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let placed = |got: Got, what: &str| {
        assert_eq!(got.kind, 1, "{what} commits: {got:?}");
        got.names[&1]
    };
    let stand_kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with("mars:frame_stand@"))
        .expect("the stand's kind")
        .clone();
    let stand = placed(
        creator_edit(Op::Place {
            name: 1,
            kind: Name::new(&stand_kind).unwrap(),
            parent: Ref::Node(g),
            at: Spot {
                slot: None,
                position: Vec3::new(48 * M, 0, -24 * M),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: g,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }),
        "a frame stand",
    );
    let fa = placed(
        creator_edit(upright(&w, &rules, Some((stand, 1)), 0, 0)),
        "a frame in the stand's slot 1",
    );
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], at: Vec3, what: &str| {
        let legs = frame_legs(crew_now(&w, hands[0].soul, hands[1].soul), frame_ends(at));
        let led = legs.len() > 1;
        for (p, q) in legs {
            // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place, and its own
            // walk then closes on it.
            if led {
                hands[0].send("eden:walk", g, heading_walk(p, q));
                let x = socket_end(&mut hands[0].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[1].soul, q, what);
                hands[1].walk_to(g, q);
                let y = socket_end(&mut hands[1].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            let (x, y) = {
                hands[0].walk_to(g, p);
                hands[1].walk_to(g, q);
                let x = socket_end(&mut hands[0].s);
                (x, socket_end(&mut hands[1].s))
            };
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let rest = where_is(&w, fa).2;
    both(&mut hands, rest, "the crew to frame A");
    let body = body_of(&w, w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, fa.to_value())]));
    assert_eq!(got.kind, 1, "taken: {got:?}");
    both(&mut hands, v3(rest.x + 4 * M, 0, rest.z), "frame A 4 m off");
    both(&mut hands, rest, "frame A back to the stand");
    assert_eq!(
        where_is(&w, fa).0,
        Some(crew),
        "frame A still rides its crew"
    );
    let got = hands[0].act(
        "part:put",
        crew,
        BTreeMap::from([(1, stand.to_value()), (2, Value::Uint(1))]),
    );
    println!("the crew puts frame A back into the live-placed stand: {got:?}");
    assert_eq!(got.kind, 1, "put back: {got:?}");
    assert_eq!(
        (where_is(&w, fa).0, where_is(&w, fa).1),
        (Some(stand), Some(1)),
        "frame A back in the stand's slot 1"
    );
}

/// 0.135 A3 (#3342's X17, narrowed), under the two-holder rule (N4 item 5): six Souls build one rack bay from the yard
/// and take it down, each step its own intent on its own gateway connection, in a served world (N2's test world, a
/// bay at the build site, the construction entries). A body plays in one activity at a time, and a crew of two starts
/// it.
///
/// - Build: crew A (Souls 1, 2) takes frame A off the stand, carries it 25 m and seats it in `upright_a`; crew B
///   (Souls 3, 4) does frame B into `upright_b`; each crew of two stays to hold its frame (a 12 ft frame needs two until
///   beams brace it). **The change of crew**, while frame A is held in its slot: a new crew of two (Souls 5, 6) on the
///   frame before the old two leave. Crew C (Souls 1, 2) seats beam 1 in `beam_low_l` and beam 2 in `beam_low_r`,
///   each joined to both frames. Then every holder lets go: the bay stands on its joints, nobody holds it.
/// - Take down, in reverse: two hold each frame again (Souls 3, 4 on frame A and Souls 5, 6 on frame B, behind its
///   posts) while crew D (Souls 1, 2) takes the beams out, `beam_low_r` first, and lays each where it lay in the yard;
///   then each hold crew takes its frame out (frame B, then frame A) and stands it back in its slot on the stand.
/// - Every part ends where it started, under the same id, and every node of the world as built is still there. The
///   checks read the world as its log replays from the start, so the history plays back.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "rack: reported, not blocking; the rack lane brings it back"]
async fn a3_four_souls_build_a_bay_and_take_it_down() {
    let d = scratch("a3bay");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 6, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, stand, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-stand"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let beams = [im.nodes["yard-beam-1"], im.nodes["yard-beam-2"]];
    let g = w.ground;
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut souls = Vec::new();
    for (k, t) in tokens.iter().enumerate() {
        souls.push(GwSoul::new(&url, t, &w, w.souls[k]).await);
    }
    // As built: every node, and where each part rests.
    let built: std::collections::BTreeSet<Id> = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let root = t.handle(w.root).unwrap();
        let mut out = std::collections::BTreeSet::new();
        let mut stack = vec![root];
        while let Some(h) = stack.pop() {
            out.insert(t.node(h).unwrap().id());
            stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        }
        out
    };
    let start: Vec<_> = [fa, fb, beams[0], beams[1]]
        .iter()
        .map(|p| where_is(&w, *p))
        .collect();
    async fn both(
        w: &Seeded,
        souls: &mut [GwSoul],
        g: Id,
        (a, b): (usize, usize),
        pa: Vec3,
        pb: Vec3,
        what: &str,
    ) {
        let p = |v: Vec3| BTreeMap::from([(1, Value::Array(vec![int(v.x), int(0), int(v.z)]))]);
        let legs = frame_legs(crew_now(w, souls[a].soul, souls[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place, and its own
            // walk then closes on it.
            if led {
                let x = souls[a].act("eden:walk", g, heading_walk(pa, pb)).await;
                walked(w, souls[a].soul, &x, pa, what);
                // #5373: the world keeps the back in its place; a walk of its own would lead the crew again.
                settled(w, souls[b].soul, pb, what);
                still(w, souls[b].soul);
                continue;
            }
            souls[a].send("eden:walk", g, p(pa)).await;
            souls[b].send("eden:walk", g, p(pb)).await;
            let (x, y) = (souls[a].end().await, souls[b].end().await);
            walked(w, souls[a].soul, &x, pa, what);
            walked(w, souls[b].soul, &y, pb, what);
        }
    }
    let crew_kind = pinned_activity(&w, "mars:carry_activity");
    // A crew on `place` (the ground, or a part it then holds): Soul `a` offers in front, Soul `b` accepts.
    let crew = async |souls: &mut [GwSoul], (a, b): (usize, usize), place: Id| {
        let body = body_of(&w, w.souls[b]);
        let got = souls[a]
            .act(
                "activity:offer",
                place,
                BTreeMap::from([
                    (1, crew_kind.clone()),
                    (2, Value::Text(Name::new("mars:front").unwrap())),
                    (3, Value::Array(vec![body.to_value()])),
                ]),
            )
            .await;
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let c = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = souls[b].act("activity:accept", c, BTreeMap::new()).await;
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        c
    };
    let leave = async |souls: &mut [GwSoul], k: usize, c: Id, what: &str| {
        let got = souls[k].act("activity:leave", c, BTreeMap::new()).await;
        assert_eq!(got.kind, 1, "{what}: {got:?}");
    };
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let slot_of = |node: Id, k: u64| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(node).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    let in_slot = |node: Id, k: u64| BTreeMap::from([(1, node.to_value()), (2, Value::Uint(k))]);
    let on_ground = |at: Vec3| {
        BTreeMap::from([
            (1, g.to_value()),
            (3, Value::Array(vec![int(at.x), int(at.y), int(at.z)])),
        ])
    };
    // A frame's second crew of two, while its first two stand beside its edges ([`frame_ends`]): off the frame's face
    // outside the bay (`out`, toward -z or +z), in line with its edges, so each is within reach of the grip at its
    // edge and a body's room from the holder there. Sent beside the holders (1.2 m from the middle, 0.24 m from a
    // holder), each stood crowded 0.33 m off a holder, in the beams' crew's way: its back, kept a walker's room from
    // it, was held up (`souls:crew-held-up`); main now answers that walk `goal-unreachable`.
    let frame_off = |at: Vec3, out: i64| {
        let edge = FRAME_FROM - sim::activity::carry::grips::HOLD_STAND;
        (
            v3(at.x + edge, 0, at.z + out * FRAME_OFF),
            v3(at.x - edge, 0, at.z + out * FRAME_OFF),
        )
    };
    // A frame's carriers stand beside its edges and a beam's at its ends, at a bay's slot at its mouth ([`frame_ends`],
    // [`beam_ends`]): each within reach of its hold (#5067).
    let beam_along = beam_ends;

    // Build. Frame A by crew A (Souls 1, 2), frame B by crew B (Souls 3, 4): each crew of two stays to hold its frame
    // (a 12 ft frame's hold crew is two until beams brace it).
    let ua = slot_of(bay, slots["upright_a"]);
    let ub = slot_of(bay, slots["upright_b"]);
    let mut holds = Vec::new();
    for (f, (a, b), slot, at, what) in [
        (fa, (0, 1), "upright_a", ua, "frame A"),
        (fb, (2, 3), "upright_b", ub, "frame B"),
    ] {
        let (f0, f1) = frame_ends(where_is(&w, f).2);
        both(&w, &mut souls, g, (a, b), f0, f1, &format!("to {what}")).await;
        let c = crew(&mut souls, (a, b), g).await;
        let got = souls[a].act("part:take", c, part(f)).await;
        assert_eq!(got.kind, 1, "{what} taken: {got:?}");
        let (f0, f1) = frame_ends(at);
        both(
            &w,
            &mut souls,
            g,
            (a, b),
            f0,
            f1,
            &format!("{what} to the bay"),
        )
        .await;
        let got = souls[a].act("part:put", c, in_slot(bay, slots[slot])).await;
        println!("its crew seats {what}: {got:?}");
        assert_eq!(got.kind, 1, "{what} seated, its crew holding it");
        holds.push(c);
    }
    let [crew_a, crew_b] = [holds[0], holds[1]];
    // The change of crew on frame A, held in its slot: a new crew of two (Souls 5, 6) on the frame, off its face by its
    // edges ([`FRAME_OFF`]), before the old two leave (four holding it, then two).
    let (f0, f1) = frame_off(ua, if ua.z < ub.z { -1 } else { 1 });
    both(
        &w,
        &mut souls,
        g,
        (4, 5),
        f0,
        f1,
        "Souls 5 and 6 to frame A",
    )
    .await;
    let crew_a2 = crew(&mut souls, (4, 5), fa).await;
    leave(
        &mut souls,
        0,
        crew_a,
        "Soul 1 leaves crew A; four hold frame A, then three",
    )
    .await;
    leave(
        &mut souls,
        1,
        crew_a,
        "Soul 2 leaves crew A; Souls 5 and 6 hold frame A",
    )
    .await;
    println!(
        "the change of crew: frame A, held in its slot, is held by Souls 5 and 6 in crew A's place"
    );
    // Beams by crew C (Souls 1, 2), each joined to both frames.
    let crew_c = crew(&mut souls, (0, 1), g).await;
    for (beam, slot) in [(beams[0], "beam_low_l"), (beams[1], "beam_low_r")] {
        let (b0, b1) = beam_along(where_is(&w, beam).2);
        both(&w, &mut souls, g, (0, 1), b0, b1, "to the beam").await;
        let got = souls[0].act("part:take", crew_c, part(beam)).await;
        assert_eq!(got.kind, 1, "beam taken: {got:?}");
        for at in beam_way(where_is(&w, crew_c).2, slot_of(bay, slots[slot])) {
            let (b0, b1) = beam_along(at);
            both(&w, &mut souls, g, (0, 1), b0, b1, "the beam to the bay").await;
        }
        let got = souls[0]
            .act("part:put", crew_c, in_slot(bay, slots[slot]))
            .await;
        println!("crew C seats beam {} in {slot}: {got:?}", beam.counter());
        assert_eq!(got.kind, 1, "beam seated");
    }
    for (k, c, what) in [
        (2, crew_b, "Soul 3 lets go of frame B"),
        (3, crew_b, "Soul 4 lets go of frame B"),
        (4, crew_a2, "Soul 5 lets go of frame A"),
        (5, crew_a2, "Soul 6 lets go of frame A"),
        (0, crew_c, "crew C goes"),
        (1, crew_c, "crew C goes"),
    ] {
        leave(&mut souls, k, c, what).await;
    }
    // Crew C steps back off the bay's mouths, where frame B's holders will stand.
    let p = |v: Vec3| BTreeMap::from([(1, Value::Array(vec![int(v.x), int(0), int(v.z)]))]);
    for (k, at) in [
        (0, v3(ua.x - 5_000_000, 0, ua.z)),
        (1, v3(ub.x - 5_000_000, 0, ub.z)),
    ] {
        let got = souls[k].act("eden:walk", g, p(at)).await;
        assert_eq!(got.kind, 1, "Soul {} steps back: {got:?}", k + 1);
    }
    {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let kids: Vec<Id> = t
            .children(t.handle(bay).unwrap())
            .unwrap()
            .iter()
            .map(|h| t.node(*h).unwrap().id())
            .collect();
        let held: usize = [fa, fb]
            .iter()
            .map(|f| t.children(t.handle(*f).unwrap()).unwrap_or(&[]).len())
            .sum();
        println!(
            "the bay stands: {} parts in it, {held} crews holding them",
            kids.len()
        );
        assert_eq!(kids.len(), 4, "two frames and two beams in the bay");
        assert_eq!(held, 0, "nobody holds the bay");
    }

    // Take down. Two hold each frame again (Souls 5, 6 on frame A and Souls 3, 4 on frame B) while crew D (Souls 1, 2)
    // takes the beams out, the right one first, and lays each where it lay.
    let mut holds = Vec::new();
    for (f, at, (a, b), what) in [
        // E209: each pair to the frame whose ends it stands beside (Souls 5 and 6 held frame A last, Souls 3 and 4
        // frame B): a pair sent to the other frame finds its holders' places taken by the pair that let go there.
        (fa, ua, (4, 5), "Souls 5 and 6 to frame A"),
        (fb, ub, (2, 3), "Souls 3 and 4 to frame B"),
    ] {
        // Behind its posts, outside the bay (571.5 mm either side of its middle, 0.35 m off its 38 mm face): the bay's
        // seated parts keep a walker off its edges' places. Once they hold it, the world walks them beside its ends.
        let out = if at.z < (ua.z + ub.z) / 2 { -1 } else { 1 };
        let (f0, f1) = (
            v3(at.x + 571_500, 0, at.z + out * 388_000),
            v3(at.x - 571_500, 0, at.z + out * 388_000),
        );
        // Each comes to its post from outside the bay, 0.7 m out, and stands there before its crew forms: walked
        // straight from where it let go of the other frame, frame B's Soul 5 stopped 0.7 m short, 0.16 m from where
        // crew D stands to take beam_low_r out, and crew D's walk there stalled to the world's act deadline.
        let wide = |p: Vec3| v3(p.x, 0, p.z + out * 700_000);
        both(&w, &mut souls, g, (a, b), wide(f0), wide(f1), what).await;
        both(&w, &mut souls, g, (a, b), f0, f1, what).await;
        for (k, post) in [(a, f0), (b, f1)] {
            settled(&w, w.souls[k], post, what);
        }
        holds.push(crew(&mut souls, (a, b), f).await);
    }
    let [hold_a, hold_b] = [holds[0], holds[1]];
    let crew_d = crew(&mut souls, (0, 1), g).await;
    for (k, slot) in [(1, "beam_low_r"), (0, "beam_low_l")] {
        let (b0, b1) = beam_along(slot_of(bay, slots[slot]));
        both(&w, &mut souls, g, (0, 1), b0, b1, "to the beam in the bay").await;
        let got = souls[0].act("part:unseat", crew_d, part(beams[k])).await;
        println!(
            "crew D takes beam {} out of {slot}: {got:?}",
            beams[k].counter()
        );
        assert_eq!(got.kind, 1, "beam out");
        let home = start[2 + k].2;
        for at in beam_way(slot_of(bay, slots[slot]), home) {
            let (b0, b1) = beam_along(at);
            both(&w, &mut souls, g, (0, 1), b0, b1, "the beam to the yard").await;
        }
        let got = souls[0].act("part:put", crew_d, on_ground(home)).await;
        assert_eq!(got.kind, 1, "beam laid in the yard: {got:?}");
    }
    leave(&mut souls, 0, crew_d, "crew D goes").await;
    leave(&mut souls, 1, crew_d, "crew D goes").await;
    // Each frame out by its hold crew of two, back to its slot on the stand.
    for (f, hold, (a, b), stand_slot) in [(fb, hold_b, (2, 3), 2), (fa, hold_a, (4, 5), 1)] {
        let got = souls[a].act("part:unseat", hold, part(f)).await;
        println!(
            "frame {} out of the bay by its hold crew: {got:?}",
            f.counter()
        );
        assert_eq!(got.kind, 1, "frame out");
        // #5373: bound while loaded, its carriers cannot step from its posts (where they held it in the bay) to its
        // edges with it in their hands: they set it down, walk to its edges and take it up again.
        let got = souls[a].act("carry:set-down", hold, BTreeMap::new()).await;
        assert_eq!(
            got.kind, 1,
            "frame set down to hold it by its edges: {got:?}"
        );
        let (e0, e1) = frame_ends_of(&w, f);
        both(&w, &mut souls, g, (a, b), e0, e1, "to the frame's edges").await;
        let got = souls[a].act("part:take", hold, part(f)).await;
        assert_eq!(got.kind, 1, "frame taken up by its edges: {got:?}");
        let to = slot_of(stand, stand_slot);
        let (f0, f1) = frame_ends(to);
        both(&w, &mut souls, g, (a, b), f0, f1, "the frame to the stand").await;
        let got = souls[a]
            .act("part:put", hold, in_slot(stand, stand_slot))
            .await;
        assert_eq!(got.kind, 1, "frame back on the stand: {got:?}");
        leave(&mut souls, a, hold, "the crew goes").await;
        leave(&mut souls, b, hold, "the crew goes").await;
        // #5373: the world kept its back in its place (within 0.4 m), not where a walk of its own would have put it,
        // so both step 3 m straight back off the stand, clear of the next frame's slot.
        for k in [a, b] {
            let at = body_at(&w, body_of(&w, w.souls[k]));
            let (dx, dz) = ((at.x - to.x) as f64, (at.z - to.z) as f64);
            let n = dx.hypot(dz).max(1.0);
            let off = v3(
                at.x + (dx / n * 3e6) as i64,
                0,
                at.z + (dz / n * 3e6) as i64,
            );
            let walk = BTreeMap::from([(1, Value::Array(vec![int(off.x), int(0), int(off.z)]))]);
            let got = souls[k].act("eden:walk", g, walk).await;
            println!(
                "Soul {} ({:?}) steps back off the stand: {got:?}",
                k + 1,
                body_of(&w, w.souls[k])
            );
            walked(&w, souls[k].soul, &got, off, "off the stand");
        }
    }

    // Every part where it started, under its id; every node of the world as built still there; the log replays.
    for (p, was) in [fa, fb, beams[0], beams[1]].iter().zip(&start) {
        let now = where_is(&w, *p);
        println!(
            "part {}: was in {:?} slot {:?} at ({}, {}) mm, now in {:?} slot {:?} at ({}, {}) mm",
            p.counter(),
            was.0.map(|i| i.counter()),
            was.1,
            was.2.x / 1000,
            was.2.z / 1000,
            now.0.map(|i| i.counter()),
            now.1,
            now.2.x / 1000,
            now.2.z / 1000
        );
        assert_eq!((now.0, now.1), (was.0, was.1), "back where it started");
        let off =
            (i128::from(now.2.x - was.2.x).pow(2) + i128::from(now.2.z - was.2.z).pow(2)).isqrt();
        assert!(off < 5_000, "within 5 mm of where it lay: {off} µm");
    }
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let missing: Vec<Id> = built
        .iter()
        .filter(|id| t.handle(**id).is_none())
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "every node as built is still there: {missing:?}"
    );
    println!(
        "{} nodes as built, all still there; the log replays to here",
        built.len()
    );
}

/// B10 (#4239): a two-sided turn game, the counter match's shape (#4391) cut to one form a side: its roles are its
/// links.
const B10_GAME: &str = r#"{
  "format": "souls-entry/1",
  "kind": "eden:turn_test",
  "owner": "thing",
  "state": {
    "turn": {"n": 1, "type": "enum", "default": "first", "audience": {"rule": "everyone"}, "values": ["first", "second"]}
  },
  "links": {
    "first": {"n": 1, "from": "body", "most": 1, "audience": {"rule": "everyone"}},
    "second": {"n": 2, "from": "body", "most": 1, "audience": {"rule": "everyone"}}
  },
  "points": {"first_stand": {"role": "stand", "at_mm": [-550, 0, 450], "yaw_mdeg": 90000}},
  "geometry": {"bounds_mm": [1500, 900, 1500]},
  "forms": {
    "take_first": {
      "who": {"link": "first"},
      "starts": "act",
      "steps": [{"step": "walk_to", "point": "first_stand"}],
      "effects": [{"change": "set", "field": "turn", "to": "second", "event": "turn_passed"}]
    }
  },
  "roles": {
    "first": {"need": "required", "places": {"in": "here", "within_mm": 3000}},
    "second": {"need": "required", "places": {"in": "here", "within_mm": 3000}}
  },
  "motion": {"how": "fixed"},
  "loose": {"ever": true},
  "text": {"card": "A two-sided turn game."}
}"#;
/// Where the board stands, mm: 4 m north of where the Souls are born.
const B10_BOARD: [i64; 2] = [44_000, -14_000];

/// N2's test world with the board on the open ground, and the folder of entries: the game and the body.
fn b10_world(d: &Path) -> String {
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    std::fs::write(entries.join("turn_test.json"), B10_GAME).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let def = "core-turn_test@1";
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref":"{def}","hash":"{}","name":"core:turn_test","form":"point","layer":"solid","door":false,"mesh":false,"slots":1}}"#,
                    "b10".repeat(21) + "b"
                ))
                .unwrap(),
            ),
            ("things", json::Value::Arr(a)) => {
                let pose =
                    json::Value::Arr([B10_BOARD[0], 0, B10_BOARD[1], 0].map(num).to_vec());
                a.push(json::Value::Obj(vec![
                    ("id".into(), json::Value::s("turn-board")),
                    ("def".into(), json::Value::s(def)),
                    ("ref".into(), json::Value::s(def)),
                    ("parent".into(), json::Value::Null),
                    ("pose".into(), pose.clone()),
                    ("world".into(), pose),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s("a turn game")),
                ]));
            }
            _ => {}
        }
    }
    f.to_json()
}

/// The role links (`eden:first`, `eden:second`) at `board`, and the turn game's activity nodes, in the served world
/// as its log stands.
fn b10_game_left(w: &Seeded, board: Id) -> (usize, usize) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let links = t
        .links_at(board)
        .iter()
        .filter(|e| ["eden:first", "eden:second"].contains(&t.ty(e).as_str()))
        .count();
    let games = t
        .to_state()
        .nodes
        .values()
        .filter(|n| n.kind.as_str().starts_with("eden:turn_test_activity@"))
        .count();
    (links, games)
}

/// B10 (#4239) review: through the creator's real edit path and BUILDSAFE, on a served world.
/// - Two Souls start a turn game at its board: Soul 1 offers it there as the first side, Soul 2 accepts; each then
///   holds its side's link on the board.
/// - The creator removes the board mid-game: the tree takes the game's node and links with it, both players are told
///   by name (`souls:activity-ended`, why `souls:thing-gone`) and let go at once: a new offer on the open ground is
///   accepted and starts.
/// - The creator undoes the removal: the board is back, with its fields, and no role link or game node with it (an
///   undo restores things, never a game).
#[test]
fn b10_a_board_removed_mid_game_frees_its_players_and_its_undo_brings_back_the_board_alone() {
    let d = scratch("b10undo");
    let facts = b10_world(&d);
    let w = seed_entries(&d, &facts, 2, (44, -18), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xb1);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut sequence, mut planned) = (0, 0);
    let mut creator_asks = |asked: Asked| loop {
        sequence += 1;
        let bytes = asked_intent(&w, creator_actor, sequence, planned, &asked);
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let board = import_eden::load(&facts).unwrap().nodes["turn-board"];
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // Each walks up to the board: a body is born at its Soul's first intent.
    for (k, dx) in [(0, -1_500_000), (1, 1_500_000)] {
        hands[k].walk_to(
            g,
            v3(B10_BOARD[0] * 1000 + dx, 0, B10_BOARD[1] * 1000 + 1_000_000),
        );
        let got = socket_end(&mut hands[k].s);
        assert_eq!(got.kind, 1, "walked to the board: {got:?}");
    }
    let bodies = [body_of(&w, w.souls[0]), body_of(&w, w.souls[1])];
    let kind = pinned_activity(&w, "eden:turn_test_activity");
    let start_at = |hands: &mut [Hand], place: Id| {
        let got = hands[0].act(
            "activity:offer",
            place,
            BTreeMap::from([
                (1, kind.clone()),
                (2, Value::Text(Name::new("eden:first").unwrap())),
                (3, Value::Array(vec![bodies[1].to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "eden:turn_test_activity@");
        let got = hands[1].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "accepted: {got:?}");
        made
    };
    let game = start_at(&mut hands, board);
    let got = hands[0].act("eden:take_first", board, BTreeMap::new());
    assert_eq!(got.kind, 1, "the first side's move: {got:?}");
    assert_eq!(
        b10_game_left(&w, board),
        (2, 1),
        "both sides linked, one game"
    );

    // The creator removes the board mid-game.
    let got = creator_asks(Asked::Batch(
        vec![Op::Remove {
            node: Ref::Node(board),
        }],
        None,
    ));
    assert_eq!(got.kind, 1, "the board removed: {got:?}");
    // Both players are told, by name, within a few ticks.
    let end = Instant::now() + Duration::from_secs(20);
    let told = loop {
        let told: Vec<Id> = logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .filter(|e| {
                e.events.iter().flatten().any(|ev| {
                    ev.name.as_str() == "souls:activity-ended"
                        && ev.fields.get(&1) == Some(&game.to_value())
                        && ev.fields.get(&2)
                            == Some(&Value::Text(Name::new("souls:thing-gone").unwrap()))
                })
            })
            .map(|e| e.envelope.node)
            .collect();
        if told.len() == 2 || Instant::now() > end {
            break told;
        }
        std::thread::sleep(Duration::from_millis(100));
    };
    assert_eq!(told, bodies.to_vec(), "each player told at its body");
    // Let go at once: an offer from the same player is answered by where the game is played (at a board, through its
    // forms), not by a body still held; on the open ground it is refused by name.
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, kind.clone()),
            (2, Value::Text(Name::new("eden:first").unwrap())),
            (3, Value::Array(vec![bodies[1].to_value()])),
        ]),
    );
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "together.at-its-thing"),
        "a board game is played at its board: {got:?}"
    );

    // The creator undoes the removal: the board alone comes back.
    let got = creator_asks(Asked::Undo);
    println!("b10: undo of the board's removal: {got:?}");
    assert_eq!(got.kind, 1, "the undo commits: {got:?}");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let n = t
        .handle(board)
        .and_then(|h| t.node(h))
        .expect("the board is back");
    assert_eq!(n.parent(), Some(g), "on the open ground");
    assert_eq!(
        b10_game_left(&w, board),
        (0, 0),
        "no role link and no game came back with it"
    );
    let got = hands[0].act("eden:take_first", board, BTreeMap::new());
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "not-permitted"),
        "nobody holds the first side of the board that came back: {got:?}"
    );
    // Both are free: they start a game at the board that came back.
    let again = start_at(&mut hands, board);
    for h in hands.iter_mut() {
        let got = h.act("activity:leave", again, BTreeMap::new());
        assert_eq!(got.kind, 1, "left: {got:?}");
    }
    drop(s);
    println!(
        "B10: a game at the board started, the board removed mid-game (both players told souls:thing-gone, and a game \
         offered on the ground refused together.at-its-thing), and its undo brought the board back with no game or \
         role link; the two then played at it again"
    );
}

/// [`yard_world`] with three bays side by side at the build site and parts for each from two yards (0.135 A4): the
/// site's bay (x 65 m) with a bay 4 m west of it and one 4 m east, each its own two frames and two low beams. The west
/// yard is the test world's (two frames on its stand, four beams) and a second stand 6 m south with one frame; the east
/// yard, 23 m east of the site, mirrors it: a stand with two frames, two beams beside it, a second stand with one.
fn three_bays_world(d: &Path) -> (String, BTreeMap<String, u64>) {
    let (text, slots) = yard_world(d);
    let mut f = json::parse(&text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let things = top
        .iter_mut()
        .find_map(|(k, v)| match (k.as_str(), v) {
            ("things", json::Value::Arr(a)) => Some(a),
            _ => None,
        })
        .unwrap();
    let find = |things: &[json::Value], id: &str| {
        things
            .iter()
            .find(|t| t.get("id").and_then(json::Value::str) == Some(id))
            .unwrap_or_else(|| panic!("the world's {id}"))
            .clone()
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    // `t` as a new thing: its id, name, parent, pose and (in a stand) its slot.
    let like = |t: &json::Value,
                id: &str,
                name: &str,
                parent: Option<&str>,
                pose: [i64; 3],
                slot: Option<i64>| {
        let json::Value::Obj(mut o) = t.clone() else {
            panic!("a thing")
        };
        for (k, v) in o.iter_mut() {
            match k.as_str() {
                "id" => *v = json::Value::s(id),
                "name" => *v = json::Value::s(name),
                "parent" => *v = parent.map_or(json::Value::Null, json::Value::s),
                "pose" => *v = json::Value::Arr([pose[0], pose[1], pose[2], 0].map(num).to_vec()),
                "slot" => *v = json::Value::Obj(vec![("n".into(), num(slot.unwrap()))]),
                _ => {}
            }
        }
        json::Value::Obj(o)
    };
    let (bay, stand, frame, beam) = (
        find(things, "site-bay"),
        find(things, "yard-stand"),
        find(things, "yard-frame-1"),
        find(things, "yard-beam-1"),
    );
    for (id, name, x) in [
        ("site-bay-w", "the site's west rack bay", 61_000),
        ("site-bay-e", "the site's east rack bay", 69_000),
    ] {
        things.push(like(&bay, id, name, None, [x, 0, -24_000], None));
    }
    for (id, name, x, z) in [
        (
            "yard-stand-w2",
            "the west yard's second stand",
            40_000,
            -30_000,
        ),
        (
            "yard-stand-e",
            "the east yard's frame stand",
            88_000,
            -24_000,
        ),
        (
            "yard-stand-e2",
            "the east yard's second stand",
            88_000,
            -30_000,
        ),
    ] {
        things.push(like(&stand, id, name, None, [x, 0, z], None));
    }
    for (id, name, parent, n) in [
        ("yard-frame-w", "rack frame w", "yard-stand-w2", 1),
        ("yard-frame-e1", "rack frame e1", "yard-stand-e", 1),
        ("yard-frame-e2", "rack frame e2", "yard-stand-e", 2),
        ("yard-frame-e3", "rack frame e3", "yard-stand-e2", 1),
    ] {
        let z = if n == 1 { -150 } else { 150 };
        things.push(like(&frame, id, name, Some(parent), [0, 100, z], Some(n)));
    }
    for (id, name, x) in [
        ("yard-beam-5", "rack beam 5", 86_000),
        ("yard-beam-6", "rack beam 6", 85_700),
    ] {
        things.push(like(&beam, id, name, None, [x, 0, -24_000], None));
    }
    (f.to_json(), slots)
}

/// What A4's steps share: the served world, its open ground and the crew's kind.
struct Site<'a> {
    w: &'a Seeded,
    g: Id,
    crew: Value,
}

/// From a standing frame's middle to each of its two carriers, along its own x (its width), µm: beside its edges,
/// 0.37 m from the edge each holds (#5067: a frame taken standing is held at its edges along its carriers' line, its
/// posts, so each carrier is within arm's reach of its hold from there, and not from 2.2 m off its faces), 30 mm clear
/// of the ground the frame's own columns take once it stands in a bay. The client's `carry grip <frame> front|back`
/// stands 0.35 m from the edge.
const FRAME_FROM: i64 = 980_000;
/// From a beam's middle to each of its end carriers along it, µm (E209): inside its end grips, so that at a bay's
/// mouth they stand inside the frames' planes, clear of a frame's holders 0.35 m beyond its ends in its plane
/// (`grips::stance`; the world keeps bodies about 0.66 m apart). A carry keeps its carriers' places from its take, so
/// they stand so from the take on: 0.44 m from each end grip, 0.63 m at the mouth once the beam is seated.
const BEAM_END: i64 = 760_000;
/// How far off a bay's beam slot's line a beam's crew stands to put it in or take it out, on the slot's own side of
/// the bay (its mouth), µm: no carrier can stand on that line within reach of an end grip (the frames' columns stand on
/// it), so the beam is set in from here on the world's straight track, each end carrier 0.57 m from its grip then.
const BEAM_MOUTH: i64 = 450_000;
/// How far off a held frame's face a second crew stands to join its holders, µm: within a grip's reach (0.7 m,
/// `carry::GRIP_REACH`) of the grip at its edge, and about 0.68 m from the holder 0.35 m beyond that edge, more than
/// two bodies' radii (0.56 m) from it.
const FRAME_OFF: i64 = 600_000;
/// A rack bay's beam slots' lines either side of its middle, x µm (`rack_bay.json`).
const BEAM_LINE: i64 = 572_000;

/// How far out of a standing frame's plane its two carriers step with it before they carry it away, and from where
/// they step in with it, µm: its carriers stand in line with its width, so beside a stand's other frame or a bay's
/// other parts the one behind cannot walk round and keep the frame square.
const FRAME_OUT: i64 = 1_000_000;
/// How far west of a bay a frame's crew walks round it from one of its ends to the other, µm.
const FRAME_ROUND: i64 = 3_500_000;
/// The three bays' middles (`three_bays_world`), x µm, and how far from the bays' middle line a frame's crew passes
/// beyond their ends (each 1.486 m from it) when it carries a frame home past one, µm (#5441).
const SITE_BAYS_X: [i64; 3] = [61_000_000, 65_000_000, 69_000_000];
const BAYS_ROUND: i64 = 2_600_000;
/// The middle line of the test worlds' stands and bays, z µm (`testworld::YARD_Z`): a frame's outer side is away from it.
const YARD_MID_Z: i64 = -24_000_000;

/// The stances a pair walks through from where its two stand (`now`) to `to`, in order. Straight there, unless both
/// are a standing frame's carriers' places ([`frame_ends`]: on one x line, 2.2 m apart), as when the pair carries a
/// frame from its stand to a bay: then it steps [`FRAME_OUT`] out of the frame's plane on its outer side (the frame
/// with it, clear of what stands beside it), walks to as far out from where it goes (round the bay when that is its
/// other end), and steps in. A pair 2.2 m apart on another line (a frame laid flat, held at its two ends) turns
/// onto the frame's line 3 m out first.
fn frame_legs(now: Option<(Vec3, Vec3)>, to: (Vec3, Vec3)) -> Vec<(Vec3, Vec3)> {
    let stance = |(p, q): (Vec3, Vec3)| {
        ((p.x - q.x).abs() - 2 * FRAME_FROM).abs() < 200_000 && (p.z - q.z).abs() < 200_000
    };
    let Some(now) = now.filter(|_| stance(to)) else {
        return vec![to];
    };
    let out = |z: i64| {
        z + if z < YARD_MID_Z {
            -FRAME_OUT
        } else {
            FRAME_OUT
        }
    };
    let (from_x, to_x) = ((now.0.x + now.1.x) / 2, (to.0.x + to.1.x) / 2);
    let at = |x: i64, z: i64| (v3(x + to.0.x - to_x, 0, z), v3(x + to.1.x - to_x, 0, z));
    let to_z = out(to.0.z);
    if !stance(now) {
        // A frame laid flat, its two carriers at its ends along it: carried 3 m out from where it goes and turned onto
        // the slot's line there, a sixth of a turn at a time (the two stay as far apart all the way), then stepped in.
        let (dx, dz) = ((now.0.x - now.1.x) as f64, (now.0.z - now.1.z) as f64);
        let half = dx.hypot(dz) / 2.0;
        if !(900_000.0..=1_600_000.0).contains(&half) {
            return vec![to];
        }
        let (cx, cz) = (to_x as f64, out(out(to_z)) as f64);
        let a0 = dz.atan2(dx);
        let n = (a0.abs() / std::f64::consts::FRAC_PI_6).ceil().max(1.0) as i64;
        let mut legs: Vec<(Vec3, Vec3)> = (0..=n)
            .map(|k| {
                let a = a0 * (n - k) as f64 / n as f64;
                let (ox, oz) = ((half * a.cos()) as i64, (half * a.sin()) as i64);
                (
                    v3(cx as i64 + ox, 0, cz as i64 + oz),
                    v3(cx as i64 - ox, 0, cz as i64 - oz),
                )
            })
            .collect();
        // It keeps its own span (as wide as it took the frame), and stops 0.45 m short of the slot's line, from where
        // each still reaches its hold where the frame goes: a take leaves a part on the walkers' ground where it
        // lay (only a part come to rest moves there), and a frame laid flat at its slot lies along that line.
        let wide = |z: i64| (v3(to_x + half as i64, 0, z), v3(to_x - half as i64, 0, z));
        let short = to.0.z + if to_z < to.0.z { -450_000 } else { 450_000 };
        legs.extend([wide(to_z), wide(short)]);
        return legs;
    }
    let from_z = out((now.0.z + now.1.z) / 2);
    let mut legs = vec![at(from_x, from_z)];
    // From one end of a bay to its other: round the bay by its west, never through it.
    if (from_z < YARD_MID_Z) != (to_z < YARD_MID_Z) && (from_x - to_x).abs() < 3_000_000 {
        legs.push(at(from_x - FRAME_ROUND, from_z));
        legs.push(at(from_x - FRAME_ROUND, to_z));
    }
    legs.extend([at(to_x, to_z), to]);
    legs
}

/// A front's walk to `front` that leads its crew, its back to stand at `back` (moving-group rule 3): the walk names the
/// crew's heading where it goes (parameter 3, from its back toward its front), so the world keeps the back its span
/// behind the front all the way, whenever the two would have sent their own walks. Two walks sent one after the other
/// let a crew walking in file stretch by as far as the first walks before the second starts.
fn heading_walk(front: Vec3, back: Vec3) -> BTreeMap<u64, Value> {
    BTreeMap::from([
        (1, Value::Array(vec![int(front.x), int(0), int(front.z)])),
        (
            3,
            Value::Array(vec![int(front.x - back.x), int(front.z - back.z)]),
        ),
    ])
}

/// A walk's end as Soul `soul`'s gateway answered it (`got`): its receipt, or, when the answer is the gateway's own
/// `act.timed-out` (its wall clock: 10 s with no word from a world slowed by a busy machine, FOR-FABLE 24), the walk's
/// end as the world writes it ([`walk_end`]): done as a receipt is (at its point, as near as the crowd allows, or at a
/// point moved off a passage), never a distance of the test's own, so a walk held off its point by a body standing
/// there passes as its receipt would. Any other answer or end fails.
fn walked(w: &Seeded, soul: Id, got: &Got, _at: Vec3, what: &str) {
    if got.kind == 1 {
        return;
    }
    assert!(
        got.kind == 2 && got.reason == "act.timed-out",
        "{what}: {got:?}"
    );
    println!("{what}: the gateway timed the walk out; waiting on the world: {got:?}");
    let body = body_of(w, soul);
    let t0 = Instant::now();
    loop {
        if let Some(how) = walk_end(w, body) {
            println!("{what}: the world ended the walk {how}");
            assert!(
                ["done", answers::DONE_SHORT, answers::GOAL_MOVED].contains(&how.as_str()),
                "{what}: the world ended the walk {how}"
            );
            return;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(90),
            "{what}: the world has not ended the walk"
        );
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// How the world ended body `body`'s last walk (`souls:move-ended` after its last `souls:move-started`, field 2), once
/// it has.
fn walk_end(w: &Seeded, body: Id) -> Option<String> {
    let moves: Vec<(bool, Option<String>)> = logged(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.fields.get(&1) == Some(&body.to_value()))
        .filter_map(|ev| match ev.name.as_str() {
            answers::MOVE_STARTED => Some((true, None)),
            answers::MOVE_ENDED => Some((
                false,
                match ev.fields.get(&2) {
                    Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
                    _ => Some(String::new()),
                },
            )),
            _ => None,
        })
        .collect();
    let last = moves.iter().rposition(|(started, _)| *started)?;
    moves[last + 1..].iter().find_map(|(_, how)| how.clone())
}

/// Waits until Soul `soul`, kept in its place by the world as its crew's front walks ([`heading_walk`]), stands within
/// 0.4 m of `at` (the world keeps a place within 0.3 m; its own walk then closes the rest): while it gets nearer, up
/// to 90 s; it fails once it has stood still for 10 s further off.
fn settled(w: &Seeded, soul: Id, at: Vec3, what: &str) {
    let mut elapsed = Duration::ZERO;
    let (mut best, mut nearer) = (i64::MAX, elapsed);
    loop {
        let here = stand_now(w, soul, soul).map(|p| p.0);
        let off = here.map_or(i64::MAX, |p| {
            (i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2)).isqrt() as i64
        });
        if off <= 400_000 {
            return;
        }
        if off.saturating_add(10_000) < best {
            (best, nearer) = (off, elapsed);
        }
        assert!(
            elapsed - nearer < Duration::from_secs(10) && elapsed < Duration::from_secs(90),
            "{what}: the one behind stands {off} µm from its place {at:?}, at {here:?}"
        );
        pass(w, Duration::from_millis(200));
        elapsed += Duration::from_millis(200);
    }
}

/// #5373: waits until Soul `soul`, walked in its place by the world, stands still: its place read twice 0.3 s apart
/// within 10 mm, for at most 10 s. A carrier no longer closes on its place by a walk of its own.
fn still(w: &Seeded, soul: Id) {
    let mut elapsed = Duration::ZERO;
    let mut last = None;
    loop {
        let here = stand_now(w, soul, soul).map(|p| p.0);
        if let (Some(a), Some(b)) = (here, last)
            && apart_mm(a, b) <= 10
        {
            return;
        }
        if elapsed > Duration::from_secs(10) {
            return;
        }
        last = here;
        pass(w, Duration::from_millis(300));
        elapsed += Duration::from_millis(300);
    }
}

/// Where `bodies` stand once the world has brought them all to rest (#6994): every one's place read twice 0.3 s apart
/// and exactly the same, as [`crew_settled`] reads a crew's node; at most 30 s.
fn bodies_settled(w: &Seeded, bodies: &[Id], what: &str) -> Vec<Vec3> {
    let mut elapsed = Duration::ZERO;
    let read = || bodies.iter().map(|b| body_at(w, *b)).collect::<Vec<_>>();
    let mut last = read();
    loop {
        pass(w, Duration::from_millis(300));
        elapsed += Duration::from_millis(300);
        let here = read();
        if here == last {
            return here;
        }
        assert!(
            elapsed < Duration::from_secs(30),
            "{what}: the bodies never came to rest: {last:?} then {here:?}"
        );
        last = here;
    }
}

/// Where crew `crew`'s node is once it has settled after its carriers' walks: read twice 0.3 s apart and exactly the
/// same (each walk's receipt comes when its carrier arrives, and the world still brings the crew to rest between them
/// for a few ticks after). Exact, so a move it waits out is never mistaken for none; at most 30 s.
fn crew_settled(w: &Seeded, crew: Id) -> (Option<Id>, Option<u64>, Vec3) {
    let mut elapsed = Duration::ZERO;
    let mut last = where_is(w, crew);
    loop {
        pass(w, Duration::from_millis(300));
        elapsed += Duration::from_millis(300);
        let here = where_is(w, crew);
        if here == last {
            return here;
        }
        assert!(
            elapsed < Duration::from_secs(30),
            "the crew {crew:?} never settled: {last:?} then {here:?}"
        );
        last = here;
    }
}

/// Where Souls `a` and `b` stand now, when they carry a part between them: a crew's node on the open ground with a
/// part riding it, within 0.5 m of their middle. None for a pair that carries nothing (its front's walk leads nobody).
fn crew_now(w: &Seeded, a: Id, b: Id) -> Option<(Vec3, Vec3)> {
    let (p, q) = stand_now(w, a, b)?;
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let g = t.handle(w.ground)?;
    let carried = t.children(g)?.iter().any(|h| {
        let Some(n) = t.node(*h) else { return false };
        let riding = t.children(*h).is_some_and(|c| !c.is_empty());
        let near = n.place().is_some_and(|at| {
            let (dx, dz) = (
                at.position.x - (p.x + q.x) / 2,
                at.position.z - (p.z + q.z) / 2,
            );
            dx.abs() < 500_000 && dz.abs() < 500_000
        });
        n.kind().as_str().starts_with("mars:carry_activity@") && riding && near
    });
    carried.then_some((p, q))
}

/// Where Souls `a` and `b` stand now; none while either has no body yet (its first walk gives it one).
fn stand_now(w: &Seeded, a: Id, b: Id) -> Option<(Vec3, Vec3)> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let body = |soul: Id| {
        t.links_at(soul)
            .iter()
            .filter(|e| t.ty(e).as_str() == "souls:body-of")
            .find_map(|e| Some(t.link(e.link)?.1[0]))
    };
    let (a, b) = (body(a)?, body(b)?);
    let mut at = BTreeMap::new();
    for p in logged_all(w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                at.insert(id, pose.position);
            }
        }
    }
    Some((*at.get(&a)?, *at.get(&b)?))
}

/// Rack frame `frame`'s two carriers where it is now: beside its edges when it stands ([`frame_ends`]); when it lies (a
/// lone holder laid it flat), off its two ends along its length, at the places its entry gives
/// (`sim::activity::carry::Load::places`, E202: 1.559 m either way from its middle, 0.34 m beyond each end),
/// the top end's first, where a take holds it by its middle.
fn frame_ends_of(w: &Seeded, frame: Id) -> (Vec3, Vec3) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = sim::ground::scene::xform_to(t, t.handle(frame).unwrap(), t.handle(w.ground).unwrap())
        .unwrap();
    let up = x.rot.rotate(Vec3::new(0, 1_219_000, 0)).unwrap();
    if up.y.abs() >= 600_000 {
        return frame_ends(x.pos);
    }
    let entry = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/construction/rack_upright.json");
    let load = sim::activity::carry::Load::of(
        &json::parse(&std::fs::read_to_string(entry).unwrap()).unwrap(),
    )
    .unwrap();
    let [foot, top] = load.places();
    let far = ((up.x as f64).hypot(up.z as f64)).max(1.0);
    let out = |v: i64, by: i64| (v as f64 * by as f64 / far) as i64;
    let mid = v3(x.pos.x + up.x, 0, x.pos.z + up.z);
    (
        v3(mid.x + out(up.x, top), 0, mid.z + out(up.z, top)),
        v3(mid.x + out(up.x, foot), 0, mid.z + out(up.z, foot)),
    )
}

/// A standing frame's carriers, the first east of it: beside its edges, along its own x ([`FRAME_FROM`]).
fn frame_ends(at: Vec3) -> (Vec3, Vec3) {
    (
        v3(at.x + FRAME_FROM, 0, at.z),
        v3(at.x - FRAME_FROM, 0, at.z),
    )
}

/// How far past a bay's end, and how far either side of its middle, a beam's crew walks round it to its far mouth, µm.
const BEAM_ROUND: (i64, i64) = (5_500_000, 3_500_000);

/// The places a beam's middle goes through, carried from `from` to `to`: straight there, unless `to` is a bay's slot
/// whose mouth is on the bay's far side from `from` (its right slot for a crew west of it), or `from` is such a slot:
/// then round the bay's south end, never through the bay between its frames' columns.
fn beam_way(from: Vec3, to: Vec3) -> Vec<Vec3> {
    let side = |at: Vec3| match at.x.rem_euclid(1_000_000) {
        o if o == 1_000_000 - BEAM_LINE => Some((-1, at.x + BEAM_LINE)),
        o if o == BEAM_LINE => Some((1, at.x - BEAM_LINE)),
        _ => None,
    };
    let round = |bay: i64, z: i64| {
        [
            v3(bay - BEAM_ROUND.1, 0, z - BEAM_ROUND.0),
            v3(bay + BEAM_ROUND.1, 0, z - BEAM_ROUND.0),
        ]
    };
    match (side(from), side(to)) {
        (_, Some((s, bay))) if (from.x - bay).signum() != s => {
            let [w, e] = round(bay, to.z);
            if s > 0 {
                vec![w, e, to]
            } else {
                vec![e, w, to]
            }
        }
        (Some((s, bay)), _) if (to.x - bay).signum() != s => {
            let [w, e] = round(bay, from.z);
            if s > 0 {
                vec![e, w, to]
            } else {
                vec![w, e, to]
            }
        }
        _ => vec![to],
    }
}

/// A beam's carriers, its length along z, the first at its +z end: [`BEAM_END`] from its middle, in line with it; for
/// a beam slot of a rack bay, at the bay's mouth on the slot's side ([`BEAM_MOUTH`] off its line). The test worlds'
/// bays stand at whole metres, so a point [`BEAM_LINE`] west or east of a whole metre is a bay's left or right slot's
/// (no beam lies or is laid on such a line otherwise).
fn beam_ends(at: Vec3) -> (Vec3, Vec3) {
    let off = at.x.rem_euclid(1_000_000);
    let x = if off == 1_000_000 - BEAM_LINE {
        at.x - BEAM_MOUTH
    } else if off == BEAM_LINE {
        at.x + BEAM_MOUTH
    } else {
        at.x
    };
    (v3(x, 0, at.z + BEAM_END), v3(x, 0, at.z - BEAM_END))
}

async fn walk_two(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    (pa, pb): (Vec3, Vec3),
    what: &str,
) {
    let legs = frame_legs(crew_now(s.w, a.soul, b.soul), (pa, pb));
    let led = legs.len() > 1;
    for (pa, pb) in legs {
        // A frame's crew is led by its front ([`heading_walk`]): the world keeps the other in its place, and its own
        // walk then closes on it.
        if led {
            let x = a.act("eden:walk", s.g, heading_walk(pa, pb)).await;
            assert_eq!(x.kind, 1, "{what}: {x:?}");
            settled(s.w, b.soul, pb, what);
            let y = b.act("eden:walk", s.g, to_point(pb)).await;
            assert_eq!(y.kind, 1, "{what}: {y:?}");
            continue;
        }
        a.send("eden:walk", s.g, to_point(pa)).await;
        b.send("eden:walk", s.g, to_point(pb)).await;
        let (x, y) = (a.end().await, b.end().await);
        assert_eq!(
            (x.kind, y.kind),
            (1, 1),
            "{what}: sent to {pa:?} and {pb:?}, at {:?} and {:?}: {x:?} {y:?}",
            body_at(s.w, body_of(s.w, a.soul)),
            body_at(s.w, body_of(s.w, b.soul))
        );
    }
}

/// A walk's parameters: to `at` on the ground.
fn to_point(at: Vec3) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, Value::Array(vec![int(at.x), int(0), int(at.z)]))])
}

/// A crew on `place` (the ground, or a part it then holds): `a` offers in front, `b` accepts.
async fn crew_of(s: &Site<'_>, a: &mut GwSoul, b: &mut GwSoul, place: Id) -> Id {
    let body = body_of(s.w, b.soul);
    let got = a
        .act(
            "activity:offer",
            place,
            BTreeMap::from([
                (1, s.crew.clone()),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        )
        .await;
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let c = created_by(s.w, &got.entries, "mars:carry_activity@");
    let got = b.act("activity:accept", c, BTreeMap::new()).await;
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    c
}

async fn leave_crew(a: &mut GwSoul, c: Id, what: &str) {
    let got = a.act("activity:leave", c, BTreeMap::new()).await;
    assert_eq!(got.kind, 1, "{what}: {got:?}");
}

fn part_of(p: Id) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, p.to_value())])
}

fn into_slot(node: Id, k: u64) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, node.to_value()), (2, Value::Uint(k))])
}

/// `part:put` by `a` for crew `c`, asked again while it is refused at its commit because a walker moved while the
/// walkers' maps were prepared (`edit.body-stale`: the part comes back to its crew, which may put again) or while it
/// is still on its way back (`part.setting-in`). Six Souls walk at once here, so a commit can meet a moving body.
async fn put_part(a: &mut GwSoul, c: Id, to: BTreeMap<u64, Value>) -> Got {
    for _ in 0..10 {
        let got = a.act("part:put", c, to.clone()).await;
        if !(got.kind == 2
            && matches!(
                got.reason.as_str(),
                "edit.body-stale" | "edit.stale" | "part.setting-in"
            ))
        {
            return got;
        }
        println!("asked again after {}", got.reason);
        // #7580: a second of world time, on the test clock when the world is served on one.
        match &a.clock {
            Some(c) => c.lock().unwrap().run(1_000_000 / TICK_US),
            None => tokio::time::sleep(Duration::from_secs(1)).await,
        }
    }
    panic!("a put refused ten times while walkers moved");
}

/// Where a part's carriers stand for it: [`frame_ends`] or [`beam_ends`].
type Ends = fn(Vec3) -> (Vec3, Vec3);

/// Pair `a`, `b` takes `part` on a new crew (its carriers at `ends` of it) and carries it along `via` (the part's
/// middle at each): the crew, the part riding it.
#[allow(clippy::too_many_arguments)]
async fn take_along(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    part: Id,
    ends: Ends,
    via: &[Vec3],
    what: &str,
) -> Id {
    walk_two(s, a, b, ends(where_is(s.w, part).2), what).await;
    let c = crew_of(s, a, b, s.g).await;
    let got = a.act("part:take", c, part_of(part)).await;
    assert_eq!(got.kind, 1, "{what}: taken: {got:?}");
    for at in via {
        walk_two(s, a, b, ends(*at), what).await;
    }
    c
}

/// As [`take_along`], then the part put by `to`: the crew (holding it if it stands in a bay).
#[allow(clippy::too_many_arguments)]
async fn carry_in(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    part: Id,
    ends: Ends,
    via: &[Vec3],
    to: BTreeMap<u64, Value>,
    what: &str,
) -> Id {
    let c = take_along(s, a, b, part, ends, via, what).await;
    let got = put_part(a, c, to).await;
    println!("{what}: {got:?}");
    assert_eq!(got.kind, 1, "{what}");
    c
}

/// A beam into slot `k` of `bay` (at `at`) by its own crew of `a`, `b`, who then go: it bears on its joints to the
/// bay's frames.
#[allow(clippy::too_many_arguments)]
async fn beam_in(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    beam: Id,
    bay: Id,
    k: u64,
    at: Vec3,
    what: &str,
) {
    let via = beam_way(where_is(s.w, beam).2, at);
    let c = carry_in(s, a, b, beam, beam_ends, &via, into_slot(bay, k), what).await;
    leave_crew(a, c, what).await;
    leave_crew(b, c, what).await;
}

/// A beam out of its bay's slot at `at` by a new crew of `a`, `b`, laid where it lay in its yard (`home`); they go.
#[allow(clippy::too_many_arguments)]
async fn beam_out(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    beam: Id,
    at: Vec3,
    home: Vec3,
    what: &str,
) {
    walk_two(s, a, b, beam_ends(at), what).await;
    let c = crew_of(s, a, b, s.g).await;
    let got = a.act("part:unseat", c, part_of(beam)).await;
    println!("{what}: {got:?}");
    assert_eq!(got.kind, 1, "{what}: out");
    for to in beam_way(at, home) {
        walk_two(s, a, b, beam_ends(to), what).await;
    }
    let on_ground = BTreeMap::from([
        (1, s.g.to_value()),
        (3, Value::Array(vec![int(home.x), int(home.y), int(home.z)])),
    ]);
    let got = put_part(a, c, on_ground).await;
    assert_eq!(got.kind, 1, "{what}: laid in the yard: {got:?}");
    leave_crew(a, c, what).await;
    leave_crew(b, c, what).await;
}

/// Crew `c` of `a`, `b` takes frame `f` out of its bay, carries it along `via` and stands it in slot `k` of `stand`
/// (at `home`); they go.
#[allow(clippy::too_many_arguments)]
async fn frame_home(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    c: Id,
    f: Id,
    (stand, k, home): (Id, u64, Vec3),
    what: &str,
) {
    let got = a.act("part:unseat", c, part_of(f)).await;
    println!("{what}: {got:?}");
    assert_eq!(got.kind, 1, "{what}: out");
    // #5373, #5441: bound while loaded, its holders cannot step from its posts to its edges with it in their hands, and
    // led home at its posts' span the one behind is held on the stand (`souls:crew-held-up`; before, it was pressed on
    // it and the walk ended). As a3's crews do, they set it down, walk to its edges and take it up again.
    let got = a.act("carry:set-down", c, BTreeMap::new()).await;
    assert_eq!(
        got.kind, 1,
        "{what}: set down to hold it by its edges: {got:?}"
    );
    walk_two(s, a, b, frame_ends_of(s.w, f), what).await;
    let got = a.act("part:take", c, part_of(f)).await;
    assert_eq!(got.kind, 1, "{what}: taken up by its edges: {got:?}");
    // Past another bay on its way home the crew goes round beyond the bays' ends on its own side, its line kept: the one
    // behind keeps its place straight from its leader, so led past a bay it was held on the bay's boxes (the middle
    // bay's frames: `souls:carriers-apart` before #5441).
    let (p, q) = crew_now(s.w, a.soul, b.soul).expect("the crew holds its frame");
    let from_x = (p.x + q.x) / 2;
    let between = |x: i64| (x - from_x).abs() > 2 * M && (x - from_x) * (home.x - x) > 0;
    if SITE_BAYS_X.iter().any(|x| between(*x)) {
        let out = if p.z + q.z < 2 * YARD_MID_Z {
            -BAYS_ROUND
        } else {
            BAYS_ROUND
        };
        for x in [from_x, home.x] {
            let (fa, fb) = (
                v3(x + p.x - from_x, 0, YARD_MID_Z + out),
                v3(x + q.x - from_x, 0, YARD_MID_Z + out),
            );
            let got = a.act("eden:walk", s.g, heading_walk(fa, fb)).await;
            println!("{what}: round the bays to {fa:?}: {got:?}");
            assert_eq!(got.kind, 1, "{what}: round the bays: {got:?}");
            still(s.w, b.soul);
        }
    }
    walk_two(s, a, b, frame_ends(home), what).await;
    let got = put_part(a, c, into_slot(stand, k)).await;
    assert_eq!(got.kind, 1, "{what}: on its stand: {got:?}");
    leave_crew(a, c, what).await;
    leave_crew(b, c, what).await;
}

/// A hold crew of `a`, `b` on frame `f`, standing in its bay at `at` on its joints: from behind its posts, outside
/// the bay (`out` -1 for `upright_a`, +1 for `upright_b`; 571.5 mm either side of its middle, 0.35 m off its 38 mm
/// face); the bay's seated parts keep a walker off its edges' places. Holding it, the world walks them beside its ends.
#[allow(clippy::too_many_arguments)]
async fn hold_two(
    s: &Site<'_>,
    a: &mut GwSoul,
    b: &mut GwSoul,
    f: Id,
    at: Vec3,
    out: i64,
    what: &str,
) -> Id {
    let behind = (
        v3(at.x + 571_500, 0, at.z + out * 388_000),
        v3(at.x - 571_500, 0, at.z + out * 388_000),
    );
    walk_two(s, a, b, behind, what).await;
    let hold = crew_of(s, a, b, f).await;
    println!("{what}");
    hold
}

/// Both of crew `c` (`a`, then `b`) let go of the frame it holds, braced by its bay's beams.
async fn let_go(a: &mut GwSoul, b: &mut GwSoul, c: Id, what: &str) {
    leave_crew(a, c, what).await;
    leave_crew(b, c, what).await;
}

/// The `name` bay stands on its joints: its two frames and two beams in it, nobody holding them.
fn stands(w: &Seeded, bay: Id, name: &str) {
    let (parts_in, held) = bay_holds(w, bay);
    println!("the {name} bay stands: {parts_in} parts in it, {held} crews holding them");
    assert_eq!(
        (parts_in, held),
        (4, 0),
        "the {name} bay stands on its joints, nobody holding it"
    );
}

/// How many parts are in `bay`, and how many crews hold them, as the served world has it.
fn bay_holds(w: &Seeded, bay: Id) -> (usize, usize) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let kids: Vec<_> = t.children(t.handle(bay).unwrap()).unwrap().to_vec();
    let held = kids
        .iter()
        .map(|h| t.children(*h).unwrap_or(&[]).len())
        .sum();
    (kids.len(), held)
}

/// 0.135 A4, under the two-holder rule (N9, as N4 item 5 did A3): six Souls build three rack bays side by side from
/// two yards and take them down again, each step its own intent on its own gateway connection, in a served world
/// ([`three_bays_world`]). Each bay is its own two frames and two low beams.
///
/// A 12 ft frame's hold crew is two until beams brace it (B18: a frame stands on beams on both its columns, or held),
/// so a bay at its beams needs a crew of two on each frame and a pair for the beams: all six. Each crew of two that
/// carries a frame in stays to hold it; the bays go up one after another:
///
/// - **The middle bay:** team 1 (Souls 1, 2) carries a frame from the west yard into its `upright_a` and holds it,
///   while team 2 (Souls 4, 5) carries one from the east yard. Team 2 asks for `upright_a` too: refused
///   `slot.occupied`, and nothing moves. It brings its frame round to `upright_b`, where Soul 3 stands: refused
///   `site.occupied`, nothing moves. Soul 3 steps out; team 2's frame goes in and team 2 holds it. Souls 3 and 6 seat
///   the two beams; then both crews let go.
/// - **The east bay** (all from the east yard): team 2 and Souls 3 and 6 a frame each, team 1 the beams. Then **the
///   west bay** (all from the west yard): team 1 and Souls 3 and 6 a frame each, team 2 the beams.
/// - Every bay stands on its joints with nobody holding it.
/// - **Take down**, in reverse: the west bay, then the east, then the middle; in each, two hold each frame again from
///   behind its posts while the third pair takes the beams out and lays each where it lay, and then each hold crew
///   takes its frame home to its stand. Every part goes back where it lay in its yard, under its id; every node of the
///   world as built is still there; the checks read the world as its log replays from the start. A frame carried
///   home past another bay goes round beyond the bays' ends (#5441).
#[tokio::test(flavor = "multi_thread")]
#[ignore = "rack: reported, not blocking; the rack lane brings it back"]
async fn a4_two_teams_build_three_bays_and_take_them_down() {
    let d = scratch("a4bays");
    let (facts, slots) = three_bays_world(&d);
    let w = seed_entries(&d, &facts, 6, (59, -34), Some(&d.join("entries")));
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let n = |k: &str| im.nodes[k];
    let (bw, bm, be) = (n("site-bay-w"), n("site-bay"), n("site-bay-e"));
    let (stand, stand_w2, stand_e, stand_e2) = (
        n("yard-stand"),
        n("yard-stand-w2"),
        n("yard-stand-e"),
        n("yard-stand-e2"),
    );
    // Frames: the middle bay's A from the west stand, its B from the east stand; the west bay's from the west yard,
    // the east bay's from the east yard. Beams 1, 2 to the middle bay, 3, 4 to the west, 5, 6 to the east.
    let (ma, wa, wb) = (n("yard-frame-1"), n("yard-frame-2"), n("yard-frame-w"));
    let (mb, ea, eb) = (n("yard-frame-e1"), n("yard-frame-e2"), n("yard-frame-e3"));
    let beam: Vec<Id> = (1..=6).map(|k| n(&format!("yard-beam-{k}"))).collect();
    let parts = [
        ma, mb, wa, wb, ea, eb, beam[0], beam[1], beam[2], beam[3], beam[4], beam[5],
    ];
    let g = w.ground;
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut souls = Vec::new();
    for (k, t) in tokens.iter().enumerate() {
        souls.push(GwSoul::new(&url, t, &w, w.souls[k]).await);
    }
    let s = Site {
        w: &w,
        g,
        crew: pinned_activity(&w, "mars:carry_activity"),
    };
    // As built: every node, where each part rests, and the slots' places (the bays and stands never move).
    let built: std::collections::BTreeSet<Id> = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let mut out = std::collections::BTreeSet::new();
        let mut stack = vec![t.handle(w.root).unwrap()];
        while let Some(h) = stack.pop() {
            out.insert(t.node(h).unwrap().id());
            stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        }
        out
    };
    let start: Vec<_> = parts.iter().map(|p| where_is(&w, *p)).collect();
    let home = |k: usize| start[k].2;
    let (ua, ub, ll, lr) = (
        slots["upright_a"],
        slots["upright_b"],
        slots["beam_low_l"],
        slots["beam_low_r"],
    );
    let places = |bay: Id| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let p = sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap();
        let at = |k: u64| p.iter().find(|(n, _)| *n == k).unwrap().1;
        (at(ua), at(ub), at(ll), at(lr))
    };
    let (w_a, w_b, w_l, w_r) = places(bw);
    let (m_a, m_b, m_l, m_r) = places(bm);
    let (e_a, e_b, e_l, e_r) = places(be);
    let refused = |got: &Got, name: &str, what: &str| {
        println!("{what}: {got:?}");
        assert_eq!((got.kind, got.reason.as_str()), (2, name), "{what}");
    };
    let [s1, s2, s3, s4, s5, s6] = &mut souls[..] else {
        unreachable!()
    };

    // Build. The middle bay: team 1 (Souls 1, 2) carries frame A into `upright_a` and stays to hold it, while team 2
    // (Souls 4, 5) carries its frame from the east yard to wait 3 m south of it; then it steps up to 0.4 m short of
    // the slot, from where each of its carriers still reaches its hold where the frame would go (#5067).
    let wait_a = v3(m_a.x, 0, m_a.z - 400_000);
    let far_a = v3(m_a.x, 0, m_a.z - 3_000_000);
    let (to_ma, to_wait) = ([m_a], [far_a]);
    let (crew_ma, crew_mb) = tokio::join!(
        carry_in(
            &s,
            s1,
            s2,
            ma,
            frame_ends,
            &to_ma,
            into_slot(bm, ua),
            "team 1 seats frame A in the middle bay and holds it"
        ),
        async {
            // Team 2 comes to its stand's east carrier place from the east: walked to straight from the west yard's
            // side, it stopped 0.7 m short of it (from the south) or was not answered in 30 s (from the north).
            for at in [
                (
                    v3(90_000_000, 0, -20_000_000),
                    v3(86_000_000, 0, -20_000_000),
                ),
                (
                    v3(90_000_000, 0, -24_150_000),
                    v3(86_000_000, 0, -22_000_000),
                ),
            ] {
                walk_two(&s, s4, s5, at, "team 2 to the east stand").await;
            }
            take_along(
                &s,
                s4,
                s5,
                mb,
                frame_ends,
                &to_wait,
                "team 2 brings frame B to the middle bay",
            )
            .await
        },
    );
    walk_two(&s, s4, s5, frame_ends(wait_a), "team 2 up to upright_a").await;
    let was = crew_settled(&w, crew_mb);
    let got = s4.act("part:put", crew_mb, into_slot(bm, ua)).await;
    refused(
        &got,
        "slot.occupied",
        "team 2 puts its frame in upright_a, where team 1's frame stands",
    );
    assert_eq!(
        where_is(&w, ma).0,
        Some(bm),
        "frame A still in the middle bay"
    );
    assert_eq!(
        where_is(&w, mb).0,
        Some(crew_mb),
        "team 2's frame still rides its crew"
    );
    assert_eq!(where_is(&w, crew_mb), was, "and nothing moved");
    // Team 2 brings its frame round the bay ([`frame_legs`]) to `upright_b`, while Soul 3 stands where frame B's west
    // column would be.
    let column = v3(m_b.x - 572_000, 0, m_b.z);
    let ((), got) = tokio::join!(
        walk_two(&s, s4, s5, frame_ends(m_b), "team 2 round frame A"),
        s3.act("eden:walk", g, to_point(column)),
    );
    assert_eq!(got.kind, 1, "Soul 3 to upright_b: {got:?}");
    let was = crew_settled(&w, crew_mb);
    let got = s4.act("part:put", crew_mb, into_slot(bm, ub)).await;
    refused(
        &got,
        "site.occupied",
        "team 2 puts its frame in upright_b, where Soul 3 stands",
    );
    assert_eq!(
        where_is(&w, mb).0,
        Some(crew_mb),
        "team 2's frame still rides its crew"
    );
    assert_eq!(where_is(&w, crew_mb), was, "and nothing moved");
    // Soul 3 steps out of the bay to the west; team 2's frame goes in, and team 2 stays to hold it.
    let got = s3
        .act(
            "eden:walk",
            g,
            to_point(v3(m_b.x - 3_000_000, 0, m_b.z + 2_000_000)),
        )
        .await;
    assert_eq!(got.kind, 1, "Soul 3 steps out: {got:?}");
    let got = put_part(s4, crew_mb, into_slot(bm, ub)).await;
    println!("team 2 seats frame B in the middle bay, Soul 3 gone: {got:?}");
    assert_eq!(got.kind, 1, "frame B seated, team 2 holding it");
    // The beams by Souls 3 and 6, each joined to both frames; then the holders let go.
    beam_in(
        &s,
        s3,
        s6,
        beam[0],
        bm,
        ll,
        m_l,
        "Souls 3 and 6 seat beam 1 in the middle bay",
    )
    .await;
    beam_in(
        &s,
        s3,
        s6,
        beam[1],
        bm,
        lr,
        m_r,
        "Souls 3 and 6 seat beam 2 in the middle bay",
    )
    .await;
    let_go(s1, s2, crew_ma, "team 1 lets go of frame A").await;
    let_go(s4, s5, crew_mb, "team 2 lets go of frame B").await;
    stands(&w, bm, "middle");

    // The east bay: team 2 its frame A, Souls 3 and 6 its frame B (each crew of two holding its frame), team 1 its
    // beams, all from the east yard.
    let crew_ea = carry_in(
        &s,
        s4,
        s5,
        ea,
        frame_ends,
        &[e_a],
        into_slot(be, ua),
        "team 2 seats frame A in the east bay and holds it",
    )
    .await;
    let crew_eb = carry_in(
        &s,
        s3,
        s6,
        eb,
        frame_ends,
        &[v3(e_b.x + 3_000_000, 0, e_b.z), e_b],
        into_slot(be, ub),
        "Souls 3 and 6 seat frame B in the east bay and hold it",
    )
    .await;
    beam_in(
        &s,
        s1,
        s2,
        beam[4],
        be,
        lr,
        e_r,
        "team 1 seats beam 5 in the east bay",
    )
    .await;
    beam_in(
        &s,
        s1,
        s2,
        beam[5],
        be,
        ll,
        e_l,
        "team 1 seats beam 6 in the east bay",
    )
    .await;
    let_go(s4, s5, crew_ea, "team 2 lets go of east frame A").await;
    let_go(s3, s6, crew_eb, "Souls 3 and 6 let go of east frame B").await;
    stands(&w, be, "east");

    // The west bay: team 1 its frame A, Souls 3 and 6 its frame B, team 2 its beams, all from the west yard.
    let crew_wa = carry_in(
        &s,
        s1,
        s2,
        wa,
        frame_ends,
        &[w_a],
        into_slot(bw, ua),
        "team 1 seats frame A in the west bay and holds it",
    )
    .await;
    // Frame B from the west yard's second stand is first carried 3 m east of it ([`frame_legs`]: out of the stand's
    // line, along it, and back in): led straight at the bay from where its crew steps out (#6022's routes take the
    // straight line), the back, still beside the stand, was pressed onto the stand's corner and the crew held up
    // (`souls:crew-held-up`, 0.5 m off its place).
    let past_w2 = v3(home(3).x + 3_000_000, 0, home(3).z);
    let crew_wb = carry_in(
        &s,
        s3,
        s6,
        wb,
        frame_ends,
        &[past_w2, v3(w_b.x - 3_000_000, 0, w_b.z), w_b],
        into_slot(bw, ub),
        "Souls 3 and 6 seat frame B in the west bay and hold it",
    )
    .await;
    beam_in(
        &s,
        s4,
        s5,
        beam[2],
        bw,
        ll,
        w_l,
        "team 2 seats beam 3 in the west bay",
    )
    .await;
    beam_in(
        &s,
        s4,
        s5,
        beam[3],
        bw,
        lr,
        w_r,
        "team 2 seats beam 4 in the west bay",
    )
    .await;
    let_go(s1, s2, crew_wa, "team 1 lets go of west frame A").await;
    let_go(s3, s6, crew_wb, "Souls 3 and 6 let go of west frame B").await;
    for (bay, name) in [(bw, "west"), (bm, "middle"), (be, "east")] {
        stands(&w, bay, name);
    }

    // Take down, in reverse. The west bay: team 1 holds its frame A and Souls 3 and 6 its frame B again, from behind
    // their posts; team 2 takes its beams out and lays each where it lay; then each hold crew takes its frame home.
    let hold_wa = hold_two(&s, s1, s2, wa, w_a, -1, "team 1 holds west frame A again").await;
    let hold_wb = hold_two(
        &s,
        s3,
        s6,
        wb,
        w_b,
        1,
        "Souls 3 and 6 hold west frame B again",
    )
    .await;
    beam_out(
        &s,
        s4,
        s5,
        beam[3],
        w_r,
        home(9),
        "team 2 takes beam 4 out of the west bay",
    )
    .await;
    beam_out(
        &s,
        s4,
        s5,
        beam[2],
        w_l,
        home(8),
        "team 2 takes beam 3 out of the west bay",
    )
    .await;
    frame_home(
        &s,
        s3,
        s6,
        hold_wb,
        wb,
        (stand_w2, 1, home(3)),
        "Souls 3 and 6 take west frame B home",
    )
    .await;
    frame_home(
        &s,
        s1,
        s2,
        hold_wa,
        wa,
        (stand, 2, home(2)),
        "team 1 takes west frame A home",
    )
    .await;
    // The east bay: team 2 holds its frame A, Souls 3 and 6 its frame B; team 1 takes its beams out.
    let hold_ea = hold_two(&s, s4, s5, ea, e_a, -1, "team 2 holds east frame A again").await;
    let hold_eb = hold_two(
        &s,
        s3,
        s6,
        eb,
        e_b,
        1,
        "Souls 3 and 6 hold east frame B again",
    )
    .await;
    beam_out(
        &s,
        s1,
        s2,
        beam[5],
        e_l,
        home(11),
        "team 1 takes beam 6 out of the east bay",
    )
    .await;
    beam_out(
        &s,
        s1,
        s2,
        beam[4],
        e_r,
        home(10),
        "team 1 takes beam 5 out of the east bay",
    )
    .await;
    frame_home(
        &s,
        s3,
        s6,
        hold_eb,
        eb,
        (stand_e2, 1, home(5)),
        "Souls 3 and 6 take east frame B home",
    )
    .await;
    frame_home(
        &s,
        s4,
        s5,
        hold_ea,
        ea,
        (stand_e, 2, home(4)),
        "team 2 takes east frame A home",
    )
    .await;
    // The middle bay: team 1 holds its frame A and team 2 its frame B; Souls 3 and 6 take its beams out; then each
    // team takes its frame home, round the bays it passes ([`frame_home`], #5441).
    {
        let hold_ma = hold_two(&s, s1, s2, ma, m_a, -1, "team 1 holds frame A again").await;
        let hold_mb = hold_two(&s, s4, s5, mb, m_b, 1, "team 2 holds frame B again").await;
        beam_out(
            &s,
            s3,
            s6,
            beam[1],
            m_r,
            home(7),
            "Souls 3 and 6 take beam 2 out of the middle bay",
        )
        .await;
        beam_out(
            &s,
            s3,
            s6,
            beam[0],
            m_l,
            home(6),
            "Souls 3 and 6 take beam 1 out of the middle bay",
        )
        .await;
        frame_home(
            &s,
            s1,
            s2,
            hold_ma,
            ma,
            (stand, 1, home(0)),
            "team 1 takes frame A home",
        )
        .await;
        frame_home(
            &s,
            s4,
            s5,
            hold_mb,
            mb,
            (stand_e, 1, home(1)),
            "team 2 takes frame B home",
        )
        .await;
    }

    // Every part where it started, under its id; every node of the world as built still there; the log replays.
    for (p, was) in parts.iter().zip(&start) {
        let now = where_is(&w, *p);
        println!(
            "part {}: was in {:?} slot {:?} at ({}, {}) mm, now in {:?} slot {:?} at ({}, {}) mm",
            p.counter(),
            was.0.map(|i| i.counter()),
            was.1,
            was.2.x / 1000,
            was.2.z / 1000,
            now.0.map(|i| i.counter()),
            now.1,
            now.2.x / 1000,
            now.2.z / 1000
        );
        assert_eq!((now.0, now.1), (was.0, was.1), "back where it started");
        let off =
            (i128::from(now.2.x - was.2.x).pow(2) + i128::from(now.2.z - was.2.z).pow(2)).isqrt();
        assert!(off < 5_000, "within 5 mm of where it lay: {off} µm");
    }
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let missing: Vec<Id> = built
        .iter()
        .filter(|id| t.handle(**id).is_none())
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "every node as built is still there: {missing:?}"
    );
    println!(
        "{} nodes as built, all still there; the log replays to here",
        built.len()
    );
}

// Keep each returning carrier beyond the tip from the first take.
// At 1.74 m the body clears the end and both hands can reach the grip.
fn return_ends(at: Vec3) -> (Vec3, Vec3) {
    let (a, b) = beam_ends(at);
    (v3(a.x, 0, at.z + 1_740_000), v3(b.x, 0, at.z - 1_740_000))
}

/// A crew of `a`, `b` lays the part it carries on the ground at `home` (its middle), walking there first (at
/// [`return_ends`] of it); they go.
async fn lay_home(s: &Site<'_>, a: &mut GwSoul, b: &mut GwSoul, c: Id, home: Vec3, what: &str) {
    walk_two(s, a, b, return_ends(home), what).await;
    let on_ground = BTreeMap::from([
        (1, s.g.to_value()),
        (3, Value::Array(vec![int(home.x), int(home.y), int(home.z)])),
    ]);
    let got = put_part(a, c, on_ground).await;
    assert_eq!(got.kind, 1, "{what}: laid in the yard: {got:?}");
    leave_crew(a, c, what).await;
    leave_crew(b, c, what).await;
}

/// 0.135 A4: a team member who leaves mid-carry leaves nobody stuck. Both teams of [`three_bays_world`] carry a beam
/// towards the bays at once (team 1 beam 1 from the west yard, team 2 beam 5 from the east). Soul 2, team 1's back
/// carrier, leaves its crew on the way: beam 1 is set down where it is (`souls:partner-left`) and team 2's carry goes
/// on, its beam still riding its crew. Soul 1 may leave the crew; Souls 1 and 2 each walk on by their own intents.
/// Then Soul 3, team 1's holder, takes Soul 2's place: a new crew of Souls 1 and 3 takes beam 1 where it lies and lays
/// it back in the yard, as team 2 does beam 5. Both beams end where they lay, under their ids; every node as built is
/// still there; the checks read the world as its log replays.
#[tokio::test(flavor = "multi_thread")]
async fn a4_a_carrier_leaves_mid_carry_and_nobody_is_stuck() {
    let d = scratch("a4leave");
    let (facts, slots) = three_bays_world(&d);
    let w = seed_entries(&d, &facts, 6, (59, -34), Some(&d.join("entries")));
    let socket = d.join("s");
    let served = serve_clocked(&w, &socket);
    served.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (b1, b5) = (im.nodes["yard-beam-1"], im.nodes["yard-beam-5"]);
    let (bm, be) = (im.nodes["site-bay"], im.nodes["site-bay-e"]);
    let g = w.ground;
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut souls = Vec::new();
    for (k, t) in tokens.iter().enumerate() {
        souls.push(GwSoul::new(&url, t, &w, w.souls[k]).await);
    }
    let s = Site {
        w: &w,
        g,
        crew: pinned_activity(&w, "mars:carry_activity"),
    };
    let built: std::collections::BTreeSet<Id> = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let mut out = std::collections::BTreeSet::new();
        let mut stack = vec![t.handle(w.root).unwrap()];
        while let Some(h) = stack.pop() {
            out.insert(t.node(h).unwrap().id());
            stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        }
        out
    };
    let start = [where_is(&w, b1), where_is(&w, b5)];
    // Where each beam is carried to: the low left beam's place in the middle bay (beam 1) and in the east bay (beam 5).
    let low_l = |bay: Id| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let p = sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap();
        p.iter().find(|(n, _)| *n == slots["beam_low_l"]).unwrap().1
    };
    let (to_m, to_e) = (low_l(bm), low_l(be));
    let [s1, s2, s3, s4, s5, _] = &mut souls[..] else {
        unreachable!()
    };

    let (c1, c5) = tokio::join!(
        take_along(&s, s1, s2, b1, return_ends, &[], "team 1 takes beam 1"),
        take_along(&s, s4, s5, b5, return_ends, &[], "team 2 takes beam 5"),
    );
    // Both carry towards the bays; 1.5 s into it, Soul 2 leaves team 1's crew.
    // Submit both walks before advancing the shared test clock. Waiting on either team's
    // answer first would run that walk to completion before the mid-carry leave.
    let (p, q) = return_ends(to_e);
    s4.send("eden:walk", g, to_point(p)).await;
    s5.send("eden:walk", g, to_point(q)).await;
    let (p, q) = return_ends(to_m);
    s1.send("eden:walk", g, to_point(p)).await;
    s2.send("eden:walk", g, to_point(q)).await;
    pass_async(&w, Duration::from_millis(1500)).await;
    assert_eq!(where_is(&w, b1).0, Some(c1), "team 1 still carries beam 1");
    let left = s2.act("activity:leave", c1, BTreeMap::new()).await;
    let front = s1.end().await;
    let (a, b) = (s4.end().await, s5.end().await);
    assert_eq!(
        (a.kind, b.kind),
        (1, 1),
        "team 2 carries beam 5 on: {a:?} {b:?}"
    );
    println!("Soul 2 leaves team 1's crew mid-carry: {left:?}; Soul 1's walk: {front:?}");
    assert_eq!(left.kind, 1, "Soul 2 may leave mid-carry");
    let down = where_is(&w, b1);
    assert_eq!(down.0, Some(g), "beam 1 set down when its carrier left");
    let moved = (i128::from(down.2.x - start[0].2.x).pow(2)
        + i128::from(down.2.z - start[0].2.z).pow(2))
    .isqrt();
    println!("beam 1 set down {} mm from where it lay", moved / 1000);
    assert!(moved > 100_000, "beam 1 was carried before it was set down");
    assert_eq!(
        where_is(&w, b5).0,
        Some(c5),
        "team 2's beam still rides its crew"
    );
    // Nobody is stuck: Soul 1 may leave the crew, and Souls 1 and 2 walk on, each by its own intent.
    leave_crew(s1, c1, "Soul 1 leaves the crew whose carry broke off").await;
    let (p, q) = return_ends(down.2);
    walk_two(
        &s,
        s1,
        s2,
        (v3(p.x - 1_500_000, 0, p.z), v3(q.x - 1_500_000, 0, q.z)),
        "Souls 1 and 2 walk on",
    )
    .await;
    // The former back leaves the return path clear for the next pair.
    let clear = v3(q.x - 1_500_000, 0, q.z - 2 * M);
    let got = s2.act("eden:walk", g, to_point(clear)).await;
    assert_eq!(got.kind, 1, "Soul 2 clears the return: {got:?}");
    // Soul 3 takes Soul 2's place: a new crew of Souls 1 and 3 takes beam 1 where it lies and lays it back in the
    // yard, while team 2 lays beam 5 back in its own.
    tokio::join!(
        async {
            let what = "Souls 1 and 3 take beam 1 again and lay it home";
            let c = take_along(&s, s1, s3, b1, return_ends, &[], what).await;
            lay_home(&s, s1, s3, c, start[0].2, what).await;
        },
        lay_home(&s, s4, s5, c5, start[1].2, "team 2 lays beam 5 home"),
    );
    for (p, was) in [b1, b5].iter().zip(&start) {
        let now = where_is(&w, *p);
        assert_eq!((now.0, now.1), (was.0, was.1), "back where it started");
        let off =
            (i128::from(now.2.x - was.2.x).pow(2) + i128::from(now.2.z - was.2.z).pow(2)).isqrt();
        assert!(off < 5_000, "within 5 mm of where it lay: {off} µm");
    }
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let missing: Vec<Id> = built
        .iter()
        .filter(|id| t.handle(**id).is_none())
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "every node as built is still there: {missing:?}"
    );
}

/// `v`'s field `key`, to change.
fn field<'a>(v: &'a mut json::Value, key: &str) -> &'a mut json::Value {
    match v {
        json::Value::Obj(o) => &mut o.iter_mut().find(|(k, _)| k == key).expect(key).1,
        _ => panic!("{key}: not an object"),
    }
}

/// The humanoid as a world seeded before #4774 holds it: `dance` takes no `for` and its move has no `for_s`.
fn humanoid_before_4774() -> json::Value {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json");
    let mut h = json::parse(&std::fs::read_to_string(p).unwrap()).unwrap();
    let json::Value::Obj(dance) = field(field(&mut h, "forms"), "dance") else {
        panic!("dance")
    };
    dance.retain(|(k, _)| k != "takes");
    for (k, v) in dance.iter_mut() {
        if let ("steps", json::Value::Arr(steps)) = (k.as_str(), v) {
            for s in steps {
                if let json::Value::Obj(s) = s {
                    s.retain(|(k, _)| k != "for_s");
                }
            }
        }
    }
    h
}

/// `worldd entries <act> --dir <world> --kinds <kinds>`: its status and its output.
fn entries_cmd(act: &str, dir: &Path, kinds: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["entries", act, "--dir"])
        .arg(dir)
        .arg("--kinds")
        .arg(kinds)
        .output()
        .expect("worldd entries runs");
    (
        out.status.code().unwrap_or(-1),
        format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        ),
    )
}

/// A dance of `secs` on the Soul's own body, sent on `souls`: its first answer (kind 3 is accepted, running).
fn dance(souls: &mut UnixStream, w: &Seeded, body: Id, sequence: u64, secs: u64) -> Got {
    let i = Intent {
        actor: Actor::Soul(w.souls[0]),
        verb: Name::new("eden:dance").unwrap(),
        target: Some(Target::Node(body)),
        parameters: BTreeMap::from([(
            1,
            Value::Array(vec![Value::Array(vec![
                Value::Bytes(b"for".to_vec()),
                Value::Uint(secs),
            ])]),
        )]),
        sequence,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    souls
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    souls.write_all(&bytes).unwrap();
    socket_answer(souls)
}

/// A world seeded with the entries in `entries` (N2's test world, one Soul).
fn seeded_with(d: &Path, entries: &Path) -> Seeded {
    seed_entries(
        d,
        &testworld::generate(1, 0).unwrap().text,
        1,
        (-40, 30),
        Some(entries),
    )
}

/// A release's content fix reaches a running world (`worldd entries`): a world seeded with the humanoid from before
/// #4774 refuses `dance for=60` (`slot-unknown`, as production Eden did on 0.136.0); `plan` lists the change and
/// changes nothing; `apply` writes it; after its restart the same world takes `dance for=60`.
#[test]
fn an_old_humanoid_brought_up_to_the_release_takes_dance_for_60() {
    let d = scratch("entries-up");
    let (old, release) = (d.join("entries"), d.join("release"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(release.join("body")).unwrap();
    std::fs::write(old.join("humanoid.json"), humanoid_before_4774().to_json()).unwrap();
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json"),
        release.join("body/humanoid.json"),
    )
    .unwrap();
    let w = seeded_with(&d, &old);
    let file = w.dir.join("entries/eden.humanoid.json");
    let seeded = std::fs::read(&file).unwrap();
    let body = {
        let socket = d.join("s1");
        let s = serve_with(&w, &socket, None);
        s.line("listening ", 60);
        let mut souls = connect_socket(&socket);
        souls
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        walk(&mut souls, &w, w.souls[0], 1, -37 * M, 30 * M);
        assert_eq!(socket_end(&mut souls).kind, 1, "the Soul's walk births it");
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let body = t
            .links_at(w.souls[0])
            .iter()
            .filter(|e| t.ty(e).as_str() == "souls:body-of")
            .find_map(|e| Some(t.link(e.link)?.1[0]))
            .expect("the Soul's body");
        let got = dance(&mut souls, &w, body, 2, 60);
        println!("before: kind {} {:?}", got.kind, got.reason);
        assert!(
            got.kind != 1 && got.kind != 3 && got.reason.contains("slot-unknown"),
            "before: refused slot-unknown, as production Eden: kind {} {:?}",
            got.kind,
            got.reason
        );
        drop(s);
        body
    };
    let (status, out) = entries_cmd("plan", &w.dir, &release);
    println!("plan: {out}");
    assert_eq!(status, 0, "{out}");
    assert!(
        out.contains("change eden:humanoid ")
            && out.contains("1 would change, 0 would be added, 0 unchanged"),
        "{out}"
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        seeded,
        "a plan changes nothing"
    );
    let (status, out) = entries_cmd("stage", &w.dir, &release);
    println!("stage: {out}");
    assert_eq!(status, 0, "{out}");
    assert!(
        out.contains("1 changed and 0 added staged, 0 unchanged"),
        "{out}"
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        seeded,
        "a stage leaves the world's own entries"
    );
    // What the release's deploy does between the pin and the restart.
    supervisor::deploy::swap_entries(&w.dir, true).unwrap();
    let now = json::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let takes = now
        .get("forms")
        .and_then(|f| f.get("dance"))
        .and_then(|f| f.get("takes"));
    assert!(
        takes.and_then(|t| t.get("for")).is_some(),
        "dance takes for"
    );
    let (_, again) = entries_cmd("stage", &w.dir, &release);
    assert!(
        again.contains("0 would change, 0 would be added, 1 unchanged (nothing to stage)")
            && !w.dir.join("entries.next").exists(),
        "staged again: {again}"
    );
    let socket = d.join("s2");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let got = dance(&mut souls, &w, body, 3, 60);
    println!("after: kind {} {:?}", got.kind, got.reason);
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (3, ""),
        "after: dance for=60 is accepted and runs"
    );
}

/// A change the world's state may no longer fit is kept out by name, and that entry of the world stays as it is: the
/// release's humanoid without its `posture` state, which every body holds (#7412: held, not a refusal of the world); a
/// world that keeps no header is refused, and a fork keeps its own. Staged and swapped in on two copies of one world,
/// the upgrade gives the same bytes, and each copy starts at the same state.
#[test]
fn an_entries_upgrade_is_refused_by_name_and_is_the_same_on_two_copies() {
    let d = scratch("entries-no");
    let (old, gone, release) = (d.join("entries"), d.join("gone"), d.join("release"));
    for f in [&old, &gone, &release] {
        std::fs::create_dir_all(f).unwrap();
    }
    std::fs::write(old.join("humanoid.json"), humanoid_before_4774().to_json()).unwrap();
    let content =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json");
    std::fs::copy(&content, release.join("humanoid.json")).unwrap();
    let mut h = json::parse(&std::fs::read_to_string(&content).unwrap()).unwrap();
    if let json::Value::Obj(o) = &mut h {
        o.retain(|(k, _)| k != "state");
    }
    std::fs::write(gone.join("humanoid.json"), h.to_json()).unwrap();
    let w = seeded_with(&d, &old);
    let file = w.dir.join("entries/eden.humanoid.json");
    let seeded = std::fs::read(&file).unwrap();
    let (status, out) = entries_cmd("stage", &w.dir, &gone);
    println!("kept: {out}");
    assert_eq!(status, 0, "{out}");
    let name = w.dir.file_name().unwrap().to_str().unwrap();
    assert!(
        out.contains(&format!(
            "kept: entries.state-removed: {name}: eden:humanoid: state field posture is gone"
        )) && out.contains("1 kept as they are")
            && out.contains("nothing to stage"),
        "{out}"
    );
    assert_eq!(
        std::fs::read(&file).unwrap(),
        seeded,
        "kept: nothing changed"
    );
    assert!(!w.dir.join("entries.next").exists(), "kept: nothing staged");
    // A world that keeps no header, and a fork, each by name.
    let cp = |to: &Path| {
        assert!(
            Command::new("cp")
                .arg("-R")
                .arg(&w.dir)
                .arg(to)
                .status()
                .unwrap()
                .success()
        )
    };
    let (bare, fork) = (d.join("bare"), d.join("fork"));
    cp(&bare);
    std::fs::remove_file(bare.join("header")).unwrap();
    let (status, out) = entries_cmd("stage", &bare, &release);
    assert_eq!(status, 3, "{out}");
    assert!(
        out.contains("refused: entries.header-missing: bare: "),
        "{out}"
    );
    cp(&fork);
    let meta = std::fs::read_to_string(fork.join("world.json")).unwrap();
    let (fields, _) = meta.rsplit_once('}').unwrap();
    std::fs::write(
        fork.join("world.json"),
        format!("{fields}, \"fork\": true}}"),
    )
    .unwrap();
    // A fork's entries are pinned by its `boot` (#6802): the release's other revision of one is kept out, never changed.
    let (status, out) = entries_cmd("stage", &fork, &release);
    assert_eq!(status, 0, "{out}");
    assert!(
        out.contains("entries: fork: a fork's boot pins them, kept as they are: eden:humanoid")
            && out.contains("nothing to stage")
            && !out.contains(" change "),
        "{out}"
    );
    assert!(!fork.join("entries.next").exists(), "{out}");
    // Two copies, one upgrade each: the same bytes, and the same state at their starts.
    let mut starts = Vec::new();
    let mut bytes = Vec::new();
    for c in ["a", "b"] {
        let copy = d.join(c);
        cp(&copy);
        let (status, out) = entries_cmd("stage", &copy, &release);
        assert_eq!(status, 0, "{out}");
        supervisor::deploy::swap_entries(&copy, true).unwrap();
        bytes.push(std::fs::read(copy.join("entries/eden.humanoid.json")).unwrap());
        let served = Seeded {
            dir: copy,
            souls: w.souls.clone(),
            root: w.root,
            zone: w.zone,
            ground: w.ground,
            wall: w.wall.clone(),
        };
        let s = serve_with(&served, &d.join(format!("s{c}")), None);
        // The tick is the real clock's at the start; the state is the log's.
        let line = s.line("worldd: started at tick", 60);
        starts.push(line.split_once(" state ").expect("a state").1.to_owned());
    }
    assert_eq!(bytes[0], bytes[1], "the same entry on both");
    assert_eq!(starts[0], starts[1], "both start at the same state");
}

/// #7412: a library kind added after a world's boot reaches it with the release even when another of the release's
/// changes does not fit the world's state. Production Eden on 0.159 held a dance floor whose release entry drops its
/// spots, and that one refusal kept every new library kind (`eden:dance_hall`, `eden:band`, ...) out of it. Here: a
/// world seeded with the humanoid alone; the release's humanoid drops `posture` (held, by name, the world's entry
/// kept byte for byte) and the release adds `eden:part`, a kind the world never had. The stage adds it, the deploy's
/// swap takes it, and the next start lists it to define at its first tick (the definition itself is
/// `a_gesture_added_by_the_upgrade_starts`'s to check).
#[test]
fn a_library_kind_added_after_boot_reaches_a_world_whose_other_change_is_held() {
    let d = scratch("entries-add");
    let (old, release) = (d.join("entries"), d.join("release"));
    for f in [&old, &release] {
        std::fs::create_dir_all(f).unwrap();
    }
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::copy(
        content.join("body/humanoid.json"),
        old.join("humanoid.json"),
    )
    .unwrap();
    let mut h =
        json::parse(&std::fs::read_to_string(content.join("body/humanoid.json")).unwrap()).unwrap();
    if let json::Value::Obj(o) = &mut h {
        o.retain(|(k, _)| k != "state");
    }
    std::fs::write(release.join("humanoid.json"), h.to_json()).unwrap();
    std::fs::copy(content.join("places/part.json"), release.join("part.json")).unwrap();
    let w = seeded_with(&d, &old);
    let file = w.dir.join("entries/eden.humanoid.json");
    let seeded = std::fs::read(&file).unwrap();
    let name = w.dir.file_name().unwrap().to_str().unwrap().to_owned();
    let (status, out) = entries_cmd("plan", &w.dir, &release);
    println!("plan: {out}");
    assert_eq!(status, 0, "{out}");
    assert!(
        out.contains(&format!(
            "kept: entries.state-removed: {name}: eden:humanoid: "
        )) && out.contains(&format!("entries: {name}: add eden:part "))
            && out.contains("0 would change, 1 would be added, 0 unchanged"),
        "{out}"
    );
    let (status, out) = entries_cmd("stage", &w.dir, &release);
    println!("stage: {out}");
    assert_eq!(status, 0, "{out}");
    assert!(out.contains("0 changed and 1 added staged"), "{out}");
    supervisor::deploy::swap_entries(&w.dir, true).unwrap();
    assert_eq!(
        std::fs::read(&file).unwrap(),
        seeded,
        "the held kind's entry is the world's, byte for byte"
    );
    assert!(
        w.dir.join("entries/eden.part.json").is_file(),
        "the added kind is among the world's entries"
    );
    let s = serve_with(&w, &d.join("s1"), None);
    let line = s.line("kinds added since the world's header: ", 60);
    println!("start: {line}");
    assert!(
        line.contains("1 to define at the first tick [eden:part@"),
        "the start defines the added kind: {line}"
    );
}

/// The group gesture the upgrade tests add (#4954): one of those Eden lacked on 0.138.
const GESTURE: &str = "eden:wave_together";

/// The world's log, record for record.
fn log_records(w: &Seeded) -> Vec<Vec<u8>> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
}

/// An intent of `soul` with `parameters` on the world's socket, and its end (a receipt, kind 1, or a refusal).
fn intent_on(
    s: &mut UnixStream,
    w: &Seeded,
    soul: Id,
    sequence: u64,
    verb: &str,
    target: Id,
    parameters: BTreeMap<u64, Value>,
) -> Got {
    let i = Intent {
        actor: Actor::Soul(soul),
        verb: Name::new(verb).unwrap(),
        target: Some(Target::Node(target)),
        parameters,
        sequence,
        basis: basis(w.root.scope(), 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
    socket_end(s)
}

/// New Soul Actions reach a running world with the release (#4954). A world seeded from `facts` with the entries in
/// `old` (before the gesture existed), two Souls born at `at`, runs once (each Soul's body born by a step) and stops.
/// Then the release's upgrade step with its entries in `release`: `entries plan` lists the gesture as an addition and
/// changes nothing; `entries stage` and the deploy's swap put it in the world's entries; the next start defines it in the
/// world's history at its first tick. The log before the upgrade is unchanged record for record, the whole log replays
/// from empty under the world's own header, and one Soul offers the gesture to the other, who accepts: it starts, two
/// members in its two roles.
fn a_gesture_added_by_the_upgrade_starts(
    tag: &str,
    facts: &str,
    old: &Path,
    release: &Path,
    at: (i64, i64),
) -> (PathBuf, Seeded, Id) {
    a_gesture_added_by_the_upgrade_starts_with(tag, facts, old, release, at, 2)
}

/// [`a_gesture_added_by_the_upgrade_starts`] in a world seeded with `souls` Souls; only the first two are born.
fn a_gesture_added_by_the_upgrade_starts_with(
    tag: &str,
    facts: &str,
    old: &Path,
    release: &Path,
    at: (i64, i64),
    souls: u64,
) -> (PathBuf, Seeded, Id) {
    let d = scratch(tag);
    let w = seed_entries(&d, facts, souls, at, Some(old));
    let name = w.dir.file_name().unwrap().to_str().unwrap().to_owned();
    let activity = format!("{GESTURE}_activity");
    let (a, b) = (w.souls[0], w.souls[1]);
    {
        let s = serve_with(&w, &d.join("s1"), None);
        let line = s.line("activities: ", 900);
        assert!(!line.contains(&activity), "seeded before it: {line}");
        s.line("listening ", 900);
        let mut souls = connect_socket(&d.join("s1"));
        souls
            .set_read_timeout(Some(Duration::from_secs(120)))
            .unwrap();
        // Each Soul's first intent births its body; a step of a metre keeps the two 2 m apart.
        for (k, soul) in [a, b].into_iter().enumerate() {
            let x = (at.0 + 2 * k as i64) * M;
            walk(&mut souls, &w, soul, 1, x, at.1 * M + M);
            println!("step {k}: {:?}", socket_end(&mut souls));
        }
    }
    let before = log_records(&w);
    let (status, out) = entries_cmd("plan", &w.dir, release);
    println!("plan: {out}");
    assert_eq!(status, 0, "{out}");
    assert!(
        out.contains(&format!("entries: {name}: add {GESTURE} ")),
        "{out}"
    );
    assert!(
        !w.dir.join("entries.next").exists(),
        "a plan changes nothing"
    );
    let (status, out) = entries_cmd("stage", &w.dir, release);
    assert_eq!(status, 0, "{out}");
    // What the release's deploy does between the pin and the restart.
    supervisor::deploy::swap_entries(&w.dir, true).unwrap();
    let file = w
        .dir
        .join("entries")
        .join(format!("{}.json", GESTURE.replace(':', ".")));
    assert!(file.exists(), "added as a seed writes it");
    let (_, again) = entries_cmd("plan", &w.dir, release);
    assert!(!again.contains(" add "), "added once: {again}");

    let s = serve_with(&w, &d.join("s2"), None);
    let line = s.line("activities: ", 900);
    assert!(line.contains(&activity), "served after the upgrade: {line}");
    let defined = s.line("kinds defined: ", 900);
    println!("{defined}");
    assert!(defined.contains(&format!("{activity}@")), "{defined}");
    let mut souls = connect_socket(&d.join("s2"));
    souls
        .set_read_timeout(Some(Duration::from_secs(120)))
        .unwrap();
    let body_b = body_of(&w, b);
    let offered = intent_on(
        &mut souls,
        &w,
        a,
        2,
        "activity:offer",
        w.ground,
        BTreeMap::from([
            (1, pinned_activity(&w, &activity)),
            (2, Value::Text(Name::new("eden:one").unwrap())),
            (3, Value::Array(vec![body_b.to_value()])),
        ]),
    );
    println!("offer: {offered:?}");
    assert_eq!(offered.kind, 1, "offered: {offered:?}");
    // The definitions follow the world's history; nothing before them changed, and the whole log replays (served_copy
    // applies every part from empty, under the header the world keeps). "kinds defined" is said as the first tick is
    // built, before its record is on the disk; an answer leaves only once its tick and every earlier one are there
    // (`answers::answer_loop`), so the log is read after the offer's receipt.
    let after = log_records(&w);
    assert!(after.len() > before.len(), "the definitions are logged");
    assert_eq!(
        after[..before.len()],
        before[..],
        "the log before the upgrade is unchanged, record for record"
    );
    let gesture = created_by(&w, &offered.entries, &format!("{activity}@"));
    let accepted = intent_on(
        &mut souls,
        &w,
        b,
        2,
        "activity:accept",
        gesture,
        BTreeMap::new(),
    );
    println!("accept: {accepted:?}");
    assert_eq!(accepted.kind, 1, "accepted: {accepted:?}");
    assert!(started_within(&w, gesture), "the gesture starts");
    // The whole log, the gesture's parts and its definition among them, still replays from empty.
    let _ = served_copy(&w);
    (d, w, gesture)
}

/// Whether the log holds `souls:activity-started` on `activity`, within 20 s.
fn started_within(w: &Seeded, activity: Id) -> bool {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let started = logged(w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .filter(|e| e.envelope.node == activity)
            .flat_map(|e| e.events.iter().flatten())
            .any(|ev| ev.name.as_str() == "souls:activity-started");
        if started || Instant::now() > end {
            return started;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// [`a_gesture_added_by_the_upgrade_starts`] on N2's test world: seeded with the body alone. Then a later release
/// changes the added gesture (its lead bows): a new revision of its activity, which the next start takes at the
/// revision the world defined, as a header's kind is taken; nothing is defined again. The gesture open across the
/// restart keeps its rules (its member leaves it), a new one is offered, accepted and starts, and a creator's edit that
/// changes the ground (a wall, so the town and the planner commit it under their own rules) and makes a node of the
/// gesture's activity at the world's revision commits.
#[tokio::test(flavor = "multi_thread")]
async fn a_group_gesture_added_by_the_release_starts_in_a_world_seeded_before_it() {
    let d = scratch("added-tw");
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let (old, release) = (d.join("old"), d.join("release"));
    std::fs::create_dir_all(&old).unwrap();
    std::fs::create_dir_all(release.join("greetings")).unwrap();
    std::fs::copy(
        content.join("body/humanoid.json"),
        old.join("humanoid.json"),
    )
    .unwrap();
    std::fs::copy(
        content.join("body/humanoid.json"),
        release.join("humanoid.json"),
    )
    .unwrap();
    std::fs::copy(
        content.join("greetings/wave_together.json"),
        release.join("greetings/wave_together.json"),
    )
    .unwrap();
    let (d, w, open) = a_gesture_added_by_the_upgrade_starts(
        "added-tw-w",
        &testworld::generate(1, 0).unwrap().text,
        &old,
        &release,
        (-40, 30),
    );
    let path = release.join("greetings/wave_together.json");
    let text = std::fs::read_to_string(&path).unwrap();
    std::fs::write(
        &path,
        text.replacen("\"move\": \"wave\"", "\"move\": \"bow\"", 1),
    )
    .unwrap();
    let (status, out) = entries_cmd("stage", &w.dir, &release);
    assert_eq!(status, 0, "{out}");
    assert!(out.contains(&format!("change {GESTURE} ")), "{out}");
    supervisor::deploy::swap_entries(&w.dir, true).unwrap();
    let (c, creator) = creator(0xc4);
    static_creator(&w, c);
    let records = log_records(&w).len();
    let activity = format!("{GESTURE}_activity");
    let socket = d.join("s3");
    let s = serve_with(&w, &socket, None);
    let line = s.line("kinds added since the world's header: ", 900);
    println!("{line}");
    assert!(
        line.contains(": 0 to define at the first tick []")
            && line
                .split_once("taken at the world's revision [")
                .is_some_and(|(_, taken)| taken.contains(&format!("{activity}@"))),
        "{line}"
    );
    s.line("listening ", 900);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(120)))
        .unwrap();
    let (a, b) = (w.souls[0], w.souls[1]);
    // The gesture open across the restart is of the world's revision, whose rules this start took: its members leave
    // it, each with a receipt, and the last one's leave takes it out.
    for soul in [b, a] {
        let left = intent_on(
            &mut souls,
            &w,
            soul,
            3,
            "activity:leave",
            open,
            BTreeMap::new(),
        );
        println!("leave the open gesture: {left:?}");
        assert_eq!(left.kind, 1, "left at the world's revision: {left:?}");
    }
    let body_b = body_of(&w, b);
    let pinned = pinned_activity(&w, &activity);
    let offered = intent_on(
        &mut souls,
        &w,
        a,
        4,
        "activity:offer",
        w.ground,
        BTreeMap::from([
            (1, pinned.clone()),
            (2, Value::Text(Name::new("eden:one").unwrap())),
            (3, Value::Array(vec![body_b.to_value()])),
        ]),
    );
    assert_eq!(
        offered.kind, 1,
        "offered at the world's revision: {offered:?}"
    );
    let gesture = created_by(&w, &offered.entries, &format!("{activity}@"));
    let accepted = intent_on(
        &mut souls,
        &w,
        b,
        4,
        "activity:accept",
        gesture,
        BTreeMap::new(),
    );
    assert_eq!(accepted.kind, 1, "accepted: {accepted:?}");
    assert!(started_within(&w, gesture), "the changed gesture starts");
    let created = logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter_map(|e| match &e.body {
            replica::effects::Body::Changes(cs) => Some(cs),
            _ => None,
        })
        .flatten()
        .filter(|c| {
            matches!(&c.change, replica::effects::Change::Create { kind, .. }
                if kind.as_str() == replica::kinds::defined::kind().0)
        })
        .count();
    assert!(log_records(&w).len() > records);
    assert_eq!(created, 2, "the gesture and its activity, defined once");
    // A creator's edit through the walkers' town (a wall changes the ground) that makes a node of the activity at the
    // world's revision: the town and the planner commit it under the rules this start took.
    let Value::Array(pin) = &pinned else {
        panic!("a pin")
    };
    let (Value::Text(plain), Value::Bytes(hash)) = (&pin[0], &pin[1]) else {
        panic!("a pin's name and hash")
    };
    let full = Name::new(&format!(
        "{}@{}",
        plain.as_str(),
        replica::encode::to_hex(hash)
    ))
    .unwrap();
    let made = Op::Place {
        name: 2,
        kind: full,
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(-30 * M, 0, 34 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let (url, tokens) = gateway(&socket, &[creator]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, creator, 1, 0, vec![wall(&w, -30 * M, 30 * M), made]),
    )
    .await;
    println!("a wall and the gesture's activity at the world's revision: {got:?}");
    assert_eq!(got.kind, 1, "the edit commits: {got:?}");
}

/// The release's library (`content/kinds`) as a world seeded before the group gestures had it: without `greetings/`.
fn library_before_the_gestures(d: &Path) -> (PathBuf, PathBuf) {
    let release = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let old = d.join("old");
    assert!(
        Command::new("cp")
            .arg("-R")
            .arg(&release)
            .arg(&old)
            .status()
            .unwrap()
            .success()
    );
    std::fs::remove_dir_all(old.join("greetings")).unwrap();
    (old, release)
}

/// [`a_gesture_added_by_the_upgrade_starts`] on Eden's facts, its library before the group gestures. Needs the Eden
/// facts file (`EDEN_FACTS`, else `.local/import-eden/eden-2026.facts.json`; `v2/tools/import-eden/README.md`).
#[test]
#[ignore = "needs the generated Eden facts file (EDEN_FACTS)"]
fn eden_seeded_before_the_group_gestures_offers_one_after_the_upgrade() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/eden-2026.facts.json"));
    let d = scratch("added-eden");
    let (old, release) = library_before_the_gestures(&d);
    a_gesture_added_by_the_upgrade_starts(
        "added-eden-w",
        &std::fs::read_to_string(&facts).expect("the Eden facts file"),
        &old,
        &release,
        (52, 3),
    );
}

/// What the public stream spends on parts that touch a kind the release added (#4954 review): Eden after the upgrade,
/// its two Souls offering, accepting and leaving the group gesture `SOULS_GESTURES` times (default 40), each part
/// touching the gesture's node, a kind its header does not pin, `SOULS_GESTURE_PAUSE_MS` (default 400) after each act so
/// the writer cuts each on its own. Run with `STREAM_PROFILE=1` (and `--release`); prints the stream writer's profile
/// lines (`public-stream profile:` with its whole cuts and its stages' time) and their sums. Needs the Eden facts file
/// (`EDEN_FACTS`). With `SOULS_PAIRS` (default 1), that many pairs of Souls a few metres apart do it at once, each step
/// for every pair in turn before the pause: a crowd whose gestures start and end in the same parts.
#[test]
#[ignore = "a measurement: needs the generated Eden facts file (EDEN_FACTS) and STREAM_PROFILE=1"]
fn eden_gesture_parts_on_the_public_stream() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/eden-2026.facts.json"));
    let times: u64 = std::env::var("SOULS_GESTURES")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(40);
    let pause = Duration::from_millis(
        std::env::var("SOULS_GESTURE_PAUSE_MS")
            .ok()
            .and_then(|n| n.parse().ok())
            .unwrap_or(400),
    );
    let pairs: u64 = std::env::var("SOULS_PAIRS")
        .ok()
        .and_then(|n| n.parse().ok())
        .unwrap_or(1);
    let d = scratch("added-eden-stream");
    let (old, release) = library_before_the_gestures(&d);
    let (d, w, open) = a_gesture_added_by_the_upgrade_starts_with(
        "added-eden-stream-w",
        &std::fs::read_to_string(&facts).expect("the Eden facts file"),
        &old,
        &release,
        (52, 3),
        2 * pairs,
    );
    let activity = format!("{GESTURE}_activity");
    let socket = d.join("s3");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 900);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(120)))
        .unwrap();
    // Pair `j` stands in a grid of four columns 5 m apart and rows 4 m apart, its two Souls 2 m apart; the first pair
    // where the setup left it. Each Soul past the first two is born by its walk there.
    for k in 2..2 * pairs {
        let j = (k / 2) as i64;
        let x = 52 + 5 * (j % 4) + 2 * (k % 2) as i64;
        walk(
            &mut souls,
            &w,
            w.souls[k as usize],
            1,
            x * M,
            (4 + 4 * (j / 4)) * M,
        );
        println!("Soul {k}: {:?}", socket_end(&mut souls));
    }
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let crowd: Vec<(Id, Id, Id)> = (0..pairs as usize)
        .map(|j| {
            let (a, b) = (w.souls[2 * j], w.souls[2 * j + 1]);
            let body = t
                .links_at(b)
                .iter()
                .filter(|e| t.ty(e).as_str() == "souls:body-of")
                .find_map(|e| Some(t.link(e.link)?.1[0]))
                .expect("a body");
            (a, b, body)
        })
        .collect();
    drop(copy);
    let pinned = pinned_activity(&w, &activity);
    let mut seq = 3;
    let leave = |souls: &mut UnixStream, seq: u64, (a, b): (Id, Id), gesture: Id| {
        for soul in [b, a] {
            let left = intent_on(
                souls,
                &w,
                soul,
                seq,
                "activity:leave",
                gesture,
                BTreeMap::new(),
            );
            assert_eq!(left.kind, 1, "left: {left:?}");
        }
    };
    leave(&mut souls, seq, (crowd[0].0, crowd[0].1), open);
    let t = Instant::now();
    for _ in 0..times {
        seq += 1;
        let mut gestures = Vec::new();
        for &(a, _, body_b) in &crowd {
            let offered = intent_on(
                &mut souls,
                &w,
                a,
                seq,
                "activity:offer",
                w.ground,
                BTreeMap::from([
                    (1, pinned.clone()),
                    (2, Value::Text(Name::new("eden:one").unwrap())),
                    (3, Value::Array(vec![body_b.to_value()])),
                ]),
            );
            assert_eq!(offered.kind, 1, "offered: {offered:?}");
            gestures.push(created_by(&w, &offered.entries, &format!("{activity}@")));
        }
        std::thread::sleep(pause);
        for (&(_, b, _), &gesture) in crowd.iter().zip(&gestures) {
            let accepted = intent_on(
                &mut souls,
                &w,
                b,
                seq,
                "activity:accept",
                gesture,
                BTreeMap::new(),
            );
            assert_eq!(accepted.kind, 1, "accepted: {accepted:?}");
        }
        std::thread::sleep(pause);
        seq += 1;
        for (&(a, b, _), &gesture) in crowd.iter().zip(&gestures) {
            leave(&mut souls, seq, (a, b), gesture);
        }
    }
    println!(
        "{times} gestures by {pairs} pairs offered, accepted and left in {:?}",
        t.elapsed()
    );
    // The writer says its profile every 10 s of its own work: wait for the window the last gesture ends in.
    let end = Instant::now() + Duration::from_secs(30);
    let (mut parts, mut whole, mut staged) = (0u64, 0u64, 0u64);
    let after = |l: &str, key: &str| -> u64 {
        l.split_once(key)
            .and_then(|(_, r)| r.split(|c: char| !c.is_ascii_digit()).next())
            .and_then(|n| n.parse().ok())
            .unwrap_or(0)
    };
    while let Some(left) = end.checked_duration_since(Instant::now()) {
        match s.lines.recv_timeout(left) {
            Ok(l) if l.starts_with("public-stream profile: ") => {
                println!("{l}");
                parts += after(&l, " parts ");
                whole += after(&l, " whole-cuts ");
                staged += after(&l, " staged ");
            }
            Ok(_) => {}
            Err(_) => break,
        }
    }
    println!(
        "public stream: {parts} parts, {whole} cut whole, {staged} ms staged ({} ms a part)",
        staged.checked_div(parts).unwrap_or(0)
    );
}

/// [`a_gesture_added_by_the_upgrade_starts`] on an older Mars world's facts, its library before the group gestures.
/// Needs the Mars template's facts file (`MARS_FACTS`, else `.local/import-eden/mars-two.facts.json`; `tests/mars.rs`).
#[test]
#[ignore = "needs the generated Mars facts file (MARS_FACTS)"]
fn a_mars_world_seeded_before_the_group_gestures_offers_one_after_the_upgrade() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("MARS_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/mars-two.facts.json"));
    let d = scratch("added-mars");
    let (old, release) = library_before_the_gestures(&d);
    a_gesture_added_by_the_upgrade_starts(
        "added-mars-w",
        &std::fs::read_to_string(&facts).expect("the Mars facts file"),
        &old,
        &release,
        (-6, -30),
    );
}

/// A Soul's next act ends its held dance (continuous activities): `act dance` with no `for` is one run that goes on
/// until the Soul's next act or `stop`; its progress answer says the longest the world gives it (an hour and the
/// step's own margin). The Soul's `wave` then ends the dance `left` at once and is done; the log's dance run ends where
/// the wave's move begins.
#[test]
fn a_held_dance_says_how_long_it_may_go_on_and_the_next_act_ends_it() {
    let d = scratch("dance-held");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let root =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/body/humanoid.json");
    std::fs::copy(root, entries.join("humanoid.json")).unwrap();
    let w = seed_entries(
        &d,
        &testworld::generate(1, 0).unwrap().text,
        1,
        (-40, 30),
        Some(&entries),
    );
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 60);
    let mut souls = connect_socket(&socket);
    souls
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    walk(&mut souls, &w, w.souls[0], 1, -37 * M, 30 * M);
    assert_eq!(socket_end(&mut souls).kind, 1, "the Soul's walk births it");
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let body = t
        .links_at(w.souls[0])
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| Some(t.link(e.link)?.1[0]))
        .expect("the Soul's body");
    let send = |souls: &mut UnixStream, verb: &str, sequence: u64| {
        let i = Intent {
            actor: Actor::Soul(w.souls[0]),
            verb: Name::new(verb).unwrap(),
            target: Some(Target::Node(body)),
            parameters: BTreeMap::new(),
            sequence,
            basis: basis(w.root.scope(), 0),
            expiry: answers::now() + 7_200_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        souls
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        souls.write_all(&bytes).unwrap();
    };
    // Each answer: (sequence, kind, reason, the µs a progress answer gives the act).
    let answer = |souls: &mut UnixStream| {
        let mut len = [0u8; 4];
        souls.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        souls.read_exact(&mut frame).expect("an answer");
        let v = decode(&frame).expect("a frame").value;
        let Value::Map(f) = v else { panic!("a frame") };
        let Some(Value::Map(a)) = f.get(&2) else {
            panic!("an answer")
        };
        let uint = |k| match a.get(&k) {
            Some(Value::Uint(n)) => Some(*n),
            _ => None,
        };
        let reason = match a.get(&4) {
            Some(Value::Text(t)) => t.as_str().to_owned(),
            _ => String::new(),
        };
        (
            uint(2).expect("a sequence"),
            uint(3).expect("a kind"),
            reason,
            uint(5),
        )
    };
    send(&mut souls, "eden:dance", 2);
    let (seq, kind, _, left) = answer(&mut souls);
    assert_eq!((seq, kind), (2, 3), "the dance is answered in progress");
    let left = left.expect("with how long it has");
    assert!(
        (3_600_000_000..3_600_000_000 + 30_000_000).contains(&left),
        "a held dance may go on an hour: {left} µs"
    );
    std::thread::sleep(Duration::from_secs(3));
    send(&mut souls, "eden:wave", 3);
    let mut ends = BTreeMap::new();
    while ends.len() < 2 {
        let (seq, kind, reason, _) = answer(&mut souls);
        if kind != 3 {
            ends.insert(seq, (kind, reason));
        }
    }
    assert_eq!(ends[&2], (2, "left".to_owned()), "the wave ends the dance");
    assert_eq!(ends[&3].0, 1, "and is done: {:?}", ends[&3]);
    // A walk is a next act too: it takes the legs the dance holds, ends the dance and gets there.
    send(&mut souls, "eden:dance", 4);
    assert_eq!(answer(&mut souls).1, 3, "the second dance is under way");
    std::thread::sleep(Duration::from_secs(2));
    walk(&mut souls, &w, w.souls[0], 5, -35 * M, 30 * M);
    let mut ends = BTreeMap::new();
    while ends.len() < 2 {
        let (seq, kind, reason, _) = answer(&mut souls);
        if kind != 3 {
            ends.insert(seq, (kind, reason));
        }
    }
    assert_eq!(ends[&5].0, 1, "the walk is done: {:?}", ends[&5]);
    assert_eq!(ends[&4].0, 2, "and ended the dance: {:?}", ends[&4]);
    println!("the walk ended the dance: {:?}", ends[&4]);
    let log = std::fs::read(w.dir.join("log")).unwrap();
    let mut events: Vec<(String, i64)> = Vec::new();
    for rec in sim::log::recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in replica::effects::Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                if v.name.as_str().starts_with("souls:form-")
                    && v.fields.get(&2) == Some(&body.to_value())
                {
                    events.push((v.name.as_str().to_owned(), e.envelope.at));
                }
            }
        }
    }
    println!("events: {events:?}");
    let moves: Vec<_> = events.iter().filter(|e| e.0 == "souls:form-move").collect();
    let (dance, wave) = (moves[0].1, moves[1].1);
    let dance_end = events
        .iter()
        .find(|e| e.0 == "souls:form-ended")
        .expect("the dance's end")
        .1;
    assert!(
        dance_end - dance >= 2_500_000,
        "it danced until the wave: {} ms",
        (dance_end - dance) / 1000
    );
    assert!(
        wave >= dance_end && wave - dance_end <= 200_000,
        "the dance ends where the wave begins: {dance_end} {wave}"
    );
}

/// Carrying together, turned with the front (moving-group rule 3): a crew seats a beam square in a bay's slot by its
/// front's commands alone, as the client's `carry to <crew> <bay> <slot>` sends them from the front (a walk to its end
/// of the slot's line, naming the load's heading there, parameter 3). On N2's test world with a bay at its build
/// site, two crews first seat its frames (each walk sent by both, as A3's), one holder left on each. Then:
///
/// - **A crew of four** (a front, a back and two sides west of the beam; the beam's entry given two grips between its
///   ends, so four may take it) takes beam 1, its length along z. Only the
///   front's Soul walks: to a point west of the bay with the load turned 60 degrees, then to its end of a line along
///   `beam_low_l`'s at the bay's mouth ([`BEAM_MOUTH`] west of it: no carrier can stand on the slot's own line within
///   reach of an end grip, the frames' columns stand on it) with the heading along it. Each time the other three walk
///   with it by their own follow orders, turning with it, and stand at their places (within 0.3 m), the back and the
///   front on that line; the front seats the beam. On the set-in track the front and the back stand, each within reach
///   of its hold at both ends, and the two sides walk beside the beam, each keeping its place at its grip (#5067).
/// - **A crew of two** does the same with beam 2 into `beam_high_l`, over the low beam now seated.
///
/// Each beam is in its slot afterwards, and no carry broke off on the way.
#[tokio::test(flavor = "multi_thread")]
async fn group_the_fronts_carry_to_alone_seats_a_beam_square_crews_of_four_and_two() {
    // E209: its end carriers inside the frames' planes, clear of the frames' holders at the mouth.
    const ALONG: i64 = BEAM_END;
    let d = scratch("hgturn");
    let (facts, slots) = yard_world(&d);
    // The beam with four grips, two between its ends, so a crew of four takes it (0.135 C5: no more than its grips).
    let p = d.join("entries").join("rack_beam.json");
    let mut e = json::parse(&std::fs::read_to_string(&p).unwrap()).unwrap();
    let json::Value::Obj(top) = &mut e else {
        panic!("an entry")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    for (k, v) in top.iter_mut() {
        if let ("points", json::Value::Obj(points)) = (k.as_str(), v) {
            points.retain(|(_, p)| p.get("role").and_then(json::Value::str) != Some("grip"));
            for (n, z) in [-1_097, -400, 400, 1_097].iter().enumerate() {
                points.push((
                    format!("grip_{n}"),
                    json::Value::Obj(vec![
                        ("role".into(), json::Value::s("grip")),
                        (
                            "at_mm".into(),
                            json::Value::Arr([0, 51, *z].map(num).to_vec()),
                        ),
                    ]),
                ));
            }
        }
    }
    std::fs::write(&p, e.to_json()).unwrap();
    let w = seed_entries(&d, &facts, 8, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_clocked(&w, &socket);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let beams = [im.nodes["yard-beam-1"], im.nodes["yard-beam-2"]];
    let g = w.ground;
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut souls = Vec::new();
    for (k, t) in tokens.iter().enumerate() {
        souls.push(GwSoul::new(&url, t, &w, w.souls[k]).await);
    }
    let crew_kind = pinned_activity(&w, "mars:carry_activity");
    let to = |v: Vec3| BTreeMap::from([(1, Value::Array(vec![int(v.x), int(0), int(v.z)]))]);
    let part = |p: Id| BTreeMap::from([(1, p.to_value())]);
    let in_slot = |node: Id, k: u64| BTreeMap::from([(1, node.to_value()), (2, Value::Uint(k))]);
    let slot_of = |node: Id, k: u64| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(node).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == k)
            .unwrap()
            .1
    };
    // Each Soul named walks to its point; every walk is answered.
    let walk_all = async |souls: &mut [GwSoul], walks: &[(usize, Vec3)], what: &str| {
        for (k, v) in walks {
            souls[*k].send("eden:walk", g, to(*v)).await;
        }
        for (k, _) in walks {
            let e = souls[*k].end().await;
            assert_eq!(e.kind, 1, "{what}, Soul {}: {e:?}", k + 1);
        }
    };
    // A crew of `members` on the ground: the first offers in front, the rest accept in turn (the back, then sides).
    let crew = async |souls: &mut [GwSoul], members: &[usize]| {
        let asked = members[1..]
            .iter()
            .map(|k| body_of(&w, w.souls[*k]).to_value())
            .collect();
        let got = souls[members[0]]
            .act(
                "activity:offer",
                g,
                BTreeMap::from([
                    (1, crew_kind.clone()),
                    (2, Value::Text(Name::new("mars:front").unwrap())),
                    (3, Value::Array(asked)),
                ]),
            )
            .await;
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let c = created_by(&w, &got.entries, "mars:carry_activity@");
        for k in &members[1..] {
            let got = souls[*k].act("activity:accept", c, BTreeMap::new()).await;
            assert_eq!(got.kind, 1, "accepted: {got:?}");
        }
        c
    };
    // Waits until each body stands within 0.3 m of its place. The wait follows progress, not a fixed time: a slow CI
    // runner walks the crew far slower than a quiet machine (a fixed 30 s failed with one carrier 0.48 m out and still
    // closing, #5128), so it goes on while some body not yet at its place gets nearer it, up to 180 s, and fails once
    // none has for 10 s.
    let settle = async |places: &[(Id, Vec3)], what: &str| {
        const MOST: Duration = Duration::from_secs(180);
        const STALL: Duration = Duration::from_secs(10);
        let t0 = std::time::Instant::now();
        let (mut best, mut nearer) = (vec![i64::MAX; places.len()], t0);
        loop {
            let off: Vec<i64> = places
                .iter()
                .map(|(b, p)| {
                    let q = body_at(&w, *b);
                    (i128::from(q.x - p.x).pow(2) + i128::from(q.z - p.z).pow(2)).isqrt() as i64
                })
                .collect();
            if off.iter().all(|d| *d < 300_000) {
                return t0.elapsed();
            }
            // Progress: a body not at its place yet stands 10 mm nearer it than it has been.
            for (b, d) in best.iter_mut().zip(&off) {
                if *d >= 300_000 && *d + 10_000 < *b {
                    *b = *d;
                    nearer = std::time::Instant::now();
                }
            }
            assert!(
                nearer.elapsed() < STALL,
                "{what}: nobody nearer their place for {} s, {} ms after the walk, µm off {off:?}",
                STALL.as_secs(),
                t0.elapsed().as_millis()
            );
            assert!(
                t0.elapsed() < MOST,
                "{what}: not all at their places within {} s, µm off {off:?}",
                MOST.as_secs()
            );
            pass_async(&w, Duration::from_millis(200)).await;
        }
    };

    // The frames, each by a crew of two whose two walks are sent by both (A3's), Souls 7 and 2, then 8 and 3: both
    // hold it on, one on each post, until beams brace it (#5067: two holders keep an unbraced frame standing).
    for (frame, slot, front, other) in [(fa, "upright_a", 6, 1), (fb, "upright_b", 7, 2)] {
        let (f0, f1) = frame_ends(where_is(&w, frame).2);
        walk_all(&mut souls, &[(front, f0), (other, f1)], "to the frame").await;
        let c = crew(&mut souls, &[front, other]).await;
        let got = souls[front].act("part:take", c, part(frame)).await;
        assert_eq!(got.kind, 1, "frame taken: {got:?}");
        let now = crew_now(&w, w.souls[front], w.souls[other]);
        for (f0, f1) in frame_legs(now, frame_ends(slot_of(bay, slots[slot]))) {
            // Led by its front ([`heading_walk`]); the world keeps the other in its place.
            let got = souls[front].act("eden:walk", g, heading_walk(f0, f1)).await;
            assert_eq!(got.kind, 1, "the frame to the bay, its front: {got:?}");
            settled(&w, w.souls[other], f1, "the frame to the bay");
            walk_all(&mut souls, &[(other, f1)], "the frame to the bay").await;
        }
        let got = souls[front]
            .act("part:put", c, in_slot(bay, slots[slot]))
            .await;
        assert_eq!(got.kind, 1, "frame seated in {slot}: {got:?}");
        // #5067: seated, its crew still holds it, each carrier on its grip.
        let (a, b) = (body_of(&w, w.souls[front]), body_of(&w, w.souls[other]));
        let held = grips_said(&w, c, |p, _| p == "souls:held");
        assert_eq!(held.1, [a, b], "frame in {slot}: both hold it");
        // (A holder's leave of it now would be kept and the frame taken down first: the fifth order.)
        // Each holder walks round to beside its end, its hands on that end (E209). The beams' puts wait for the world to
        // have ended those walks: a holder still on its way round stood where a beam is set in (`site.occupied`, a load
        // race on a busy runner).
        at_stances(&w, c, frame, slot);
        hands_on_the_end_held_from(&w, c, frame);
    }

    // Each beam by the front's commands alone. The crew's places at the take, in the carry's frame from its middle
    // (`[along, across]`, +along toward the front, +across to the west while the length runs along +z).
    // Each side beside its own grip (the first to join at the one nearer the back), 0.45 m off the beam's middle line.
    let sides = [[-400_000, 450_000], [400_000, 450_000]];
    let at_frame = |mid: Vec3, h: [i64; 2], p: [i64; 2]| {
        let o = worldd::engine::on_plan(p, h);
        v3(mid.x + o[0], 0, mid.z + o[1])
    };
    let turned = [866_025, 500_000];
    for (beam, slot, members) in [
        (beams[0], "beam_low_l", vec![0, 3, 4, 5]),
        (beams[1], "beam_high_l", vec![0, 3]),
    ] {
        let n = members.len();
        let places = |mid: Vec3, h: [i64; 2]| {
            let mut v = vec![at_frame(mid, h, [ALONG, 0]), at_frame(mid, h, [-ALONG, 0])];
            v.extend(sides[..n - 2].iter().map(|p| at_frame(mid, h, *p)));
            v
        };
        let start = where_is(&w, beam).2;
        let walks: Vec<(usize, Vec3)> =
            members.iter().copied().zip(places(start, [0, M])).collect();
        walk_all(&mut souls, &walks, "to the beam").await;
        let c = crew(&mut souls, &members).await;
        let got = souls[0].act("part:take", c, part(beam)).await;
        assert_eq!(got.kind, 1, "beam taken: {got:?}");
        let crew_bodies: Vec<Id> = members.iter().map(|k| body_of(&w, w.souls[*k])).collect();
        // Only the front walks from here, naming the load's heading at its goal.
        let s = slot_of(bay, slots[slot]);
        let staged = v3(s.x - 4_500_000, 0, s.z);
        let mouth = v3(s.x - BEAM_MOUTH, 0, s.z);
        for (mid, h, what) in [
            (staged, turned, "turned 60 degrees, west of the bay"),
            (
                mouth,
                [0, M],
                "square at the bay's mouth, along the slot's line",
            ),
        ] {
            let want = places(mid, h);
            let mut walk = to(want[0]);
            walk.insert(3, Value::Array(vec![int(h[0]), int(h[1])]));
            let got = souls[0].act("eden:walk", g, walk).await;
            assert_eq!(got.kind, 1, "the front's walk, {what}: {got:?}");
            let took = settle(
                &crew_bodies
                    .iter()
                    .copied()
                    .zip(want.iter().copied())
                    .collect::<Vec<_>>(),
                what,
            )
            .await;
            let (f, k) = (body_at(&w, crew_bodies[0]), body_at(&w, crew_bodies[1]));
            println!(
                "crew of {n}, {what}: all at their places {} ms after the front's walk; the back {} mm east and {} mm \
                 south of the front",
                took.as_millis(),
                (k.x - f.x) / 1000,
                (k.z - f.z) / 1000
            );
        }
        // Its last 0.3 m the back closes by two thirds a second: square on the slot's line within 5 s of world time
        // (25 reads 0.2 s apart).
        let mut reads = 0;
        let across = loop {
            let (f, k) = (body_at(&w, crew_bodies[0]), body_at(&w, crew_bodies[1]));
            reads += 1;
            if (f.x - k.x).abs() < 50_000 || reads > 25 {
                break k.x - f.x;
            }
            pass_async(&w, Duration::from_millis(200)).await;
        };
        println!(
            "crew of {n}: the back {} mm across from the front, on the slot's line",
            across / 1000
        );
        assert!(
            across.abs() < 50_000,
            "square on the slot's line: the back {} mm across from the front",
            across / 1000
        );
        // #6994: where the crew stands once the world has brought it to rest, not a sample of it still closing on its
        // places (within 0.3 m above) or still walking its set-in after the put's answer: how far a body had got when
        // it was read depended on the runner's speed, not on the world.
        let seen: Vec<Vec3> = crew_bodies.iter().map(|b| body_at(&w, *b)).collect();
        let before = bodies_settled(&w, &crew_bodies, "before the set-in");
        let moved = |a: &[Vec3], b: &[Vec3]| {
            a.iter()
                .zip(b)
                .map(|(p, q)| apart_mm(*p, *q))
                .collect::<Vec<_>>()
        };
        println!(
            "crew of {n}: moved {:?} mm from first read to rest, before the set-in",
            moved(&seen, &before)
        );
        let got = souls[0].act("part:put", c, in_slot(bay, slots[slot])).await;
        println!(
            "crew of {n} seats beam {} in {slot}: {got:?}",
            beam.counter()
        );
        assert_eq!(got.kind, 1, "beam seated in {slot}");
        let seen: Vec<Vec3> = crew_bodies.iter().map(|b| body_at(&w, *b)).collect();
        let after = bodies_settled(&w, &crew_bodies, "after the set-in");
        println!(
            "crew of {n}: moved {:?} mm from the put's answer to rest",
            moved(&seen, &after)
        );
        // #5067: on the set-in track the front and the back stood and each side walked beside the beam, as far east
        // as it went.
        // Where each carrier stands, µm: on the test clock the same every run (#6999).
        println!(
            "crew of {n}: carriers at {:?}",
            crew_bodies
                .iter()
                .map(|b| {
                    let p = body_at(&w, *b);
                    [p.x, p.z]
                })
                .collect::<Vec<_>>()
        );
        let went = where_is(&w, beam).2.x - (before[0].x + before[1].x) / 2;
        for k in 0..crew_bodies.len() {
            let dx = after[k].x - before[k].x;
            println!(
                "crew of {n}: carrier {k} went {} mm east; the beam {} mm",
                dx / 1000,
                went / 1000
            );
            let want = if k < 2 { 0 } else { went };
            assert!(
                (dx - want).abs() <= 30_000,
                "carrier {k} went {dx} µm; the beam {went} µm"
            );
        }
        // A hold for each carrier, let go of as the beam is seated.
        let (phase, holding) = grips_said(&w, c, |p, _| p == "souls:released");
        assert_eq!(
            (phase.as_str(), holding),
            ("souls:released", crew_bodies.clone())
        );
        for k in &members {
            let got = souls[*k].act("activity:leave", c, BTreeMap::new()).await;
            assert_eq!(got.kind, 1, "Soul {} leaves the crew: {got:?}", k + 1);
        }
        assert_eq!(
            where_is(&w, beam).1,
            Some(slots[slot]),
            "the beam is in {slot}"
        );
        // The sides step off the next beam's way.
        let off: Vec<(usize, Vec3)> = members[2..]
            .iter()
            .enumerate()
            .map(|(j, k)| (*k, v3(s.x - 8 * M, 0, s.z - 6 * M - j as i64 * M)))
            .collect();
        walk_all(&mut souls, &off, "the sides step away").await;
    }
    let downs = logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == "souls:carry-set-down")
        .count();
    assert_eq!(downs, 0, "no carry broke off");
}

/// The members of crew `crew` as the served tree holds them (its membership links), or `None` once its node is gone.
fn tree_members(w: &Seeded, crew: Id) -> Option<usize> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let h = t.handle(crew)?;
    Some(
        t.links_of(h)
            .unwrap_or(&[])
            .iter()
            .filter(|e| t.ty(e).as_str() == replica::activity::MEMBER)
            .count(),
    )
}

/// The coordinator's decision of 28 Nov (N4): a member who retires leaves its crew; then the rules of a holder letting
/// go. Frame A is seated in `upright_a` by Souls 1 and 2, both holding it (a 12 ft frame's hold crew is two). Soul 1
/// retires: it is no longer in the crew (the tree says one member), and Soul 2 alone does not hold the frame up, so it
/// is laid down beside the bay; the bay then takes frame B from Souls 3 and 4 (before, it was refused `support.holders`
/// naming frame A). Soul 2 retires too: its crew ends, its node gone. Started again from its log, the world has no crew
/// left on frame A, and frame A lies where it was laid.
#[test]
fn a_holder_who_retires_leaves_its_crew_and_the_part_is_laid_down_and_the_crew_ends() {
    let d = scratch("retirecrew");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 4, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa, fb) = (
        im.nodes["site-bay"],
        im.nodes["yard-frame-1"],
        im.nodes["yard-frame-2"],
    );
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (a, b): (usize, usize), (pa, pb): (Vec3, Vec3), what: &str| {
        let legs = frame_legs(crew_now(&w, hands[a].soul, hands[b].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            if led {
                hands[a].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[a].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[b].soul, pb, what);
                hands[b].walk_to(g, pb);
                let y = socket_end(&mut hands[b].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            hands[a].walk_to(g, pa);
            hands[b].walk_to(g, pb);
            let (x, y) = (socket_end(&mut hands[a].s), socket_end(&mut hands[b].s));
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let crew = |hands: &mut [Hand], (a, b): (usize, usize)| {
        let body = body_of(&w, w.souls[b]);
        let got = hands[a].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offered: {got:?}");
        let made = created_by(&w, &got.entries, "mars:carry_activity@");
        assert_eq!(
            hands[b].act("activity:accept", made, BTreeMap::new()).kind,
            1
        );
        made
    };
    let slot_at = |k: &str| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == slots[k])
            .unwrap()
            .1
    };
    // A crew of `ab` takes frame `f` where it stands and puts it in `slot`, both holding it.
    let seat = |hands: &mut [Hand], ab: (usize, usize), f: Id, slot: &str| {
        both(
            hands,
            ab,
            frame_ends_of(&w, f),
            &format!("to {}", f.counter()),
        );
        let c = crew(hands, ab);
        let got = hands[ab.0].act("part:take", c, BTreeMap::from([(1, f.to_value())]));
        assert_eq!(got.kind, 1, "taken: {got:?}");
        both(hands, ab, frame_ends(slot_at(slot)), &format!("to {slot}"));
        let got = hands[ab.0].act(
            "part:put",
            c,
            BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]),
        );
        assert_eq!(got.kind, 1, "put in {slot}: {got:?}");
        c
    };
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    let retire = |hands: &mut [Hand], k: usize| {
        let body = body_of(&w, w.souls[k]);
        hands[k].send_to(answers::LEAVE, None, BTreeMap::new());
        let got = socket_end(&mut hands[k].s);
        assert_eq!(got.kind, 1, "Soul {} retires: {got:?}", k + 1);
        left_the_world(&w, body, "a retire");
        got
    };

    let c = seat(&mut hands, (0, 1), fa, "upright_a");
    assert_eq!(tree_members(&w, c), Some(2), "two hold frame A");
    let got = retire(&mut hands, 0);
    wait("frame A laid down beside the bay", &|| {
        where_is(&w, fa).0 == Some(g)
    });
    let why = whys_caused(&w, &got.entries, "souls:carry-set-down");
    assert!(
        why.contains(&(fa, "souls:holder-retired".into())),
        "the set-down names the retire as its reason: {why:?}"
    );
    let kept = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        t.handle(c)
            .and_then(|h| t.node(h))
            .and_then(|n| match n.fields().get(&sim::structure::F_KEPT) {
                Some(Value::Uint(k)) => Some(*k),
                _ => None,
            })
            .unwrap_or(0)
    };
    assert_eq!(
        kept, 0,
        "the retired share is given back once frame A is laid down"
    );
    println!(
        "Soul 1 retired: frame A lies at {:?}; its crew has {:?} members in the tree",
        where_is(&w, fa).2,
        tree_members(&w, c)
    );
    assert_eq!(tree_members(&w, c), Some(1), "Soul 1 is out of the crew");
    // The bay takes frame B: no hold is left counted for a member who is gone.
    seat(&mut hands, (2, 3), fb, "upright_b");
    assert_eq!(where_is(&w, fb).0, Some(bay), "frame B in upright_b");
    let _ = retire(&mut hands, 1);
    wait("frame A's crew ends", &|| tree_members(&w, c).is_none());
    drop(s);
    // Started again from its log.
    let socket2 = d.join("s2");
    let s2 = serve_with(&w, &socket2, None);
    s2.line("listening ", 120);
    assert_eq!(tree_members(&w, c), None, "no crew left after the restart");
    assert_eq!(where_is(&w, fa).0, Some(g), "frame A where it was laid");
    drop(s2);
}

/// #5378 T8.4: a part that would fall stays held, and the world names who is missing. Frame A is seated in
/// `upright_a` by Souls 1 and 2, both holding it (its hold crew is two). A gateway tells the world every Soul is here,
/// then that Soul 1's client went (the test world's time away is 1.5 s). Soul 1 is taken out of the crew (the tree
/// says one member) with its share of the hold kept, so frame A stays standing in its slot, never laid down; the world
/// says the hold is kept, naming Soul 1 (`souls:hold-kept`, why `souls:member-gone`), and tells the crew
/// (`souls:member-gone`). Then Soul 2's client goes: it is frame A's only holder left, so it stays in the crew holding
/// it, and the world names it missing too. Nobody is moved.
#[test]
fn t8_4_a_part_that_would_fall_stays_held_and_the_world_names_who_is_missing() {
    let d = scratch("gonecrew");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 4, (36, -20), Some(&d.join("entries")));
    let socket = d.join("s");
    let s = serve_env(&w, &socket, None, &[("WORLDD_GONE_AFTER_MS", "1500")]);
    s.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let (bay, fa) = (im.nodes["site-bay"], im.nodes["yard-frame-1"]);
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], (pa, pb): (Vec3, Vec3), what: &str| {
        let legs = frame_legs(crew_now(&w, hands[0].soul, hands[1].soul), (pa, pb));
        let led = legs.len() > 1;
        for (pa, pb) in legs {
            if led {
                hands[0].send("eden:walk", g, heading_walk(pa, pb));
                let x = socket_end(&mut hands[0].s);
                assert_eq!(x.kind, 1, "{what}: {x:?}");
                settled(&w, hands[1].soul, pb, what);
                hands[1].walk_to(g, pb);
                let y = socket_end(&mut hands[1].s);
                assert_eq!(y.kind, 1, "{what}: {y:?}");
                continue;
            }
            hands[0].walk_to(g, pa);
            hands[1].walk_to(g, pb);
            let (x, y) = (socket_end(&mut hands[0].s), socket_end(&mut hands[1].s));
            assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
        }
    };
    let slot_at = |k: &str| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == slots[k])
            .unwrap()
            .1
    };
    both(&mut hands, frame_ends_of(&w, fa), "to frame A");
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body_of(&w, w.souls[1]).to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let c = created_by(&w, &got.entries, "mars:carry_activity@");
    assert_eq!(hands[1].act("activity:accept", c, BTreeMap::new()).kind, 1);
    let got = hands[0].act("part:take", c, BTreeMap::from([(1, fa.to_value())]));
    assert_eq!(got.kind, 1, "taken: {got:?}");
    both(&mut hands, frame_ends(slot_at("upright_a")), "to upright_a");
    let got = hands[0].act(
        "part:put",
        c,
        BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots["upright_a"]))]),
    );
    assert_eq!(got.kind, 1, "put in upright_a: {got:?}");
    assert_eq!(tree_members(&w, c), Some(2), "two hold frame A");
    let stood: Vec<Vec3> = (0..2)
        .map(|k| where_is(&w, body_of(&w, w.souls[k])).2)
        .collect();

    // The gateway: every Soul here, then Soul 1's client goes.
    let grant = |soul: Id| {
        let scope = replica::encode::to_hex(&soul.scope().0);
        format!("soul-{scope}-{}", soul.counter())
    };
    let mut gw = connect_socket(&socket);
    let tell = |gw: &mut UnixStream, rows: &[(usize, bool)], whole: bool| {
        let rows: Vec<(String, bool)> =
            rows.iter().map(|(k, h)| (grant(w.souls[*k]), *h)).collect();
        let f = worldd::away::frame(&rows, whole);
        gw.write_all(&u32::try_from(f.len()).unwrap().to_be_bytes())
            .unwrap();
        gw.write_all(&f).unwrap();
    };
    tell(&mut gw, &[(0, true), (1, true), (2, true), (3, true)], true);
    tell(&mut gw, &[(0, false)], false);
    let kept_naming = |soul: Id| {
        logged(&w)
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .any(|ev| {
                ev.name.as_str() == "souls:hold-kept"
                    && ev.fields.get(&3)
                        == Some(&Value::Text(Name::new("souls:member-gone").unwrap()))
                    && ev
                        .fields
                        .get(&4)
                        .and_then(|v| replica::effects::read_id(v).ok())
                        == Some(soul)
            })
    };
    let wait = |what: &str, done: &dyn Fn() -> bool| {
        let end = Instant::now() + Duration::from_secs(30);
        while !done() {
            assert!(Instant::now() < end, "{what}");
            std::thread::sleep(Duration::from_millis(200));
        }
    };
    wait("the hold kept, naming Soul 1", &|| kept_naming(w.souls[0]));
    assert_eq!(tree_members(&w, c), Some(1), "Soul 1 is out of the crew");
    assert_eq!(
        where_is(&w, fa).0,
        Some(bay),
        "frame A still stands in its bay"
    );
    let gone: Vec<Id> = logged(&w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == replica::activity::MEMBER_GONE)
        .filter_map(|ev| replica::effects::read_id(&ev.fields[&3]).ok())
        .collect();
    assert_eq!(gone, vec![w.souls[0]], "the crew is told Soul 1 is gone");
    println!("t8.4: Soul 1 out of the crew, frame A held on by Soul 2 and the kept share");

    // Soul 2, the only holder left, goes too: it stays holding, named missing; frame A stays.
    tell(&mut gw, &[(1, false)], false);
    wait("the hold kept, naming Soul 2", &|| kept_naming(w.souls[1]));
    assert_eq!(tree_members(&w, c), Some(1), "Soul 2 still holds frame A");
    assert_eq!(
        where_is(&w, fa).0,
        Some(bay),
        "frame A still stands in its bay"
    );
    let now: Vec<Vec3> = (0..2)
        .map(|k| where_is(&w, body_of(&w, w.souls[k])).2)
        .collect();
    // Not walked anywhere: a holder's stance settles by millimetres as its hold ends (as at its own leave).
    for (a, b) in now.iter().zip(&stood) {
        let off = ((a.x - b.x).pow(2) + (a.z - b.z).pow(2)).isqrt();
        assert!(off < 50_000, "nobody was moved: {now:?} {stood:?}");
    }
    println!("t8.4: Soul 2 stays holding frame A, named missing");
    drop(gw);
    drop(s);
}

/// FOR-FABLE 10, a raise into a slot that declares a turn: the deck bay's `upright_b` declares a quarter turn (this
/// test's copy of its entry). The 12 ft frame lies at it as [`a_frame_turned_a_half_turn_is_raised_into_upright_b_the_same_either_way`]
/// lays it, which stood up faces as the bay's frames do (a half turn from them, the same either way): neither the
/// slot's turn nor its half turn, so the raise is refused `raise.not-at-slot` before anything moves, naming the turn the
/// slot expects.
#[test]
fn a_frame_turned_as_the_bay_is_not_raised_into_a_slot_that_declares_a_quarter_turn() {
    use sim::activity::carry::raise::{SIDE, Spec};
    let d = scratch("raiseturned");
    let (facts, _) = yard_world(&d);
    // The deck bay's `upright_b` declares a quarter turn (FOR-FABLE 10), in this test's copy of its entry.
    let path = d.join("entries/deck_bay.json");
    let mut entry = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    if let json::Value::Obj(top) = &mut entry
        && let Some((_, json::Value::Obj(slots))) = top.iter_mut().find(|(k, _)| k == "slots")
        && let Some((_, json::Value::Obj(b))) = slots.iter_mut().find(|(k, _)| k == "upright_b")
    {
        b.push(("turn_mdeg".into(), json::Value::Int(90_000)));
    }
    std::fs::write(&path, entry.to_json()).unwrap();
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xab);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    let g = w.ground;
    let kind = |prefix: &str| {
        Name::new(rules.kinds.keys().find(|k| k.starts_with(prefix)).unwrap()).unwrap()
    };
    let place = |prefix: &str, at: Vec3, q: Quat| Op::Place {
        name: 1,
        kind: kind(prefix),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: at,
            orientation: q,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    let got = creator_edit(place(
        "mars:deck_bay@",
        Vec3::new(56 * M, 0, -24 * M),
        Quat::IDENTITY,
    ));
    assert_eq!(got.kind, 1, "a deck bay: {got:?}");
    // Its slots by number, in its entry's order.
    let deck: BTreeMap<String, u64> =
        match json::parse(&std::fs::read_to_string(d.join("entries/deck_bay.json")).unwrap())
            .unwrap()
            .get("slots")
        {
            Some(json::Value::Obj(o)) => o
                .iter()
                .enumerate()
                .map(|(k, (n, _))| (n.clone(), k as u64 + 1))
                .collect(),
            _ => panic!("its slots"),
        };
    let slots = deck;
    let bay = got.names[&1];
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let points =
        sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap()).unwrap();
    let at = |k: u64| points.iter().find(|(n, _)| *n == k).unwrap().1;
    let ub = at(slots["upright_b"]);
    drop(copy);
    // Lying on its face at upright_b, its length along +z from its foot (outward from the bay), turned so its own x runs
    // along -x: stood up, it faces opposite to the slot (#5067: the 12 ft frame raised with its top away from the bay).
    let spec = Spec::of(
        &json::parse(&std::fs::read_to_string(d.join("entries/rack_upright_12ft.json")).unwrap())
            .unwrap(),
    )
    .unwrap();
    let half = 759_250_125;
    let lie = Quat::from_yaw_mdeg(180_000)
        .unwrap()
        .then(Quat::new(half, -half, 0, 0).unwrap())
        .unwrap();
    let foot = Vec3::new(ub.x + 80_000, spec.half_thick, ub.z);
    let got = creator_edit(place("mars:rack_upright_12ft@", foot, lie));
    assert_eq!(got.kind, 1, "a frame lying: {got:?}");
    let frame = got.names[&1];

    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // The lifter beside its top end, the footer beside its base on the other side.
    let beside = spec.half_width + SIDE;
    let stations = [
        v3(foot.x - beside, 0, foot.z + spec.height),
        v3(foot.x + beside, 0, foot.z),
    ];
    for (k, p) in stations.iter().enumerate() {
        hands[k].walk_to(g, *p);
    }
    for h in hands.iter_mut() {
        let e = socket_end(&mut h.s);
        assert_eq!(e.kind, 1, "to its raise station: {e:?}");
    }
    let body = body_of(&w, w.souls[1]);
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![body.to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    assert_eq!(
        hands[1].act("activity:accept", crew, BTreeMap::new()).kind,
        1
    );
    let into = |k: u64| {
        BTreeMap::from([
            (1, frame.to_value()),
            (4, bay.to_value()),
            (5, Value::Uint(k)),
        ])
    };
    let got = hands[0].act("part:raise", crew, into(slots["upright_b"]));
    println!("raised into upright_b, which declares a quarter turn: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "raise.not-at-slot"),
        "{got:?}"
    );
    assert!(
        got.detail
            .contains("turned 90000 millidegrees from the bay's frames"),
        "names the slot's turn: {got:?}"
    );
}

#[path = "edit_served/outline_slots.rs"]
mod outline_slots;

/// Where a deck bay's beam carriers stand along the beam as the bay is built, mm from the bay's middle: beyond the
/// beam's ends, outside the frames and clear of the frames' holders (#6940). A holder stands beside its frame's edge,
/// 1,448 mm out. A body holding a part is never stepped aside, so a carrier's place keeps the walk's room for two
/// bodies (`sim::unstick::APART`, 315 mm) from it: 332 mm here, within a grip's reach of the lying beam's end. It was
/// 1,547 mm, 100 mm from the holder, reached only because the world stepped the holder aside, off its frame.
const BAY_BEAM_END: i64 = 1_780;
/// How far outside its frame's line a holder stands while the bay is taken down, mm (#6940): the beams' carriers
/// stand at the seated beams' ends, 100 mm outside that line (a seated beam's grip is out of reach from further),
/// so the holders stand clear of them, 0.4 m off, still within a grip's reach of the frame's edge.
const HOLDER_OUT: i64 = 500;

/// `z`, a frame's line, moved [`HOLDER_OUT`] away from the bay's middle.
fn outside(z: i64) -> i64 {
    z + z.signum() * HOLDER_OUT
}

/// What a fork's history holds of node `id` now: its kind's pin and its fields' bytes, from the fork's newest checkpoint
/// and every record after it applied under the header it keeps (each must apply).
fn fork_node(dir: &Path, id: Id) -> (String, Vec<u8>) {
    let header =
        replica::effects::Header::read(&std::fs::read(dir.join("header")).unwrap()).unwrap();
    let r = sim::checkpoint::restore(&dir.join("checkpoints"))
        .unwrap()
        .expect("the fork's checkpoint");
    let record = r.root.record;
    let mut copy = replica::apply::Replica::restored(header, r.tree, r.root.version.sequence);
    let found = sim::log::recover(&std::fs::read(dir.join("log")).unwrap()).unwrap();
    for bytes in found.after(record) {
        if !sim::recorder::is_input(bytes) {
            copy.apply(&replica::effects::Part::read(bytes).unwrap())
                .expect("the fork's log applies");
        }
    }
    let t = copy.tree();
    let n = t.node(t.handle(id).expect("the node")).unwrap();
    (
        n.kind().as_str().to_owned(),
        encode(&Value::Map(n.fields().clone())).unwrap(),
    )
}

/// The pin of each `plain` name a line of pins names (`kinds defined: <n> [<pin>, ...]`).
fn pin_in(line: &str, plain: &str) -> Name {
    let at = format!("{plain}@");
    let start = line
        .find(&at)
        .unwrap_or_else(|| panic!("{plain} in {line}"));
    let end = line[start..]
        .find([',', ']'])
        .map_or(line.len(), |e| start + e);
    Name::new(&line[start..end]).unwrap()
}

/// #6802: a world made from a template (a fork) gets the release's new kinds. The `empty` template is published on a
/// library of the body and `eden:railing`; the release's adds `eden:part`, a group gesture and a new thing kind,
/// `eden:trial_railing` (the railing's entry under another name: a thing kind that is no rack part), and changes the
/// railing's entry. The fork's creator places a railing; then the release's move: `entries plan` lists the three as
/// added and no change
/// (the fork's railing is kept, its `boot` pins it), `entries stage` and the deploy's swap put them in the fork's
/// entries, and the next start defines them in its history. The creator's place of the new thing kind and of a part
/// (`label`'s place of `eden:part`, without its words) commit; before the move both are refused `edit.kind-unknown`.
/// The railing placed before keeps its pin and its bytes, `header` and `boot` are the same bytes, the log before the
/// move is unchanged record for record and the whole log applies; a second start defines nothing again.
#[test]
fn a_fork_gets_the_releases_new_kinds_at_its_move_and_defines_them_at_its_start() {
    let d = scratch("fk6802");
    let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let (old, release) = (d.join("old"), d.join("release"));
    for f in [&old, &release] {
        std::fs::create_dir_all(f).unwrap();
        std::fs::copy(content.join("body/humanoid.json"), f.join("humanoid.json")).unwrap();
    }
    let railing = std::fs::read_to_string(content.join("street/railing.json")).unwrap();
    std::fs::write(old.join("railing.json"), &railing).unwrap();
    std::fs::write(
        release.join("railing.json"),
        railing.replacen("never leaned on.", "never leaned on, changed.", 1),
    )
    .unwrap();
    std::fs::write(
        release.join("trial_railing.json"),
        railing.replacen("\"eden:railing\"", "\"eden:trial_railing\"", 1),
    )
    .unwrap();
    std::fs::copy(content.join("places/part.json"), release.join("part.json")).unwrap();
    // A group Soul Action too: a child of the open ground's kind, which changes no pin the fork's header holds.
    std::fs::create_dir_all(release.join("greetings")).unwrap();
    std::fs::copy(
        content.join("greetings/wave_together.json"),
        release.join("greetings/wave_together.json"),
    )
    .unwrap();
    // New world, as the placement makes one: the template seeded and published on the earlier library, then forked.
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = format!("{root}/worlds/templates/empty/facts.json");
    let text = std::fs::read_to_string(&facts).unwrap();
    let ground = import_eden::load(&text).expect("loads").nodes["ground"];
    let (support, out, dir) = (d.join("support"), d.join("out"), d.join("w"));
    let run = |args: &[&std::ffi::OsStr]| {
        let o = Command::new(env!("CARGO_BIN_EXE_worldd"))
            .args(args)
            .output()
            .expect("worldd runs");
        assert!(
            o.status.success(),
            "{args:?}: {}",
            String::from_utf8_lossy(&o.stderr)
        );
    };
    run(&[
        "seed".as_ref(),
        "--facts".as_ref(),
        facts.as_ref(),
        "--entries".as_ref(),
        old.as_ref(),
        "--souls".as_ref(),
        "0".as_ref(),
        "--at".as_ref(),
        "0,0".as_ref(),
        "--dir".as_ref(),
        support.as_ref(),
    ]);
    templates::publish_facts(
        &text,
        &out,
        "empty",
        Some(&support),
        Scope([0x5a; 16]),
        vec![7; 32],
        1_795_000_000_000_000,
    )
    .expect("the template is published");
    let template = out.join("empty");
    let through = format!("{}:1", "ab".repeat(16));
    run(&[
        "fork".as_ref(),
        "--from".as_ref(),
        template.join("ckpt").as_ref(),
        "--template".as_ref(),
        template.as_ref(),
        "--to".as_ref(),
        dir.as_ref(),
        "--through".as_ref(),
        through.as_ref(),
        "--scope".as_ref(),
        "cd".repeat(16).as_ref(),
    ]);
    let header =
        replica::effects::Header::read(&std::fs::read(dir.join("header")).unwrap()).unwrap();
    let pinned = |plain: &str| {
        header
            .kinds
            .iter()
            .find(|k| replica::world_model::plain(k.as_str()) == plain)
            .cloned()
    };
    assert!(pinned("eden:part").is_none() && pinned("eden:trial_railing").is_none());
    let railing_pin = pinned("eden:railing").expect("the railing is pinned");
    let w = Seeded {
        dir: dir.clone(),
        souls: Vec::new(),
        // The fork's lineage, which its intents' basis names.
        root: Id::new(Scope([0xcd; 16]), 0).unwrap(),
        zone: header.zone,
        ground,
        wall: railing_pin.clone(),
    };
    let (_, creator) = creator(0xab);
    // The creator's place of `kind` at (x m, 5 m) on the ground, its answer (planned against the newest version seen).
    let place = |w: &Seeded, world: &mut UnixStream, sequence: &mut u64, kind: &Name, x: i64| {
        let mut planned = 0;
        loop {
            *sequence += 1;
            let op = Op::Place {
                name: 1,
                kind: kind.clone(),
                parent: Ref::Node(ground),
                at: Spot {
                    slot: None,
                    position: Vec3::new(x * M, 0, 5 * M),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            };
            let bytes = edit_intent(w, creator, *sequence, planned, op);
            world
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            world.write_all(&bytes).unwrap();
            let got = socket_answer(world);
            planned = planned.max(got.version);
            if got.reason != "edit.stale" {
                println!("place {}: {got:?}", kind.as_str());
                return got;
            }
        }
    };
    let mut sequence = 0;
    let placed = {
        let s = serve_with(&w, &d.join("s1"), None);
        s.line("listening ", 300);
        let mut world = connect_socket(&d.join("s1"));
        let got = place(&w, &mut world, &mut sequence, &railing_pin, 3);
        assert_eq!(got.kind, 1, "a railing placed before the move: {got:?}");
        got.names[&1]
    };
    let before = fork_node(&dir, placed);
    let (header_bytes, boot) = (
        std::fs::read(dir.join("header")).unwrap(),
        std::fs::read(dir.join("boot")).unwrap(),
    );
    let records = sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records;
    let unmoved = d.join("unmoved");
    assert!(
        Command::new("cp")
            .arg("-R")
            .arg(&dir)
            .arg(&unmoved)
            .status()
            .unwrap()
            .success()
    );

    // The release's move (A6): the added kinds listed and no change, though the release changed the fork's railing.
    let (status, said) = entries_cmd("plan", &dir, &release);
    println!("plan: {said}");
    assert_eq!(status, 0, "{said}");
    assert!(
        said.contains("entries: w: add eden:part ")
            && said.contains("entries: w: add eden:trial_railing ")
            && said.contains("entries: w: add eden:wave_together ")
            && !said.contains(" change ")
            && said.contains("a fork's boot pins them, kept as they are: eden:railing"),
        "{said}"
    );
    let (status, said) = entries_cmd("stage", &dir, &release);
    assert_eq!(status, 0, "{said}");
    supervisor::deploy::swap_entries(&dir, true).unwrap();

    // The next start defines them (A1, A7): the creator places each.
    let (trial, part) = {
        let s = serve_with(&w, &d.join("s2"), None);
        let activities = s.line("activities: ", 300);
        assert!(
            activities.contains("eden:wave_together_activity"),
            "{activities}"
        );
        let line = s.line("kinds defined: ", 300);
        println!("{line}");
        let _ = pin_in(&line, "eden:wave_together_activity");
        let (trial, part) = (
            pin_in(&line, "eden:trial_railing"),
            pin_in(&line, "eden:part"),
        );
        let mut world = connect_socket(&d.join("s2"));
        let got = place(&w, &mut world, &mut sequence, &trial, 8);
        assert_eq!(got.kind, 1, "the new thing kind is placed: {got:?}");
        let got = place(&w, &mut world, &mut sequence, &part, 13);
        assert_eq!(got.kind, 1, "a part is placed: {got:?}");
        (trial, part)
    };
    // A2: the railing placed before keeps its pin and its bytes; header and boot are the same bytes; the log before the
    // move is unchanged and the whole log applies.
    assert_eq!(fork_node(&dir, placed), before, "the railing placed before");
    assert_eq!(std::fs::read(dir.join("header")).unwrap(), header_bytes);
    assert_eq!(std::fs::read(dir.join("boot")).unwrap(), boot);
    let after = sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records;
    assert!(after.len() > records.len(), "the definitions are logged");
    assert_eq!(
        after[..records.len()],
        records[..],
        "the log before the move"
    );

    // A3: a second start defines nothing again.
    {
        let s = serve_with(&w, &d.join("s3"), None);
        let line = s.line("kinds added since the world's header: ", 300);
        println!("{line}");
        assert!(
            line.contains(": 0 to define at the first tick []"),
            "{line}"
        );
        s.line("listening ", 300);
    }

    // Before the move (the copy taken then), each is refused `edit.kind-unknown`.
    let w = Seeded { dir: unmoved, ..w };
    let s = serve_with(&w, &d.join("s4"), None);
    s.line("listening ", 300);
    let mut world = connect_socket(&d.join("s4"));
    for kind in [&trial, &part] {
        let got = place(&w, &mut world, &mut sequence, kind, 18);
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, "edit.kind-unknown"),
            "before the move: {got:?}"
        );
    }
    drop(s);
    let _ = std::fs::remove_dir_all(&d);
}
