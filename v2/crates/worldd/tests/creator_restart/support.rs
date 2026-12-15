// Public-process helpers copied from edit_served.rs at defabec1c.
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex, Weak};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use futures_util::{SinkExt, StreamExt};
use gatewayd::receipts::Receipts;
use gatewayd::token::{Grant, Token, Tokens};
use gatewayd::{Gateway, Log, resume, socket, world_link};
use replica::edit::wire::{VERB, parameters};
use replica::edit::{Op, Ref, Spot};
use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Hello, Intent, PROTOCOL};
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json;
use replica::world_model::Audience;
use tokio::net::TcpStream;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::{MaybeTlsStream, WebSocketStream};

#[path = "../world_child/mod.rs"]
mod world_child;
use world_child::SpawnWorld;

type Ws = WebSocketStream<MaybeTlsStream<TcpStream>>;

const BUILD: [u8; 4] = [0x12, 0x20, 0xab, 0xcd];

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

struct Served {
    child: Arc<Mutex<Child>>,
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
        let mut child = self.child.lock().unwrap_or_else(|e| e.into_inner());
        let _ = child.kill();
        let _ = child.wait();
    }
}

struct Seeded {
    dir: PathBuf,
    root: Id,
    ground: Id,
    /// The worldd serving this world now (`serve_env`), so a read of what it serves waits while it runs.
    serving: Mutex<Weak<Mutex<Child>>>,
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
    Seeded {
        dir,
        root,
        ground,
        serving: Mutex::new(Weak::new()),
    }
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

fn serve_env(w: &Seeded, socket: &Path, bucket: Option<&Path>, envs: &[(&str, &str)]) -> Served {
    let mut command = Command::new(env!("CARGO_BIN_EXE_worldd"));
    command.envs(envs.iter().copied());
    command
        .args(["serve", "--dir"])
        .arg(&w.dir)
        .arg("--socket")
        .arg(socket);
    if let Some(bucket) = bucket {
        command
            .arg("--store")
            .arg(format!("folder:{}", bucket.display()));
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
    let child = Arc::new(Mutex::new(child));
    *w.serving.lock().unwrap() = Arc::downgrade(&child);
    Served { child, lines }
}

/// The file `views/<path>` of `w`, once its public stream has written it: worldd listens before the stream's first
/// flush (#8424), so it is waited for as long as the worldd serving `w` runs. A worldd that ended, or none serving, is
/// a failure that says so.
fn served_file(w: &Seeded, path: &Path) -> Vec<u8> {
    let at = w.dir.join("views").join(path);
    loop {
        match std::fs::read(&at) {
            Ok(bytes) => return bytes,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => panic!("{}: {e}", at.display()),
        }
        let ended = match w.serving.lock().unwrap().upgrade() {
            Some(child) => child
                .lock()
                .unwrap()
                .try_wait()
                .expect("worldd's state")
                .map(|status| format!("worldd ended ({status})")),
            None => Some("no worldd serves this world".to_owned()),
        };
        if let Some(why) = ended {
            panic!("{why} before its public stream wrote {}", at.display());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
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
    let records = sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records;
    let first = records
        .iter()
        .find(|record| !sim::recorder::is_input(record))
        .expect("the served log has a part");
    let first = replica::effects::Part::read(first).expect("a non-input log record is a part");
    let path = PathBuf::from(replica::stream::header_path(&prefix))
        .with_file_name(replica::encode::to_hex(&first.header));
    let header = replica::effects::Header::read(
        &served_file(w, &path),
    )
    .expect("a canonical served header");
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
    tokio::spawn(world_link::run(gw.clone(), socket.to_owned()));
    let tcp = tokio::net::TcpListener::bind((std::net::Ipv4Addr::LOCALHOST, 0))
        .await
        .unwrap();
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

async fn send(ws: &mut Ws, bytes: Vec<u8>) -> (Got, Duration) {
    let t = Instant::now();
    put(ws, bytes).await;
    let got = read_answer(&next(ws).await);
    println!(
        "receipt version={} entries={:?} detail={}",
        got.version, got.entries, got.detail
    );
    (got, t.elapsed())
}

fn creator(n: u8) -> (Id, Actor) {
    let id = Id::new(Scope([n; 16]), 1).unwrap();
    (id, Actor::Creator(id))
}

fn v3(x: i64, y: i64, z: i64) -> Vec3 {
    Vec3::new(x, y, z)
}

fn refused_as(got: &Got, reason: &str, what: &str) {
    assert_eq!(got.kind, 2, "{what}: {got:?}");
    assert_eq!(got.reason, reason, "{what}: {got:?}");
}
