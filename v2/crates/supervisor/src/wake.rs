//! The machine's alarm daemon (Engine v2 O2, #2731): `supervisor alarms`, one per machine
//! (`souls-alarms.service`), the one writer of its alarm record ([`crate::alarm`]) and the one that wakes sleeping
//! worlds.
//!
//! - **At start** it reads the record and arms every alarm, overdue first: a world whose alarm came due while the
//!   daemon or the machine was down is woken at once. A killed daemon or a reboot loses no alarm.
//! - **Early by the wake and the queue:** a world is woken at its due time less the longest wake measured lately and
//!   a quarter more (start to `awake`, or the world's own start when its unit started it; at least [`WAKE_FLOOR_US`]),
//!   and at least [`BATCH_WAIT_US`] before the world [`BATCH`] places after it in the queue of due times, so a crowd is
//!   started earlier, never late (#5487). A woken world waits for its due time; it never commits early.
//! - **A few at a time (#5487):** at most [`BATCH`] alarm starts are in flight: a start's place is freed by its
//!   world's `awake`, or when [`BATCH_WAIT_US`] has passed. A start peaks near twice a world's settled memory, so a
//!   crowd due together never starts all at once.
//! - **`awake` is answered** `alarm <due>` when the daemon's own alarm started this start (`<due>` the due time it was
//!   woken for), else `asked` (an intent, or its unit): an alarm's world sleeps again as soon as that due change is
//!   committed and no intent has come, and never before it (#5487).
//! - **By an intent:** `wake <world>` (the gateway holds an intent for it) starts the world now, if it is asleep.
//! - **Lazy when nobody could see (#6531):** `agents <world> <n>` (its gateway, when its open agent sockets go between
//!   zero and more) and `watched <world>` (the viewers' origin, when it serves the world's stream pointer, at most once
//!   a minute) say who could see a world. An alarm is lazy when its gateway said `agents 0` and neither that nor a
//!   `watched` came in the last [`QUIET_US`]: its wake time passes and it is not started. It is started at once, as an
//!   alarm start, when it becomes eager: `agents` above 0 or `watched`; `wake` starts it too. The world then runs every
//!   owed tick, each due change at its due world time, before it answers. This is in memory only: a daemon restarted
//!   has heard no `agents`, so every alarm is eager, which is safe.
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
/// The most worlds one call to the waker starts (#5487): a start peaks near twice a world's settled memory, and four
/// Eden villages starting is about 4 GB.
pub const BATCH: usize = 4;
/// How long an alarm start holds its place among the [`BATCH`] in flight when its world has not said `awake`, µs
/// (#5487). A crowd of twenty due together is woken about 20 s early, which costs nothing: a world never commits early.
pub const BATCH_WAIT_US: i64 = 5_000_000;
/// How long a world is going down after its alarm is accepted, µs (#5487): its last word to the public stream (worldd
/// waits up to 5 s) and its unit's stop (`TimeoutStopSec=10s`), with room. A start of a unit still up is lost
/// (`systemctl start` leaves a running unit as it is), so an alarm the plan would wake within this is refused (`no
/// wake-near`: the world stays up and asks again), and `fire` holds back a world armed less than this ago, however
/// alarms set after it moved its wake.
pub const GOING_DOWN_US: i64 = 20_000_000;
/// The longest start measured, µs (#5487): an alarm start with no `awake` within this is started again (the first was
/// lost, or the unit is still starting and a second start leaves it as it is), and a longer measure is not counted, so
/// one lost start never sets the lead. Imported Eden starts in 9.7 to 11.7 s (0.133 S3b).
pub const WAKE_MAX_US: i64 = 30_000_000;
/// The longest the daemon blocks before it reads the wall clock again, µs.
pub const RECHECK_US: i64 = 1_000_000;
/// How long a world nobody is connected to must also go unwatched before its alarm is lazy, µs (#6531): ten minutes.
pub const QUIET_US: i64 = 600_000_000;
/// Wakes measured that the lead is the longest of.
const MEASURED: usize = 16;

/// Starts worlds: at most [`BATCH`] in one call, so a crowd costs a few start requests, not one per world.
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
    /// A world up, with how long its own start took (µs) when it says; answered `alarm` or `asked` (#5487).
    Awake(String, Option<i64>, Sender<String>),
    /// An operator stopping a world: it is not asleep, so no intent starts it.
    Stopped(String, Sender<String>),
    /// #6531: how many agent sockets the world's gateway holds open, when that goes between zero and more.
    Agents(String, u64, Sender<String>),
    /// #6531: the viewers' origin served the world's stream pointer.
    Watched(String, Sender<String>),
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
        [
            "alarm" | "wake" | "awake" | "stopped" | "agents" | "watched",
            world,
            ..,
        ] if !known(root, world) => {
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
        ["agents", world, n] => n.parse().ok().map(|n| Msg::Agents(world.into(), n, tx)),
        ["watched", world] => Some(Msg::Watched(world.into(), tx)),
        ["awake", world] => Some(Msg::Awake(world.into(), None, tx)),
        ["awake", world, took] => Some(Msg::Awake(world.into(), took.parse().ok(), tx)),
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

/// What started a world the daemon woke (#5487).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum By {
    /// Its alarm, for that due time: `awake` is answered `alarm <due>`.
    Alarm(i64),
    /// An intent its gateway holds: `awake` is answered `asked`.
    Intent,
}

/// The daemon's state: the record, the worlds woken and not yet asleep again, the starts in flight, the wakes measured.
pub struct Daemon<S: Store> {
    pub record: Record<S>,
    /// Worlds woken (by alarm or intent), with when and by what, until they set a new alarm.
    fired: BTreeMap<String, (i64, By)>,
    /// The alarm starts in flight, at most [`BATCH`]: each world, and when it was started (#5487).
    starting: Vec<(String, i64)>,
    /// When each world's alarm was accepted, until it is up again: it is going down for [`GOING_DOWN_US`] (#5487).
    armed: BTreeMap<String, i64>,
    /// #7823: intent wakes asked while their world was still going down (a start then is lost on a unit still up), each
    /// with when it is down: it is started again then, unless the world said `awake`, set an alarm or was stopped.
    held: BTreeMap<String, i64>,
    /// #6531: each world whose gateway said its open agent sockets went between zero and more: whether it holds any, and
    /// when it said so or the origin last said `watched`, the later. In memory only.
    seen: BTreeMap<String, (bool, i64)>,
    wakes: VecDeque<i64>,
}

impl<S: Store> Daemon<S> {
    pub fn new(record: Record<S>) -> Daemon<S> {
        Daemon {
            record,
            fired: BTreeMap::new(),
            starting: Vec::new(),
            armed: BTreeMap::new(),
            held: BTreeMap::new(),
            seen: BTreeMap::new(),
            wakes: VecDeque::new(),
        }
    }

    /// #6531: whether `world`'s alarm is lazy at `now`: its gateway said it holds no agent socket, and neither that nor
    /// a `watched` came within [`QUIET_US`]. A world the daemon heard nothing of is eager.
    pub fn lazy(&self, world: &str, now: i64) -> bool {
        self.seen
            .get(world)
            .is_some_and(|(agents, since)| !agents && now - since >= QUIET_US)
    }

    /// The lead a world is woken with: the longest wake measured lately and a quarter more (a large world's start
    /// varies by a second or two: 0.133 S3b measured imported Eden at 9.7 to 11.7 s), at least [`WAKE_FLOOR_US`].
    pub fn lead(&self) -> i64 {
        let longest = self.wakes.iter().copied().max().unwrap_or(0);
        (longest + longest / 4).max(WAKE_FLOOR_US)
    }

    /// Each armed alarm's wake time, in the order of the due times (overdue first): its due time less the lead, at
    /// least [`BATCH_WAIT_US`] before the world [`BATCH`] places after it (its place in the queue: that world's start
    /// waits for one of the [`BATCH`] places, each held at most that long), and no later than the wake time of any
    /// world due after it.
    pub fn plan(&self) -> Vec<(i64, String)> {
        self.plan_with(None)
    }

    /// The plan with `world`'s alarm at `due` too, in place of any it has (`None`: the plan as it is).
    fn plan_with(&self, alarm: Option<(&String, i64)>) -> Vec<(i64, String)> {
        let other = |w: &String| alarm.is_none_or(|(a, _)| a != w);
        let mut due: Vec<(i64, &String)> = self
            .record
            .alarms
            .iter()
            .filter(|(w, _)| !self.fired.contains_key(*w) && other(w))
            .filter_map(|(w, d)| d.map(|d| (d, w)))
            .chain(alarm.map(|(w, d)| (d, w)))
            .collect();
        due.sort();
        let lead = self.lead();
        let mut out: Vec<(i64, String)> =
            due.iter().map(|(d, w)| (d - lead, (*w).clone())).collect();
        // From the last: a world is woken a batch's wait before the one a batch after it, and never after one due
        // later than it, so the queue keeps the order of the due times and its last batch is up in time.
        for k in (0..out.len()).rev() {
            if let Some(&(after, _)) = out.get(k + BATCH) {
                out[k].0 = out[k].0.min(after - BATCH_WAIT_US);
            }
            if let Some(&(next, _)) = out.get(k + 1) {
                out[k].0 = out[k].0.min(next);
            }
        }
        out
    }

    /// Wakes the worlds whose wake time has come, as many as there are free places among the [`BATCH`] alarm starts in
    /// flight (a place is freed by its world's `awake`, or [`BATCH_WAIT_US`] after its start); returns when to look
    /// again.
    pub fn fire(&mut self, now: i64, waker: &mut dyn Waker) -> Option<i64> {
        self.starting.retain(|(_, at)| now - at < BATCH_WAIT_US);
        // An alarm start with no `awake` for the longest start is planned again (#5487); #7823: so is a world an
        // intent's start never brought up (its wake lost), named, so no `fired` entry outlives the wake it records.
        self.fired.retain(|world, (at, by)| {
            let lost = now - *at >= WAKE_MAX_US;
            if lost && *by == By::Intent {
                eprintln!("alarms: {world}: wake-lost: no awake {WAKE_MAX_US} us after an intent's start; its alarm is planned again");
            }
            !lost
        });
        let mut next: Option<i64> = None;
        // #7823: an intent's wake held while its world went down is started now it is down.
        let down: Vec<String> = self
            .held
            .iter()
            .filter(|(_, at)| **at <= now)
            .map(|(w, _)| w.clone())
            .collect();
        if !down.is_empty() {
            waker.wake(&down);
            for world in down {
                self.held.remove(&world);
                self.fired.insert(world, (now, By::Intent));
            }
        }
        next = self.held.values().copied().min().or(next);
        let mut due = Vec::new();
        for (at, world) in self.plan() {
            if at > now {
                next = Some(next.map_or(at, |n| n.min(at)));
                break;
            }
            // #6531: nobody could see its due change: it waits for an agent, a viewer or an intent.
            if self.lazy(&world, now) {
                continue;
            }
            // Still going down: held back until it is, never started while its unit is up (#5487).
            if let Some(down) = self.armed.get(&world).map(|a| a + GOING_DOWN_US)
                && down > now
            {
                next = Some(next.map_or(down, |n| n.min(down)));
                continue;
            }
            if self.starting.len() + due.len() == BATCH {
                // One waits for a place: look again when the oldest start's wait is up (or at an `awake`).
                let oldest = self.starting.iter().map(|(_, at)| *at).min().unwrap_or(now);
                next = Some(next.map_or(oldest + BATCH_WAIT_US, |n| n.min(oldest + BATCH_WAIT_US)));
                break;
            }
            due.push(world);
        }
        if due.is_empty() {
            return next;
        }
        waker.wake(&due);
        let alarms = &self.record.alarms;
        for world in due {
            let at = alarms.get(&world).copied().flatten().unwrap_or(now);
            self.fired.insert(world.clone(), (now, By::Alarm(at)));
            self.starting.push((world, now));
        }
        next
    }

    /// Handles one message from the socket.
    pub fn handle(&mut self, msg: Msg, now: i64, waker: &mut dyn Waker) {
        match msg {
            Msg::Alarm(world, due, answer) => {
                // #5487: a world the plan would start while it is still going down stays up, or its start is lost.
                let wake = due.and_then(|d| {
                    let plan = self.plan_with(Some((&world, d)));
                    plan.into_iter()
                        .find(|(_, w)| *w == world)
                        .map(|(at, _)| at)
                });
                if wake.is_some_and(|at| at < now + GOING_DOWN_US) {
                    let _ = answer.send("no wake-near".into());
                    return;
                }
                let r = self.record.set(&world, due);
                if r.is_ok() {
                    self.armed.insert(world.clone(), now);
                    self.fired.remove(&world);
                    self.held.remove(&world);
                    self.starting.retain(|(w, _)| *w != world);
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
                // #7823: started while it is still going down, the start is lost on a unit still up: it is started
                // again once it is down.
                if let Some(down) = self.armed.get(&world).map(|a| a + GOING_DOWN_US)
                    && down > now
                {
                    self.held.insert(world.clone(), down);
                }
                self.fired.entry(world).or_insert((now, By::Intent));
                let _ = answer.send("ok".into());
            }
            Msg::Awake(world, took, answer) => {
                // Measured from the daemon's wake when it woke the world, else the world's own start (0.133 S3b).
                let fired = self.fired.remove(&world);
                self.starting.retain(|(w, _)| *w != world);
                self.armed.remove(&world);
                self.held.remove(&world);
                // #5487: whether this start was the daemon's alarm, and for which due time; any other start, or one
                // it does not know of (a restarted daemon), is `asked`, and the world keeps its full quiet spell.
                let by = match fired {
                    Some((_, By::Alarm(due))) => format!("alarm {due}"),
                    _ => "asked".to_owned(),
                };
                let _ = answer.send(by);
                let measured = fired.map(|(at, _)| now - at).or(took);
                // #5487: a lost start answered later (by an intent's start) is no measure of a start.
                if let Some(m) = measured.filter(|m| *m <= WAKE_MAX_US) {
                    self.wakes.push_back(m);
                    if self.wakes.len() > MEASURED {
                        self.wakes.pop_front();
                    }
                }
                // Up: no longer asleep. Written at the next idle second, never one write per world.
                self.record.forget(&world);
            }
            // #6531: who could see the world, in memory only. A lazy alarm past due that becomes eager is started at
            // the next `fire`, which follows every message.
            Msg::Agents(world, n, answer) => {
                self.seen.insert(world, (n > 0, now));
                let _ = answer.send("ok".into());
            }
            Msg::Watched(world, answer) => {
                if let Some(seen) = self.seen.get_mut(&world) {
                    seen.1 = now;
                }
                let _ = answer.send("ok".into());
            }
            Msg::Stopped(world, answer) => {
                // In memory at once, so no wake after this answer starts it. Written now too: an operator's stop is
                // rare, and a daemon restarted before an idle second would read the line back. A failed write is
                // tried again at each idle second.
                self.record.forget(&world);
                self.fired.remove(&world);
                self.starting.retain(|(w, _)| *w != world);
                self.armed.remove(&world);
                self.held.remove(&world);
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

    /// `awake <world> [took]` at `now`; its answer.
    fn up<S: Store>(
        d: &mut Daemon<S>,
        w: &mut Woken,
        world: &str,
        took: Option<i64>,
        now: i64,
    ) -> String {
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Awake(world.into(), took, tx), now, w);
        rx.recv().expect("answered")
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
        // #5487: the last batch is woken its lead early; each batch before it a batch's wait earlier still.
        assert_eq!(plan[99], (10_495_000 - WAKE_FLOOR_US, "w099".to_owned()));
        assert_eq!(plan[96].0, 10_480_000 - WAKE_FLOOR_US);
        assert_eq!(plan[95].0, plan[99].0 - BATCH_WAIT_US);
        assert_eq!(plan[0].0, plan[96].0 - 24 * BATCH_WAIT_US);
        assert!(plan.windows(2).all(|p| p[0].0 <= p[1].0 && p[0].1 < p[1].1));
    }

    /// #5487 A3: twenty worlds due in the same second are handed to the waker four at a time, the next four once
    /// those are `awake` or a batch's wait has passed, and every one is up before its due time, however long its
    /// start takes up to the lead.
    #[test]
    fn twenty_worlds_due_together_are_started_four_at_a_time_and_all_up_in_time() {
        // Two cases: each batch says `awake` after half the lead, or never (held its full wait).
        for answers in [true, false] {
            let store = Memory::default();
            let mut d = daemon(&store);
            let mut w = Woken::default();
            // A measured start of 2 s: the lead is 2.5 s.
            up(&mut d, &mut w, "measured", Some(2_000_000), 0);
            let due = 600_000_000;
            for k in 0..20 {
                d.record.set(&format!("w{k:02}"), Some(due)).expect("set");
            }
            let mut now = 0;
            let mut started: Vec<(i64, Vec<String>)> = Vec::new();
            while w.0.len() < 20 && now < due {
                let before = w.0.len();
                let next = d.fire(now, &mut w);
                if w.0.len() > before {
                    started.push((now, w.0[before..].to_vec()));
                }
                // The worlds started say `awake` half a lead later, when they answer at all.
                let mut t = next.unwrap_or(now + RECHECK_US).max(now + 1);
                if answers && w.0.len() > before {
                    let at = now + d.lead() / 2;
                    let batch: Vec<String> = w.0[before..].into();
                    for world in &batch {
                        assert_eq!(up(&mut d, &mut w, world, None, at), format!("alarm {due}"));
                    }
                    t = t.min(at);
                }
                now = t;
            }
            assert_eq!(w.0.len(), 20, "all twenty started");
            assert!(started.iter().all(|(_, b)| b.len() <= BATCH), "{started:?}");
            assert_eq!(started.len(), 5);
            let (last, _) = started.last().expect("a batch");
            assert!(
                last + d.lead() <= due,
                "the last batch is up before its due time: started {last}, lead {}",
                d.lead()
            );
            for p in started.windows(2) {
                let gap = p[1].0 - p[0].0;
                assert!(gap > 0, "one batch at a time");
                if !answers {
                    assert_eq!(
                        gap, BATCH_WAIT_US,
                        "a silent batch holds the next its full wait"
                    );
                }
            }
        }
    }

    /// #5487 review: worlds due at uneven times each get a place of their own: one start in flight never holds the
    /// next world while a place is free, so each is up before its due time. B due a second before A, a lead of 3 s, a
    /// start of 2.4 s: A was up 0.8 s late when one world in flight held every other.
    #[test]
    fn a_world_due_just_after_another_is_not_held_behind_it() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        up(&mut d, &mut w, "measured", Some(2_400_000), 0);
        assert_eq!(d.lead(), 3_000_000);
        let due = 100_000_000;
        d.record.set("b", Some(due - 1_000_000)).expect("set");
        d.record.set("a", Some(due)).expect("set");
        let mut now = 0;
        let mut started = BTreeMap::new();
        while started.len() < 2 && now < due {
            let before = w.0.len();
            let next = d.fire(now, &mut w);
            for world in w.0[before..].iter().cloned() {
                started.insert(world, now);
            }
            now = next.unwrap_or(now + RECHECK_US).max(now + 1);
        }
        let a = started.get("a").copied().expect("a started");
        assert!(
            a + 2_400_000 <= due,
            "a is up at {}, due {due}",
            a + 2_400_000
        );
        let b = started.get("b").copied().expect("b started");
        assert!(b + 2_400_000 <= due - 1_000_000, "b is up in time");
    }

    /// #5487 (sleep-linux's runs): an alarm the plan would wake before its world is down is refused, and the world
    /// stays up: `systemctl start` leaves a unit still going down as it is, so that start would be lost.
    #[test]
    fn an_alarm_whose_wake_is_near_is_refused_and_the_world_stays_up() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let mut alarm = |d: &mut Daemon<&Memory>, world: &str, due: i64| {
            let (tx, rx) = std::sync::mpsc::channel();
            d.handle(Msg::Alarm(world.into(), Some(due), tx), 0, &mut w);
            rx.recv().expect("answered")
        };
        // Its next due change 3 s on (a world its alarm started, just after its change): it stays up.
        assert_eq!(alarm(&mut d, "a", 3_000_000), "no wake-near");
        assert!(!d.record.alarms.contains_key("a"));
        assert_eq!(alarm(&mut d, "a", 60_000_000), "ok");
        // Twenty due together 40 s on, the back first: the front would be woken 20.5 s early, so it stays up.
        let said: Vec<String> = (0..20)
            .rev()
            .map(|k| alarm(&mut d, &format!("c{k:02}"), 40_000_000))
            .collect();
        assert_eq!(said.first().map(String::as_str), Some("ok"));
        assert_eq!(said.last().map(String::as_str), Some("no wake-near"));
        assert!(d.plan().iter().all(|(at, _)| *at >= GOING_DOWN_US));
    }

    /// #5487 (review 5): alarms set after a world's move its wake into its going-down time; `fire` holds it back
    /// until it is down, and starts it then, no later than the wake it was accepted with.
    #[test]
    fn a_world_still_going_down_is_held_back_however_its_wake_moved() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Alarm("a".into(), Some(30_000_000), tx), 0, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        // Twelve more due with it (set without asking): its wake is now 14.5 s, inside its going-down time.
        for k in 0..12 {
            d.record
                .set(&format!("b{k:02}"), Some(30_000_000))
                .expect("set");
        }
        assert_eq!(d.plan().first(), Some(&(14_500_000, "a".to_owned())));
        // Looked at again at 19.5 s, the next worlds' wake.
        assert_eq!(d.fire(15_000_000, &mut w), Some(19_500_000));
        assert!(
            w.0.is_empty(),
            "nothing started while a is going down: {:?}",
            w.0
        );
        d.fire(GOING_DOWN_US, &mut w);
        assert_eq!(w.0.first().map(String::as_str), Some("a"));
    }

    /// #5487 (review 5): an alarm start lost on a unit still up gets no `awake`; after [`WAKE_MAX_US`] the world is
    /// started again, so it is never left asleep past its due time.
    #[test]
    fn an_alarm_start_with_no_awake_is_started_again() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        d.record.set("a", Some(60_000_000)).expect("set");
        d.fire(59_500_000, &mut w);
        assert_eq!(w.0, ["a"]);
        d.fire(59_500_000 + WAKE_MAX_US - 1, &mut w);
        assert_eq!(w.0, ["a"]);
        d.fire(59_500_000 + WAKE_MAX_US, &mut w);
        assert_eq!(w.0, ["a", "a"]);
        // Up after the second start: measured from it, 2 s.
        up(
            &mut d,
            &mut w,
            "a",
            None,
            59_500_000 + WAKE_MAX_US + 2_000_000,
        );
        assert_eq!(d.lead(), 2_500_000);
    }

    /// #7823 A1: an intent's wake asked while its world is still going down after its alarm (its start lost on a unit
    /// still up) is started again once the world is down, and the world comes up on it.
    #[test]
    fn a_wake_asked_while_the_world_goes_down_is_started_again_once_it_is_down() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Alarm("a".into(), Some(3_600_000_000), tx), 0, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Wake("a".into(), tx), 1_000_000, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        assert_eq!(w.0, ["a"], "started at once, as before");
        assert_eq!(
            d.fire(2_000_000, &mut w),
            Some(GOING_DOWN_US),
            "looked at again when it is down"
        );
        assert_eq!(w.0, ["a"]);
        d.fire(GOING_DOWN_US, &mut w);
        assert_eq!(w.0, ["a", "a"], "started again once it is down");
        assert_eq!(
            up(&mut d, &mut w, "a", None, GOING_DOWN_US + 2_000_000),
            "asked"
        );
        d.fire(GOING_DOWN_US + 60_000_000, &mut w);
        assert_eq!(w.0, ["a", "a"], "nothing more once it is up");
        assert!(d.fired.is_empty() && d.held.is_empty());
    }

    /// #7823 A1, A2: an intent's start that never brings its world up is cleared, named `wake-lost`, after
    /// [`WAKE_MAX_US`]: no `fired` entry outlives it, so the world's alarm fires again, and a later wake starts it.
    #[test]
    fn a_lost_wake_is_cleared_and_the_alarm_and_a_later_wake_fire() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let due = 600_000_000;
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Alarm("a".into(), Some(due), tx), 0, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Wake("a".into(), tx), 1_000_000, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        d.fire(GOING_DOWN_US, &mut w);
        assert_eq!(w.0, ["a", "a"]);
        // No `awake`: the start is lost. Its record lasts no longer than the longest start.
        assert!(
            d.plan().is_empty(),
            "the alarm waits on the start in flight"
        );
        d.fire(GOING_DOWN_US + WAKE_MAX_US, &mut w);
        assert!(d.fired.is_empty(), "the lost wake is cleared");
        assert_eq!(
            d.plan().first().map(|(_, w)| w.as_str()),
            Some("a"),
            "the alarm is planned again"
        );
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Wake("a".into(), tx), 100_000_000, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        assert_eq!(w.0, ["a", "a", "a"], "a later wake starts it");
        d.fire(100_000_000 + WAKE_MAX_US, &mut w);
        d.fire(due, &mut w);
        assert_eq!(w.0, ["a", "a", "a", "a"], "and its alarm fires at its time");
    }

    /// `agents <world> <n>` at `now`.
    fn agents<S: Store>(d: &mut Daemon<S>, w: &mut Woken, world: &str, n: u64, now: i64) {
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Agents(world.into(), n, tx), now, w);
        assert_eq!(rx.recv().expect("answered"), "ok");
    }

    /// `watched <world>` at `now`.
    fn watched<S: Store>(d: &mut Daemon<S>, w: &mut Woken, world: &str, now: i64) {
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Watched(world.into(), tx), now, w);
        assert_eq!(rx.recv().expect("answered"), "ok");
    }

    /// #6531 A1: a world nobody is connected to and nobody has watched for ten minutes is not started at its alarm;
    /// past due, it is started at once by `watched`, by `agents` above 0, or by `wake`, each an alarm start but the last.
    #[test]
    fn a_lazy_alarm_waits_past_its_due_time_for_a_viewer_an_agent_or_an_intent() {
        let due = 3_600_000_000;
        let lazy = |name: &str| {
            let store: &'static Memory = Box::leak(Box::default());
            let mut d = daemon(store);
            let mut w = Woken::default();
            d.record.set(name, Some(due)).expect("set");
            agents(&mut d, &mut w, name, 0, 0);
            d.fire(due, &mut w);
            d.fire(due + 3_600_000_000, &mut w);
            assert!(
                w.0.is_empty(),
                "not started at its due time, nor an hour after"
            );
            (d, w)
        };
        let late = due + 3_600_000_000 + 1;

        let (mut d, mut w) = lazy("a");
        watched(&mut d, &mut w, "a", late);
        d.fire(late, &mut w);
        assert_eq!(w.0, ["a"], "a viewer starts it");
        assert_eq!(
            up(&mut d, &mut w, "a", None, late + 2_000_000),
            format!("alarm {due}")
        );

        let (mut d, mut w) = lazy("b");
        agents(&mut d, &mut w, "b", 1, late);
        d.fire(late, &mut w);
        assert_eq!(w.0, ["b"], "an agent starts it");

        let (mut d, mut w) = lazy("c");
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Wake("c".into(), tx), late, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        assert_eq!(w.0, ["c"], "an intent starts it");
        assert_eq!(up(&mut d, &mut w, "c", None, late + 2_000_000), "asked");
    }

    /// #6531 A1: a world with an agent connected, one whose last agent left or that was watched within ten minutes, and
    /// one the daemon has heard nothing of (as after its restart), are each started before their due time, as before.
    #[test]
    fn an_alarm_is_eager_while_an_agent_is_connected_or_lately_watched_or_unheard() {
        let due = 3_600_000_000;
        let early = due - WAKE_FLOOR_US;
        let started = |set: &dyn Fn(&mut Daemon<&Memory>, &mut Woken)| {
            let store: &'static Memory = Box::leak(Box::default());
            let mut d = daemon(store);
            let mut w = Woken::default();
            d.record.set("a", Some(due)).expect("set");
            set(&mut d, &mut w);
            d.fire(early - 1, &mut w);
            assert!(w.0.is_empty(), "not before its wake time");
            d.fire(early, &mut w);
            w.0
        };
        assert_eq!(
            started(&|d, w| agents(d, w, "a", 3, 0)),
            ["a"],
            "an agent connected"
        );
        assert_eq!(started(&|_, _| {}), ["a"], "heard nothing of");
        assert_eq!(
            started(&|d, w| agents(d, w, "a", 0, early - QUIET_US + 1)),
            ["a"],
            "its last agent left under ten minutes ago"
        );
        assert_eq!(
            started(&|d, w| {
                agents(d, w, "a", 0, 0);
                watched(d, w, "a", early - QUIET_US + 1);
            }),
            ["a"],
            "watched under ten minutes ago"
        );
        assert!(
            started(&|d, w| {
                agents(d, w, "a", 0, 0);
                watched(d, w, "a", early - QUIET_US);
            })
            .is_empty(),
            "watched ten minutes before: lazy"
        );
    }

    /// #5487 (review 6): a lost alarm start answered hours later by an intent's start is no measure: the lead stays
    /// as it was, so one bad measure never refuses every alarm.
    #[test]
    fn a_start_measured_past_the_longest_is_not_counted() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        d.record.set("a", Some(60_000_000)).expect("set");
        d.fire(59_500_000, &mut w);
        let (tx, rx) = mpsc::channel();
        d.handle(Msg::Wake("a".into(), tx), 3_600_000_000, &mut w);
        assert_eq!(rx.recv().expect("answered"), "ok");
        up(&mut d, &mut w, "a", None, 3_601_000_000);
        assert_eq!(d.lead(), WAKE_FLOOR_US);
        // An alarm 30 s on is still accepted.
        let (tx, rx) = mpsc::channel();
        d.handle(
            Msg::Alarm("a".into(), Some(3_631_000_000), tx),
            3_601_000_000,
            &mut w,
        );
        assert_eq!(rx.recv().expect("answered"), "ok");
    }

    /// #5487: `awake` is answered `alarm` only for a start the daemon's alarm made; an intent's start, a unit's own
    /// start, and one a restarted daemon does not know are `asked`.
    #[test]
    fn awake_says_whether_the_alarm_started_it() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        d.record.set("by-alarm", Some(1_000_000)).expect("set");
        d.fire(1_000_000, &mut w);
        assert_eq!(
            up(&mut d, &mut w, "by-alarm", None, 2_000_000),
            "alarm 1000000",
            "the due time it was woken for"
        );
        // Up already: a second `awake` (a sleep that failed) is not the alarm's start.
        assert_eq!(up(&mut d, &mut w, "by-alarm", None, 3_000_000), "asked");
        assert_eq!(ask(&mut d, &mut w, alarm("by-intent")), "ok");
        assert_eq!(ask(&mut d, &mut w, wake("by-intent")), "ok");
        assert_eq!(up(&mut d, &mut w, "by-intent", None, 0), "asked");
        assert_eq!(up(&mut d, &mut w, "by-unit", Some(5), 0), "asked");
    }

    #[test]
    fn the_lead_is_the_longest_wake_measured() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        let (tx, _rx) = mpsc::channel();
        d.record.set("a", None).expect("asleep");
        d.handle(Msg::Wake("a".into(), tx), 0, &mut w);
        up(&mut d, &mut w, "a", None, 900_000);
        assert_eq!(d.lead(), 1_125_000);
        assert_eq!(w.0, ["a"]);
        // Up again later by its unit (not by the daemon): its own start is measured, not the time since that wake.
        up(&mut d, &mut w, "a", Some(100_000), 9_000_000_000);
        assert_eq!(d.lead(), 1_125_000);
    }

    #[test]
    fn a_world_started_by_its_unit_says_how_long_its_start_took() {
        let store = Memory::default();
        let mut d = daemon(&store);
        let mut w = Woken::default();
        // Not woken by the daemon: its own measure is the one it has.
        up(&mut d, &mut w, "eden", Some(10_000_000), 0);
        assert_eq!(d.lead(), 12_500_000);
        up(&mut d, &mut w, "other", None, 0);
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
        up(&mut d, &mut w, "b", None, 0);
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
            let (said, _) = mpsc::channel();
            tx.send(Msg::Awake(format!("w{k:02}"), None, said))
                .expect("sent");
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
        up(&mut d, &mut w, "a", None, 0);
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
                format!("agents {name} 0"),
                format!("watched {name}"),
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
        assert_eq!(said(&d, &format!("awake {w} 100")), "asked");
        assert_eq!(said(&d, &format!("stopped {w}")), "ok");
        // #6531: who could see it, answered and starting nothing; a count that is not a number is not read.
        assert_eq!(said(&d, &format!("agents {w} 2")), "ok");
        assert_eq!(said(&d, &format!("watched {w}")), "ok");
        assert!(said(&d, &format!("agents {w} many")).starts_with("no unread"));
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
