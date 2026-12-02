//! #5634: what a thread the world needs says never holds it up. The watchdog, the answers thread's disk-failed exit,
//! the sleep watch and the stream's backup each hand their lines to a printer thread (one per stream), never waiting:
//! a line it cannot take (its queue full, as when stderr is a full pipe nothing reads) is lost, and a line it cannot
//! write (no reader) is passed over, so the thread that said it carries on. An exit waits for its last lines at most
//! [`EXIT_WITHIN`], then ends the process with its code whatever became of them. Nothing changes stderr's or stdout's
//! own behaviour, or SIGPIPE's.

use std::io::Write;
use std::sync::OnceLock;
use std::sync::mpsc::{Receiver, Sender, SyncSender, channel, sync_channel};
use std::time::Duration;

/// Lines queued for the printer at most; past them a line is lost.
const QUEUED: usize = 256;

/// How long an exit waits for its last lines to be written before it ends the process all the same.
pub const EXIT_WITHIN: Duration = Duration::from_millis(500);

/// Where a line goes.
#[derive(Clone, Copy, Debug)]
pub enum To {
    Out,
    Err,
}

struct Line {
    to: To,
    text: String,
    /// Told once the line is written or passed over.
    done: Option<Sender<()>>,
}

/// Each stream's printer's queue (stdout's, stderr's), started at its first line; none if its thread could not start.
/// One each, so a stream nothing reads never costs the other its lines.
static PRINTERS: [OnceLock<Option<SyncSender<Line>>>; 2] = [OnceLock::new(), OnceLock::new()];

fn print(lines: Receiver<Line>) {
    for l in lines {
        let _ = match l.to {
            To::Out => writeln!(std::io::stdout().lock(), "{}", l.text),
            To::Err => writeln!(std::io::stderr().lock(), "{}", l.text),
        };
        if let Some(done) = l.done {
            let _ = done.send(());
        }
    }
}

/// Queues the line, never waiting; whether it was taken.
fn say(to: To, text: String, done: Option<Sender<()>>) -> bool {
    let printer = PRINTERS[to as usize].get_or_init(|| {
        let (tx, rx) = sync_channel(QUEUED);
        std::thread::Builder::new()
            .name(format!("said-{to:?}").to_lowercase())
            .spawn(move || print(rx))
            .ok()
            .map(|_| tx)
    });
    printer
        .as_ref()
        .is_some_and(|p| p.try_send(Line { to, text, done }).is_ok())
}

/// Says `text` on stderr, never waiting.
pub fn err(text: String) {
    say(To::Err, text, None);
}

/// Says `text` on stdout, never waiting.
pub fn out(text: String) {
    say(To::Out, text, None);
}

/// Says `lines` in order on each stream, waits for them at most [`EXIT_WITHIN`] in all, and ends the process with
/// `code`.
// The exit's wait is real time, off the world's clock.
#[allow(clippy::disallowed_methods)]
pub fn exit(code: i32, lines: Vec<(To, String)>) -> ! {
    let until = std::time::Instant::now() + EXIT_WITHIN;
    let (done, said) = channel();
    let mut queued = 0;
    for (to, text) in lines {
        if say(to, text, Some(done.clone())) {
            queued += 1;
        }
    }
    for _ in 0..queued {
        if said
            .recv_timeout(until.saturating_duration_since(std::time::Instant::now()))
            .is_err()
        {
            break;
        }
    }
    std::process::exit(code)
}
