//! A world going to sleep (Engine v2 O2, #2731): the world's side of the alarm daemon's socket.
//!
//! - **When:** a world still, with nothing due for [`QUIET_US`] ([`may_sleep`]). Agents' sockets live in the gateway
//!   and keep no world awake.
//! - **Order:** its checkpoint; then its alarm, a real time or "nothing due", written to the directory by the
//!   machine's alarm daemon and acknowledged; then it exits with [`EXIT_ASLEEP`], which its unit does not restart.
//!   An alarm not acknowledged is no sleep: the world stays up and tries again later, so no wake is ever missed.
//! - **Waking:** at start it says [`awake`], so the daemon learns how long a wake takes and wakes the next one that
//!   much early. World time never stops: a woken world catches up to now exactly (K9's jump) and commits each due
//!   change at its due time.
//!
//! The socket's lines, one asked and one answered per connection: `alarm <world> <due µs|none>` (answered `ok` once
//! written, or `no <reason>`), `wake <world>` (the gateway holding an intent; answered `ok`, or `no not-asleep` for a
//! world the daemon holds no alarm for, which it does not start), `awake <world>` (the world is up: its alarm line is
//! removed; answered `alarm <due>` when the daemon's alarm made this start, else `asked` (#5487); a world whose sleep failed
//! after its alarm was acknowledged says it again), `stopped <world>` (an operator
//! stopping it: its line is removed, so no intent starts it; answered `ok`). #6377.

use std::io::{BufRead, BufReader, Write};
use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

/// Still and nothing due for this long (µs): the world may sleep.
pub const QUIET_US: i64 = 60_000_000;

/// The quiet spell of a world its alarm started, once its due change is committed and no intent has come (#5487).
pub const ALARM_QUIET_US: i64 = 2_000_000;

/// The exit code of a world that went to sleep: its unit neither restarts it nor counts it a failure
/// (`RestartPreventExitStatus` and `SuccessExitStatus` in `worldd@.service`).
pub const EXIT_ASLEEP: i32 = 75;

/// How long a world waits for the daemon's answer.
const ANSWER_WITHIN: Duration = Duration::from_secs(5);

/// Whether a world may sleep at `now`: it is still, and nothing is due for [`QUIET_US`].
pub fn may_sleep(now: i64, next_due: Option<i64>, still: bool) -> bool {
    still && next_due.is_none_or(|d| d - now >= QUIET_US)
}

/// Puts `world` to sleep: `checkpoint` first, then its alarm (`next_due`, or none) through the daemon at `socket`.
/// `Ok` means the alarm is durable and the caller exits with [`EXIT_ASLEEP`]; an error means stay awake.
pub fn sleep(
    socket: &Path,
    world: &str,
    next_due: Option<i64>,
    checkpoint: impl FnOnce() -> std::io::Result<()>,
) -> Result<(), String> {
    checkpoint().map_err(|e| format!("checkpoint: {e}"))?;
    let due = next_due.map_or_else(|| "none".to_owned(), |d| d.to_string());
    match ask(socket, &format!("alarm {world} {due}"))?.as_str() {
        "ok" => Ok(()),
        other => Err(format!("alarm: {other}")),
    }
}

/// Tells the daemon `world` is up (best effort: a missed one only leaves the wake lead as it was).
pub fn awake(socket: &Path, world: &str) {
    let _ = ask(socket, &format!("awake {world}"));
}

/// What started a world, as the daemon answers its `awake` (#5487).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Started {
    /// Anything but its alarm (an intent, its unit), or a daemon that did not say.
    Asked,
    /// Its alarm, for the due change at this world time (µs).
    Alarm(i64),
}

impl Started {
    /// The daemon's answer to `awake`: `alarm <due>`, else asked.
    pub fn read(answer: &str) -> Started {
        match answer.split_whitespace().collect::<Vec<_>>()[..] {
            ["alarm", due] => due.parse().map_or(Started::Asked, Started::Alarm),
            _ => Started::Asked,
        }
    }
}

/// As [`awake`], with how long its own start took (µs): the daemon learns a world's start even when it did not start
/// it (the first start, by its unit), so its first alarm already wakes it early enough (0.133 S3b). What started it
/// (#5487): only the answer `alarm <due>` says its alarm did; any other answer, or none, is asked.
pub fn awake_after(socket: &Path, world: &str, took_us: i64) -> Started {
    ask(socket, &format!("awake {world} {took_us}")).map_or(Started::Asked, |a| Started::read(&a))
}

/// Asks the daemon at `socket` to wake `world` now (the gateway, holding an intent for it).
pub fn wake(socket: &Path, world: &str) -> Result<(), String> {
    match ask(socket, &format!("wake {world}"))?.as_str() {
        "ok" => Ok(()),
        other => Err(format!("wake: {other}")),
    }
}

/// Tells the daemon at `socket` that an operator is stopping `world` (`world-stop.sh`): it is not asleep, so no
/// intent starts it again until it is started.
pub fn stopped(socket: &Path, world: &str) -> Result<(), String> {
    match ask(socket, &format!("stopped {world}"))?.as_str() {
        "ok" => Ok(()),
        other => Err(format!("stopped: {other}")),
    }
}

/// One line asked, one answered.
fn ask(socket: &Path, line: &str) -> Result<String, String> {
    let mut s = UnixStream::connect(socket).map_err(|e| format!("alarm daemon: {e}"))?;
    let _ = s.set_read_timeout(Some(ANSWER_WITHIN));
    s.write_all(format!("{line}\n").as_bytes())
        .map_err(|e| format!("alarm daemon: {e}"))?;
    let mut answer = String::new();
    BufReader::new(s)
        .read_line(&mut answer)
        .map_err(|e| format!("alarm daemon: {e}"))?;
    Ok(answer.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_world_sleeps_only_when_still_with_nothing_due_for_a_minute() {
        assert!(may_sleep(0, None, true));
        assert!(may_sleep(0, Some(QUIET_US), true));
        assert!(!may_sleep(0, Some(QUIET_US - 1), true));
        assert!(!may_sleep(0, None, false));
    }

    #[test]
    fn only_alarm_and_its_due_time_is_an_alarm_start() {
        assert_eq!(Started::read("alarm 5000000"), Started::Alarm(5_000_000));
        for other in ["asked", "alarm", "ok", "alarm x", ""] {
            assert_eq!(Started::read(other), Started::Asked, "{other}");
        }
    }

    #[test]
    fn no_daemon_is_no_sleep() {
        let gone = std::env::temp_dir().join(format!("o2-no-daemon-{}.sock", std::process::id()));
        let mut checkpointed = false;
        let r = sleep(&gone, "w", Some(1), || {
            checkpointed = true;
            Ok(())
        });
        assert!(checkpointed, "the checkpoint comes first");
        assert!(r.is_err(), "no acknowledged alarm, no sleep");
    }
}
