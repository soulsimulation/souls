//! THROWAWAY measurement code (Memory M4, #5484). Never merged.
//! `m4-count`: a counting allocator, so each start-up stage prints bytes in use, the peak since the last stage, and
//! anonymous memory. `m4-dhat`: a heap profile (dhat) written `$M4_SETTLE` seconds after the world listens.
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

static LISTENING: AtomicBool = AtomicBool::new(false);

#[cfg(feature = "m4-dhat")]
#[global_allocator]
static ALLOC: dhat::Alloc = dhat::Alloc;
#[cfg(feature = "m4-dhat")]
static PROFILER: std::sync::Mutex<Option<dhat::Profiler>> = std::sync::Mutex::new(None);

#[cfg(feature = "m4-count")]
mod count {
    use super::*;
    use std::alloc::{GlobalAlloc, Layout, System};
    pub static CUR: AtomicUsize = AtomicUsize::new(0);
    pub static PEAK: AtomicUsize = AtomicUsize::new(0);
    pub static BLOCKS: AtomicUsize = AtomicUsize::new(0);
    pub static USABLE: AtomicUsize = AtomicUsize::new(0);
    pub static TOTAL: AtomicUsize = AtomicUsize::new(0);
    pub struct Counting;
    fn add(ptr: *mut u8, n: usize) {
        if ptr.is_null() {
            return;
        }
        let c = CUR.fetch_add(n, Relaxed) + n;
        PEAK.fetch_max(c, Relaxed);
        BLOCKS.fetch_add(1, Relaxed);
        TOTAL.fetch_add(n, Relaxed);
        USABLE.fetch_add(unsafe { libc::malloc_usable_size(ptr.cast()) }, Relaxed);
    }
    fn sub(ptr: *mut u8, n: usize) {
        CUR.fetch_sub(n, Relaxed);
        BLOCKS.fetch_sub(1, Relaxed);
        USABLE.fetch_sub(unsafe { libc::malloc_usable_size(ptr.cast()) }, Relaxed);
    }
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(l) };
            add(p, l.size());
            p
        }
        unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
            let p = unsafe { System.alloc_zeroed(l) };
            add(p, l.size());
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
            sub(p, l.size());
            unsafe { System.dealloc(p, l) }
        }
        unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
            sub(p, l.size());
            let q = unsafe { System.realloc(p, l, new) };
            if q.is_null() {
                add(p, l.size());
            } else {
                add(q, new);
            }
            q
        }
    }
    #[global_allocator]
    static ALLOC: Counting = Counting;
}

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

/// One line per start-up stage.
pub fn stage(name: &str) {
    let anon = status("RssAnon:");
    let hwm = status("VmHWM:");
    let threads = status("Threads:");
    #[cfg(feature = "m4-count")]
    {
        let cur = count::CUR.load(Relaxed);
        let peak = count::PEAK.swap(cur, Relaxed);
        println!(
            "m4\t{name}\tin_use_B={cur}\tpeak_since_B={peak}\tusable_B={}\tblocks={}\ttotal_alloc_B={}\trss_anon_kB={anon}\thwm_kB={hwm}\tthreads={threads}",
            count::USABLE.load(Relaxed),
            count::BLOCKS.load(Relaxed),
            count::TOTAL.load(Relaxed),
        );
    }
    #[cfg(feature = "m4-dhat")]
    {
        let s = dhat::HeapStats::get();
        println!(
            "m4\t{name}\tin_use_B={}\tmax_B={}\tblocks={}\ttotal_alloc_B={}\trss_anon_kB={anon}\thwm_kB={hwm}\tthreads={threads}",
            s.curr_bytes, s.max_bytes, s.curr_blocks, s.total_bytes
        );
    }
    #[cfg(not(any(feature = "m4-count", feature = "m4-dhat")))]
    println!("m4\t{name}\trss_anon_kB={anon}\thwm_kB={hwm}\tthreads={threads}");
    if name == "listening" {
        LISTENING.store(true, Relaxed);
    }
}

/// Called first in `main`.
pub fn start() {
    #[cfg(feature = "m4-dhat")]
    {
        let frames = std::env::var("M4_FRAMES").ok().and_then(|s| s.parse().ok()).unwrap_or(40usize);
        let out = std::env::var("M4_DHAT_OUT").unwrap_or_else(|_| "dhat-heap.json".into());
        *PROFILER.lock().unwrap() =
            Some(dhat::Profiler::builder().file_name(out).trim_backtraces(Some(frames)).build());
    }
    if std::env::var_os("M4").is_none() {
        return;
    }
    std::thread::Builder::new()
        .name("m4".into())
        .spawn(|| {
            let settle = std::env::var("M4_SETTLE").ok().and_then(|s| s.parse().ok()).unwrap_or(40u64);
            while !LISTENING.load(Relaxed) {
                std::thread::sleep(std::time::Duration::from_millis(200));
            }
            let mut t = 0;
            while t < settle {
                let step = 10.min(settle - t);
                std::thread::sleep(std::time::Duration::from_secs(step));
                t += step;
                stage(&format!("settled+{t}s"));
            }
            #[cfg(feature = "m4-dhat")]
            {
                drop(PROFILER.lock().unwrap().take());
                println!("m4\tdhat written");
            }
            loop {
                std::thread::sleep(std::time::Duration::from_secs(30));
                t += 30;
                stage(&format!("settled+{t}s"));
            }
        })
        .unwrap();
}
