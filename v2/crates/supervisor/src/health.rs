//! The restart record and the health record, kept by the supervisor because a world that cannot start writes none.
//!
//! - **The restart record** (`health/<world>.log`): one line per event, `<ms> start`, `<ms> ready` (the world said it
//!   serves), `<ms> exit <what>` (a failure), `<ms> asleep` (the world went to sleep, exit 75: its next start is a
//!   wake) or `<ms> stop` (any other planned stop, no failure). The launcher writes `start`, the unit's
//!   `ExecStartPost` `ready` and its `ExecStopPost` the end. An operator letting a held world go writes `<ms> unheld`
//!   (#8105). The last [`KEEP`] lines are kept.
//! - **The health record** (`health/<world>.json`), judged from it at each event by [`judge`]: `running`, `starting`,
//!   `restarting`, `asleep`, `stopped`, `held` (the launcher refused it for good, #7783: its last exit says why, and
//!   no restart follows), or `restart-loop` for a world started [`LOOP_STARTS`] times in [`LOOP_WINDOW_MS`] that is
//!   not serving, with its count, its last exit and its next try.

use std::path::{Path, PathBuf};

use crate::sleep::EXIT_ASLEEP;
use crate::{
    EXIT_BUILD_MISMATCH, EXIT_BUILD_MISSING, EXIT_HELD, EXIT_PIN_MISSING, RESTART_MAX_MS,
    RESTART_SEC_MS, RESTART_STEPS,
};

/// Starts within [`LOOP_WINDOW_MS`] that make a world not serving a `restart-loop`.
pub const LOOP_STARTS: usize = 5;
pub const LOOP_WINDOW_MS: i64 = 5 * 60 * 1000;
/// Lines of the restart record kept.
pub const KEEP: usize = 200;
/// Kills for memory within [`HOLD_WINDOW_MS`] after which a world is held, not started again (#8105).
pub const HOLD_KILLS: usize = 3;
pub const HOLD_WINDOW_MS: i64 = 30 * 60 * 1000;
/// How the restart record begins the exit of a world held for memory: [`memory_hold`] finds it again after any restart.
const HELD_FOR_MEMORY: &str = "held: oom-kill: ";

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Event {
    Start,
    Ready,
    Exit(String),
    Stop,
    /// Gone to sleep (exit [`EXIT_ASLEEP`]): no failure, and not a start.
    Asleep,
    /// Refused for good by the launcher (exit [`EXIT_HELD`], #7783): not restarted; the exit before it says why.
    Held,
    /// An operator let a world held for memory go (#8105): kills before it no longer count.
    Unheld,
}

/// What the health record says of one world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Health {
    pub state: &'static str,
    /// Starts within the last five minutes.
    pub count: usize,
    /// Failures since the world last served.
    pub failures: i64,
    pub last_exit: Option<String>,
    /// When the next try is due, ms, while the world waits for one.
    pub next_try: Option<i64>,
}

/// systemd's delay before restart `n` (0 the first): from [`RESTART_SEC_MS`] growing exponentially to
/// [`RESTART_MAX_MS`] over [`RESTART_STEPS`] restarts.
pub fn delay_ms(n: i64) -> i64 {
    if n >= RESTART_STEPS {
        return RESTART_MAX_MS;
    }
    let ratio = RESTART_MAX_MS as f64 / RESTART_SEC_MS as f64;
    (RESTART_SEC_MS as f64 * ratio.powf(n as f64 / RESTART_STEPS as f64)) as i64
}

/// The health record judged from the restart record at `now`.
pub fn judge(events: &[(i64, Event)], now: i64) -> Health {
    let count = events
        .iter()
        .filter(|(t, e)| *e == Event::Start && now - t < LOOP_WINDOW_MS)
        .count();
    let since_ready = events
        .iter()
        .rposition(|(_, e)| *e == Event::Ready)
        .map_or(0, |k| k + 1);
    let failures = events[since_ready..]
        .iter()
        .filter(|(_, e)| matches!(e, Event::Exit(_)))
        .count() as i64;
    let last_exit = events.iter().rev().find_map(|(_, e)| match e {
        Event::Exit(what) => Some(what.clone()),
        _ => None,
    });
    let last = events.last();
    let next_try = match last {
        Some((t, Event::Exit(_))) => Some(t + delay_ms(failures - 1)),
        _ => None,
    };
    let state = match last.map(|(_, e)| e) {
        Some(Event::Ready) => "running",
        Some(Event::Stop | Event::Unheld) => "stopped",
        Some(Event::Asleep) => "asleep",
        Some(Event::Held) => "held",
        _ if count >= LOOP_STARTS => "restart-loop",
        Some(Event::Exit(_)) => "restarting",
        _ => "starting",
    };
    Health {
        state,
        count,
        failures,
        last_exit,
        next_try,
    }
}

/// Why the launcher holds a world for memory (#8105), from its restart record before this start, or `None`. A world whose
/// last end is the [`HOLD_KILLS`]th `oom-kill` (systemd's own result for the unit) within [`HOLD_WINDOW_MS`] is held;
/// one already held stays held, through a reboot or a release's restart, until [`Event::Unheld`]. No other exit counts.
pub fn memory_hold(events: &[(i64, Event)]) -> Option<String> {
    let from = events
        .iter()
        .rposition(|(_, e)| *e == Event::Unheld)
        .map_or(0, |k| k + 1);
    let events = &events[from..];
    let exits = |begins: &'static str| {
        events.iter().filter_map(move |(t, e)| match e {
            Event::Exit(what) if what.starts_with(begins) => Some((*t, what)),
            _ => None,
        })
    };
    if let Some((_, what)) = exits(HELD_FOR_MEMORY).next_back() {
        return what.strip_prefix("held: ").map(str::to_owned);
    }
    let Some((last, Event::Exit(what))) = events.last() else {
        return None;
    };
    let kills = exits("oom-kill")
        .filter(|(t, _)| last - t <= HOLD_WINDOW_MS)
        .count();
    (what.starts_with("oom-kill") && kills >= HOLD_KILLS).then(|| {
        format!(
            "oom-kill: killed for memory {HOLD_KILLS} times within {} min",
            HOLD_WINDOW_MS / 60_000
        )
    })
}

/// Lets a world held for memory go (#8105): its next start runs it, and its kills are counted afresh. Whether it was
/// held; a world that was not is left as it is.
pub fn unhold(root: &Path, world: &str, now: i64) -> std::io::Result<bool> {
    let held = memory_hold(&read(root, world)).is_some();
    if held {
        record(root, world, now, Event::Unheld)?;
    }
    Ok(held)
}

/// How a unit's main process ended, from what systemd hands `ExecStopPost`: `$SERVICE_RESULT`, `$EXIT_CODE` and
/// `$EXIT_STATUS`. `None` is a planned stop, no failure.
pub fn exit_name(result: &str, code: &str, status: &str) -> Option<String> {
    if result == "success" {
        return None;
    }
    let named = match (code, status.parse::<i32>().ok()) {
        ("exited", Some(EXIT_PIN_MISSING)) => "pin.missing",
        ("exited", Some(EXIT_HELD)) => "held",
        ("exited", Some(EXIT_BUILD_MISSING)) => "build.missing",
        ("exited", Some(EXIT_BUILD_MISMATCH)) => "build.mismatch",
        ("exited", Some(86)) => "tick-stalled",
        ("exited", Some(87)) => "disk-failed",
        _ => result,
    };
    Some(format!("{named} ({code} {status})"))
}

/// The event for how a unit's main process ended: [`Event::Asleep`] for exit [`EXIT_ASLEEP`] (a success to systemd),
/// else [`exit_name`]'s failure, else [`Event::Stop`].
pub fn ended(result: &str, code: &str, status: &str) -> Event {
    if code == "exited" && status.parse() == Ok(EXIT_ASLEEP) {
        return Event::Asleep;
    }
    if code == "exited" && status.parse() == Ok(EXIT_HELD) {
        return Event::Held;
    }
    exit_name(result, code, status).map_or(Event::Stop, Event::Exit)
}

fn log_path(root: &Path, world: &str) -> PathBuf {
    root.join("health").join(format!("{world}.log"))
}

pub fn record_path(root: &Path, world: &str) -> PathBuf {
    root.join("health").join(format!("{world}.json"))
}

/// The restart record, oldest first; lines it cannot read are skipped.
pub fn read(root: &Path, world: &str) -> Vec<(i64, Event)> {
    let text = std::fs::read_to_string(log_path(root, world)).unwrap_or_default();
    text.lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, ' ');
            let t = parts.next()?.parse().ok()?;
            let e = match (parts.next()?, parts.next()) {
                ("start", _) => Event::Start,
                ("ready", _) => Event::Ready,
                ("stop", _) => Event::Stop,
                ("asleep", _) => Event::Asleep,
                ("held", _) => Event::Held,
                ("unheld", _) => Event::Unheld,
                ("exit", Some(what)) => Event::Exit(what.to_owned()),
                _ => return None,
            };
            Some((t, e))
        })
        .collect()
}

/// Adds `event` to the restart record at `now` and writes the health record again. Returns the health record.
pub fn record(root: &Path, world: &str, now: i64, event: Event) -> std::io::Result<Health> {
    let mut events = read(root, world);
    events.push((now, event));
    let from = events.len().saturating_sub(KEEP);
    let events = &events[from..];
    let mut text = String::new();
    for (t, e) in events {
        let line = match e {
            Event::Start => format!("{t} start\n"),
            Event::Ready => format!("{t} ready\n"),
            Event::Stop => format!("{t} stop\n"),
            Event::Asleep => format!("{t} asleep\n"),
            Event::Held => format!("{t} held\n"),
            Event::Unheld => format!("{t} unheld\n"),
            Event::Exit(what) => format!("{t} exit {}\n", what.replace('\n', " ")),
        };
        text.push_str(&line);
    }
    std::fs::create_dir_all(root.join("health"))?;
    write_whole(&log_path(root, world), &text)?;
    let health = judge(events, now);
    write_whole(&record_path(root, world), &to_json(world, now, &health))?;
    Ok(health)
}

fn write_whole(path: &Path, text: &str) -> std::io::Result<()> {
    write_synced(path, text.as_bytes())
}

/// Writes `bytes` whole under `<path>.new`, syncs it, renames it to `path` and syncs the folder, so a crash or a power
/// cut leaves the old file or the new one, never a short one (B1-7).
pub(crate) fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let tmp = path.with_extension("new");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    if let Some(dir) = path.parent().filter(|d| !d.as_os_str().is_empty()) {
        std::fs::File::open(dir)?.sync_all()?;
    }
    Ok(())
}

/// The health record as one line of JSON.
pub fn to_json(world: &str, at: i64, h: &Health) -> String {
    let opt_str = |s: &Option<String>| {
        s.as_ref().map_or("null".to_owned(), |s| {
            format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
        })
    };
    let opt_num = |n: Option<i64>| n.map_or("null".to_owned(), |n| n.to_string());
    format!(
        "{{\"world\":\"{world}\",\"at\":{at},\"state\":\"{}\",\"count\":{},\"failures\":{},\"last_exit\":{},\"next_try\":{}}}\n",
        h.state,
        h.count,
        h.failures,
        opt_str(&h.last_exit),
        opt_num(h.next_try)
    )
}

#[cfg(test)]
mod tests {
    /// B1-7: the synced write leaves the whole new file under its name and no temporary.
    #[test]
    fn a_synced_write_leaves_the_whole_file_and_no_temporary() {
        let dir = std::env::temp_dir().join(format!("supervisor-synced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("world.json");
        std::fs::write(&path, "old").unwrap();
        let new = "{\"world\":\"w\"}\n".repeat(500);
        super::write_synced(&path, new.as_bytes()).unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), new);
        assert!(!path.with_extension("new").exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    use super::*;

    #[test]
    fn five_failed_starts_in_five_minutes_are_a_restart_loop() {
        let mut events = vec![(0, Event::Start), (10, Event::Ready)];
        for k in 0..5 {
            events.push((
                1000 + k * 100,
                Event::Exit("build.missing (exited 78)".into()),
            ));
            events.push((1050 + k * 100, Event::Start));
        }
        events.push((2000, Event::Exit("build.missing (exited 78)".into())));
        let h = judge(&events, 2001);
        assert_eq!(h.state, "restart-loop");
        assert_eq!(h.count, 6);
        assert_eq!(h.failures, 6);
        assert_eq!(h.last_exit.as_deref(), Some("build.missing (exited 78)"));
        assert_eq!(h.next_try, Some(2000 + delay_ms(5)));
        // Serving again ends the loop.
        events.push((2100, Event::Start));
        events.push((2200, Event::Ready));
        assert_eq!(judge(&events, 2201).state, "running");
    }

    #[test]
    fn the_delay_grows_to_its_longest_and_stays() {
        assert_eq!(delay_ms(0), RESTART_SEC_MS);
        assert!((1..RESTART_STEPS).all(|n| delay_ms(n) > delay_ms(n - 1)));
        assert_eq!(delay_ms(RESTART_STEPS), RESTART_MAX_MS);
        assert_eq!(delay_ms(1000), RESTART_MAX_MS);
    }

    #[test]
    fn a_planned_stop_is_no_failure() {
        assert_eq!(exit_name("success", "exited", "0"), None);
        assert_eq!(
            exit_name("exit-code", "exited", "78").as_deref(),
            Some("build.missing (exited 78)")
        );
        assert_eq!(
            exit_name("oom-kill", "killed", "KILL").as_deref(),
            Some("oom-kill (killed KILL)")
        );
        assert_eq!(
            exit_name("exit-code", "exited", "87").as_deref(),
            Some("disk-failed (exited 87)")
        );
        assert_eq!(
            exit_name("exit-code", "exited", "86").as_deref(),
            Some("tick-stalled (exited 86)")
        );
    }

    /// #6377 A4: a sleep is written `asleep`, read back, and judged `asleep`: no failure, not a start.
    #[test]
    fn exit_75_is_asleep() {
        assert_eq!(ended("success", "exited", "75"), Event::Asleep);
        assert_eq!(ended("success", "exited", "0"), Event::Stop);
        assert_eq!(ended("success", "killed", "TERM"), Event::Stop);
        assert_eq!(
            ended("exit-code", "exited", "86"),
            Event::Exit("tick-stalled (exited 86)".into())
        );
        let root = std::env::temp_dir().join(format!("supervisor-asleep-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        record(&root, "w", 0, Event::Start).unwrap();
        record(&root, "w", 10, Event::Ready).unwrap();
        let h = record(&root, "w", 20, Event::Asleep).unwrap();
        assert_eq!((h.state, h.failures, h.next_try), ("asleep", 0, None));
        assert_eq!(read(&root, "w").last(), Some(&(20, Event::Asleep)));
        let json = std::fs::read_to_string(record_path(&root, "w")).unwrap();
        assert!(json.contains("\"state\":\"asleep\""), "{json}");
        assert_eq!(
            record(&root, "w", 30, Event::Start).unwrap().state,
            "starting"
        );
        std::fs::remove_dir_all(&root).unwrap();
    }

    /// #7783: a launch refused for good writes its reason, then the unit's exit 76 is `held`: judged `held` with that
    /// reason as its last exit and no next try, never `restart-loop` however many starts came before it.
    #[test]
    fn exit_76_is_held_with_its_reason() {
        assert_eq!(ended("exit-code", "exited", "76"), Event::Held);
        let root =
            std::env::temp_dir().join(format!("supervisor-held-record-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for k in 0..LOOP_STARTS as i64 {
            record(&root, "w", k * 100, Event::Start).unwrap();
            record(
                &root,
                "w",
                k * 100 + 10,
                Event::Exit("pin.missing (exited 77)".into()),
            )
            .unwrap();
        }
        record(&root, "w", 1_000, Event::Start).unwrap();
        record(
            &root,
            "w",
            1_010,
            Event::Exit("held: pin.missing: record-missing: w/x".into()),
        )
        .unwrap();
        let h = record(&root, "w", 1_020, Event::Held).unwrap();
        assert_eq!(h.state, "held");
        assert_eq!(
            h.last_exit.as_deref(),
            Some("held: pin.missing: record-missing: w/x")
        );
        assert_eq!(h.next_try, None, "no restart follows");
        assert_eq!(read(&root, "w").last(), Some(&(1_020, Event::Held)));
        let json = std::fs::read_to_string(record_path(&root, "w")).unwrap();
        assert!(json.contains("\"state\":\"held\""), "{json}");
        std::fs::remove_dir_all(&root).unwrap();
    }

    const MIN: i64 = 60_000;

    fn kill() -> Event {
        ended("oom-kill", "killed", "KILL")
    }

    /// A run that served and ended with `end` at `at`.
    fn run_ended(at: i64, end: Event) -> [(i64, Event); 3] {
        [(at - 20, Event::Start), (at - 10, Event::Ready), (at, end)]
    }

    /// #8105: the third kill for memory within 30 minutes holds a world; kills further apart, and every other end, do
    /// not, however many.
    #[test]
    fn three_kills_for_memory_in_thirty_minutes_hold_a_world() {
        let ends = |ends: &[(i64, Event)]| -> Option<String> {
            let events: Vec<_> = ends
                .iter()
                .flat_map(|(at, e)| run_ended(*at, e.clone()))
                .collect();
            memory_hold(&events)
        };
        let why = Some("oom-kill: killed for memory 3 times within 30 min".to_owned());
        assert_eq!(ends(&[(MIN, kill()), (11 * MIN, kill())]), None);
        assert_eq!(
            ends(&[(MIN, kill()), (11 * MIN, kill()), (31 * MIN, kill())]),
            why
        );
        // Seven kills, never three within 30 minutes.
        let slow: Vec<_> = (1..8).map(|k| (k * 16 * MIN, kill())).collect();
        assert_eq!(ends(&slow), None);
        // A release's restarts, crashes, wedged clocks and a lost store never hold one, alone or beside two kills.
        let others = [
            ended("success", "killed", "TERM"),
            ended("signal", "dumped", "SEGV"),
            ended("exit-code", "exited", "86"),
            ended("exit-code", "exited", "77"),
            ended("timeout", "killed", "KILL"),
            ended("watchdog", "dumped", "ABRT"),
        ];
        for other in &others {
            let many: Vec<_> = (1..20).map(|k| (k * 1000, other.clone())).collect();
            assert_eq!(ends(&many), None, "{other:?}");
            assert_eq!(
                ends(&[(1000, kill()), (2000, kill()), (3000, other.clone())]),
                None,
                "{other:?}"
            );
        }
        // Two kills, a release's restart, a third kill: still three kills.
        let restarted = ended("success", "killed", "TERM");
        assert_eq!(
            ends(&[
                (1000, kill()),
                (2000, kill()),
                (3000, restarted.clone()),
                (4000, kill())
            ]),
            why
        );
        // Kills a world served on from are not its last end: a release's restart after them starts it.
        assert_eq!(
            ends(&[
                (1000, kill()),
                (2000, kill()),
                (3000, kill()),
                (4000, restarted)
            ]),
            None
        );
    }

    /// #8105: a held world stays held at every later start (a reboot's, a release's), however late and however often,
    /// until `unhold`; its kills then count afresh. Another world's record is not touched.
    #[test]
    fn a_hold_for_memory_stays_until_an_operator_lets_the_world_go() {
        let root =
            std::env::temp_dir().join(format!("supervisor-memory-hold-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        for (at, e) in run_ended(1000, kill()) {
            record(&root, "other", at, e).unwrap();
        }
        let other = std::fs::read(log_path(&root, "other")).unwrap();
        for k in 1..=HOLD_KILLS as i64 {
            assert!(!unhold(&root, "w", k * 1000).unwrap(), "not held yet");
            for (at, e) in run_ended(k * 1000, kill()) {
                record(&root, "w", at, e).unwrap();
            }
        }
        // Each later start is refused as the launcher refuses it, past the record's length and days on.
        let mut t = 4000;
        for _ in 0..=KEEP / 3 {
            let why = memory_hold(&read(&root, "w")).expect("held");
            record(&root, "w", t, Event::Start).unwrap();
            record(&root, "w", t + 1, Event::Exit(format!("held: {why}"))).unwrap();
            let h = record(&root, "w", t + 2, ended("exit-code", "exited", "76")).unwrap();
            assert_eq!((h.state, h.next_try), ("held", None));
            assert_eq!(
                h.last_exit.as_deref(),
                Some("held: oom-kill: killed for memory 3 times within 30 min")
            );
            t += 24 * 60 * MIN;
        }
        assert!(unhold(&root, "w", t).unwrap());
        assert_eq!(read(&root, "w").last(), Some(&(t, Event::Unheld)));
        assert_eq!(memory_hold(&read(&root, "w")), None);
        for k in 1..=HOLD_KILLS as i64 {
            assert_eq!(memory_hold(&read(&root, "w")), None, "{k}");
            for (at, e) in run_ended(t + k * 1000, kill()) {
                record(&root, "w", at, e).unwrap();
            }
        }
        assert!(memory_hold(&read(&root, "w")).is_some(), "held again");
        assert_eq!(std::fs::read(log_path(&root, "other")).unwrap(), other);
        std::fs::remove_dir_all(&root).unwrap();
    }
}
