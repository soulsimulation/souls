//! The machine's alarm daemon (Engine v2 O2, #2731): `supervisor alarms`, one per machine
//! (`souls-alarms.service`), the one writer of its alarm record ([`crate::alarm`]) and the one that wakes sleeping
//! worlds.
//!
//! - **At start** it reads the record and arms every alarm, overdue first: a world whose alarm came due while the
//!   daemon or the machine was down is woken at once. A killed daemon or a reboot loses no alarm.
//! - **Early by the wake and the queue:** a world is woken at its due time less the longest wake measured lately and
//!   a quarter more (start to `awake`, or the world's own start when its unit started it; at least [`WAKE_FLOOR_US`])
//!   less [`START_US`] for each other world due within a second either side of it, so 100 worlds due in one second
//!   are started in order and each is up before its due change. A woken world waits for
//!   its due time; it never commits early.
//! - **By an intent:** `wake <world>` (the gateway holds an intent for it) starts the world now, if it is asleep.
//!   Nothing else wakes one: a viewer never reaches this socket.
//! - **Only a world it knows is asleep (#6377):** a world is asleep from the alarm the daemon acknowledged until it
//!   says `awake`, or an operator says `stopped <world>` (`supervisor stopped`, sent by `world-stop.sh`): its line in
//!   the record. `wake` for a world with no line is answered `no not-asleep` and starts nothing, so a world an
//!   operator stopped stays stopped while its gateway holds intents. A removed line is written at the daemon's next
//!   idle second ([`Record::flush`]), so a crowd waking costs one write.
//! - **Only this machine's worlds (#6589):** a line's name must be a world's name with a folder under the worlds
//!   root, or it is answered `no name` and starts and writes nothing; a line is at most [`LINE_MAX`] bytes sent
//!   within [`LINE_WITHIN`], and at most [`CONNECTIONS_MAX`] connections are served at once ([`listen`]).
//! - **Idle:** with nothing to fire it blocks on its queue, re-reading the wall clock at least every
//!   [`RECHECK_US`], so a stepped clock moves an alarm by at most that much (clock jumps are O10's).
//!
//! Waking is [`Waker`]: `systemctl start --no-block worldd@<world>.service` on a machine ([`Systemd`]), or a program
//! given the world's name ([`Program`]).

use std::collections::{BTreeMap, VecDeque};
use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::time::{Duration, Instant};

use directoryd::directory::store::Store;

use crate::alarm::Record;
use crate::{World, world_folder};

/// The shortest lead a world is woken with, µs: before any wake is measured, and the floor after.
pub const WAKE_FLOOR_US: i64 = 500_000;
/// The extra lead for each other world due within a second either side of this one, µs: systemd starts units one at
/// a time, and O2's runs measured 30 to 68 ms a start on a loaded 2-processor machine. A crowd of 100 is woken about
/// 8 s early, which costs nothing: a world never commits early.
pub const START_US: i64 = 80_000;
/// The longest the daemon blocks before it reads the wall clock again, µs.
pub const RECHECK_US: i64 = 1_000_000;
/// Wakes measured that the lead is the longest of.
const MEASURED: usize = 16;

/// Starts worlds: every world due at once in one call, so a crowd costs one start request, not one per world.
pub trait Waker {
    fn wake(&mut self, worlds: &[String]);
}

/// `systemctl start --no-block worldd@<world>.service ...`, all in one call: a world already running is left as it
/// is. One call per world measured about 20 ms each, so 100 due in one second were started over 2 s (O2's runs). Not
/// waited for: the daemon's loop never blocks on systemd.
pub struct Systemd;

impl Waker for Systemd {
    fn wake(&mut self, worlds: &[String]) {
        if worlds.is_empty() {
            return;
        }
        let child = Command::new("systemctl")
            .args(["start", "--no-block"])
            .args(worlds.iter().map(|w| format!("worldd@{w}.service")))
            .stdin(Stdio::null())
            .spawn();
        let n = worlds.len();
        match child {
            // Reaped on its own thread, so the loop goes on while systemd queues the starts.
            Ok(mut c) => {
                std::thread::spawn(move || {
                    if !c.wait().is_ok_and(|s| s.success()) {
                        eprintln!("alarms: wake of {n} worlds: systemctl failed");
                    }
                });
            }
            Err(e) => eprintln!("alarms: wake of {n} worlds: {e}"),
        }
    }
}

/// A program run with the world's name, not waited for (a machine without systemd).
pub struct Program(pub String);

impl Waker for Program {
    fn wake(&mut self, worlds: &[String]) {
        for world in worlds {
            let r = Command::new(&self.0)
                .arg(world)
                .stdin(Stdio::null())
                .spawn();
            if let Err(e) = r {
                eprintln!("alarms: wake {world}: {e}");
            }
        }
    }
}

/// What the socket hands the daemon; each carries where its answer goes.
pub enum Msg {
    Alarm(String, Option<i64>, Sender<String>),
    Wake(String, Sender<String>),
    /// A world up, with how long its own start took (µs) when it says.
    Awake(String, Option<i64>),
    /// An operator stopping a world: it is not asleep, so no intent starts it.
    Stopped(String, Sender<String>),
}

/// The longest line the socket reads, its newline included: a longer one is closed with no answer.
pub const LINE_MAX: usize = 256;
/// How long a connection has to send its line, from its start: a slower one is closed with no answer.
pub const LINE_WITHIN: Duration = Duration::from_secs(2);
/// Connections served at once: one over is closed at once. A world says one short line when it sleeps and one when
/// it is up, each answered in milliseconds, so this is far above a machine's worth of worlds doing so together.
pub const CONNECTIONS_MAX: usize = 64;

/// Reads one line from each connection to `socket` and hands it on; answers what comes back (#6589).
///
/// The daemon runs as root and every service of the machine can write to its socket, so it takes a name only of a
/// world of this machine: one that parses as a world's name, in that exact form, with a folder under `root`
/// ([`crate::world_folder`]). Any other is answered `no name` and nothing is started or written, so the record and
/// the daemon's memory hold only this machine's worlds. A line is at most [`LINE_MAX`] bytes sent within
/// [`LINE_WITHIN`], and at most [`CONNECTIONS_MAX`] are served at once; past either the connection is closed.
pub fn listen(socket: &Path, root: &Path, to: Sender<Msg>) -> std::io::Result<()> {
    let _ = std::fs::remove_file(socket);
    let listener = UnixListener::bind(socket)?;
    let root = root.to_owned();
    let live = Arc::new(AtomicUsize::new(0));
    std::thread::Builder::new()
        .name("alarms-listen".into())
        .spawn(move || {
            for stream in listener.incoming().flatten() {
                // One over the limit is dropped here: closed at once.
                let Some(held) = Held::take(&live) else {
                    continue;
                };
                let (to, root) = (to.clone(), root.clone());
                // A thread that fails to start drops its closure, and with it the connection and its place.
                let started = std::thread::Builder::new().spawn(move || {
                    let mut stream = stream;
                    serve(&mut stream, &root, &to);
                    // Its place is given back before it closes: a caller that saw it close finds the place free.
                    drop(held);
                    drop(stream);
                });
                if let Err(e) = started {
                    eprintln!("alarms: connection not served: {e}");
                }
            }
        })?;
    Ok(())
}

/// One connection's place among the [`CONNECTIONS_MAX`] served at once, given back when it ends.
struct Held(Arc<AtomicUsize>);

impl Held {
    fn take(live: &Arc<AtomicUsize>) -> Option<Held> {
        live.fetch_update(Ordering::SeqCst, Ordering::SeqCst, |n| {
            (n < CONNECTIONS_MAX).then_some(n + 1)
        })
        .ok()
        .map(|_| Held(live.clone()))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Whether `name` is a world of this machine: a world's name in its own form, with a folder under `root`.
fn known(root: &Path, name: &str) -> bool {
    World::parse(name).is_ok_and(|w| w.name() == name && world_folder(root, &w).is_dir())
}

/// The connection's one line, without its newline: `None` when it is longer than [`LINE_MAX`], not sent within
/// [`LINE_WITHIN`], not text, or the connection failed. A line ended by the connection's end counts.
#[allow(clippy::disallowed_methods)] // a connection's deadline is real time, never a world's
fn read_line(s: &mut UnixStream) -> Option<String> {
    let by = Instant::now() + LINE_WITHIN;
    let mut line = Vec::with_capacity(LINE_MAX);
    let mut chunk = [0u8; LINE_MAX];
    loop {
        let left = by.saturating_duration_since(Instant::now());
        if left.is_zero() || line.len() >= LINE_MAX {
            return None;
        }
        s.set_read_timeout(Some(left)).ok()?;
        let n = match s.read(&mut chunk[..LINE_MAX - line.len()]) {
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) => return None,
        };
        let got = &chunk[..n];
        if let Some(k) = got.iter().position(|b| *b == b'\n') {
            line.extend_from_slice(&got[..k]);
            return String::from_utf8(line).ok();
        }
        if n == 0 {
            return if line.is_empty() {
                None
            } else {
                String::from_utf8(line).ok()
            };
        }
        line.extend_from_slice(got);
    }
}

/// Reads one connection's line, hands it on, and answers it.
fn serve(s: &mut UnixStream, root: &Path, to: &Sender<Msg>) {
    let Some(line) = read_line(s) else {
        return;
    };
    let (tx, rx) = mpsc::channel();
    let msg = match line.split_whitespace().collect::<Vec<_>>()[..] {
        ["alarm" | "wake" | "awake" | "stopped", world, ..] if !known(root, world) => {
            let _ = s.write_all(b"no name\n");
            return;
        }
        ["alarm", world, "none"] => Some(Msg::Alarm(world.into(), None, tx)),
        ["alarm", world, due] => due
            .parse()
            .ok()
            .map(|d| Msg::Alarm(world.into(), Some(d), tx)),
        ["wake", world] => Some(Msg::Wake(world.into(), tx)),
        ["stopped", world] => Some(Msg::Stopped(world.into(), tx)),
        ["awake", world] => {
            let _ = to.send(Msg::Awake(world.into(), None));
            let _ = s.write_all(b"ok\n");
            return;
        }
        ["awake", world, took] => {
            let _ = to.send(Msg::Awake(world.into(), took.parse().ok()));
            let _ = s.write_all(b"ok\n");
            return;
        }
        _ => None,
    };
    let answer = match msg {
        Some(m) => match to.send(m) {
            Ok(()) => rx.recv().unwrap_or_else(|_| "no gone".into()),
            Err(_) => "no gone".into(),
        },
        None => format!("no unread {:?}", line.trim()),
    };
    let _ = s.write_all(format!("{answer}\n").as_bytes());
}

/// The daemon's state: the record, the worlds woken and not yet asleep again, the wakes measured.
pub struct Daemon<S: Store> {
    pub record: Record<S>,
    /// Worlds woken (by alarm or intent), with when, until they set a new alarm.
    fired: BTreeMap<String, i64>,
    wakes: VecDeque<i64>,
}

impl<S: Store> Daemon<S> {
    pub fn new(record: Record<S>) -> Daemon<S> {
        Daemon {
            record,
            fired: BTreeMap::new(),
            wakes: VecDeque::new(),
        }
    }

    /// The lead a world is woken with: the longest wake measured lately and a quarter more (a large world's start
    /// varies by a second or two: 0.133 S3b measured imported Eden at 9.7 to 11.7 s), at least [`WAKE_FLOOR_US`].
    pub fn lead(&self) -> i64 {
        let longest = self.wakes.iter().copied().max().unwrap_or(0);
        (longest + longest / 4).max(WAKE_FLOOR_US)
    }

    /// Each armed alarm's wake time, in the order of the due times (overdue first): its due time less the lead and
    /// the queue (every other world due within a second either side, started with it), and no later than the wake
    /// time of any world due after it.
    pub fn plan(&self) -> Vec<(i64, String)> {
        let mut due: Vec<(i64, &String)> = self
            .record
            .alarms
            .iter()
            .filter(|(w, _)| !self.fired.contains_key(*w))
            .filter_map(|(w, d)| d.map(|d| (d, w)))
            .collect();
        due.sort();
        let lead = self.lead();
        let mut out: Vec<(i64, String)> = due
            .iter()
            .map(|(d, w)| {
                let lo = due.partition_point(|(e, _)| *e < d - 1_000_000);
                let hi = due.partition_point(|(e, _)| *e <= d + 1_000_000);
                let queue = (hi - lo - 1) as i64;
                (d - lead - queue * START_US, (*w).clone())
            })
            .collect();
        // A world is never woken after one due later than it: the queue keeps the order of the due times.
        for k in (1..out.len()).rev() {
            out[k - 1].0 = out[k - 1].0.min(out[k].0);
        }
        out
    }

    /// Wakes every world whose wake time has come; returns when the next one is.
    pub fn fire(&mut self, now: i64, waker: &mut dyn Waker) -> Option<i64> {
        let mut due = Vec::new();
        let mut next = None;
        for (at, world) in self.plan() {
            if at > now {
                next = Some(at);
                break;
            }
            due.push(world);
        }
        waker.wake(&due);
        for world in due {
            self.fired.insert(world, now);
        }
        next
    }

    /// Handles one message from the socket.
    pub fn handle(&mut self, msg: Msg, now: i64, waker: &mut dyn Waker) {
        match msg {
            Msg::Alarm(world, due, answer) => {
                let r = self.record.set(&world, due);
                if r.is_ok() {
                    self.fired.remove(&world);
                }
                let _ = answer.send(r.map_or_else(|e| format!("no {e}"), |()| "ok".into()));
            }
            Msg::Wake(world, answer) => {
                // Only a world asleep is started: one stopped, or up, has no line (#6377).
                if !self.record.alarms.contains_key(&world) {
                    let _ = answer.send("no not-asleep".into());
                    return;
                }
                waker.wake(std::slice::from_ref(&world));
                self.fired.entry(world).or_insert(now);
                let _ = answer.send("ok".into());
            }
            Msg::Awake(world, took) => {
                // Measured from the daemon's wake when it woke the world, else the world's own start (0.133 S3b).
                let measured = self.fired.remove(&world).map(|at| now - at).or(took);
                if let Some(m) = measured {
                    self.wakes.push_back(m);
                    if self.wakes.len() > MEASURED {
                        self.wakes.pop_front();
                    }
                }
                // Up: no longer asleep. Written at the next idle second, never one write per world.
                self.record.forget(&world);
            }
            Msg::Stopped(world, answer) => {
                // In memory at once, so no wake after this answer starts it. Written now too: an operator's stop is
                // rare, and a daemon restarted before an idle second would read the line back. A failed write is
                // tried again at each idle second.
                self.record.forget(&world);
                self.fired.remove(&world);
                self.flush();
                let _ = answer.send("ok".into());
            }
        }
    }

    /// Writes the record if a line was removed since its last write; a failure is tried again at the next.
    fn flush(&mut self) {
        if let Err(e) = self.record.flush() {
            eprintln!("alarms: record not written, tried again: {e}");
        }
    }

    /// Runs until the socket's sender is gone: fires what is due, then waits for a message or the next wake time.
    pub fn run(&mut self, rx: &Receiver<Msg>, waker: &mut dyn Waker, mut now: impl FnMut() -> i64) {
        loop {
            let t = now();
            let next = self.fire(t, waker);
            let wait = next.map_or(RECHECK_US, |n| (n - t).clamp(0, RECHECK_US));
            match rx.recv_timeout(Duration::from_micros(wait as u64)) {
                Ok(msg) => self.handle(msg, now(), waker),
                Err(RecvTimeoutError::Timeout) => self.flush(),
                Err(RecvTimeoutError::Disconnected) => {
                    self.flush();
                    return;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use directoryd::directory::store::Memory;

    #[derive(Default)]
    struct Woken(Vec<String>);

    impl Waker for Woken {
        fn wake(&mut self, worlds: &[String]) {
            self.0.extend_from_slice(worlds);
        }
    }

    fn daemon(store: &Memory) -> Daemon<&Memory> {
        Daemon::new(Record::load(store, "m").expect("loaded"))
    }

    #[test]
    fn overdue_alarms_fire_first_at_start_and_nothing_due_never_fires() {
        let store = Memory::default();
        let mut d = daemon(&store);
        d.record.set("late", Some(1_000_000)).expect("set");
        d.record.set("later", Some(2_000_000)).expect("set");
        d.record.set("future", Some(100_000_000)).expect("set");
        d.record.set("idle", None).expect("set");
        // A restarted daemon: the record is all it has.
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let next = d.fire(50_000_000, &mut w);
        assert_eq!(w.0, ["late", "later"]);
        assert_eq!(next, Some(100_000_000 - WAKE_FLOOR_US));
        // Fired once: not again until the world sleeps again.
        assert_eq!(d.fire(60_000_000, &mut w), next);
        assert_eq!(w.0.len(), 2);
    }

    #[test]
    fn a_world_due_in_a_crowded_second_is_woken_earlier() {
        let store = Memory::default();
        let mut d = daemon(&store);
        for k in 0..100 {
            d.record
                .set(&format!("w{k:03}"), Some(10_000_000 + k * 5_000))
                .expect("set");
        }
        let plan = d.plan();
        // Each of the crowd is woken its lead and 99 starts early: the first of it too.
        let early = WAKE_FLOOR_US + 99 * START_US;
        assert_eq!(plan[0], (10_000_000 - early, "w000".to_owned()));
        assert_eq!(plan[99], (10_495_000 - early, "w099".to_owned()));
        assert!(plan.windows(2).all(|p| p[0].0 <= p[1].0 && p[0].1 < p[1].1));
    }

    #[test]
    fn the_lead_is_the_longest_wake_measured() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let (tx, _rx) = mpsc::channel();
        d.record.set("a", None).expect("asleep");
        d.handle(Msg::Wake("a".into(), tx), 0, &mut w);
        d.handle(Msg::Awake("a".into(), None), 900_000, &mut w);
        assert_eq!(d.lead(), 1_125_000);
        assert_eq!(w.0, ["a"]);
        // Up again later by its unit (not by the daemon): its own start is measured, not the time since that wake.
        d.handle(Msg::Awake("a".into(), Some(100_000)), 9_000_000_000, &mut w);
        assert_eq!(d.lead(), 1_125_000);
    }

    #[test]
    fn a_world_started_by_its_unit_says_how_long_its_start_took() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        // Not woken by the daemon: its own measure is the one it has.
        d.handle(Msg::Awake("eden".into(), Some(10_000_000)), 0, &mut w);
        assert_eq!(d.lead(), 12_500_000);
        d.handle(Msg::Awake("other".into(), None), 0, &mut w);
        assert_eq!(
            d.lead(),
            12_500_000,
            "an awake with no measure measures nothing"
        );
    }

    /// A store that counts its writes.
    struct Counted<'a>(&'a Memory, std::cell::Cell<usize>);

    impl Store for Counted<'_> {
        fn get(
            &self,
            key: &str,
        ) -> directoryd::directory::store::R<Option<directoryd::directory::store::Object>> {
            self.0.get(key)
        }

        fn put(
            &self,
            key: &str,
            bytes: &[u8],
            when: directoryd::directory::store::When,
        ) -> directoryd::directory::store::R<String> {
            self.1.set(self.1.get() + 1);
            self.0.put(key, bytes, when)
        }
    }

    /// Sends `msg` built with an answer channel; returns the answer.
    fn ask<S: Store>(
        d: &mut Daemon<S>,
        w: &mut Woken,
        msg: impl FnOnce(Sender<String>) -> Msg,
    ) -> String {
        let (tx, rx) = mpsc::channel();
        d.handle(msg(tx), 0, w);
        rx.recv().expect("answered")
    }

    fn alarm(world: &str) -> impl FnOnce(Sender<String>) -> Msg {
        let world = world.to_owned();
        move |tx| Msg::Alarm(world, None, tx)
    }

    fn wake(world: &str) -> impl FnOnce(Sender<String>) -> Msg {
        let world = world.to_owned();
        move |tx| Msg::Wake(world, tx)
    }

    fn stopped(world: &str) -> impl FnOnce(Sender<String>) -> Msg {
        let world = world.to_owned();
        move |tx| Msg::Stopped(world, tx)
    }

    /// #6377 A1: a world the daemon does not know is asleep is not started by an intent.
    #[test]
    fn a_wake_for_a_world_with_no_line_starts_nothing() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        assert_eq!(ask(&mut d, &mut w, wake("up")), "no not-asleep");
        assert!(w.0.is_empty(), "the waker is not called");
    }

    /// #6377 A2: after its alarm a world is started by an intent; after `awake` or an operator's `stopped` it is not.
    #[test]
    fn only_a_world_asleep_is_woken_by_an_intent() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();

        assert_eq!(ask(&mut d, &mut w, alarm("a")), "ok");
        assert_eq!(ask(&mut d, &mut w, wake("a")), "ok");
        assert_eq!(w.0, ["a"]);

        assert_eq!(ask(&mut d, &mut w, alarm("b")), "ok");
        d.handle(Msg::Awake("b".into(), None), 0, &mut w);
        assert_eq!(ask(&mut d, &mut w, wake("b")), "no not-asleep");

        assert_eq!(ask(&mut d, &mut w, alarm("c")), "ok");
        assert_eq!(ask(&mut d, &mut w, stopped("c")), "ok");
        assert_eq!(ask(&mut d, &mut w, wake("c")), "no not-asleep");
        assert_eq!(w.0, ["a"], "only the sleeper was started");

        // A world woken and then stopped before it said `awake` is not asleep either.
        assert_eq!(ask(&mut d, &mut w, stopped("a")), "ok");
        assert_eq!(ask(&mut d, &mut w, wake("a")), "no not-asleep");

        // `stopped` for a world it never knew is answered too: the operator's stop goes on.
        assert_eq!(ask(&mut d, &mut w, stopped("never")), "ok");

        // A restarted daemon reads what the loop wrote before it ended: none of them is asleep.
        let (tx, rx) = mpsc::channel::<Msg>();
        drop(tx);
        d.run(&rx, &mut w, || 0);
        assert!(daemon(&store).record.alarms.is_empty());
    }

    /// #6377 A5: a crowd waking costs one write of the record, at the daemon's next idle second.
    #[test]
    fn twenty_worlds_awake_in_a_row_are_one_write() {
        let memory = Memory::default();
        let counted = Counted(&memory, std::cell::Cell::new(0));
        let mut d = Daemon::new(Record::load(&counted, "m").expect("loaded"));
        let mut w = Woken::default();
        for k in 0..20 {
            assert_eq!(ask(&mut d, &mut w, alarm(&format!("w{k:02}"))), "ok");
        }
        let before = counted.1.get();
        let (tx, rx) = mpsc::channel();
        for k in 0..20 {
            tx.send(Msg::Awake(format!("w{k:02}"), None)).expect("sent");
        }
        // The loop handles the twenty, then is idle: one write. Ends once the sender is gone.
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1_500));
            drop(tx);
        });
        d.run(&rx, &mut w, || 0);
        sender.join().expect("joined");
        assert_eq!(counted.1.get() - before, 1, "one write for twenty");
        assert!(
            Record::load(&memory, "m")
                .expect("loaded")
                .alarms
                .is_empty()
        );
    }

    /// #6377: a world that tried to sleep and stayed up says `awake` again, so its acknowledged alarm is no sleep.
    #[test]
    fn a_world_that_stayed_up_is_not_asleep() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        assert_eq!(ask(&mut d, &mut w, alarm("a")), "ok");
        d.handle(Msg::Awake("a".into(), None), 0, &mut w);
        assert_eq!(ask(&mut d, &mut w, wake("a")), "no not-asleep");
        assert!(w.0.is_empty());
    }

    /// #6589: a daemon over a real socket in a temporary folder with one world's folder in it, its record in memory,
    /// its waker writing down what it starts.
    struct Served {
        socket: std::path::PathBuf,
        world: String,
        woken: std::sync::Arc<std::sync::Mutex<Vec<String>>>,
        store: &'static Memory,
    }

    struct Shared(std::sync::Arc<std::sync::Mutex<Vec<String>>>);

    impl Waker for Shared {
        fn wake(&mut self, worlds: &[String]) {
            self.0.lock().expect("woken").extend_from_slice(worlds);
        }
    }

    fn served(tag: &str) -> Served {
        let root = std::env::temp_dir().join(format!("supervisor-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let world =
            World::parse(&format!("{}-{}-7", "ab".repeat(16), "01".repeat(16))).expect("a world");
        std::fs::create_dir_all(world_folder(&root, &world)).expect("its folder");
        let socket = root.join("a.sock");
        let store: &'static Memory = Box::leak(Box::default());
        let woken = std::sync::Arc::default();
        let (tx, rx) = mpsc::channel();
        listen(&socket, &root, tx).expect("listening");
        let mut waker = Shared(std::sync::Arc::clone(&woken));
        std::thread::spawn(move || {
            let mut d = Daemon::new(Record::load(store, "m").expect("loaded"));
            d.run(&rx, &mut waker, || 0);
        });
        Served {
            socket,
            world: world.name(),
            woken,
            store,
        }
    }

    /// Sends `line` as it is, then reads until the daemon closes or `within` has passed: what came back, and whether
    /// the daemon had closed by then.
    #[allow(clippy::disallowed_methods)] // a socket's timeouts are real time
    fn send(socket: &Path, line: &[u8], within: Duration) -> (String, bool) {
        let mut s = UnixStream::connect(socket).expect("connected");
        let _ = s.write_all(line);
        read_to_close(&s, Instant::now() + within)
    }

    /// Reads `s` until it is closed or `by`: what came back, and whether it was closed.
    #[allow(clippy::disallowed_methods)] // a socket's timeouts are real time
    fn read_to_close(mut s: &UnixStream, by: Instant) -> (String, bool) {
        let mut got = Vec::new();
        let mut buf = [0u8; 64];
        loop {
            let left = by.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return (String::from_utf8_lossy(&got).into(), false);
            }
            match s.set_read_timeout(Some(left)) {
                Ok(()) => {}
                // macOS refuses a timeout (EINVAL) on a socket its peer has already closed.
                Err(e) if e.kind() == std::io::ErrorKind::InvalidInput => {
                    return (String::from_utf8_lossy(&got).into(), true);
                }
                Err(e) => panic!("timeout set: {e}"),
            }
            match s.read(&mut buf) {
                Ok(0) => return (String::from_utf8_lossy(&got).into(), true),
                Ok(n) => got.extend_from_slice(&buf[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) =>
                {
                    return (String::from_utf8_lossy(&got).into(), false);
                }
                // A reset is a close too: the daemon closed with bytes it had not read.
                Err(_) => return (String::from_utf8_lossy(&got).into(), true),
            }
        }
    }

    /// One line asked, its answer.
    fn said(d: &Served, line: &str) -> String {
        let (answer, closed) = send(
            &d.socket,
            format!("{line}\n").as_bytes(),
            Duration::from_secs(5),
        );
        assert!(closed, "{line}: the daemon answered and closed");
        answer.trim().to_owned()
    }

    /// #6589 A1: a made-up name, and a world's name with no folder here, start nothing and write nothing.
    #[test]
    fn a_name_not_of_this_machines_worlds_is_refused() {
        let d = served("names");
        let elsewhere = World::parse(&format!("{}-{}-7", "cd".repeat(16), "01".repeat(16)))
            .expect("a world")
            .name();
        // The world here in another form (capitals, a padded counter) is not its name either.
        let capitals = d.world.to_uppercase();
        let padded = d.world.replace("-7", "-07");
        for name in ["eden", "../../etc", &elsewhere, &capitals, &padded] {
            for line in [
                format!("alarm {name} none"),
                format!("alarm {name} 5"),
                format!("wake {name}"),
                format!("awake {name}"),
                format!("awake {name} 100"),
                format!("stopped {name}"),
            ] {
                assert_eq!(said(&d, &line), "no name", "{line}");
            }
        }
        assert!(
            d.woken.lock().expect("woken").is_empty(),
            "the waker is not called"
        );
        assert!(d.store.keys().is_empty(), "the record is not written");

        // This machine's world is served as before.
        let w = &d.world;
        assert_eq!(said(&d, &format!("alarm {w} none")), "ok");
        assert_eq!(said(&d, &format!("wake {w}")), "ok");
        assert_eq!(said(&d, &format!("awake {w} 100")), "ok");
        assert_eq!(said(&d, &format!("stopped {w}")), "ok");
        assert_eq!(*d.woken.lock().expect("woken"), std::slice::from_ref(w));
        assert_eq!(said(&d, "hello"), "no unread \"hello\"");
    }

    /// #6589 A2: a line far too long, and a connection that sends nothing, are closed with no answer within 3 s, and
    /// the daemon answers the next.
    #[test]
    #[allow(clippy::disallowed_methods)] // a socket's timeouts are real time
    fn a_long_or_silent_line_is_closed_and_the_daemon_goes_on() {
        let d = served("bounded");
        let start = Instant::now();
        let silent = UnixStream::connect(&d.socket).expect("connected");
        let (answer, closed) = send(&d.socket, &[b'a'; 10_000], Duration::from_secs(3));
        assert!(
            closed && answer.is_empty(),
            "the long line: closed, unanswered ({answer:?})"
        );
        let (answer, closed) = read_to_close(&silent, start + Duration::from_secs(3));
        assert!(
            closed && answer.is_empty(),
            "the silent one: closed, unanswered ({answer:?})"
        );
        assert!(start.elapsed() >= LINE_WITHIN, "the silent one had its 2 s");
        // Just under the bound is a line; just over is not.
        let w = &d.world;
        let line = format!("alarm {w} none");
        let pad = " ".repeat(LINE_MAX - 1 - line.len());
        assert_eq!(said(&d, &format!("{line}{pad}")), "ok");
        assert_eq!(said(&d, &format!("{line}{pad} ")), "");
    }

    /// #6589 A3: 80 idle connections: the 16 over the limit are closed at once, the rest when their 2 s are up, and
    /// then a real world's alarm is answered within a second.
    #[test]
    #[allow(clippy::disallowed_methods)] // a socket's timeouts are real time
    fn eighty_idle_connections_leave_the_daemon_answering() {
        let d = served("crowd");
        let start = Instant::now();
        let idle: Vec<UnixStream> = (0..80)
            .map(|_| UnixStream::connect(&d.socket).expect("connected"))
            .collect();
        std::thread::sleep(Duration::from_millis(500));
        let closed_at_once = idle
            .iter()
            .filter(|s| read_to_close(s, Instant::now() + Duration::from_millis(10)).1)
            .count();
        assert_eq!(closed_at_once, 80 - CONNECTIONS_MAX);
        for s in &idle {
            let (answer, closed) = read_to_close(s, start + Duration::from_secs(3));
            assert!(
                closed && answer.is_empty(),
                "closed, unanswered ({answer:?})"
            );
        }
        let asked = Instant::now();
        assert_eq!(said(&d, &format!("alarm {} none", d.world)), "ok");
        assert!(
            asked.elapsed() < Duration::from_secs(1),
            "answered in {:?}",
            asked.elapsed()
        );
    }
}
