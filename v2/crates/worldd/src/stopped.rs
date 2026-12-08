//! D6 (0.132): a world stopped by SIGTERM or SIGINT says so, one line on stderr naming the signal, then ends as it
//! did before: by that signal's default action, so its exit status is unchanged (143 or 130 for a shell). No save:
//! the log and its checkpoints are what a restart reads, as after any stop. R15: once a stop hook is set
//! ([`on_stop`], the public stream's backup drain), the signal's thread runs it first, bounded by the hook itself, and
//! then ends the process the same way. #5631: whatever the hook does, a panic included, the process ends by the signal
//! within [`HOOK_WITHIN`]. #5634: the handler only hands the signal to the `stopping` thread, which [`install`] starts,
//! so no thread that takes a signal ever waits on a print; with no hook set, the line has [`worldd::said::EXIT_WITHIN`].
//! If that thread could not start, the handler ends the process by the signal at once, unsaid. #5731: the hooks are a
//! short list, run in the order set ([`on_stop`], then [`on_stop_after`]), all inside the one [`HOOK_WITHIN`]: the
//! archiver is asked for its last window first, the stream's drain runs, then the archiver's answer is waited for in
//! what time is left.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicI32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

/// The longest the process waits for the hook and for the line after it: the hook's own limit (1 s for the stream to
/// park, 8 s of its backup's drain) and half a second for what it says last, inside the unit's 10 s stop timeout.
const HOOK_WITHIN: Duration = Duration::from_millis(9_500);

/// The pipe's write end the handler hands a signal to, once [`install`] has started the `stopping` thread; -1 before.
static HOOK: AtomicI32 = AtomicI32::new(-1);

/// The half second of [`HOOK_WITHIN`] kept for the line said after the hooks: a hook is done by the instant it is given.
const SAY_WITHIN: Duration = Duration::from_millis(500);

/// A stop hook, given the instant by which the hooks are to be done.
type Hook = Box<dyn FnOnce(Instant) + Send>;
/// The stop hooks: those [`on_stop`] set, in order, then those [`on_stop_after`] set, in order.
static HOOKED: Mutex<(Vec<Hook>, Vec<Hook>)> = Mutex::new((Vec::new(), Vec::new()));

fn line(sig: libc::c_int) -> &'static [u8] {
    if sig == libc::SIGTERM {
        b"worldd: stopped by SIGTERM\n"
    } else {
        b"worldd: stopped by SIGINT\n"
    }
}

/// Says the line and ends by the signal's default action.
fn end(sig: libc::c_int) {
    let line = line(sig);
    // SAFETY: write is async-signal-safe; the line is a static byte string.
    unsafe {
        libc::write(2, line.as_ptr().cast(), line.len());
    }
    end_unsaid(sig);
}

/// Ends by the signal's default action.
fn end_unsaid(sig: libc::c_int) {
    // SAFETY: each call is async-signal-safe.
    unsafe {
        libc::signal(sig, libc::SIG_DFL);
        libc::raise(sig);
    }
}

/// The handler: async-signal-safe calls only (write, signal, raise). The write is to this process's own pipe, whose
/// write end never waits.
extern "C" fn said(sig: libc::c_int) {
    let fd = HOOK.load(Ordering::Relaxed);
    if fd >= 0 {
        let b = sig as u8;
        // SAFETY: write is async-signal-safe; `b` lives for the call.
        unsafe {
            libc::write(fd, (&b as *const u8).cast(), 1);
        }
        return;
    }
    end_unsaid(sig);
}

/// Starts the `stopping` thread, then installs the handler for SIGTERM and SIGINT.
pub fn install() {
    if let Some(fd) = stopping() {
        HOOK.store(fd, Ordering::Relaxed);
    }
    for sig in [libc::SIGTERM, libc::SIGINT] {
        // SAFETY: `said` is an `extern "C" fn(c_int)` that calls only async-signal-safe functions.
        unsafe {
            libc::signal(
                sig,
                said as extern "C" fn(libc::c_int) as libc::sighandler_t,
            );
        }
    }
}

/// The `stopping` thread, waiting for a signal on a pipe of its own; the pipe's write end, or none.
// A stop's limit is real time on the machine's clock, counted from the signal.
#[allow(clippy::disallowed_methods)]
fn stopping() -> Option<libc::c_int> {
    let mut fds = [0 as libc::c_int; 2];
    // SAFETY: `fds` has room for the two descriptors pipe writes; fcntl sets a flag on this pipe's own write end.
    let made = unsafe {
        libc::pipe(fds.as_mut_ptr()) == 0
            && libc::fcntl(fds[1], libc::F_SETFL, libc::O_NONBLOCK) == 0
    };
    if !made {
        return None;
    }
    let read = fds[0];
    std::thread::Builder::new()
        .name("stopping".into())
        .spawn(move || {
            let mut b = 0u8;
            // SAFETY: reads one byte into `b` from the pipe this thread owns.
            let n = unsafe { libc::read(read, (&mut b as *mut u8).cast(), 1) };
            let sig = if n == 1 {
                libc::c_int::from(b)
            } else {
                libc::SIGTERM
            };
            let from = Instant::now();
            let hooks: Vec<Hook> = {
                let mut set = HOOKED.lock().unwrap_or_else(PoisonError::into_inner);
                let (first, after) = std::mem::take(&mut *set);
                first.into_iter().chain(after).collect()
            };
            let within = if hooks.is_empty() {
                worldd::said::EXIT_WITHIN
            } else {
                HOOK_WITHIN
            };
            let by = from + HOOK_WITHIN.saturating_sub(SAY_WITHIN);
            // #5631: a print in the hook panics when nothing can read stderr, and never returns when its pipe is full
            // and nothing reads it (nor does the line's write). Neither keeps the process from ending by the signal.
            let _ = std::thread::Builder::new()
                .name("stop-limit".into())
                .spawn(move || {
                    std::thread::sleep(within);
                    end_unsaid(sig);
                });
            // Each in the order set; one that panics leaves the next to run.
            for hook in hooks {
                let _ = catch_unwind(AssertUnwindSafe(move || hook(by)));
            }
            end(sig);
        })
        .ok()
        .map(|_| fds[1])
}

/// R15: runs `hook` (which bounds its own wait) when SIGTERM or SIGINT comes, before the process ends by it, after
/// the hooks set before it (#5731). It is given the instant by which the hooks are to be done.
pub fn on_stop(hook: impl FnOnce(Instant) + Send + 'static) {
    HOOKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .0
        .push(Box::new(hook));
}

/// [`on_stop`], run after every hook [`on_stop`] sets, whenever that one is set (#5731: the wait for the archiver's
/// last window follows the stream's drain).
pub fn on_stop_after(hook: impl FnOnce(Instant) + Send + 'static) {
    HOOKED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .1
        .push(Box::new(hook));
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Read};
    use std::os::unix::process::ExitStatusExt;
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc::channel;
    use std::time::Instant;

    const CASE: &str = "SOULS_5631_STOP_CASE";

    struct Ended(Child);

    impl Drop for Ended {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// #5631: the limit runs from the signal, not from when the hook is set. A hook that takes all its 9 s (its two
    /// waits' last steps over, 5 ms and 20 ms, with it) is never cut short and both lines are said; one that panics
    /// ends at once, its signal said; one that never returns ends by the signal at the limit, before the unit's 10 s.
    // Real processes on the real clock.
    #[allow(clippy::disallowed_methods)]
    #[test]
    fn w5631_the_limit_runs_from_the_signal_and_cuts_no_wait_of_the_hook_short() {
        if let Ok(case) = std::env::var(CASE) {
            install();
            on_stop(move |_| match case.as_str() {
                "whole" => {
                    std::thread::sleep(Duration::from_millis(9_025));
                    eprintln!("the hook is done");
                }
                "panics" => panic!("a hook that panics"),
                _ => loop {
                    std::thread::park();
                },
            });
            println!("\nhooked");
            // Never left running: well past the test's own wait.
            std::thread::sleep(Duration::from_secs(30));
            return;
        }
        let ms = Duration::from_millis;
        for (case, from, to, said) in [
            ("whole", ms(9_025), ms(10_000), Some(true)),
            ("panics", ms(0), ms(8_000), Some(false)),
            ("never", HOOK_WITHIN, ms(10_000), None),
        ] {
            let mut child = Ended(
                Command::new(std::env::current_exe().expect("this test"))
                    .args([
                        "--exact",
                        "stopped::tests::w5631_the_limit_runs_from_the_signal_and_cuts_no_wait_of_the_hook_short",
                        "--nocapture",
                    ])
                    .env(CASE, case)
                    .stdout(Stdio::piped())
                    .stderr(Stdio::piped())
                    .spawn()
                    .expect("the hook's process starts"),
            );
            let out = child.0.stdout.take().expect("its stdout");
            // Each read has its limit: past it this fails, and the child is ended as it is dropped.
            let (tx, hooked) = channel();
            std::thread::spawn(move || {
                for l in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = tx.send(l);
                }
            });
            let until = Instant::now() + ms(20_000);
            while hooked
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|e| panic!("{case}: the hook is not set within 20 s: {e}"))
                != "hooked"
            {}
            // A limit counted from the hook's being set would end it 2 s early.
            std::thread::sleep(ms(2_000));
            let sent = Instant::now();
            // SAFETY: a signal to this test's own child, not yet waited for.
            let kill = unsafe { libc::kill(child.0.id() as libc::pid_t, libc::SIGTERM) };
            assert_eq!(kill, 0);
            let status = loop {
                if let Some(status) = child.0.try_wait().expect("its state") {
                    break status;
                }
                assert!(sent.elapsed() < ms(10_000), "{case}: still running");
                std::thread::sleep(ms(5));
            };
            let took = sent.elapsed();
            let mut pipe = child.0.stderr.take().expect("its stderr");
            let (tx, read) = channel();
            std::thread::spawn(move || {
                let mut err = String::new();
                let _ = tx.send(pipe.read_to_string(&mut err).map(|_| err));
            });
            let err = read
                .recv_timeout(ms(10_000))
                .unwrap_or_else(|e| panic!("{case}: its stderr does not end within 10 s: {e}"))
                .expect("its stderr reads");
            println!("{case}: {status} after {} ms: {err:?}", took.as_millis());
            assert_eq!(status.signal(), Some(libc::SIGTERM), "{case}");
            assert!((from..to).contains(&took), "{case}: {took:?}");
            let last = err.ends_with("worldd: stopped by SIGTERM\n");
            assert_eq!(last, said.is_some(), "{case}: {err}");
            let hook = err.contains("the hook is done\n");
            assert_eq!(hook, said == Some(true), "{case}: {err}");
        }
    }

    const NO_HOOK: &str = "SOULS_5634_NO_HOOK";

    /// Writes to `pipe` until it takes no more, and leaves a writer on it that fills any room it gets, until its reader
    /// goes.
    // A real pipe on the real clock.
    #[allow(clippy::disallowed_methods)]
    fn fill(pipe: std::io::PipeWriter) {
        use std::io::Write;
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

    /// #5634: a world asked to stop before any stop hook is set (start-up, recovery, a public stream still refused)
    /// ends by the signal within the line's half second, whether its stderr is read (the line said), has no reader, or
    /// is a full pipe nothing reads. The handler wrote the line itself before: a full pipe held the thread that took
    /// the signal, and the world ran on.
    // Real processes on the real clock.
    #[allow(clippy::disallowed_methods)]
    #[test]
    fn w5634_a_stop_with_no_hook_ends_by_the_signal_whatever_stderr_is() {
        if std::env::var_os(NO_HOOK).is_some() {
            install();
            println!("\ninstalled");
            // Never left running: well past the test's own wait.
            std::thread::sleep(Duration::from_secs(30));
            return;
        }
        let ms = Duration::from_millis;
        let mut wrong = Vec::new();
        for case in ["open", "closed", "full"] {
            let (said, pipe) = std::io::pipe().expect("a pipe");
            let mut child = Ended(
                Command::new(std::env::current_exe().expect("this test"))
                    .args([
                        "--exact",
                        "stopped::tests::w5634_a_stop_with_no_hook_ends_by_the_signal_whatever_stderr_is",
                        "--nocapture",
                    ])
                    .env(NO_HOOK, "1")
                    .stdout(Stdio::piped())
                    .stderr(pipe.try_clone().expect("its stderr"))
                    .spawn()
                    .expect("the process starts"),
            );
            let out = child.0.stdout.take().expect("its stdout");
            let (tx, lines) = channel();
            std::thread::spawn(move || {
                for l in BufReader::new(out).lines().map_while(Result::ok) {
                    let _ = tx.send(l);
                }
            });
            let until = Instant::now() + ms(20_000);
            while lines
                .recv_timeout(until.saturating_duration_since(Instant::now()))
                .unwrap_or_else(|e| panic!("{case}: not installed within 20 s: {e}"))
                != "installed"
            {}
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
            let sent = Instant::now();
            // SAFETY: a signal to this test's own child, not yet waited for.
            assert_eq!(
                unsafe { libc::kill(child.0.id() as libc::pid_t, libc::SIGTERM) },
                0
            );
            let ended = loop {
                if let Some(status) = child.0.try_wait().expect("its state") {
                    break Some((status, sent.elapsed()));
                }
                if sent.elapsed() > ms(5_000) {
                    break None;
                }
                std::thread::sleep(ms(5));
            };
            let Some((status, took)) = ended else {
                wrong.push(format!("{case}: still running 5 s after SIGTERM"));
                continue;
            };
            println!("{case}: {status} after {} ms", took.as_millis());
            if status.signal() != Some(libc::SIGTERM) || took > ms(2_000) {
                wrong.push(format!("{case}: {status} after {took:?}"));
            }
            if let (Some(mut said), "open") = (said, case) {
                let (tx, read) = channel();
                std::thread::spawn(move || {
                    let mut err = String::new();
                    let _ = tx.send(said.read_to_string(&mut err).map(|_| err));
                });
                let err = read.recv_timeout(ms(10_000)).expect("its stderr ends");
                if !err.is_ok_and(|e| e.ends_with("worldd: stopped by SIGTERM\n")) {
                    wrong.push(format!("{case}: the line is not said last"));
                }
            }
        }
        assert!(wrong.is_empty(), "{}", wrong.join("\n"));
    }
}
