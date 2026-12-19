//! Engine v2 O10 (#2806): a served world on a host fault, with a Soul walking through the world's end of the gateway's
//! socket. A full disk (a small file system filled under the world, [`small_disk`]: those tests are ignored in a plain
//! run and run by `v2/tools/ci.sh worldd`) and a host clock stepped back and forward by two minutes, while the world
//! runs and while it is down. A store out of reach is `serve.rs`'s (R17, #1960).
//! Each prints its timeline; the act ledger is every walk's answer, and each acknowledged one answered again, kept,
//! after the fault.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use replica::effects::{Actor, Part};
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::rules::json;
use worldd::answers;

mod end_group;
mod full_pipe;
mod world_child;
use end_group::end_group;
use full_pipe::fill;
use world_child::SpawnWorld;

fn worldd() -> Command {
    Command::new(env!("CARGO_BIN_EXE_worldd"))
}

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

/// The small file system test `name` fills, emptied: `$WORLDD_SMALL_DISKS/<name>`, mounted there beforehand (ci.yml
/// mounts them; a test may not). With none the test fails, so it never passes unrun. One that is not a file system of
/// its own, or is not small, is refused: the test would fill a disk others use.
fn small_disk(name: &str) -> PathBuf {
    use std::os::unix::fs::MetadataExt;
    let all = std::env::var_os("WORLDD_SMALL_DISKS")
        .expect("not run: WORLDD_SMALL_DISKS names no folder of small file systems");
    let disk = Path::new(&all).join(name);
    let on = |p: &Path| {
        std::fs::metadata(p)
            .unwrap_or_else(|e| panic!("not run: no small file system at {}: {e}", p.display()))
            .dev()
    };
    assert_ne!(
        on(&disk),
        on(Path::new(&all)),
        "not run: {name} is no file system of its own"
    );
    let s = rustix::fs::statvfs(&disk).expect("its room");
    let size = s.f_blocks * s.f_frsize;
    assert!(
        size <= 64 << 20,
        "not run: {name} holds {size} bytes, more than 64 MiB"
    );
    println!("{name}: a file system of its own, {size} bytes");
    empty(&disk);
    disk
}

fn empty(disk: &Path) {
    for e in std::fs::read_dir(disk).expect("it reads").flatten() {
        let p = e.path();
        if e.file_type().expect("its type").is_dir() {
            std::fs::remove_dir_all(&p).expect("it goes");
        } else {
            std::fs::remove_file(&p).expect("it goes");
        }
    }
}

/// Grows `<disk>/fill` until the disk refuses it for want of room: the file, and the bytes it took.
fn fill_disk(disk: &Path) -> (PathBuf, u64) {
    let path = disk.join("fill");
    let mut f = std::fs::File::create(&path).expect("the fill");
    let mb = vec![7u8; 1 << 20];
    let refused = loop {
        if let Err(e) = f.write_all(&mb) {
            break e;
        }
    };
    let kind = refused.kind();
    assert_eq!(kind, std::io::ErrorKind::StorageFull, "{refused}");
    let _ = f.sync_all();
    let took = f.metadata().expect("its size").len();
    println!("the disk is full: {refused}, after {took} bytes");
    (path, took)
}

/// The seeded world: its folder, its Soul's body, its root and its ground.
fn seeded(d: &Path) -> (PathBuf, Id, Id, Id) {
    let facts = d.join("facts.json");
    std::fs::write(
        &facts,
        testworld::generate(1, 0).expect("the test world").text,
    )
    .expect("facts");
    let im = import_eden::load(&std::fs::read_to_string(&facts).unwrap()).expect("loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let dir = d.join("w");
    let out = worldd()
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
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

/// A running process, its stdout and stderr lines on one channel, each with when it came.
struct Run {
    child: Child,
    lines: Receiver<String>,
    early: RefCell<Vec<String>>,
    all: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
    began: Instant,
}

impl Drop for Run {
    fn drop(&mut self) {
        // The whole group: a shell's loop and the world it runs.
        let _ = end_group(self.child.id());
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// A real process on the real clock: its lines' times are real time.
#[allow(clippy::disallowed_methods)]
fn run(mut c: Command) -> Run {
    use std::os::unix::process::CommandExt;
    c.env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    // A world started through a namespace and its shell is theirs, as before.
    let mut child = if c.get_program() == env!("CARGO_BIN_EXE_worldd") {
        c.spawn_world()
    } else {
        c.spawn()
    }
    .expect("it starts");
    let (tx, lines) = channel();
    let all = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let began = Instant::now();
    for pipe in [
        Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ] {
        let (tx, all) = (tx.clone(), all.clone());
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                if let Ok(mut a) = all.lock() {
                    a.push(format!("{:>7} ms  {l}", began.elapsed().as_millis()));
                }
                let _ = tx.send(l);
            }
        });
    }
    Run {
        child,
        lines,
        early: RefCell::default(),
        all,
        began,
    }
}

impl Run {
    /// The first line holding `part`, within `wait`.
    // A real process on the real clock.
    #[allow(clippy::disallowed_methods)]
    fn line_within(&self, part: &str, wait: Duration) -> Option<String> {
        let mut early = self.early.borrow_mut();
        if let Some(i) = early.iter().position(|l| l.contains(part)) {
            return Some(early.remove(i));
        }
        let end = Instant::now() + wait;
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) if l.contains(part) => return Some(l),
                Ok(l) => early.push(l),
                Err(_) => break,
            }
        }
        None
    }

    fn line(&self, part: &str) -> String {
        self.line_within(part, Duration::from_secs(60))
            .unwrap_or_else(|| panic!("no line {part:?}; it printed:\n{}", self.said()))
    }

    fn said(&self) -> String {
        self.all.lock().map(|a| a.join("\n")).unwrap_or_default()
    }

    // A real process on the real clock.
    #[allow(clippy::disallowed_methods)]
    fn at(&self) -> u128 {
        self.began.elapsed().as_millis()
    }
}

fn serve(dir: &Path, socket: &Path, env: &[(&str, &Path)]) -> Run {
    let mut c = worldd();
    c.args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .args(["--checkpoint-every", "2048"]);
    for (k, v) in env {
        c.env(k, v);
    }
    run(c)
}

/// A client of the world's socket, its reads bounded so a world that does not answer is a timeline, not a hung test.
// A real process on the real clock: the wait for its socket is real time.
#[allow(clippy::disallowed_methods)]
fn connect(socket: &Path, within: Duration) -> Option<UnixStream> {
    let end = Instant::now() + within;
    loop {
        match UnixStream::connect(socket) {
            Ok(s) => {
                s.set_read_timeout(Some(Duration::from_secs(1))).ok()?;
                return Some(s);
            }
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}

/// A walk to `(x_m, 0, z_m)` under `sequence`, with no expiry (the Soul client's default), so a world whose time is
/// not the test's is never what refuses it.
fn walk(s: &mut UnixStream, w: &Walker, sequence: u64, x_m: i64, z_m: i64) -> bool {
    let i =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let to = Value::Array(vec![i(x_m * 1_000_000), i(0), i(z_m * 1_000_000)]);
    let intent = Intent {
        actor: Actor::Soul(w.body),
        verb: Name::new("eden:walk").expect("a name"),
        target: Some(Target::Node(w.ground)),
        parameters: BTreeMap::from([(1, to)]),
        sequence,
        basis: Version {
            lineage: w.root.scope(),
            zone: Id::new(w.root.scope(), 0).expect("the zone"),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: (1 << 53) - 1,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&intent.to_value()).expect("bytes");
    s.write_all(&(bytes.len() as u32).to_be_bytes()).is_ok() && s.write_all(&bytes).is_ok()
}

/// The next final answer within `within`: (its sequence, 1 a receipt or 2 a refusal, its reason). `None`: none came
/// (a world that does not answer), or the socket closed (a world that ended).
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
fn answer(s: &mut UnixStream, within: Duration) -> Option<(u64, u64, String)> {
    let end = Instant::now() + within;
    loop {
        let mut len = [0u8; 4];
        match s.read_exact(&mut len) {
            Ok(()) => {}
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                ) && Instant::now() < end =>
            {
                continue;
            }
            Err(_) => return None,
        }
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).ok()?;
        if answers::progress_of(&frame).is_some() {
            continue;
        }
        let Value::Map(m) = decode(&frame).ok()?.value else {
            return None;
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            continue;
        };
        let sequence = match a.get(&2) {
            Some(Value::Uint(n)) => *n,
            _ => 0,
        };
        return match (a.get(&3), a.get(&4)) {
            (Some(Value::Uint(k)), Some(Value::Text(t))) => {
                Some((sequence, *k, t.as_str().to_owned()))
            }
            (Some(Value::Uint(k)), _) => Some((sequence, *k, String::new())),
            _ => None,
        };
    }
}

struct Walker {
    body: Id,
    root: Id,
    ground: Id,
}

/// The newest world time of an effect in the log on the disk, µs.
fn log_reached(log: &Path) -> i64 {
    reached_from(log, 0).expect("a tick with an effect")
}

/// The newest world time of an effect in the log's records from record `from` on, µs, and how many records it holds.
fn reached_from(log: &Path, from: usize) -> Option<i64> {
    let bytes = std::fs::read(log).expect("the log");
    sim::log::recover(&bytes)
        .expect("the log")
        .records
        .iter()
        .skip(from)
        .filter(|r| !sim::recorder::is_input(r))
        .filter_map(|r| Part::read(r).ok())
        .flat_map(|p| p.effects.into_iter().map(|e| e.envelope.at))
        .max()
}

fn records(log: &Path) -> usize {
    sim::log::recover(&std::fs::read(log).expect("the log"))
        .expect("the log")
        .records
        .len()
}

/// How far the public stream shows the world, world µs: its pointer's newest part's end or its quiet mark.
fn shown(dir: &Path) -> Option<i64> {
    let world = json::parse(&std::fs::read_to_string(dir.join("views/world.json")).ok()?).ok()?;
    let stream = world.get("stream")?.str()?.to_owned();
    let p = replica::stream::Pointer::read(&std::fs::read(dir.join(stream).join("pointer")).ok()?)
        .ok()?;
    p.newest_to.max(p.quiet_until)
}

/// Waits up to `within` for the public stream to show world time `t`: how long it took, or `None`.
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
fn shown_by(dir: &Path, t: i64, within: Duration) -> Option<u128> {
    let began = Instant::now();
    while began.elapsed() < within {
        if shown(dir).is_some_and(|s| s >= t) {
            return Some(began.elapsed().as_millis());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    None
}

/// Walks `sequence` and waits up to `within` for its answer, reconnecting once when the socket is gone: (ms it took,
/// the answer).
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
fn ask(
    socket: &Path,
    c: &mut Option<UnixStream>,
    w: &Walker,
    sequence: u64,
    within: Duration,
) -> (u128, Option<(u64, u64, String)>) {
    let began = Instant::now();
    let x = -40 + (sequence % 5) as i64;
    for _ in 0..2 {
        if c.is_none() {
            *c = connect(socket, within.saturating_sub(began.elapsed()));
        }
        let Some(s) = c.as_mut() else { break };
        if walk(s, w, sequence, x, 30) {
            let a = answer(s, within.saturating_sub(began.elapsed()));
            if a.is_some() {
                return (began.elapsed().as_millis(), a);
            }
        }
        *c = None;
    }
    (began.elapsed().as_millis(), None)
}

/// When the line holding `part` came, ms, from [`Run::said`]'s lines.
fn at_of(said: &str, part: &str) -> Option<u128> {
    said.lines()
        .find(|l| l.contains(part))?
        .split(" ms")
        .next()?
        .trim()
        .parse()
        .ok()
}

/// A3: the host clock stepped back and forward two minutes, while the world runs and before a restart. World time
/// never goes back, the world never waits for the host clock, and every walk is answered.
// A real process on the real clock: the steps are a file the world's clock reads; the waits are real time.
// #7137: only a debug build's world reads that file (`worldd::answers::now`); a release build's never sees a step, so
// there the test would fail for want of a step, not of a name. CI's worldd leg runs it in a debug build.
#[allow(clippy::disallowed_methods)]
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the machine-clock step (WORLDD_TEST_CLOCK_STEP) is a debug build's only"
)]
fn o10_a_stepped_host_clock_never_freezes_a_world() {
    let d = scratch("o10c");
    let (dir, body, root, ground) = seeded(&d);
    let w = Walker { body, root, ground };
    let socket = d.join("s");
    let step = d.join("step");
    let log = dir.join("log");
    std::fs::write(&step, "0").unwrap();
    let env = [("WORLDD_TEST_CLOCK_STEP", step.as_path())];
    let mut ledger: Vec<(u64, u64)> = Vec::new();
    let mut c = None;
    let mut seq = 0u64;
    let mut next = |c: &mut Option<UnixStream>, label: &str, within: Duration| {
        seq += 1;
        let (ms, a) = ask(&socket, c, &w, seq, within);
        println!("A3 {label}: walk {seq} answered {a:?} in {ms} ms");
        if let Some((_, kind, _)) = a {
            ledger.push((seq, kind));
            return ms;
        }
        u128::MAX
    };

    let world = serve(&dir, &socket, &env);
    world.line("listening");
    next(&mut c, "before", Duration::from_secs(30));
    for (label, by) in [
        ("running, stepped back 120 s", -120),
        ("running, stepped forward 120 s", 120),
    ] {
        std::fs::write(&step, (by * 1_000_000i64).to_string()).unwrap();
        let named = world.line_within(
            "clock.stepped: the machine's clock moved",
            Duration::from_secs(2),
        );
        println!("A3 {label}: named {named:?}");
        assert!(
            named.is_some(),
            "{label}: clock.stepped is named within 2 s; it printed:\n{}",
            world.said()
        );
        let ms = next(&mut c, label, Duration::from_secs(10));
        // Viewers: the public stream shows the walk's last effect within 5 s, whatever the machine's clock says.
        let viewed = shown_by(&dir, log_reached(&log), Duration::from_secs(5));
        println!("A3 {label}: shown in {viewed:?} ms");
        assert!(ms < 5_000, "{label}: {ms} ms");
        assert!(viewed.is_some(), "{label}: viewers see the walk within 5 s");
    }
    std::fs::write(&step, "0").unwrap();
    drop(c.take());
    drop(world);

    for (label, by) in [
        ("restart, stepped back 120 s", -120i64),
        ("restart, stepped forward 120 s", 120),
    ] {
        let reached = log_reached(&log);
        let kept = records(&log);
        std::fs::write(&step, (by * 1_000_000).to_string()).unwrap();
        let world = serve(&dir, &socket, &env);
        world.line("listening");
        let named = world.line_within("clock.stepped", Duration::from_secs(2));
        println!("A3 {label}: named {named:?} at {} ms", world.at());
        let ms = next(&mut c, label, Duration::from_secs(30));
        let started = world.line_within("started at tick", Duration::from_secs(1));
        // World time from the effects written since the restart only, never those before it.
        let after = reached_from(&log, kept);
        // Viewers: the public stream shows the walk's last effect within 5 s.
        let viewed = after.and_then(|t| shown_by(&dir, t, Duration::from_secs(5)));
        println!(
            "A3 {label}: {started:?}; world time {reached} before, {after:?} after; shown in {viewed:?} ms; it \
             printed:\n{}",
            world.said()
        );
        drop(c.take());
        drop(world);
        assert!(
            after.is_some_and(|a| a >= reached),
            "{label}: world time went back"
        );
        assert!(viewed.is_some(), "{label}: viewers see the walk within 5 s");
        // Back: the world goes on at once. Forward: it first catches up the step's ticks exactly, back to back (K7),
        // here 120 s of them in a debug build on a shared machine: no freeze, a catch-up as long as the step's work.
        let bar = if by < 0 { 5_000 } else { 20_000 };
        assert!(ms < bar, "{label}: the walk waited {ms} ms");
        if by < 0 {
            assert!(named.is_some(), "{label}: clock.stepped is named");
        }
        std::fs::write(&step, "0").unwrap();
    }
    // The ledger: every acknowledged walk, sent again, gets its kept answer.
    let world = serve(&dir, &socket, &[]);
    world.line("listening");
    let mut s = connect(&socket, Duration::from_secs(30)).expect("the socket");
    for (n, kind) in &ledger {
        assert!(walk(&mut s, &w, *n, -40 + (*n % 5) as i64, 30));
        let a = answer(&mut s, Duration::from_secs(10));
        assert_eq!(a.as_ref().map(|a| a.1), Some(*kind), "walk {n}: {a:?}");
    }
    drop(world);
    let _ = std::fs::remove_dir_all(&d);
}

/// A1: the disk under a world fills ([`small_disk`]), while a Soul walks; then it clears. A shell restarts the world as
/// its unit does.
// A real process on the real clock: the fill, the waits and the restarts are real time.
#[allow(clippy::disallowed_methods)]
#[test]
#[ignore = "needs a small file system of its own (WORLDD_SMALL_DISKS): v2/tools/ci.sh worldd"]
fn o10_a_full_disk_never_freezes_a_world() {
    let disk = small_disk("o10_a_full_disk_never_freezes_a_world");
    let d = scratch("o10d");
    let (seed, body, root, ground) = seeded(&d);
    let w = Walker { body, root, ground };
    let socket = d.join("s");
    // A unit's restart, at its first delay (100 ms; `worldd@.service`), for ever.
    let script = r#"cp -a "$2" "$1/w" || exit 98
while :; do "$3" serve --dir "$1/w" --socket "$4" --checkpoint-every 2048; echo "o10: exited $?"; sleep 0.1; done"#;
    let mut c = Command::new("sh");
    c.args(["-c", script, "sh"])
        .arg(&disk)
        .arg(&seed)
        .arg(env!("CARGO_BIN_EXE_worldd"))
        .arg(&socket);
    let world = run(c);
    world.line("listening");
    let health = || std::fs::read_to_string(disk.join("w/health.json")).unwrap_or_default();
    let mut ledger: Vec<(u64, u64)> = Vec::new();
    let mut c = None;
    let mut seq = 0u64;
    let mut ask_one = |c: &mut Option<UnixStream>, label: &str, within: Duration| {
        seq += 1;
        let (ms, a) = ask(&socket, c, &w, seq, within);
        println!(
            "A1 {label} at {} ms: walk {seq} answered {a:?} in {ms} ms",
            world.at()
        );
        if let Some((_, kind, _)) = &a {
            ledger.push((seq, *kind));
        }
        a
    };
    assert!(ask_one(&mut c, "before", Duration::from_secs(30)).is_some());

    let filled_at = world.at();
    let (fill, _) = fill_disk(&disk);
    println!("A1: filled at {filled_at} ms");
    let mut answered_full = Vec::new();
    for k in 0..5 {
        let a = ask_one(&mut c, "full", Duration::from_secs(3));
        answered_full.push(a);
        if k % 4 == 0 {
            println!(
                "A1 full: health {}",
                health().chars().take(300).collect::<String>()
            );
        }
    }
    // The disk clears.
    std::fs::remove_file(&fill).expect("the fill goes");
    let cleared_at = world.at();
    let mut back = None;
    for _ in 0..30 {
        if let Some((_, 1, _)) = ask_one(&mut c, "cleared", Duration::from_secs(2)) {
            back = Some(world.at() - cleared_at);
            break;
        }
    }
    println!(
        "A1: cleared at {cleared_at} ms; a walk accepted {back:?} ms after; it printed:\n{}",
        world.said()
    );
    drop(c.take());
    // The ledger: every acknowledged walk, sent again, gets its kept answer.
    let mut s = connect(&socket, Duration::from_secs(30)).expect("the socket");
    for (n, kind) in ledger.iter().filter(|(_, k)| *k == 1) {
        assert!(walk(&mut s, &w, *n, -40 + (*n % 5) as i64, 30));
        let a = answer(&mut s, Duration::from_secs(10));
        assert_eq!(a.as_ref().map(|a| a.1), Some(*kind), "walk {n}: {a:?}");
    }
    let said = world.said();
    let restarts = said.matches("o10: exited").count();
    let (failed, named) = (at_of(&said, "disk-failed:"), at_of(&said, "disk.full:"));
    println!(
        "A1: {restarts} restarts; disk-failed at {failed:?} ms, disk.full named at {named:?} ms; full answers \
         {answered_full:?}"
    );
    assert!(restarts <= 1, "restarts at most once: {restarts}");
    assert!(
        failed.zip(named).is_some_and(|(f, n)| n - f < 2_000),
        "disk.full named within 2 s of the failure"
    );
    assert!(
        back.is_some_and(|ms| ms < 5_000),
        "accepted within 5 s of the clear: {back:?}"
    );
    drop(world);
    let _ = std::fs::remove_dir_all(&d);
}

/// A shell's process group, ended whole (the shell and the world it runs) whatever happens to the test.
struct Group(Child);

impl Drop for Group {
    fn drop(&mut self) {
        let _ = end_group(self.0.id());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// #8748: a dropped `Run` or `Group` ends its own group, the members its shell started too, and no other group; and a
/// number that names no one group is refused before any signal.
#[test]
fn w8748_a_drop_ends_its_own_group_and_no_other() {
    use std::os::unix::process::CommandExt;
    for n in [0, 1, u32::MAX] {
        let refused = end_group(n).expect_err("refused");
        assert_eq!(refused.kind(), std::io::ErrorKind::InvalidInput, "{n}");
    }
    // Another group, which answers a line for as long as it lives.
    let mut other = Command::new("cat");
    other
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .process_group(0);
    let mut other = Group(other.spawn().expect("it starts"));
    let mut to = other.0.stdin.take().expect("its stdin");
    let mut from = BufReader::new(other.0.stdout.take().expect("its stdout"));
    let mut answers = |what: &str| {
        writeln!(to, "{what}").expect("the other group reads");
        let mut l = String::new();
        from.read_line(&mut l).expect("the other group answers");
        assert_eq!(l.trim_end(), what, "the other group is alive");
    };
    answers("before");
    // A shell and a member it starts, both holding the pipe: it ends once neither is left.
    let shell = || {
        let (held, holds) = std::io::pipe().expect("a pipe");
        let mut c = Command::new("sh");
        c.args(["-c", "sleep 300 <&0 & echo up; wait"]).stdin(holds);
        (c, held)
    };
    let ends = |mut held: std::io::PipeReader, what: &str| {
        let (tx, ended) = channel();
        std::thread::spawn(move || tx.send(held.read(&mut [0; 1]).ok()));
        let read = ended.recv_timeout(Duration::from_secs(30));
        assert_eq!(read, Ok(Some(0)), "{what}: its whole group ended");
    };

    let (c, held) = shell();
    let world = run(c);
    world.line("up");
    drop(world);
    ends(held, "Run");
    answers("after a Run's drop");

    let (mut c, held) = shell();
    c.stdout(Stdio::piped()).process_group(0);
    let mut group = Group(c.spawn().expect("it starts"));
    // It holds a copy of the pipe's write end.
    drop(c);
    let mut up = String::new();
    BufReader::new(group.0.stdout.take().expect("its stdout"))
        .read_line(&mut up)
        .expect("it starts its member");
    drop(group);
    ends(held, "Group");
    answers("after a Group's drop");
}

/// #5634: a world whose disk fills ends with `disk-failed` (exit 87), so its supervisor starts it again from its log,
/// whether its stderr is read (the control), has no reader, or is a full pipe nothing reads. Before, the answers
/// thread said the fault first: with no reader that panicked it, and a full pipe never returned, so the world ran on
/// answering nothing. The disk is [`small_disk`]. Its stdout is read throughout.
// A real process on the real clock: the fill and the waits are real time.
#[allow(clippy::disallowed_methods)]
#[test]
#[ignore = "needs a small file system of its own (WORLDD_SMALL_DISKS): v2/tools/ci.sh worldd"]
fn w5634_a_full_disk_ends_the_world_whatever_stderr_is() {
    use std::os::unix::process::CommandExt;
    let disk = small_disk("w5634_a_full_disk_ends_the_world_whatever_stderr_is");
    let d = scratch("5634d");
    let (seed, body, root, ground) = seeded(&d);
    let w = Walker { body, root, ground };
    let mut wrong = Vec::new();
    for case in ["open", "closed", "full"] {
        let socket = d.join(format!("s-{case}"));
        // The case before ended its world, or is already wrong.
        empty(&disk);
        // One run, and the code it ended with.
        let script = r#"cp -a "$2" "$1/w" || exit 98
"$3" serve --dir "$1/w" --socket "$4" --checkpoint-every 2048
echo "o10: exited $?""#;
        let (said, pipe) = std::io::pipe().expect("a pipe");
        let mut c = Command::new("sh");
        c.args(["-c", script, "sh"])
            .arg(&disk)
            .arg(&seed)
            .arg(env!("CARGO_BIN_EXE_worldd"))
            .arg(&socket)
            .env_remove("SOULS_BACKUP_URL")
            .env_remove("SOULS_BACKUP_KEY_FILE")
            .stdout(Stdio::piped())
            .stderr(pipe.try_clone().expect("its stderr"))
            .process_group(0);
        // A world a shell starts is the shell's: its group is ended as it is dropped.
        let mut group = Group(c.spawn().expect("it starts"));
        // It holds a copy of the pipe's write end: kept, the world's stderr would never end.
        drop(c);
        let out = group.0.stdout.take().expect("its stdout");
        let (tx, lines) = channel();
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
        let next = |part: &str, within: Duration| {
            let until = Instant::now() + within;
            loop {
                match lines.recv_timeout(until.saturating_duration_since(Instant::now())) {
                    Ok(l) if l.contains(part) => return Some(l),
                    Ok(_) => {}
                    Err(_) => return None,
                }
            }
        };
        assert!(
            next("listening", Duration::from_secs(60)).is_some(),
            "{case}: the world listens"
        );
        let said = match case {
            "open" => {
                drop(pipe);
                Some(said)
            }
            "closed" => {
                drop(pipe);
                drop(said);
                None
            }
            _ => {
                fill(pipe);
                // Kept open and unread until it has ended.
                Some(said)
            }
        };
        fill_disk(&disk);
        // Walks, so the log has records to write; then its end.
        let mut s = None;
        for seq in 1..=5 {
            let _ = ask(&socket, &mut s, &w, seq, Duration::from_secs(2));
        }
        let ended = next("o10: exited", Duration::from_secs(30));
        println!("5634 {case}: {ended:?}");
        if ended.as_deref() != Some("o10: exited 87") {
            wrong.push(format!("{case}: {ended:?}"));
        }
        drop(s);
        drop(group);
        if let (Some(mut said), "open") = (said, case) {
            let (tx, read) = channel();
            std::thread::spawn(move || {
                let mut err = String::new();
                let _ = tx.send(said.read_to_string(&mut err).map(|_| err));
            });
            let err = read
                .recv_timeout(Duration::from_secs(10))
                .expect("its stderr ends");
            let named = err
                .ok()
                .and_then(|e| {
                    e.lines()
                        .find(|l| l.contains("disk-failed:"))
                        .map(String::from)
                });
            println!("5634 {case}: stderr said {named:?}");
            if !named.is_some_and(|l| l.contains("worldd: disk-failed: ")) {
                wrong.push(format!("{case}: disk-failed is not said"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let _ = std::fs::remove_dir_all(&d);
}

/// `disk.low` (#2806 follow-up): the disk under a world runs low ([`small_disk`], filled to under the threshold), then
/// clears. The world says it once each way, `health.json` names it, acts are still answered, and it never restarts.
// A real process on the real clock: the fill and the waits are real time.
#[allow(clippy::disallowed_methods)]
#[test]
#[ignore = "needs a small file system of its own (WORLDD_SMALL_DISKS): v2/tools/ci.sh worldd"]
fn o10_b_a_low_disk_is_said_before_it_is_full() {
    const LOW: u64 = 16 << 20;
    let disk = small_disk("o10_b_a_low_disk_is_said_before_it_is_full");
    let d = scratch("o10l");
    let (seed, body, root, ground) = seeded(&d);
    let w = Walker { body, root, ground };
    let socket = d.join("s");
    let script = r#"cp -a "$2" "$1/w" || exit 98
"$3" serve --dir "$1/w" --socket "$4" --checkpoint-every 2048; echo "o10: exited $?""#;
    let mut c = Command::new("sh");
    c.args(["-c", script, "sh"])
        .arg(&disk)
        .arg(&seed)
        .arg(env!("CARGO_BIN_EXE_worldd"))
        .arg(&socket)
        .env("WORLDD_DISK_LOW_BYTES", LOW.to_string())
        .env("WORLDD_DISK_LOW_PCT", "0");
    let world = run(c);
    world.line("listening");
    let health = || std::fs::read_to_string(disk.join("w/health.json")).unwrap_or_default();
    let health_says = |state: &str, within: Duration| {
        let began = Instant::now();
        let want = format!("\"disk\":{{\"state\":\"{state}\"");
        while began.elapsed() < within {
            if health().contains(&want) {
                return Some(began.elapsed().as_millis());
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        None
    };
    assert!(
        health_says("ok", Duration::from_secs(5)).is_some(),
        "health names the disk ok at the start: {}",
        health()
    );
    let mut c = None;
    let (ms, a) = ask(&socket, &mut c, &w, 1, Duration::from_secs(30));
    println!("B before: walk 1 answered {a:?} in {ms} ms");
    assert!(a.is_some(), "a walk is answered before");

    // The fill: all but 8 MiB of what is free, under the 16 MiB threshold and well short of full.
    let s = rustix::fs::statvfs(&disk).expect("the disk's room");
    let free = s.f_bavail * s.f_frsize;
    let fill = disk.join("fill");
    {
        let mut f = std::fs::File::create(&fill).expect("the fill");
        let mb = vec![7u8; 1 << 20];
        for _ in 0..(free.saturating_sub(8 << 20) >> 20) {
            f.write_all(&mb).expect("room for the fill");
        }
        f.sync_all().expect("the fill synced");
    }
    let filled_at = world.at();
    println!("B: {free} bytes were free; filled at {filled_at} ms");
    let named = world.line_within("disk.low:", Duration::from_secs(3));
    println!("B: named {named:?} at {} ms", world.at());
    assert!(
        named
            .as_deref()
            .is_some_and(|l| l.contains("nothing is safe to shed")),
        "disk.low is named within 3 s, with what is shed: {named:?}"
    );
    let in_health = health_says("low", Duration::from_secs(3));
    println!("B: health says low after {in_health:?} ms: {}", health());
    assert!(in_health.is_some(), "health.json names disk.low");
    // Nothing is refused for it while low: a walk is answered, never by the disk.
    let (ms, a) = ask(&socket, &mut c, &w, 2, Duration::from_secs(10));
    println!("B low: walk 2 answered {a:?} in {ms} ms");
    assert!(
        a.as_ref().is_some_and(|a| !a.2.contains("disk")),
        "a walk is answered while low: {a:?}"
    );
    // Said once, not at each reading.
    std::thread::sleep(Duration::from_secs(3));
    assert_eq!(
        world.said().matches("worldd: disk.low:").count(),
        1,
        "disk.low is said once: {}",
        world.said()
    );

    std::fs::remove_file(&fill).expect("the fill goes");
    let cleared = world.line_within("disk.low cleared", Duration::from_secs(3));
    println!("B: cleared {cleared:?} at {} ms", world.at());
    assert!(cleared.is_some(), "disk.low cleared is named within 3 s");
    assert!(
        health_says("ok", Duration::from_secs(3)).is_some(),
        "health.json names the disk ok again: {}",
        health()
    );
    let (ms, a) = ask(&socket, &mut c, &w, 3, Duration::from_secs(10));
    println!("B after: walk 3 answered {a:?} in {ms} ms");
    assert!(a.is_some(), "a walk is answered after");
    let said = world.said();
    println!("B: it printed:\n{said}");
    assert_eq!(
        said.matches("o10: exited").count(),
        0,
        "the world never restarts"
    );
    drop(c.take());
    drop(world);
    let _ = std::fs::remove_dir_all(&d);
}

/// O10 (#2806): a start whose disk has no room says so by name with the shortfall (on stderr, and as a start-up stamp
/// on stdout), says it again each 10 s on both, and waits without listening and without writing or removing anything
/// in the world's folder. The low room is forced (`$WORLDD_START_ROOM_BYTES` beyond any disk), never made by filling
/// one; the control, the same world at the default room, listens.
// A real process on the real clock: the wait is real time.
#[allow(clippy::disallowed_methods)]
#[test]
fn o10_c_a_start_without_room_is_said_while_it_waits() {
    fn listing(dir: &Path) -> BTreeMap<PathBuf, u64> {
        let mut out = BTreeMap::new();
        let mut todo = vec![dir.to_path_buf()];
        while let Some(d) = todo.pop() {
            for e in std::fs::read_dir(&d).expect("the folder reads").flatten() {
                let m = e.metadata().expect("its metadata");
                if m.is_dir() {
                    todo.push(e.path());
                } else {
                    out.insert(e.path(), m.len());
                }
            }
        }
        out
    }
    let d = scratch("o10r");
    let (dir, ..) = seeded(&d);
    let before = listing(&dir);
    let socket = d.join("s");
    let mut c = worldd();
    c.args(["serve", "--dir"])
        .arg(&dir)
        .arg("--socket")
        .arg(&socket)
        .env("WORLDD_START_ROOM_BYTES", (u64::MAX / 4).to_string());
    let mut world = run(c);
    let said = world.line("worldd: disk.full:");
    assert!(said.contains("short"), "the shortfall: {said}");
    world.line("start-up: disk.full, waiting for room");
    let again = world.line("worldd: disk.full: still");
    assert!(again.contains("short"), "the shortfall again: {again}");
    world.line("start-up: disk.full: still");
    assert!(
        world.child.try_wait().expect("its status").is_none(),
        "it still waits: {}",
        world.said()
    );
    println!("C: waiting; it printed:\n{}", world.said());
    assert!(
        !world.said().contains("listening"),
        "never listens without room"
    );
    assert_eq!(listing(&dir), before, "nothing written or removed");
    drop(world);

    // The control: the same world, the room a start needs by default, listens.
    let mut c = worldd();
    c.args(["serve", "--dir"])
        .arg(&dir)
        .arg("--socket")
        .arg(&socket)
        .env_remove("WORLDD_START_ROOM_BYTES");
    let world = run(c);
    world.line("listening");
    assert!(
        !world.said().contains("disk.full"),
        "no wait with room: {}",
        world.said()
    );
    drop(world);
    let _ = std::fs::remove_dir_all(&d);
}
