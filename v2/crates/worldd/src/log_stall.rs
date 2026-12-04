//! A disk that stops answering, on a test box only (built with `log-stall`): the log's syncs that start inside a window
//! named by `$WORLDD_LOG_STALL` return only when it ends, as a stuck disk's `fdatasync` does. Windows are
//! `<after s>:<for s>` from when the world opened its log, comma-separated (`300:30,600:90`). Everything else is the
//! file's own storage; a release build has no such code (`v2/tools/soak/log-stall/`).

use std::time::{Duration, Instant};

use replica::effects::Refusal;
use sim::log::{At, Storage, compact::Prepared};

type R<T> = Result<T, Refusal>;

pub struct Stalling<S> {
    inner: S,
    from: Instant,
    windows: Vec<(Duration, Duration)>,
}

impl<S> Stalling<S> {
    // A test box's stuck disk is timed on the wall clock, never the engine's.
    #[allow(clippy::disallowed_methods)]
    pub fn new(inner: S) -> Stalling<S> {
        let windows = std::env::var("WORLDD_LOG_STALL")
            .unwrap_or_default()
            .split(',')
            .filter_map(|w| {
                let (a, f) = w.split_once(':')?;
                Some((
                    Duration::from_secs(a.trim().parse().ok()?),
                    Duration::from_secs(f.trim().parse().ok()?),
                ))
            })
            .collect();
        println!("log-stall: test build, sync stalls {windows:?} after the log opened");
        Stalling {
            inner,
            from: Instant::now(),
            windows,
        }
    }
}

impl<S: Storage> Storage for Stalling<S> {
    fn append(&mut self, bytes: &[u8]) -> R<()> {
        self.inner.append(bytes)
    }

    #[allow(clippy::disallowed_methods)]
    fn sync(&mut self) -> R<()> {
        let now = self.from.elapsed();
        if let Some((a, f)) = self
            .windows
            .iter()
            .find(|(a, f)| now >= *a && now < *a + *f)
        {
            let left = *a + *f - now;
            println!(
                "log-stall: sync held {} ms (window {}:{} s)",
                left.as_millis(),
                a.as_secs(),
                f.as_secs()
            );
            std::thread::sleep(left);
            println!("log-stall: sync released");
        }
        self.inner.sync()
    }

    fn read(&mut self) -> R<Vec<u8>> {
        self.inner.read()
    }

    fn read_from(&mut self, at: u64, max: usize) -> R<Vec<u8>> {
        self.inner.read_from(at, max)
    }

    fn truncate(&mut self, len: u64) -> R<()> {
        self.inner.truncate(len)
    }

    fn cut(&mut self) -> R<Option<At>> {
        self.inner.cut()
    }

    fn compact(&mut self, p: Prepared) -> Result<(), (Refusal, bool)> {
        self.inner.compact(p)
    }
}
