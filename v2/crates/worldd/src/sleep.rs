//! A served world going to sleep (Engine v2 O2, #2731; 0.133 S3b): `worldd serve --sleep <alarm socket>`, as the
//! launcher starts it (`supervisor launch`). The world's side of `supervisor::sleep`, on a thread of its own:
//!
//! - **At start**, once it serves, it tells the alarm daemon it is `awake` and how long its start took, so the daemon
//!   learns how early to wake it, even before it has woken it once. The daemon answers whether its alarm made this
//!   start (#5487).
//! - **Each second** it reads the clock's [`Quiet`]: still (no intent in hand, no body moving for one) and the next
//!   due time over the world's due lists. Still for its quiet spell on end ([`Spell`]: [`QUIET_US`]; a world its alarm
//!   started, [`ALARM_QUIET_US`] after its last due change commits and never before the change it was woken for,
//!   until anything not still puts the full spell back), with nothing due within [`QUIET_US`] ([`may_sleep`]), the
//!   world sleeps.
//! - **Shipped first (#5487):** it sleeps only when its copy off the machine is current: every log record landed in
//!   the bucket and no act unshipped (`shipping::Mark`), and the public stream's backup holding its spool's head. It
//!   waits up to [`SHIPPED_WITHIN`] for that; past it, it stays up, says `staying awake: unshipped` with why, and
//!   tries at its next quiet spell. Then: the log durable to its last record (a restart replays from the newest
//!   checkpoint and the records after it, as after any restart, K18c), then its alarm acknowledged by the daemon, then
//!   the public stream's pointer saying it is still until that due time (S4w, `PublicWriter::sleep`), then exit
//!   [`EXIT_ASLEEP`]. An alarm not acknowledged, or the stream refusing (`stream-sleep`: what it has published is not
//!   the world's still state), is no sleep: it stays up and waits another quiet spell. An alarm set for a world that
//!   stayed up is harmless: its wake finds it running, and its next sleep sets a new one.
//! - An intent sent while it sleeps is held by its gateway, which asks the daemon to wake it (`gatewayd --wake`).
//!
//! Runbook: `v2/docs/runbook/sleep-and-wake.md`.

use std::path::PathBuf;
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use sim::log::Durable;
use supervisor::sleep::{
    ALARM_QUIET_US, EXIT_ASLEEP, QUIET_US, Started, awake, awake_after, may_sleep, sleep,
};
use worldd::answers::{Quiet, Real};
use worldd::shipping::Mark;
use worldd::view_out::BackupDrain;

/// How long a world that may sleep waits for its copy off the machine to be current (#5487).
pub const SHIPPED_WITHIN: Duration = Duration::from_secs(30);

/// How often that wait reads the shipper's marks.
const SHIPPED_LOOK: Duration = Duration::from_millis(100);

/// How often the watch reads the clock's [`Quiet`].
const LOOK: Duration = Duration::from_secs(1);

/// How long the public stream has to write its sleeping pointer.
const STREAM_WITHIN: Duration = Duration::from_secs(5);

/// A request to the public stream's thread: the world sleeps until `due` (none: nothing is due); answer whether its
/// pointer now says so.
pub type Ask = (Option<i64>, Sender<Result<(), String>>);

/// The public stream's pointer, still until `next_due`: written, or why not.
fn stream_asleep(stream: &Sender<Ask>, next_due: Option<i64>) -> Result<(), String> {
    let (tx, rx) = channel();
    stream
        .send((next_due, tx))
        .map_err(|_| "the public stream has stopped".to_owned())?;
    rx.recv_timeout(STREAM_WITHIN)
        .map_err(|_| "the public stream did not answer".to_owned())?
}

/// A world's quiet spell (#5487), read once each [`LOOK`] in world time: [`QUIET_US`] still on end; for a world its
/// alarm started, [`ALARM_QUIET_US`] still after its last due change committed (its next due time moved), and never
/// while the due change it was woken for is still to come (a crowd's front is woken minutes early: asleep again before
/// its change, it would be woken again and again), until any read not still (an intent, a body moving) puts the full
/// spell back for good.
#[derive(Debug)]
pub struct Spell {
    /// The due time its alarm woke it for, while that start's short spell holds.
    alarm: Option<i64>,
    since: Option<i64>,
    next: Option<Option<i64>>,
    moved: i64,
}

impl Spell {
    /// A spell for a world started as `started` says.
    pub fn new(started: Started) -> Spell {
        Spell {
            alarm: match started {
                Started::Alarm(due) => Some(due),
                Started::Asked => None,
            },
            since: None,
            next: None,
            moved: i64::MIN,
        }
    }

    /// One read at world time `t`: whether the world may now try to sleep.
    pub fn look(&mut self, still: bool, next: Option<i64>, t: i64) -> bool {
        if self.next.is_some_and(|was| was != next) {
            self.moved = t;
        }
        self.next = Some(next);
        if !still {
            self.since = None;
            self.alarm = None;
            return false;
        }
        let since = *self.since.get_or_insert(t);
        let enough = match self.alarm {
            // Its change not committed yet: it is up for it.
            Some(due) if next.is_some_and(|n| n <= due) => false,
            Some(_) => t - since.max(self.moved) >= ALARM_QUIET_US,
            None => t - since >= QUIET_US,
        };
        enough && may_sleep(t, next, still)
    }

    /// A sleep that failed: the next try is a full quiet spell on.
    pub fn stayed(&mut self) {
        self.since = None;
        self.alarm = None;
    }
}

/// Whether the world is as it was read before a wait (#5487 review): still, with the same next due time and the same
/// log records. Records that came during the wait, or anything not still, are no sleep on the old read.
fn unchanged(before: (bool, Option<i64>, u64), now: (bool, Option<i64>, u64)) -> bool {
    now.0 && now == before
}

/// Whether the world's copy off the machine is current (#5487), waited for up to `within`: every record of its log
/// (`..records`) landed and no act unshipped (`marks` reads the shipper's: records landed, acts unshipped; none when
/// the world ships nothing), then the public stream's backup holding its spool's head (`backup`, none before it has
/// started or when there is none). Why not, if not.
#[allow(clippy::disallowed_methods)] // a bounded wait on another thread's work is real time, never a world's
fn shipped(
    marks: Option<&dyn Fn() -> (u64, u64)>,
    records: u64,
    backup: &Mutex<Option<BackupDrain>>,
    within: Duration,
) -> Result<(), String> {
    let end = std::time::Instant::now() + within;
    if let Some(read) = marks {
        loop {
            let (landed, acts) = read();
            if landed >= records && acts == 0 {
                break;
            }
            if std::time::Instant::now() >= end {
                return Err(format!(
                    "{acts} acts not off the machine, records {landed} to {records} not landed"
                ));
            }
            std::thread::sleep(SHIPPED_LOOK);
        }
    }
    let drain = backup.lock().unwrap_or_else(|p| p.into_inner()).clone();
    match drain {
        Some(d) if !d.drain(end.saturating_duration_since(std::time::Instant::now())) => {
            Err("the public stream's backup is behind".to_owned())
        }
        _ => Ok(()),
    }
}

/// Starts the watch for the world `name` (its folder's name, the unit's instance), the daemon at `socket`; `mark` the
/// shipper's (none when the world ships nothing), `backup` the public stream's backup once started.
#[allow(clippy::too_many_arguments)]
pub fn watch(
    name: String,
    socket: PathBuf,
    quiet: Arc<Quiet>,
    durable: Durable,
    clock: Real,
    stream: Sender<Ask>,
    took_us: i64,
    mark: Option<Mark>,
    backup: Arc<Mutex<Option<BackupDrain>>>,
) {
    std::thread::Builder::new()
        .name("sleep".into())
        .spawn(move || {
            let mut spell = Spell::new(awake_after(&socket, &name, took_us));
            loop {
                std::thread::sleep(LOOK);
                let (still, next, records) = quiet.read();
                // The world's time (O10): its due times are on it, not on the machine's clock.
                let t = clock.now_us();
                if !spell.look(still, next, t) {
                    continue;
                }
                // #5487: no alarm is set, and so no sleep, while its copy off the machine is behind.
                let marks = mark
                    .as_ref()
                    .map(|m| move || (m.landed(), m.gauges().unshipped_acts));
                let marks = marks.as_ref().map(|f| f as &dyn Fn() -> (u64, u64));
                if let Err(why) = shipped(marks, records, &backup, SHIPPED_WITHIN) {
                    worldd::said::err(format!("worldd: staying awake: unshipped: {why}"));
                    spell.stayed();
                    continue;
                }
                // The wait may have taken seconds: sleep only on a read that is still true.
                if !unchanged((still, next, records), quiet.read()) {
                    continue;
                }
                let made_durable = || {
                    durable
                        .wait(records)
                        .map(|_| ())
                        .map_err(|r| std::io::Error::other(format!("{r:?}")))
                };
                match sleep(&socket, &name, next, made_durable)
                    .and_then(|()| stream_asleep(&stream, next))
                {
                    // #5634: neither line holds up the watch or its exit (`worldd::said`).
                    Ok(()) => worldd::said::exit(
                        EXIT_ASLEEP,
                        vec![(worldd::said::To::Out, format!("asleep: next due {next:?}"))],
                    ),
                    Err(e) => {
                        worldd::said::err(format!("worldd: staying awake: {e}"));
                        awake(&socket, &name);
                        spell.stayed();
                    }
                }
            }
        })
        .expect("the sleep thread");
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Reads `spell` once a second of world time from `from` to `to`, still unless `moving` holds, the next due
    /// time `next(t)`: the first time it may sleep.
    fn first_sleep(
        spell: &mut Spell,
        from: i64,
        to: i64,
        next: impl Fn(i64) -> Option<i64>,
        moving: impl Fn(i64) -> bool,
    ) -> Option<i64> {
        (from..=to)
            .step_by(1_000_000)
            .find(|&t| spell.look(!moving(t), next(t), t))
    }

    /// The sky's light due at 100 s, then the hour after: the due change commits at 100 s.
    fn hourly(t: i64) -> Option<i64> {
        Some(if t < 100_000_000 {
            100_000_000
        } else {
            3_700_000_000
        })
    }

    /// #5487 A2: a world its alarm started, up before its due change, sleeps within 5 s of that change committing.
    #[test]
    fn a_world_its_alarm_started_sleeps_again_just_after_its_due_change() {
        let mut spell = Spell::new(Started::Alarm(100_000_000));
        let slept = first_sleep(&mut spell, 90_000_000, 400_000_000, hourly, |_| false);
        let after = slept.expect("it sleeps") - 100_000_000;
        assert!(
            (ALARM_QUIET_US..=5_000_000).contains(&after),
            "{after} µs after its due change"
        );
    }

    /// #5487 A2: an intent after an alarm's start puts the full spell back; so does any world not started by its alarm.
    #[test]
    fn an_intent_after_an_alarm_start_waits_the_full_spell() {
        let mut spell = Spell::new(Started::Alarm(100_000_000));
        // An intent in hand at 102 s, two seconds after the due change: the world is not still for that second.
        let slept = first_sleep(&mut spell, 90_000_000, 400_000_000, hourly, |t| {
            t == 102_000_000
        });
        assert_eq!(
            slept,
            Some(103_000_000 + QUIET_US),
            "a full spell from the last read not still"
        );
        let mut spell = Spell::new(Started::Asked);
        let slept = first_sleep(&mut spell, 90_000_000, 400_000_000, hourly, |_| false);
        assert_eq!(
            slept,
            Some(90_000_000 + QUIET_US),
            "a world its alarm did not start keeps the full spell"
        );
    }

    /// #5487: a due change still within a minute keeps any world up, its alarm's too (`may_sleep`'s other half).
    #[test]
    fn nothing_due_within_a_minute_still_binds_an_alarm_start() {
        let mut spell = Spell::new(Started::Alarm(0));
        assert!(!spell.look(true, Some(30_000_000), 0));
        assert!(!spell.look(true, Some(30_000_000), 10_000_000));
        assert!(
            !spell.look(true, None, 12_000_000),
            "the due list moved: its 2 s begin"
        );
        assert!(
            spell.look(true, None, 14_000_000),
            "nothing due: 2 s after the due list moved"
        );
    }

    /// #5487 review: a crowd's front is woken minutes before its due change (its place in the queue). It stays up
    /// until that change commits, then sleeps within 5 s: before, it slept at once (nothing due within a minute), was
    /// planned at the front again and woken again, taking a start's place from the worlds behind it.
    #[test]
    fn a_world_woken_minutes_early_stays_up_for_its_due_change() {
        let due = 300_000_000;
        let mut spell = Spell::new(Started::Alarm(due));
        let next = |t: i64| Some(if t < due { due } else { due + 3_600_000_000 });
        let slept = first_sleep(
            &mut spell,
            due - 120_000_000,
            due + 120_000_000,
            next,
            |_| false,
        );
        let after = slept.expect("it sleeps") - due;
        assert!(
            (ALARM_QUIET_US..=5_000_000).contains(&after),
            "{after} µs after its due change"
        );
    }

    /// #5487 review: records that came while the world waited for shipping, a moved due time, or anything not still
    /// is no sleep on the read before the wait.
    #[test]
    fn a_read_changed_during_the_wait_is_no_sleep() {
        let before = (true, Some(5), 10);
        assert!(unchanged(before, (true, Some(5), 10)));
        assert!(!unchanged(before, (true, Some(5), 11)), "records came");
        assert!(
            !unchanged(before, (true, Some(6), 10)),
            "the due list moved"
        );
        assert!(!unchanged(before, (false, Some(5), 10)), "not still");
    }

    /// #5487 A1 (the wait): a mark with an act not shipped is waited for, then said; once shipped, it passes at once.
    #[test]
    fn an_unshipped_act_keeps_the_world_awake_until_it_ships() {
        let none = Mutex::new(None);
        let behind = || (0, 1);
        let why =
            shipped(Some(&behind), 1, &none, Duration::from_millis(300)).expect_err("not shipped");
        assert!(why.contains("1 acts not off the machine"), "{why}");
        // It ships while the world waits: the wait ends as soon as it has.
        let reads = std::cell::Cell::new(0);
        let ships = || {
            reads.set(reads.get() + 1);
            if reads.get() < 3 { (0, 1) } else { (1, 0) }
        };
        assert_eq!(
            shipped(Some(&ships), 1, &none, Duration::from_secs(5)),
            Ok(())
        );
        assert_eq!(reads.get(), 3);
        assert_eq!(
            shipped(None, 9, &none, Duration::ZERO),
            Ok(()),
            "a world that ships nothing"
        );
    }
}
