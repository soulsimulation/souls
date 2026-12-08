//! D6 (0.132): a served world stopped by SIGTERM or SIGINT leaves one line naming the signal, and still ends by that
//! signal, as before. #5731: it writes its history's open window before it ends.

use std::io::{BufRead, BufReader, Read};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use directoryd::directory::stand_in::{KEY_ID, StandIn};

mod full_pipe;
mod world_child;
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

/// N2's test world, seeded into `d/w`.
fn seeded(d: &Path) -> PathBuf {
    let facts = d.join("facts.json");
    std::fs::write(
        &facts,
        testworld::generate(1, 0).expect("the test world").text,
    )
    .expect("facts");
    let dir = d.join("w");
    let out = worldd()
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .args(["--souls", "0"])
        .output()
        .expect("seed runs");
    assert!(
        out.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    dir
}

/// Serves `dir` until it listens, sends it `signal` by its pid, and gives its exit status and every line it wrote.
// A real process on the real clock: the wait for its line is real time.
#[allow(clippy::disallowed_methods)]
fn stopped_by(dir: &Path, socket: &Path, signal: &str) -> (std::process::ExitStatus, Vec<String>) {
    let mut child = worldd()
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_world()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let mut readers = Vec::new();
    for pipe in [
        Box::new(child.stdout.take().unwrap()) as Box<dyn Read + Send>,
        Box::new(child.stderr.take().unwrap()),
    ] {
        let tx = tx.clone();
        readers.push(std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        }));
    }
    drop(tx);
    let mut all = Vec::new();
    loop {
        let l = lines
            .recv_timeout(Duration::from_secs(60))
            .expect("worldd serve listens within 60 s");
        let ready = l.starts_with("listening");
        all.push(l);
        if ready {
            break;
        }
    }
    let kill = Command::new("kill")
        .args([signal, &child.id().to_string()])
        .status()
        .expect("kill runs");
    assert!(kill.success());
    let status = child.wait().expect("worldd serve ends");
    for r in readers {
        let _ = r.join();
    }
    all.extend(lines.try_iter());
    (status, all)
}

#[test]
fn d6_a_sigterm_or_sigint_leaves_one_line_and_ends_by_that_signal() {
    let d = scratch("d6");
    let dir = seeded(&d);
    for (signal, number, line) in [
        ("-TERM", 15, "worldd: stopped by SIGTERM"),
        ("-INT", 2, "worldd: stopped by SIGINT"),
    ] {
        let (status, all) = stopped_by(&dir, &d.join("w.sock"), signal);
        assert_eq!(
            all.iter().filter(|l| *l == line).count(),
            1,
            "one line naming the signal: {all:?}"
        );
        assert_eq!(
            status.signal(),
            Some(number),
            "it still ends by the signal, as before: {status:?}"
        );
    }
    let _ = std::fs::remove_dir_all(&d);
}

/// The longest a stop may take: the hook's own limit (1 s for the stream to park, 8 s of the backup's drain), and 1 s
/// more. The world's unit is given the same 10 s.
const STOP_WITHIN: Duration = Duration::from_secs(10);

/// The longest a world may take to start: to listen, its stream's stop hook set.
const START_WITHIN: Duration = Duration::from_secs(60);

/// What becomes of a world's stderr before it is asked to stop.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Stderr {
    /// Its reader stays (the control).
    Open,
    /// Its reader is gone: a print to it fails.
    Closed,
    /// Its reader stays but reads nothing, and the pipe is full: a print to it waits.
    Full,
}

/// A served world, ended (this exact child, and no other) whatever happens to its test.
struct World(Child);

impl Drop for World {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl World {
    /// Sends it `signal`. It is this process's child and not yet waited for, so its pid is its own.
    fn signal(&self, signal: libc::c_int) {
        // SAFETY: a signal to this test's own child.
        assert_eq!(unsafe { libc::kill(self.0.id() as libc::pid_t, signal) }, 0);
    }

    /// How it ended and how long that took from `sent`, or none while it still runs [`STOP_WITHIN`] after it. `sent` is
    /// read before the signal goes: the world's own limit may start before the call that sends it returns.
    // A real process on the real clock.
    #[allow(clippy::disallowed_methods)]
    fn ended(&mut self, sent: Instant) -> Option<(std::process::ExitStatus, Duration)> {
        loop {
            if let Some(status) = self.0.try_wait().expect("its state") {
                return Some((status, sent.elapsed()));
            }
            if sent.elapsed() > STOP_WITHIN {
                return None;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// Whether its `stopping` thread, the one that runs a stop hook (started with the handler, #5634), is there
    /// (Linux: elsewhere not looked for).
    fn stopping(&self) -> Option<bool> {
        let tasks = std::fs::read_dir(format!("/proc/{}/task", self.0.id())).ok()?;
        Some(tasks.flatten().any(|t| {
            std::fs::read_to_string(t.path().join("comm")).is_ok_and(|c| c.trim() == "stopping")
        }))
    }
}

/// Waits until the world in `dir` says in `health.json` that its stream's backup is behind.
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
fn behind(dir: &Path) {
    let until = Instant::now() + Duration::from_secs(60);
    let behind = "\"stream_backup\":{\"state\":\"degraded\"";
    while !std::fs::read_to_string(dir.join("health.json")).is_ok_and(|h| h.contains(behind)) {
        assert!(Instant::now() < until, "the stream's backup falls behind");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// Serves `dir` until its public stream has set the stop hook and it listens, makes its stderr `stderr`, then sends it
/// `signal`. With a `store`, its stream is backed up there, and the store refuses every write before the signal, so
/// the hook's drain takes all the time it has. How it ended and what it last said on stderr, or, still running, what a
/// second signal then did. Every wait has its limit: past it this fails, and the world is ended as it is dropped.
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
fn asked_to_stop(
    dir: &Path,
    socket: &Path,
    signal: libc::c_int,
    stderr: Stderr,
    store: Option<&StandIn>,
) -> Result<(std::process::ExitStatus, Duration, Vec<String>), String> {
    let (said, pipe) = std::io::pipe().expect("a pipe");
    let mut serve = worldd();
    serve
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE");
    if let Some(store) = store {
        store.refuse_writes(0, 503, "");
        serve
            .args(["--store", &format!("{}/w5631", store.url("souls"))])
            .args(["--machine", "test-machine"])
            .env("AWS_ACCESS_KEY_ID", KEY_ID)
            .env("AWS_SECRET_ACCESS_KEY", "stand-in-secret");
    }
    let mut world = World(
        serve
            .stdout(Stdio::piped())
            .stderr(pipe.try_clone().expect("its stderr"))
            .spawn_world()
            .expect("worldd serve starts"),
    );
    // It holds a copy of the pipe's write end: kept, the world's stderr would never end.
    drop(serve);
    let (tx, lines) = channel();
    let out = world.0.stdout.take().expect("stdout");
    // Its stdout stays read in every case.
    std::thread::spawn(move || {
        for l in BufReader::new(out).lines().map_while(Result::ok) {
            let _ = tx.send(l);
        }
    });
    // The stream's thread says this line after it has set the hook.
    let (mut hooked, mut listening) = (false, false);
    let until = Instant::now() + START_WITHIN;
    while !(hooked && listening) {
        let l = lines
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .expect("the world listens and its public stream starts, both within START_WITHIN");
        hooked |= l.starts_with("start-up: public stream at ");
        listening |= l.starts_with("listening ");
    }
    if cfg!(target_os = "linux") {
        assert_eq!(world.stopping(), Some(true), "the stopping thread runs");
    }
    if let Some(store) = store {
        store.refuse_writes(usize::MAX, 503, "");
        behind(dir);
    }
    let said = match stderr {
        Stderr::Open => {
            drop(pipe);
            Some(said)
        }
        Stderr::Closed => {
            drop(pipe);
            drop(said);
            None
        }
        Stderr::Full => {
            fill(pipe);
            // Kept open and unread until the world has ended.
            Some(said)
        }
    };
    assert!(
        world.0.try_wait().expect("its state").is_none(),
        "it runs until it is asked to stop"
    );
    let sent = Instant::now();
    world.signal(signal);
    if let Some((status, took)) = world.ended(sent) {
        let mut all = String::new();
        if let (Stderr::Open, Some(mut said)) = (stderr, said) {
            let (tx, read) = channel();
            std::thread::spawn(move || {
                let mut all = String::new();
                let _ = tx.send(said.read_to_string(&mut all).map(|_| all));
            });
            all = read
                .recv_timeout(STOP_WITHIN)
                .expect("the ended world's stderr ends")
                .expect("its stderr reads");
        }
        return Ok((status, took, all.lines().map(str::to_owned).collect()));
    }
    let hook = match world.stopping() {
        Some(true) => "there",
        Some(false) => "gone",
        None => "not looked for",
    };
    let sent = Instant::now();
    world.signal(signal);
    let second = match world.ended(sent) {
        Some((status, took)) => format!("ended it after {} ms ({status})", took.as_millis()),
        None => format!("left it running {} s more", STOP_WITHIN.as_secs()),
    };
    Err(format!(
        "still running {} s after the signal, its stopping thread {hook}; a second one {second}",
        STOP_WITHIN.as_secs()
    ))
}

/// #5631: once its public stream has set the stop hook, a world asked to stop ends by that signal within the hook's
/// limit, whether or not its stderr can be written. On stderr, when it is read: the hook's line, which follows its
/// drain, then the line naming the signal, last, once each. A drain that the store refuses has its whole 8 s in both
/// cases, said or not, and only a print that never returns is ended by the limit.
#[test]
fn w5631_a_world_whose_stderr_nothing_reads_still_ends_by_the_signal() {
    let d = scratch("5631-stop");
    let dir = seeded(&d);
    let refused = d.join("refused");
    std::fs::create_dir(&refused).expect("a folder");
    let refused = seeded(&refused);
    let store = StandIn::start(1000).expect("a stand-in");
    // How long each kind of stop takes: well under the drain's 8 s; those 8 s, which the limit leaves whole; or the
    // limit, counted from the signal and before the unit's 10 s.
    let (whole, limit) = (Duration::from_secs(8), Duration::from_millis(9_500));
    let (soon, drain, cut) = (Duration::ZERO..whole, whole..limit, limit..STOP_WITHIN);
    let refusing = Some(&store);
    let (term, int) = ((libc::SIGTERM, "SIGTERM"), (libc::SIGINT, "SIGINT"));
    let mut wrong = Vec::new();
    for ((signal, name), stderr, store, within) in [
        (term, Stderr::Open, None, &soon),
        (int, Stderr::Open, None, &soon),
        (term, Stderr::Closed, None, &soon),
        (int, Stderr::Closed, None, &soon),
        (term, Stderr::Full, None, &cut),
        (term, Stderr::Open, refusing, &drain),
        (term, Stderr::Closed, refusing, &drain),
    ] {
        let (dir, backup) = match store {
            None => (&dir, "is current"),
            Some(_) => (&refused, "is still behind"),
        };
        let case = format!("{name}, stderr {stderr:?}, its backup {backup}");
        match asked_to_stop(dir, &d.join("w.sock"), signal, stderr, store) {
            Ok((status, took, said)) => {
                println!("{case}: {status} after {} ms; {said:?}", took.as_millis());
                if status.signal() != Some(signal) {
                    wrong.push(format!("{case}: not ended by it: {status}"));
                }
                if !within.contains(&took) {
                    wrong.push(format!("{case}: not within {within:?}: {took:?}"));
                }
                let at = |part: &str| -> Vec<usize> {
                    let has = |l: &String| l.contains(part);
                    (0..said.len()).filter(|&i| has(&said[i])).collect()
                };
                let hook = at(&format!(
                    "worldd: the public stream's backup {backup} before the stop"
                ));
                let last = at("worldd: stopped by ");
                if stderr == Stderr::Open
                    && !(hook.len() == 1
                        && last == [said.len() - 1]
                        && said.last() == Some(&format!("worldd: stopped by {name}")))
                {
                    wrong.push(format!(
                        "{case}: the hook's line, then the signal's: {said:?}"
                    ));
                }
            }
            Err(e) => {
                println!("{case}: {e}");
                wrong.push(format!("{case}: {e}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    let _ = std::fs::remove_dir_all(&d);
}

/// N2's test world with one Soul at (-40, 30) m, seeded into `d/h`: its folder, the Soul's body and the ground.
fn seeded_with_a_soul(d: &Path) -> (PathBuf, replica::ids::Id, replica::ids::Id) {
    let facts = d.join("facts.json");
    let text = testworld::generate(1, 0).expect("the test world").text;
    std::fs::write(&facts, &text).expect("facts");
    let ground = import_eden::load(&text).expect("loads").nodes["ground"];
    let dir = d.join("h");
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
    let meta =
        replica::rules::json::parse(&std::fs::read_to_string(dir.join("world.json")).unwrap())
            .unwrap();
    let scope: [u8; 16] = replica::encode::from_hex(
        meta.get("souls_scope")
            .and_then(replica::rules::json::Value::str)
            .unwrap(),
    )
    .unwrap()
    .try_into()
    .unwrap();
    let body = replica::ids::Id::new(replica::ids::Scope(scope), 1).unwrap();
    (dir, body, ground)
}

/// Sends the Soul `body` a walk to (`x`, 30) m over `s`, and reads its answer's kind (1 a receipt), past any progress.
fn walked(
    s: &mut std::os::unix::net::UnixStream,
    body: replica::ids::Id,
    ground: replica::ids::Id,
    sequence: u64,
    x: i64,
) -> u64 {
    use replica::encode::{Name, Value, decode, encode};
    use replica::intents::{Intent, Target};
    use std::io::Write;
    let i =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let lineage = body.scope();
    let intent = Intent {
        actor: replica::effects::Actor::Soul(body),
        verb: Name::new("eden:walk").expect("a name"),
        target: Some(Target::Node(ground)),
        parameters: std::collections::BTreeMap::from([(
            1,
            Value::Array(vec![i(x * 1_000_000), i(0), i(30_000_000)]),
        )]),
        sequence,
        basis: replica::ids::Version {
            lineage,
            zone: replica::ids::Id::new(lineage, 0).expect("the zone"),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: worldd::answers::now() + 60_000_000,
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
    loop {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).expect("an answer");
        if worldd::answers::progress_of(&frame).is_some() {
            continue;
        }
        let Value::Map(m) = decode(&frame).expect("a frame").value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = m.get(&2) else {
            panic!("an answer")
        };
        let Some(Value::Uint(k)) = a.get(&3) else {
            panic!("an answer's kind: {a:?}")
        };
        return *k;
    }
}

/// The newest bundle a day index under `h/` in `store` names: its window's start and the bundle.
fn newest_bundle(
    store: &impl directoryd::directory::store::Store,
) -> Option<replica::history::Bundle> {
    let mut rows = Vec::new();
    for key in store.list("h/").expect("lists") {
        if !key.ends_with("/index") || !key.contains("/bundles/") {
            continue;
        }
        let ix = store.get(&key).expect("reads").expect("the index");
        // An index names its bundles from the history's own prefix (`h/<world>/<lineage>/`), the part before `bundles/`.
        let prefix = &key[..key.find("bundles/").expect("a bundles key")];
        rows.extend(
            replica::history::DayIndex::read(&ix.bytes)
                .expect("a day index")
                .bundles
                .into_iter()
                .map(|(start, k, h)| (start, format!("{prefix}{k}"), h)),
        );
    }
    let (_, key, _) = rows.into_iter().max_by_key(|(start, _, _)| *start)?;
    let o = store
        .get(&key)
        .expect("reads")
        .unwrap_or_else(|| panic!("the bundle {key}"));
    Some(
        replica::history::Bundle::read(&archive::bundle_body(&o.bytes).expect("inflates"))
            .expect("a bundle"),
    )
}

/// What `dir`'s log says the history's open window held when it last changed at or before `when`, for each such
/// change: the world time of the change's newest effect and the window's bundle as a bundler fed the log's parts in
/// order gives it.
fn open_windows(dir: &Path, since: i64) -> Vec<(i64, replica::history::Bundle)> {
    let header =
        replica::effects::Header::read(&std::fs::read(dir.join("header")).expect("the header"))
            .expect("a header");
    let kind = header
        .kinds
        .iter()
        .find(|k| k.as_str().starts_with("souls:place@"))
        .expect("the world's place kind")
        .clone();
    let mut b = archive::Bundler::new(header.zone, kind);
    let mut out = Vec::new();
    for r in sim::log::recover(&std::fs::read(dir.join("log")).expect("the log"))
        .expect("the log")
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let p = replica::effects::Part::read(&r).expect("a part");
        let at = p.effects.iter().map(|e| e.envelope.at).max();
        b.feed(&header, &r).expect("fed");
        if let Some(at) = at.filter(|at| *at >= since)
            && let Some(open) = b.open_bundle().expect("the open window")
        {
            out.push((at, open));
        }
    }
    out
}

/// Serves `dir` with its history kept in `store` (`spec`) until it listens: the world, and every line it says.
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
fn served_with_a_store(
    dir: &Path,
    socket: &Path,
    spec: &str,
    env: &[(&str, &str)],
) -> (World, std::sync::mpsc::Receiver<String>) {
    let mut serve = worldd();
    serve
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .args(["--store", spec, "--machine", "test-machine"])
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE");
    for (k, v) in env {
        serve.env(k, v);
    }
    let mut world = World(
        serve
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn_world()
            .expect("worldd serve starts"),
    );
    let (tx, lines) = channel();
    for pipe in [
        Box::new(world.0.stdout.take().unwrap()) as Box<dyn Read + Send>,
        Box::new(world.0.stderr.take().unwrap()),
    ] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    let until = Instant::now() + START_WITHIN;
    loop {
        let l = lines
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .expect("the world listens within START_WITHIN");
        if l.starts_with("listening ") {
            break;
        }
    }
    (world, lines)
}

/// #5731 (A2): a world stopped by SIGTERM in the middle of a history window, its Soul walking to and fro until the
/// signal, publishes that window as it stands before it ends: the newest bundle read back from its store is the open
/// window as the log has it through the Soul's last walk, the last effect before the signal. Before #5731 the stop
/// ended the process with the archiver's last publish up to 5 s (and its lag) old, and those seconds were lost for a
/// world never started again. What was missing is printed, in ms.
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
#[test]
fn h5731_a_stopped_worlds_history_holds_its_last_window() {
    let d = scratch("5731");
    let (dir, body, ground) = seeded_with_a_soul(&d);
    let spec = d.join("bucket").display().to_string();
    let socket = d.join("w.sock");
    let (mut world, lines) = served_with_a_store(&dir, &socket, &spec, &[]);
    let mut s = std::os::unix::net::UnixStream::connect(&socket).expect("the socket");
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    // Walks of 2 m to and fro for 12 s: more than two of the archiver's 5 s publishes, and the last walk's end the
    // newest effect before the signal.
    let from = Instant::now();
    let mut sequence = 0;
    while from.elapsed() < Duration::from_secs(12) {
        sequence += 1;
        let x = if sequence % 2 == 0 { -40 } else { -38 };
        assert_eq!(
            walked(&mut s, body, ground, sequence, x),
            1,
            "walk {sequence} ends done"
        );
    }
    let signalled = worldd::answers::now();
    let sent = Instant::now();
    world.signal(libc::SIGTERM);
    let (status, took) = world.ended(sent).expect("it ends within STOP_WITHIN");
    let said: Vec<String> = lines.try_iter().collect();
    println!("ended {status} after {} ms; {said:?}", took.as_millis());
    assert_eq!(status.signal(), Some(libc::SIGTERM));
    let store = supervisor::bucket::Bucket::parse(&spec, |_| String::new()).expect("the store");
    let newest = newest_bundle(&store).expect("a bundle");
    let windows = open_windows(&dir, signalled - 30_000_000);
    let last = windows
        .iter()
        .filter(|(at, _)| *at <= signalled)
        .map(|(at, _)| *at)
        .max()
        .expect("an effect before the signal");
    let held = windows
        .iter()
        .filter(|(_, b)| b.hash() == newest.hash())
        .map(|(at, _)| *at)
        .max();
    println!(
        "#5731 measure: the newest bundle starts at {}; the log's last effect before the signal at {last}; the history \
         holds the log through {held:?}: {} ms missing",
        newest.start,
        held.map_or(i64::MAX, |h| (last - h).max(0) / 1000)
    );
    assert!(
        held.is_some_and(|h| h >= last),
        "the history holds the last effect before the stop"
    );
    assert!(
        said.iter()
            .any(|l| l == "worldd: the history's last window is written before the stop"),
        "{said:?}"
    );
    let _ = std::fs::remove_dir_all(&d);
}

/// #5731 (A3): a store that takes the history's writes and never answers them (each stalled 60 s) does not hold the
/// stop: the process ends by the signal within the stop's limit, the wait for the archiver's last window cut at its
/// 2 s, and it says the window is not written.
// A real process on the real clock.
#[allow(clippy::disallowed_methods)]
#[test]
fn h5731_a_store_that_never_answers_does_not_hold_the_stop() {
    let d = scratch("5731-stall");
    let (dir, body, ground) = seeded_with_a_soul(&d);
    let store = StandIn::start(1000).expect("a stand-in");
    let spec = format!("{}/h5731", store.url("souls"));
    let env = [
        ("AWS_ACCESS_KEY_ID", KEY_ID),
        ("AWS_SECRET_ACCESS_KEY", "stand-in-secret"),
    ];
    let socket = d.join("w.sock");
    let (mut world, lines) = served_with_a_store(&dir, &socket, &spec, &env);
    let mut s = std::os::unix::net::UnixStream::connect(&socket).expect("the socket");
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    assert_eq!(
        walked(&mut s, body, ground, 1, -38),
        1,
        "the walk ends done"
    );
    // From here every call on the history's objects waits 60 s before it is answered.
    store.stall_calls(usize::MAX, Duration::from_secs(60), "/h/");
    assert_eq!(
        walked(&mut s, body, ground, 2, -40),
        1,
        "the walk ends done"
    );
    let sent = Instant::now();
    world.signal(libc::SIGTERM);
    let (status, took) = world.ended(sent).expect("it ends within STOP_WITHIN");
    let said: Vec<String> = lines.try_iter().collect();
    println!("ended {status} after {} ms; {said:?}", took.as_millis());
    assert_eq!(status.signal(), Some(libc::SIGTERM));
    // The stream's drain (its store answers) and the 2 s wait for the archiver, and well inside the stop's limit.
    assert!(
        took < Duration::from_millis(4_000),
        "the archiver's wait is cut at its 2 s: {took:?}"
    );
    assert!(
        said.iter()
            .any(|l| l == "worldd: the public stream's backup is current before the stop"),
        "the stream's drain runs with the history stalled: {said:?}"
    );
    assert!(
        said.iter()
            .any(|l| l == "worldd: the history's last window is not written before the stop"),
        "{said:?}"
    );
    assert_eq!(
        said.last().map(String::as_str),
        Some("worldd: stopped by SIGTERM")
    );
    let _ = std::fs::remove_dir_all(&d);
}
