//! The auditor's faults and the clock (K21, #3422): a world whose every pass names standing faults runs on
//! the real clock for ten seconds while its stderr drains slowly, as a loaded log reader does, so a write to stderr
//! blocks. The clock never waits on a print: the auditor's phase stays far under one blocked write (250 ms here), and
//! the lines its printer could not keep up with are dropped, counted (`health.json`'s `audit`) and said on
//! stderr. A fault that stands is one counted line a pass (souls#7956), so 80 standing faults are one line, not 80:
//! to hold the printer up the child first fills its stderr with other writing, as a busy process does, and gives the
//! printer a short queue. `cargo test -p worldd --release --test audit_print -- --nocapture` prints the numbers.
//!
//! The slow stderr is real: the test runs itself again as a child process whose stderr is a pipe this process reads
//! a little at a time, then all at once when the child's run is measured.

#![allow(clippy::disallowed_methods)]

use std::io::{BufRead, BufReader, Read};
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use replica::ids::Scope;
use sim::log::Mem;
use worldd::answers::{self, Config};
use worldd::checkers::toggles;
use worldd::measures::{AUDIT, PHASES};

const LINEAGE: Scope = Scope([0x21; 16]);
const CHILD: &str = "WORLDD_AUDIT_CHILD";
const NAME: &str = "the_clock_never_waits_on_the_auditors_prints";
/// Bodies in the world, each holding two things in each hand.
const BODIES: usize = 40;
/// How long the world runs.
const RUN: Duration = Duration::from_secs(10);
/// The slow reader: this much of stderr every 250 ms, 16 KiB a second.
const READ: usize = 4096;
const EVERY: Duration = Duration::from_millis(250);
/// The child's other writing to stderr: the pipe's 64 KiB and six seconds of the slow reader, so the printer is held
/// up for most of the run and has the rest to catch up and say what it dropped.
const FILL: usize = 64 * 1024 + 6 * 4 * READ;
/// The printer's queue in the child: a few passes' lines.
const QUEUE: usize = 8;
/// The most the auditor's phase may take of a tick: well under one blocked write (`EVERY`), well over its slice
/// (`answers::AUDIT_TIME`, 2 ms), for a loaded machine.
const AUDIT_MOST_US: u64 = 100_000;

/// The world, run in the child: its numbers on one line of stdout.
fn child() {
    let mut w = toggles::World::build(1, BODIES, 0);
    let per_pass = w.overfill_hands();
    let mut cfg = Config::new(LINEAGE, 1);
    // 256 nodes a slice, not 64: about a pass a tick, so the printer's short queue fills at once while it is held up.
    cfg.audit = 256;
    cfg.audit_lines = QUEUE;
    // Other writing that fills the slow stderr first: the printer's writes wait behind it.
    std::thread::spawn(|| {
        let line = format!("filler {}\n", "x".repeat(4089));
        for _ in 0..FILL / line.len() {
            eprint!("{line}");
        }
    });
    let world = answers::start(w.replica, toggles::rules(), Mem::with(Vec::new()), cfg)
        .expect("the world starts");
    // The first tick, so the ticks run are counted from it.
    let mut waits = 0;
    while world.beat.read().0 < 0 {
        waits += 1;
        assert!(waits < 2_000, "the world ticks within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
    let (first, _) = world.beat.read();
    std::thread::sleep(RUN);
    let m = world.measures.clone().expect("measures are on");
    let ticks = world.beat.read().0 - first;
    let audit = PHASES
        .iter()
        .position(|p| *p == "audit")
        .expect("the audit phase");
    let health = m.health(0);
    let gauge = health
        .split_once("\"audit\":{\"passes")
        .and_then(|(_, g)| g.split_once('}'))
        .map(|(g, _)| format!("{{\"passes{g}}}"));
    println!(
        "audit-print: {per_pass} faults a pass; {ticks} ticks in {} s; worst tick {} us (p99 {} us); audit phase \
         worst {} us (p99 {} us); auditor {}",
        RUN.as_secs(),
        m.ticks.quantile(1.0),
        m.ticks.quantile(0.99),
        m.phases[audit].quantile(1.0),
        m.phases[audit].quantile(0.99),
        gauge.as_deref().unwrap_or("none"),
    );
    world.stop();
    assert!(
        m.phases[audit].quantile(1.0) < AUDIT_MOST_US,
        "the clock never waited on a print"
    );
    assert!(gauge.is_some(), "health.json carries the printer's gauge");
    assert!(
        AUDIT.drops() > 0,
        "the printer fell behind, and the clock dropped lines rather than wait"
    );
}

#[test]
fn the_clock_never_waits_on_the_auditors_prints() {
    if std::env::var_os(CHILD).is_some() {
        return child();
    }
    let mut c = Command::new(std::env::current_exe().expect("this test's binary"))
        .args(["--exact", NAME, "--nocapture", "--test-threads", "1"])
        .env(CHILD, "1")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the child runs");
    let fast = Arc::new(AtomicBool::new(false));
    let mut err = c.stderr.take().expect("its stderr");
    let reader = {
        let fast = fast.clone();
        std::thread::spawn(move || {
            let (mut text, mut buf) = (Vec::new(), vec![0; READ]);
            loop {
                let n = err.read(&mut buf).unwrap_or(0);
                if n == 0 {
                    break;
                }
                text.extend_from_slice(&buf[..n]);
                if !fast.load(Ordering::Relaxed) {
                    std::thread::sleep(EVERY);
                }
            }
            String::from_utf8_lossy(&text).into_owned()
        })
    };
    let mut numbers = None;
    for line in BufReader::new(c.stdout.take().expect("its stdout")).lines() {
        let line = line.expect("a line");
        // The harness writes the test's name on the same line, before its output.
        if let Some((_, n)) = line.split_once("audit-print: ") {
            numbers = Some(n.to_string());
            fast.store(true, Ordering::Relaxed);
        }
    }
    let status = c.wait().expect("the child ends");
    let err = reader.join().expect("the reader");
    let faults = err
        .lines()
        .filter(|l| l.starts_with("worldd: audit: Fault"))
        .count();
    let said: Vec<&str> = err
        .lines()
        .filter(|l| l.starts_with("worldd: audit:") && !l.starts_with("worldd: audit: Fault"))
        .collect();
    println!("{}", numbers.as_deref().unwrap_or("no numbers"));
    println!(
        "stderr: {faults} fault lines read; {} other audit lines, the last: {:?}",
        said.len(),
        said.last()
    );
    assert!(status.success(), "the child passed: {status}");
    assert!(numbers.is_some(), "the child measured its run");
    assert!(faults > 0, "the faults were printed");
    assert!(
        said.iter().any(|l| l.contains("fault lines dropped")),
        "the printer said it dropped lines"
    );
    // souls#7956: every pass's standing faults on one counted line, the first shown and the next two named.
    let counted = format!("({} slot-over-full this pass; also on ", 2 * BODIES);
    assert!(
        err.lines()
            .filter(|l| l.starts_with("worldd: audit: Fault"))
            .all(|l| l.contains(&counted)),
        "each pass's faults are one counted line"
    );
}
