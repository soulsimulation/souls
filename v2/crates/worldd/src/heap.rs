//! What a world's memory is, for a test box only (Memory M12, #5511; measured first in M4, #5484). Built only with
//! one of two features, both off by default, so a release build keeps the system's allocator and has no `dhat`:
//!
//! - `heap-count`: a counting allocator over the system's. Each start-up stage prints one `heap` line: bytes in use,
//!   the peak since the last stage, blocks, bytes allocated in all, and the process's anonymous memory.
//! - `heap-profile`: dhat's allocator, which records every allocation's stack. The profile is written
//!   `$WORLDD_HEAP_SETTLE` seconds (default 40) after the world listens, to `$WORLDD_HEAP_OUT` (default
//!   `dhat-heap.json`), with stacks of `$WORLDD_HEAP_FRAMES` frames (default 40). About a hundred times slower; the
//!   watchdog's hard limit is lifted in this build.
//!
//! After the world listens, a `settled+<n>s` line follows every 10 s until the settle time; the count build goes
//! on with one every 30 s.
//! `v2/tools/bench/memory/` runs it and reads the profile by owner.

#[cfg(all(feature = "heap-count", feature = "heap-profile"))]
compile_error!(
    "heap-count and heap-profile each install a global allocator: build with one of them"
);

use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::time::Duration;

static LISTENING: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "heap-profile")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;
#[cfg(feature = "heap-profile")]
static PROFILER: std::sync::Mutex<Option<dhat::Profiler>> = std::sync::Mutex::new(None);

#[cfg(feature = "heap-count")]
mod count {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
    pub static CUR: AtomicUsize = AtomicUsize::new(0);
    pub static PEAK: AtomicUsize = AtomicUsize::new(0);
    pub static BLOCKS: AtomicUsize = AtomicUsize::new(0);
    pub static TOTAL: AtomicUsize = AtomicUsize::new(0);
    fn add(n: usize) {
        let c = CUR.fetch_add(n, Relaxed) + n;
        PEAK.fetch_max(c, Relaxed);
        TOTAL.fetch_add(n, Relaxed);
    }
    pub struct Counting;
    // SAFETY: every call is the system allocator's own; the counters only add and subtract sizes.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            if !p.is_null() {
                add(l.size());
                BLOCKS.fetch_add(1, Relaxed);
            }
            p
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc_zeroed(l) };
            if !p.is_null() {
                add(l.size());
                BLOCKS.fetch_add(1, Relaxed);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            CUR.fetch_sub(l.size(), Relaxed);
            BLOCKS.fetch_sub(1, Relaxed);
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            let q = unsafe { System.realloc(p, l, new) };
            if !q.is_null() {
                CUR.fetch_sub(l.size(), Relaxed);
                add(new);
            }
            q
        }
    }
    #[global_allocator]
    static ALLOC: Counting = Counting;
}

/// One field of `/proc/self/status`, kB (0 where there is none).
fn status(field: &str) -> u64 {
    std::fs::read_to_string("/proc/self/status")
        .ok()
        .and_then(|s| {
            s.lines()
                .find(|l| l.starts_with(field))
                .and_then(|l| l.split_whitespace().nth(1).and_then(|v| v.parse().ok()))
        })
        .unwrap_or(0)
}

/// One `heap` line for a start-up stage (called from `serve`'s `stamp`).
pub fn stage(name: &str) {
    let anon = status("RssAnon:");
    let hwm = status("VmHWM:");
    let threads = status("Threads:");
    #[cfg(feature = "heap-count")]
    {
        let cur = count::CUR.load(Relaxed);
        println!(
            "heap\t{name}\tin_use_B={cur}\tpeak_since_B={}\tblocks={}\ttotal_alloc_B={}\trss_anon_kB={anon}\thwm_kB={hwm}\tthreads={threads}",
            count::PEAK.swap(cur, Relaxed),
            count::BLOCKS.load(Relaxed),
            count::TOTAL.load(Relaxed),
        );
    }
    #[cfg(feature = "heap-profile")]
    {
        let s = dhat::HeapStats::get();
        println!(
            "heap\t{name}\tin_use_B={}\tmax_B={}\tblocks={}\ttotal_alloc_B={}\trss_anon_kB={anon}\thwm_kB={hwm}\tthreads={threads}",
            s.curr_bytes, s.max_bytes, s.curr_blocks, s.total_bytes
        );
    }
    if name == "listening" {
        LISTENING.store(true, Relaxed);
    }
}

fn env<T: std::str::FromStr>(name: &str, default: T) -> T {
    std::env::var(name)
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(default)
}

/// Called first in `main`: starts the profile, and the thread that prints the settled lines (and writes the
/// profile) once the world listens.
pub fn start() {
    #[cfg(feature = "heap-profile")]
    {
        let out = std::env::var("WORLDD_HEAP_OUT").unwrap_or_else(|_| "dhat-heap.json".into());
        let frames = env("WORLDD_HEAP_FRAMES", 40usize);
        *PROFILER.lock().unwrap_or_else(|e| e.into_inner()) = Some(
            dhat::Profiler::builder()
                .file_name(out)
                .trim_backtraces(Some(frames))
                .build(),
        );
    }
    let settle = env("WORLDD_HEAP_SETTLE", 40u64);
    let spawned = std::thread::Builder::new()
        .name("heap".into())
        .spawn(move || {
            while !LISTENING.load(Relaxed) {
                std::thread::sleep(Duration::from_millis(200));
            }
            let mut t = 0;
            while t < settle {
                let step = 10.min(settle - t);
                std::thread::sleep(Duration::from_secs(step));
                t += step;
                stage(&format!("settled+{t}s"));
            }
            #[cfg(feature = "heap-profile")]
            {
                drop(PROFILER.lock().unwrap_or_else(|e| e.into_inner()).take());
                // dhat has no heap stats once its profiler ends, so the profile build prints no more lines.
                println!("heap\tprofile written");
            }
            #[cfg(feature = "heap-count")]
            loop {
                std::thread::sleep(Duration::from_secs(30));
                t += 30;
                stage(&format!("settled+{t}s"));
            }
        });
    if let Err(e) = spawned {
        eprintln!("heap: no report thread: {e}");
    }
}
