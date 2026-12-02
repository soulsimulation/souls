//! K7's watchdog (#2647), soft and hard: a tick held 600 ms is a stall the world says and runs on from, with no
//! exit; a tick held for good ends the process at the hard limit, exit 86 (`tick-stalled`). Runs `worldd --dir`, the
//! clock alone, with a tick blocked on purpose (`--stall-at`, `--stall-for`).

// Times the process it watches: the wall-clock rule (K7) binds the engine, not its tests.
#![allow(clippy::disallowed_methods)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

mod full_pipe;
mod world_child;
use full_pipe::fill;
use world_child::SpawnWorld;

/// Runs `worldd --dir` with `args`, gathering its output lines until `done` holds for one, the process ends, or 20 s
/// pass. Returns the lines and the exit code (`None`: still running, then killed).
///
/// The output ends (its pipe closes) a moment before the ended process can be waited for: the kernel closes its files
/// first. So once the output has ended, the exit code is waited for (to the same 20 s), not read once: a single
/// `try_wait` there can land in that moment, see the process still running and kill it (#3819's flake on CI).
fn run(name: &str, args: &[&str], done: impl Fn(&str) -> bool) -> (Vec<String>, Option<i32>) {
    let dir = std::env::temp_dir().join(format!("worldd-k7-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .arg("--dir")
        .arg(&dir)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn_world()
        .expect("worldd starts");
    let out = child.stdout.take().expect("its output");
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(out).lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                return;
            }
        }
    });
    let until = Instant::now() + Duration::from_secs(20);
    let mut lines = Vec::new();
    let mut ended = false;
    while Instant::now() < until {
        match rx.recv_timeout(Duration::from_millis(100)) {
            Ok(l) => {
                let stop = done(&l);
                lines.push(l);
                if stop {
                    break;
                }
            }
            Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {}
            Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
                ended = true;
                break;
            }
        }
    }
    let mut state = child.try_wait().expect("its state");
    while ended && state.is_none() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(5));
        state = child.try_wait().expect("its state");
    }
    let code = match state {
        Some(s) => s.code(),
        None => {
            let _ = child.kill();
            let _ = child.wait();
            None
        }
    };
    let _ = std::fs::remove_dir_all(&dir);
    (lines, code)
}

fn tick_of(line: &str) -> Option<i64> {
    line.strip_prefix("tick ")?.split(' ').next()?.parse().ok()
}

#[test]
fn k7_a_600_ms_stall_is_said_and_the_world_runs_on_with_no_exit() {
    let (lines, code) = run("soft", &["--stall-at", "20", "--stall-for", "600"], |l| {
        tick_of(l).is_some_and(|n| n >= 40)
    });
    let text = lines.join("\n");
    assert_eq!(code, None, "still running after the stall:\n{text}");
    let said = lines
        .iter()
        .position(|l| l.starts_with("watchdog: stalled: no tick for"))
        .expect(&text);
    let again = lines
        .iter()
        .position(|l| l.starts_with("watchdog: ticking again after a stall of"))
        .expect(&text);
    assert!(said < again, "{text}");
    assert!(!text.contains("tick-stalled"), "{text}");
    // Every tick from the blocked one on, none skipped.
    let after: Vec<i64> = lines
        .iter()
        .filter_map(|l| tick_of(l))
        .filter(|n| *n >= 20)
        .collect();
    assert_eq!(after, (20..=40).collect::<Vec<_>>(), "{text}");
}

#[test]
fn k7_a_tick_held_for_good_ends_the_process_at_the_hard_limit() {
    let t = Instant::now();
    let (lines, code) = run(
        "hard",
        &["--stall-at", "20", "--watchdog-hard-ms", "1500"],
        |_| false,
    );
    let text = lines.join("\n");
    assert_eq!(code, Some(86), "{text}");
    let said = lines
        .iter()
        .position(|l| l.starts_with("watchdog: stalled:"))
        .expect(&text);
    let ended = lines
        .iter()
        .position(|l| l.starts_with("watchdog: tick-stalled: no tick for"))
        .expect(&text);
    assert!(said < ended, "{text}");
    assert!(
        t.elapsed() < Duration::from_secs(10),
        "ended at the given hard limit, not the default"
    );
}

/// #5634: a tick held for good ends the process at the hard limit, exit 86, whatever its stderr is: read (the
/// control), with no reader, or a full pipe nothing reads. Its stdout is read throughout. Before, the watchdog's first
/// print to a stderr with no reader panicked its thread, and to a full pipe never returned: a wedged world ran on.
#[test]
fn w5634_a_wedged_clock_ends_the_process_whatever_stderr_is() {
    let mut wrong = Vec::new();
    for case in ["open", "closed", "full"] {
        let dir = std::env::temp_dir().join(format!("worldd-5634-{case}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (said, pipe) = std::io::pipe().expect("a pipe");
        let mut c = Command::new(env!("CARGO_BIN_EXE_worldd"));
        c.arg("--dir")
            .arg(&dir)
            .args(["--stall-at", "40", "--watchdog-hard-ms", "1500"])
            .stdout(Stdio::piped())
            .stderr(pipe.try_clone().expect("its stderr"));
        let mut child = c.spawn_world().expect("worldd starts");
        // It holds a copy of the pipe's write end: kept, the world's stderr would never end.
        drop(c);
        let out = child.stdout.take().expect("its output");
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            for line in BufReader::new(out).lines().map_while(Result::ok) {
                if tx.send(line).is_err() {
                    return;
                }
            }
        });
        // Ticking, well before the held tick 40 (2 s in).
        let until = Instant::now() + Duration::from_secs(20);
        while !rx
            .recv_timeout(until.saturating_duration_since(Instant::now()))
            .is_ok_and(|l| tick_of(&l).is_some_and(|n| n >= 2))
        {
            assert!(Instant::now() < until, "{case}: it ticks within 20 s");
        }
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
        let from = Instant::now();
        let status = loop {
            if let Some(s) = child.try_wait().expect("its state") {
                break Some(s);
            }
            if from.elapsed() > Duration::from_secs(15) {
                break None;
            }
            std::thread::sleep(Duration::from_millis(10));
        };
        println!("{case}: {status:?} {} ms after", from.elapsed().as_millis());
        match status {
            Some(s) if s.code() == Some(86) => {}
            Some(s) => wrong.push(format!("{case}: ended {s}, not 86")),
            None => {
                wrong.push(format!("{case}: still running 15 s on"));
                let _ = child.kill();
                let _ = child.wait();
            }
        }
        if let (Some(mut said), "open") = (said, case) {
            let (tx, read) = channel();
            std::thread::spawn(move || {
                let mut err = String::new();
                let _ = tx.send(said.read_to_string(&mut err).map(|_| err));
            });
            let err = read
                .recv_timeout(Duration::from_secs(10))
                .expect("its stderr ends");
            if !err.is_ok_and(|e| e.contains("worldd: tick-stalled: no tick for")) {
                wrong.push(format!("{case}: tick-stalled is not said"));
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
