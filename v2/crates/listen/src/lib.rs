//! A private listener whose address is not up yet (#7520). A gateway and the directory each listen on their machine's
//! listed private address beside their own (loopback or public) one. At boot that address may come up after the
//! process starts (an overlay network the boot does not wait for): failing to bind it must not end the process, whose
//! other listener serves meanwhile, and the private one is bound as soon as its address exists. One rule for both:
//!
//! - **At start** ([`first`]): the bind is tried once. Bound, it serves at once. An address that is not up yet
//!   (`AddrNotAvailable`) is [`Private::Later`]. Any other failure (a port another process holds, a bad address) is the
//!   caller's to refuse, as before: it is not an address coming up.
//! - **Waiting** ([`when_up`]): on a thread of its own the bind is tried again every [`RETRY`] until it binds; the
//!   process is told once when it starts waiting and once a minute after ([`SAY_EVERY`] tries), with how many tries.
//!   It never gives up and never ends the process.
//!
//! Its time is counted in tries, never read from a clock.

use std::io;
use std::net::{SocketAddr, TcpListener};
use std::time::Duration;

/// How long between two tries of a private address that is not up yet.
pub const RETRY: Duration = Duration::from_millis(500);

/// How many tries between two lines saying the address is still not up: a minute of [`RETRY`]s.
pub const SAY_EVERY: u64 = 120;

/// A private listener at start: bound, or its address not up yet.
#[derive(Debug)]
pub enum Private {
    Bound(TcpListener),
    Later(SocketAddr),
}

/// Whether a failed bind is an address that is not up yet (and so is waited for), not another failure.
pub fn not_up_yet(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::AddrNotAvailable
}

/// The first try of the private listener at `at`, with `bind`: bound, its address not up yet, or another failure.
pub fn first_with(
    at: SocketAddr,
    bind: &dyn Fn(SocketAddr) -> io::Result<TcpListener>,
) -> io::Result<Private> {
    match bind(at) {
        Ok(l) => Ok(Private::Bound(l)),
        Err(e) if not_up_yet(&e) => Ok(Private::Later(at)),
        Err(e) => Err(e),
    }
}

/// [`first_with`] by the operating system's bind.
pub fn first(at: SocketAddr) -> io::Result<Private> {
    first_with(at, &TcpListener::bind)
}

/// Hands `private`'s listener to `up` once it is bound: at once when it is, else from a thread that tries `bind` every
/// [`RETRY`] until it binds, saying on `say` when it starts waiting and every [`SAY_EVERY`] tries. A failed thread start
/// is said and the listener is not served; the process goes on.
pub fn when_up_with<B, S, U>(private: Private, bind: B, say: S, up: U)
where
    B: Fn(SocketAddr) -> io::Result<TcpListener> + Send + 'static,
    S: Fn(&str) + Send + 'static,
    U: FnOnce(TcpListener) + Send + 'static,
{
    let at = match private {
        Private::Bound(l) => return up(l),
        Private::Later(at) => at,
    };
    say(&format!(
        "{at} is not up yet: serving the other listener, and binding it once it is"
    ));
    let started = std::thread::Builder::new()
        .name("private-listener".into())
        .spawn(move || {
            let mut tries = 1u64;
            loop {
                std::thread::sleep(RETRY);
                tries += 1;
                match bind(at) {
                    Ok(l) => {
                        say(&format!("{at} is up after {tries} tries"));
                        return up(l);
                    }
                    Err(e) if tries.is_multiple_of(SAY_EVERY) => {
                        say(&format!("{at} is still not bound after {tries} tries: {e}"))
                    }
                    Err(_) => {}
                }
            }
        });
    if let Err(e) = started {
        eprintln!("{at}: degraded: the private listener's wait not started: {e}");
    }
}

/// [`when_up_with`] by the operating system's bind.
pub fn when_up<S, U>(private: Private, say: S, up: U)
where
    S: Fn(&str) + Send + 'static,
    U: FnOnce(TcpListener) + Send + 'static,
{
    when_up_with(private, TcpListener::bind, say, up);
}

/// One counter of refused sources and when it was last said (#7520): the count goes up on each refusal, and a line is
/// due at the first and then once a minute at most, so a scan of the network cannot fill the log. `now` is the
/// caller's wall clock in seconds: this crate reads none.
#[derive(Debug, Default)]
pub struct Refused {
    count: std::sync::atomic::AtomicU64,
    said: std::sync::atomic::AtomicU64,
}

impl Refused {
    pub const fn new() -> Refused {
        Refused {
            count: std::sync::atomic::AtomicU64::new(0),
            said: std::sync::atomic::AtomicU64::new(0),
        }
    }

    /// Counts one refusal at `now` (s); `Some(count so far)` when a line is due.
    pub fn count(&self, now: u64) -> Option<u64> {
        use std::sync::atomic::Ordering::Relaxed;
        let n = self.count.fetch_add(1, Relaxed) + 1;
        let said = self.said.load(Relaxed);
        (n == 1 || now >= said + 60)
            .then(|| {
                self.said
                    .compare_exchange(said, now, Relaxed, Relaxed)
                    .is_ok()
                    .then_some(n)
            })
            .flatten()
    }

    /// How many were refused so far.
    pub fn so_far(&self) -> u64 {
        self.count.load(std::sync::atomic::Ordering::Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::{Ipv4Addr, TcpStream};
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::sync::{Arc, Mutex, mpsc};

    /// #7520: an address that comes up only after a delay (its first binds fail as an address not up yet) is bound
    /// once it is, and served; nothing ends meanwhile, and the wait is said once at its start and once when it is up.
    #[test]
    fn t7520_an_address_that_comes_up_late_is_bound_once_it_is() {
        // a port of loopback that is free, standing in for the private address
        let at = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
            .unwrap()
            .local_addr()
            .unwrap();
        let tried = Arc::new(AtomicU32::new(0));
        let t = tried.clone();
        let bind = move |a: SocketAddr| {
            if t.fetch_add(1, Ordering::SeqCst) < 4 {
                Err(io::Error::from(io::ErrorKind::AddrNotAvailable))
            } else {
                TcpListener::bind(a)
            }
        };
        let first = first_with(at, &bind).unwrap();
        assert!(matches!(first, Private::Later(a) if a == at), "{first:?}");
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let s = said.clone();
        let (give, bound) = mpsc::channel();
        when_up_with(
            first,
            bind,
            move |l| s.lock().unwrap().push(l.to_owned()),
            move |l: TcpListener| {
                give.send(()).unwrap();
                for mut c in l.incoming().flatten() {
                    let _ = c.write_all(b"up");
                }
            },
        );
        bound
            .recv_timeout(RETRY * 20)
            .expect("bound once its address is up");
        assert_eq!(
            tried.load(Ordering::SeqCst),
            5,
            "tried until it bound, then no more"
        );
        let mut c = TcpStream::connect(at).unwrap();
        let mut got = String::new();
        c.read_to_string(&mut got).unwrap();
        assert_eq!(got, "up");
        let said = said.lock().unwrap();
        assert_eq!(said.len(), 2, "{said:?}");
        assert!(
            said[0].contains("not up yet") && said[1].contains("is up after 5 tries"),
            "{said:?}"
        );
    }

    /// #7520: a bound address is served at once, and another failure is not waited for: it is the caller's to refuse.
    #[test]
    fn t7520_bound_now_or_refused_by_the_caller() {
        let held = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        let at = held.local_addr().unwrap();
        let in_use =
            first(at).expect_err("a port another listener holds is not an address coming up");
        assert!(!not_up_yet(&in_use), "{in_use:?}");
        drop(held);
        let Private::Bound(l) = first(at).unwrap() else {
            panic!("bound at once")
        };
        let (give, got) = mpsc::channel();
        when_up(
            Private::Bound(l),
            |_| panic!("nothing to say"),
            move |_| give.send(()).unwrap(),
        );
        got.try_recv()
            .expect("handed over at once, on the caller's thread");
    }

    /// #7520: refused sources are counted, and said at the first and once a minute at most.
    #[test]
    fn t7520_refused_sources_are_counted_and_said_once_a_minute() {
        let r = Refused::new();
        assert_eq!(r.count(1_000), Some(1));
        assert_eq!(r.count(1_001), None);
        assert_eq!(r.count(1_059), None);
        assert_eq!(r.count(1_060), Some(4));
        assert_eq!(r.count(1_061), None);
        assert_eq!(r.so_far(), 5);
    }
}
