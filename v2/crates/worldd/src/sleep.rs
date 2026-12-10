//! A served world going to sleep (Engine v2 O2, #2731; 0.133 S3b): `worldd serve --sleep <alarm socket>`, as the
//! launcher starts it (`supervisor launch`). The world's side of `supervisor::sleep`, on a thread of its own:
//!
//! - **At start**, once it serves, it tells the alarm daemon it is `awake` and how long its start took, so the daemon
//!   learns how early to wake it, even before it has woken it once.
//! - **Each second** it reads the clock's [`Quiet`]: still (no intent in hand, no body moving for one) and the next
//!   due time over the world's due lists. Still for [`QUIET_US`] on end, with nothing due within it
//!   ([`may_sleep`]), the world sleeps: the log durable to its last record (a restart replays from the newest
//!   checkpoint and the records after it, as after any restart, K18c), then its alarm acknowledged by the daemon, then
//!   the public stream's pointer saying it is still until that due time (S4w, `PublicWriter::sleep`), then exit
//!   [`EXIT_ASLEEP`]. An alarm not acknowledged, or the stream refusing (`stream-sleep`: what it has published is not
//!   the world's still state), is no sleep: it stays up and waits another quiet spell. An alarm set for a world that
//!   stayed up is harmless: its wake finds it running, and its next sleep sets a new one.
//! - An intent sent while it sleeps is held by its gateway, which asks the daemon to wake it (`gatewayd --wake`).
//!
//! Runbook: `v2/docs/runbook/sleep-and-wake.md`.

use std::path::PathBuf;
use std::sync::Arc;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;

use sim::log::Durable;
use supervisor::sleep::{EXIT_ASLEEP, QUIET_US, awake, awake_after, may_sleep, sleep};
use worldd::answers::{Quiet, Real};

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

/// Starts the watch for the world `name` (its folder's name, the unit's instance), the daemon at `socket`.
pub fn watch(
    name: String,
    socket: PathBuf,
    quiet: Arc<Quiet>,
    durable: Durable,
    clock: Real,
    stream: Sender<Ask>,
    took_us: i64,
) {
    std::thread::Builder::new()
        .name("sleep".into())
        .spawn(move || {
            awake_after(&socket, &name, took_us);
            let mut since: Option<i64> = None;
            loop {
                std::thread::sleep(LOOK);
                let (still, next, records) = quiet.read();
                // The world's time (O10): its due times are on it, not on the machine's clock.
                let t = clock.now_us();
                if !still {
                    since = None;
                    continue;
                }
                let from = *since.get_or_insert(t);
                if t - from < QUIET_US || !may_sleep(t, next, still) {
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
                        since = None;
                    }
                }
            }
        })
        .expect("the sleep thread");
}
