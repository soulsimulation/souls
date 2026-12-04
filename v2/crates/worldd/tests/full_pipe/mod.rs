//! #5631, #5634: a pipe filled until it takes no more, as a world's stderr is when nothing reads it.

use std::io::Write;
use std::os::fd::AsRawFd;
use std::time::{Duration, Instant};

/// Writes to `pipe` until it takes no more, and leaves a writer waiting on it that fills any room it gets, until its
/// reader goes.
// A real pipe on the real clock.
#[allow(clippy::disallowed_methods)]
pub fn fill(pipe: std::io::PipeWriter) {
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
