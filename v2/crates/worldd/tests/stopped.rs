//! D6 (0.132): a served world stopped by SIGTERM or SIGINT leaves one line naming the signal, and still ends by that
//! signal, as before (no new shutdown behaviour).

use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

use directoryd::directory::stand_in::{KEY_ID, StandIn};

mod world_child;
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

    /// Whether its `stopping` thread, the one a stop hook starts, is there (Linux: elsewhere not looked for).
    fn stopping(&self) -> Option<bool> {
        let tasks = std::fs::read_dir(format!("/proc/{}/task", self.0.id())).ok()?;
        Some(tasks.flatten().any(|t| {
            std::fs::read_to_string(t.path().join("comm")).is_ok_and(|c| c.trim() == "stopping")
        }))
    }
}

/// Writes to `pipe` until it takes no more, and leaves a writer waiting on it that fills any room it gets, until its
/// reader goes.
// A real pipe on the real clock.
#[allow(clippy::disallowed_methods)]
fn fill(pipe: std::io::PipeWriter) {
    use std::os::fd::AsRawFd;
    let mut writer = pipe.try_clone().expect("its writer");
    std::thread::spawn(move || while writer.write_all(&[b'.'; 512]).is_ok() {});
    let until = Instant::now() + Duration::from_secs(10);
    let mut full = 0;
    while full < 10 {
        assert!(Instant::now() < until, "the pipe fills");
        let mut p = libc::pollfd {
            fd: pipe.as_raw_fd(),
            events: libc::POLLOUT,
            revents: 0,
        };
        // SAFETY: one descriptor, which `pipe` holds open; no wait.
        let room = unsafe { libc::poll(&mut p, 1, 0) } != 0;
        full = if room { 0 } else { full + 1 };
        std::thread::sleep(Duration::from_millis(5));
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
        assert_eq!(world.stopping(), Some(true), "the stop hook is set");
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
