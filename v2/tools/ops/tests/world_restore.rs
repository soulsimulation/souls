//! #6590 A2 and A3: a placed world's folder rebuilt from the bucket alone (`ops world-restore`). A `worldd serve` world
//! with one Soul walks and ships its log and its own stores to folders standing in for the bucket (as `o12-restore.sh`
//! does); it is killed and its folder deleted. It is on a store generation (a reseed's label) and holds a creator's
//! uploads, a kept one and a held one: both come back, and the restore finds the label with no `--generation` (#6752). `world-restore` writes a new folder from the bucket and the seed's
//! support files (the release's bundle, for an imported world), all but the world's `facts.json` and `world.json`, which
//! come back byte for byte from the bucket alone (#7797). Started with no store it prints the state hash the lost
//! world had at its last shipped record and answers the Soul's next act with a receipt; the tool wrote nothing to
//! either store. Restored again and started with the store, it takes the next epoch, and the lost writer's next write
//! is refused (`claim-taken`). No host, bucket or service is touched.
//!
//! The lost writer: a killed process holds no claim, so it is played by one the test takes right after the kill, as
//! a writer that was cut off rather than dead would hold it.
//!
//! `worldd` is built into the same target folder as this test's `ops` (`cargo build -p worldd`), so the two are one
//! build.
// A real process on the real clock: the waits for shipping are real time.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use directoryd::directory::Directory;
use directoryd::directory::store::Store;
use replica::effects::{Actor, Part};
use replica::encode::{Name, Value, decode, encode, from_hex, to_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::rules::json;
use worldd::answers::{self, STATE};

/// `ops` and `worldd`, from one target folder.
fn programs() -> (PathBuf, PathBuf) {
    let ops = PathBuf::from(env!("CARGO_BIN_EXE_ops"));
    let bin = ops.parent().expect("a folder").to_path_buf();
    let profile = bin.file_name().and_then(|n| n.to_str()).unwrap_or("debug");
    let mut c = Command::new(option_env!("CARGO").unwrap_or("cargo"));
    c.args([
        "build",
        "-p",
        "worldd",
        "--locked",
        "--quiet",
        "--target-dir",
    ])
    .arg(bin.parent().expect("the target folder"))
    .current_dir(env!("CARGO_MANIFEST_DIR"));
    if profile == "release" {
        c.arg("--release");
    }
    let built = c.status().expect("cargo runs");
    assert!(built.success(), "cargo build -p worldd");
    (ops, bin.join("worldd"))
}

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

/// N2's test world seeded with one Soul: its folder, the Soul's body, the world's root and its ground.
fn seeded(worldd: &Path, d: &Path) -> (PathBuf, Id, Id, Id) {
    let facts = d.join("facts.json");
    std::fs::write(
        &facts,
        testworld::generate(1, 0).expect("the test world").text,
    )
    .expect("facts");
    let im = import_eden::load(&std::fs::read_to_string(&facts).unwrap()).expect("loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let dir = d.join("seed");
    let entries = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/doors");
    let out = Command::new(worldd)
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .arg("--entries")
        .arg(&entries)
        .args(["--souls", "1", "--at", "-40,30"])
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
    (dir, Id::new(Scope(scope), 1).unwrap(), root, ground)
}

fn copy_tree(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let (p, t) = (e.path(), to.join(e.file_name()));
        let kind = e.file_type().unwrap();
        if kind.is_dir() {
            copy_tree(&p, &t);
        } else if kind.is_file() {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

/// Every file under `root` and its bytes: what a store folder holds.
fn files(root: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(p) = stack.pop() {
        if p.is_dir() {
            stack.extend(std::fs::read_dir(&p).unwrap().flatten().map(|e| e.path()));
        } else if let Ok(b) = std::fs::read(&p) {
            out.insert(p.strip_prefix(root).unwrap().to_path_buf(), b);
        }
    }
    out
}

/// A running `worldd serve`, its stdout and stderr lines on one channel.
struct Served {
    child: Child,
    lines: Receiver<String>,
    seen: Vec<String>,
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Served {
    fn start(
        worldd: &Path,
        dir: &Path,
        socket: &Path,
        more: &[&str],
        env: &[(&str, String)],
    ) -> Served {
        let mut c = Command::new(worldd);
        c.args(["serve", "--dir"])
            .arg(dir)
            .arg("--socket")
            .arg(socket)
            .args(["--checkpoint-every", "2048"])
            .args(more)
            .env_remove("SOULS_BACKUP_URL")
            .env_remove("SOULS_BACKUP_KEY_FILE")
            .env_remove("WORLDD_STORE")
            .env_remove("DIRECTORY_STORE_URL")
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        for (k, v) in env {
            c.env(k, v);
        }
        let mut child = c.spawn().expect("worldd serve starts");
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
        Served {
            child,
            lines,
            seen: Vec::new(),
        }
    }

    /// The first line starting with `prefix` (one seen while waiting for another too), within 120 s.
    fn line(&mut self, prefix: &str) -> String {
        if let Some(l) = self.seen.iter().find(|l| l.starts_with(prefix)) {
            return l.clone();
        }
        let end = Instant::now() + Duration::from_secs(120);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) => {
                    self.seen.push(l.clone());
                    if l.starts_with(prefix) {
                        return l;
                    }
                }
                Err(_) => break,
            }
        }
        panic!("no line {prefix:?}; it printed:\n{}", self.seen.join("\n"))
    }

    /// Every line printed within `wait`, kept.
    fn drain(&mut self, wait: Duration) {
        let end = Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) => self.seen.push(l),
                Err(_) => break,
            }
        }
    }

    fn kill(mut self) {
        // SIGKILL: no flush, no goodbye.
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn connect(socket: &Path) -> UnixStream {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        match UnixStream::connect(socket) {
            Ok(s) => return s,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the socket: {e}"),
        }
    }
}

/// The Soul walks to `x_m`, `z_m` on the ground; the world's answer: 1 a receipt, 2 a refusal.
fn walk(s: &mut UnixStream, body: Id, ground: Id, sequence: u64, x_m: i64, z_m: i64) -> u64 {
    let i =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let lineage = body.scope();
    let intent = Intent {
        actor: Actor::Soul(body),
        verb: Name::new("eden:walk").expect("a name"),
        target: Some(Target::Node(ground)),
        parameters: BTreeMap::from([(
            1,
            Value::Array(vec![i(x_m * 1_000_000), i(0), i(z_m * 1_000_000)]),
        )]),
        sequence,
        basis: Version {
            lineage,
            zone: Id::new(lineage, 0).expect("the zone"),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 60_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&intent.to_value()).expect("bytes");
    s.write_all(&(bytes.len() as u32).to_be_bytes())
        .expect("sent");
    s.write_all(&bytes).expect("sent");
    // A progress answer (C20) is read past.
    let frame = loop {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).expect("an answer");
        if answers::progress_of(&frame).is_none() {
            break frame;
        }
    };
    let Value::Map(m) = decode(&frame).expect("a frame").value else {
        panic!("a frame")
    };
    match m.get(&2) {
        Some(Value::Map(a)) => match a.get(&3) {
            Some(Value::Uint(k)) => *k,
            other => panic!("an answer: {other:?}"),
        },
        other => panic!("an answer: {other:?}"),
    }
}

/// The records on the disk, read from a copy of the live log's bytes.
fn on_disk(log: &Path) -> Vec<Vec<u8>> {
    sim::log::recover(&std::fs::read(log).expect("the log"))
        .expect("the log")
        .records
}

/// The state hash a record names, if it is a tick's part.
fn state_of(record: &[u8]) -> Option<String> {
    match Part::read(record).ok()?.rest.get(&STATE) {
        Some(Value::Bytes(h)) => Some(to_hex(h)),
        _ => None,
    }
}

/// What the bucket holds of the world: the checkpoint's record, if one was shipped, and the records through the last.
fn shipped(bucket: &impl Store, root: Id) -> (Option<u64>, u64, Option<String>) {
    let Ok(f) = worldd::shipping::fetch(bucket, &root.scope().0, root) else {
        return (None, 0, None);
    };
    let end = f
        .pieces
        .last()
        .map_or(0, |p| p.first + p.records.len() as u64);
    let state = f
        .pieces
        .iter()
        .flat_map(|p| &p.records)
        .rev()
        .find_map(|r| state_of(r));
    (f.checkpoint.map(|c| c.0), end, state)
}

fn restore(
    ops: &Path,
    instance: &str,
    to: &Path,
    support: &Path,
    spec: &str,
    backup: &[(&str, String)],
) -> String {
    let mut c = Command::new(ops);
    c.args(["world-restore", instance, "--to"])
        .arg(to)
        .arg("--from")
        .arg(support)
        .args(["--store", spec])
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE");
    for (k, v) in backup {
        c.env(k, v);
    }
    let out = c.output().expect("ops runs");
    let said = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    println!("{said}");
    assert!(out.status.success(), "world-restore: {said}");
    said
}

/// The lost world's store generation (#4954) and an upload's name, its hash, as the gateway keeps it (#6752).
const LABEL: &str = "20261209T120000Z";
const UPLOAD: &str = "1220bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb";

#[test]
fn i6590_a_placed_world_is_rebuilt_from_the_bucket_alone() {
    let (ops, worldd) = programs();
    let d = scratch("wr");
    let (seed, body, root, ground) = seeded(&worldd, &d);
    // The release's bundle for an imported world: a seed of the same facts, kept apart from the world's own folder. The
    // world's `facts.json` and `world.json` are not in it (#7797): an imported world's facts exist only on its machine,
    // so they come back from the bucket, where its stores shipped them.
    let support = d.join("support");
    copy_tree(&seed, &support);
    for f in ["facts.json", "world.json"] {
        std::fs::remove_file(support.join(f)).unwrap();
    }
    let own = ["facts.json", "world.json"].map(|f| std::fs::read(seed.join(f)).unwrap());
    let lost = d.join("a");
    std::fs::rename(&seed, &lost).unwrap();
    // #6752: a reseeded world's label, and the gateway's uploads as it keeps them (by hash; a held one under held/).
    std::fs::write(lost.join(supervisor::GENERATION_FILE), format!("{LABEL}\n")).unwrap();
    std::fs::create_dir_all(lost.join("uploads/held")).unwrap();
    std::fs::write(lost.join("uploads").join(UPLOAD), b"a creator's picture").unwrap();
    std::fs::write(lost.join("uploads/held").join(UPLOAD), b"a held model").unwrap();
    let instance = format!("{0}-{0}-{1}", to_hex(&root.scope().0), root.counter());
    let world = supervisor::World::parse(&instance).expect("the instance");
    let (bucket_dir, backup_dir) = (d.join("bucket"), d.join("backup"));
    let spec = format!("folder:{}", bucket_dir.display());
    // The world's objects are under its generation; the test reads them there.
    let bucket = supervisor::bucket::Generation::new(
        supervisor::bucket::Bucket::from_spec(&spec).expect("the store"),
        world,
        Some(LABEL),
    );
    let key = d.join("backup.key");
    std::fs::write(&key, "a test passphrase, never production's\n").unwrap();
    let backup = [
        (
            "SOULS_BACKUP_URL",
            format!("folder:{}", backup_dir.display()),
        ),
        ("SOULS_BACKUP_KEY_FILE", key.display().to_string()),
    ];
    let socket = d.join("s");

    // The lost world: served with the store, its own stores shipped each second, the Soul walking until a checkpoint
    // is shipped and every record on its disk is in the bucket.
    let mut env = backup.to_vec();
    env.push(("SOULS_BACKUP_SHIP_S", "1".into()));
    let store_args = ["--store", spec.as_str(), "--machine", "machine-a"];
    let mut a = Served::start(&worldd, &lost, &socket, &store_args, &env);
    println!("{}", a.line("shipping: "));
    a.line("listening");
    let mut s = connect(&socket);
    let mut seq = 0;
    let end = Instant::now() + Duration::from_secs(90);
    while shipped(&bucket, root).0.is_none_or(|c| c == 0) {
        assert!(
            Instant::now() < end,
            "no checkpoint past record 0 shipped in 90 s"
        );
        seq += 1;
        let x = if seq % 2 == 0 { -38 } else { -34 };
        assert_eq!(
            walk(&mut s, body, ground, seq, x, 30),
            1,
            "the walk ends in a receipt"
        );
        std::thread::sleep(Duration::from_millis(2_000));
    }
    // Still: the records on the disk all landed, twice over a second apart, and the world's stores shipped.
    let tokens = format!("store/worlds/{}/world-tokens", to_hex(&root.scope().0));
    let shipped_too = ["uploads", "generation", "facts", "world-json"]
        .map(|n| format!("store/worlds/{}/{n}", to_hex(&root.scope().0)));
    let mut last = (0, 0);
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        let now = (
            on_disk(&lost.join("log")).len() as u64,
            shipped(&bucket, root).1,
        );
        if now.0 == now.1
            && now == last
            && backup_dir.join(&tokens).is_file()
            && shipped_too.iter().all(|k| backup_dir.join(k).is_file())
        {
            break;
        }
        assert!(Instant::now() < end, "the bucket never caught up: {now:?}");
        last = now;
        std::thread::sleep(Duration::from_millis(1_000));
    }
    a.kill();
    let records = on_disk(&lost.join("log"));
    let (checkpoint, end, want) = shipped(&bucket, root);
    let want = want.expect("a shipped tick's state");
    assert_eq!(
        end,
        records.len() as u64,
        "every record on the disk was shipped"
    );
    assert_eq!(
        records.iter().rev().find_map(|r| state_of(r)).as_deref(),
        Some(want.as_str()),
        "the last shipped state is the lost world's last"
    );
    println!("lost: {end} records, checkpoint at {checkpoint:?}, state {want}");
    let checkpoint = checkpoint.expect("a checkpoint");
    assert!(end > checkpoint, "records follow the shipped checkpoint");
    let original_tokens = std::fs::read(lost.join("tokens")).unwrap();
    std::fs::remove_dir_all(&lost).unwrap();
    // The lost writer, still holding its claim (see the module's notes): the claim in force when it was lost.
    let store = || {
        supervisor::bucket::Generation::new(
            supervisor::bucket::Bucket::from_spec(&spec).expect("the store"),
            world,
            Some(LABEL),
        )
    };
    let mut stale = Directory::new(store(), Name::new("machine-a").unwrap())
        .claim(&root.scope().0, root)
        .expect("the lost writer's claim");
    let lost_epoch = stale.takeover.epoch;

    // A2: restored with no store started, a drill copy with the lost world's state that answers a new act.
    let before = (files(&bucket_dir), files(&backup_dir));
    let b = d.join("b");
    let said = restore(&ops, &instance, &b, &support, &spec, &backup);
    // Kept from where the archive's closed objects reach, never after the checkpoint; cut there, as the compactor
    // leaves a log. The seed's part closes the first object (the served world's first part falls in a later world day),
    // so that is past part 0 and the restarts below take on a log cut past it (#6761).
    let kept: u64 = said
        .lines()
        .find_map(|l| l.strip_prefix("log: kept from record "))
        .and_then(|l| l.split(' ').next()?.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    // The archive's part number there (the cut's note): past part 0, the restarts below resume the public history.
    let note: u64 = said
        .lines()
        .find_map(|l| l.split(" (part ").nth(1))
        .and_then(|l| l.split(';').next()?.parse().ok())
        .unwrap_or_else(|| panic!("{said}"));
    println!("kept from record {kept}, part {note}");
    assert!(kept > 0 && note > 0, "a log cut past part 0: {said}");
    assert!(kept <= checkpoint, "{said}");
    assert!(
        said.contains(&format!(
            "world-restore: {instance} records {kept} to {end}, checkpoint {checkpoint}"
        )),
        "{said}"
    );
    assert_eq!(
        (files(&bucket_dir), files(&backup_dir)),
        before,
        "the tool wrote nothing to either store"
    );
    assert_eq!(
        b.join("log.cut").is_file(),
        kept > 0,
        "a cut where the log is kept from"
    );
    assert_eq!(
        std::fs::read(b.join("tokens")).unwrap(),
        original_tokens,
        "the world's tokens came back"
    );
    assert!(b.join("log.text").is_dir(), "the world's words came back");
    // #7797 A1: the world's facts and world.json, byte for byte, from the bucket alone (the support had neither).
    for (f, bytes) in ["facts.json", "world.json"].iter().zip(&own) {
        assert_eq!(
            &std::fs::read(b.join(f)).unwrap(),
            bytes,
            "{f} came back from the bucket"
        );
    }
    // #6752: no `--generation` and none in the support folder: the label the world's stores shipped; and its uploads.
    assert!(
        said.contains(&format!(
            "generation: {LABEL}, as the world's stores last shipped it"
        )),
        "{said}"
    );
    assert_eq!(supervisor::generation(&b).unwrap().as_deref(), Some(LABEL));
    assert_eq!(
        std::fs::read(b.join("uploads").join(UPLOAD)).unwrap(),
        b"a creator's picture"
    );
    assert_eq!(
        std::fs::read(b.join("uploads/held").join(UPLOAD)).unwrap(),
        b"a held model"
    );
    let mut w = Served::start(&worldd, &b, &socket, &[], &[]);
    let started = w.line("worldd: started at tick");
    println!("A2: {started}");
    assert!(
        started.ends_with(&format!("state {want}")),
        "{started}, not {want}"
    );
    w.line("listening");
    let mut s = connect(&socket);
    seq += 1;
    assert_eq!(
        walk(&mut s, body, ground, seq, -36, 30),
        1,
        "the Soul's next act gets a receipt"
    );
    assert!(
        w.seen.iter().all(|l| !l.starts_with("shipping: ")),
        "a drill copy ships nothing"
    );
    w.kill();
    assert_eq!(
        files(&bucket_dir),
        before.0,
        "the drill copy wrote nothing to the store"
    );

    // A2b: the archive's reach cannot be read (its head is not one): the restore is refused by that name, and the
    // folder it had begun is taken away.
    let heads: Vec<PathBuf> = files(&bucket_dir)
        .into_keys()
        .filter(|p| p.ends_with("archive/head"))
        .collect();
    assert!(!heads.is_empty(), "the archive's head is in the store");
    let kept: Vec<Vec<u8>> = heads
        .iter()
        .map(|h| std::fs::read(bucket_dir.join(h)).unwrap())
        .collect();
    for h in &heads {
        std::fs::write(bucket_dir.join(h), [1u8]).unwrap();
    }
    let e = d.join("e");
    let out = Command::new(&ops)
        .args(["world-restore", &instance, "--to"])
        .arg(&e)
        .arg("--from")
        .arg(&support)
        .args(["--store", &spec])
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .envs(backup.iter().map(|(k, v)| (*k, v.as_str())))
        .output()
        .expect("ops runs");
    let said = String::from_utf8_lossy(&out.stderr);
    println!("{}A2b: {said}", String::from_utf8_lossy(&out.stdout));
    assert!(!out.status.success(), "refused");
    assert!(said.contains("ops: archive-bad: "), "{said}");
    assert!(!e.exists(), "the refused restore's folder is taken away");
    for (h, b) in heads.iter().zip(&kept) {
        std::fs::write(bucket_dir.join(h), b).unwrap();
    }

    // A3: restored again and started with the store: it takes the next epoch, and the lost writer is refused.
    let c = d.join("c");
    restore(&ops, &instance, &c, &support, &spec, &backup);
    let store_c = ["--store", spec.as_str(), "--machine", "machine-c"];
    let mut w = Served::start(&worldd, &c, &socket, &store_c, &[]);
    let started = w.line("worldd: started at tick");
    assert!(
        started.ends_with(&format!("state {want}")),
        "{started}, not {want}"
    );
    let shipping = w.line("shipping: ");
    println!("A3: {shipping}");
    assert!(
        shipping.starts_with(&format!("shipping: epoch {} from record ", lost_epoch + 1)),
        "{shipping}"
    );
    let refused =
        Directory::new(store(), Name::new("machine-a").unwrap()).ship(&mut stale, end - 1);
    assert_eq!(refused.err().map(|e| e.name), Some("claim-taken"));
    w.line("listening");
    let mut s = connect(&socket);
    seq += 1;
    assert_eq!(
        walk(&mut s, body, ground, seq, -34, 30),
        1,
        "the restored world answers"
    );
    // The archive took the restored log on with no gap: its thread never stopped. A log cut past part 0 (#6761) first
    // brought its public history to the cut from the archive's closed objects.
    w.drain(Duration::from_secs(5));
    assert!(
        w.seen.iter().all(|l| !l.contains("the archiver stopped")),
        "{}",
        w.seen.join("\n")
    );
    assert_eq!(
        w.seen.iter().any(|l| l
            == &format!(
                "archive: the public history resumes at part {note}, from the archive's closed objects"
            )),
        note > 0,
        "{}",
        w.seen.join("\n")
    );
    w.kill();

    // A4 (#7660): lost again seconds after A3's takeover (its first checkpoint at its first record, before its first
    // piece), the world is restored again, with every record the store holds.
    let (_, end_again, _) = shipped(&bucket, root);
    assert!(end_again > 0, "records shipped");
    let f = d.join("f");
    let said = restore(&ops, &instance, &f, &support, &spec, &backup);
    println!("A4: {said}");
    assert!(
        said.lines()
            .any(|l| l.starts_with("world-restore: ") && l.contains(&format!(" to {end_again}, "))),
        "the restored log ends at the store's last shipped record, {end_again}: {said}"
    );
    let _ = std::fs::remove_dir_all(&d);
}
