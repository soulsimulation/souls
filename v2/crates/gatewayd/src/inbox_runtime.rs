//! Authenticated capture has no hub session, presence update, intent, or wake request.
use super::{
    Recipient, array,
    bell::{self, Bells},
    map,
    store::Store,
};
use crate::{Gateway, token::Grant};
use replica::effects::Actor;
use replica::encode::{Value, decode, encode, from_hex};
use replica::ids::{Hash, Purpose};
use replica::rules::json::{self, Value as Json};
use replica::sync::wire;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::fs::{File, OpenOptions};
use std::io;
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

enum Profile {
    Available(String),
    Retired,
    Unavailable,
}

/// What a proof that this Soul owns its body found (#7104). `Unanswered`: the world did not answer in time (its link
/// down, an ask past its 3 s, the proof past its 5 s). That is not a "no": the capture keeps listening, and words said
/// meanwhile wait for the next proof. `Refused`: the world answered, and its records do not prove the body.
enum Owner {
    /// The recipient, the stream it was proven on, and the sequence the world had sealed when it was.
    Proven(Recipient, Hash, u64),
    Refused,
    Unanswered,
}

/// #7104: a guard on memory, not a plan: addressed words held while their proof goes unanswered, as many as one Soul
/// keeps. Past it the oldest are let go, counted as overflow for that Soul (the loss its client reads) and in the
/// gateway's gauge ([`Runtime::let_go`]).
const WAITING: usize = 64;

/// #7147: the name a second opener of a kept-inbox folder is refused with while another runtime holds it. Two
/// runtimes on one folder each had a writer of their own and shared one `.pending` copy, and corrupted each other's
/// files; a runtime holds the folder for its whole life and never shares it.
pub const HELD: &str = "inbox-folder-held";

/// #7147: how often an opener refused with [`HELD`] tries again, and after how many tries (30 s) it says again that
/// it still waits.
const RETRY: Duration = Duration::from_millis(100);
const SAY_AGAIN: u64 = 300;

/// #7147: takes the folder's lock, an OS file lock on its `held` file (`flock`, let go by the kernel when the file is
/// closed or its process ends however it ends, and not handed to a child process: std opens files close-on-exec).
/// Refused with [`HELD`] while another runtime holds it.
fn hold(path: &Path) -> io::Result<File> {
    std::fs::create_dir_all(path)?;
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .mode(0o600)
        .open(path.join("held"))?;
    match file.try_lock() {
        Ok(()) => Ok(file),
        Err(std::fs::TryLockError::WouldBlock) => {
            Err(io::Error::new(io::ErrorKind::WouldBlock, HELD))
        }
        Err(std::fs::TryLockError::Error(e)) => Err(e),
    }
}

/// #7147: whether an open was refused because another runtime holds the folder.
pub fn held(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::WouldBlock && e.to_string() == HELD
}

/// What the kept-words writer is handed: a proven word (who it is for, and the runtime its bell rings on), or a
/// reminder that an entry changed in memory waits to be written.
enum Job {
    Word(Arc<Gateway>, Grant, super::Item, tokio::runtime::Handle),
    Flush,
}

/// #7045: the kept-words writer's gauge: words handed to it and not yet taken, the largest burst and the slowest flush
/// (µs) since the gateway started, and whether it has stopped.
#[derive(Default)]
struct Writing {
    waiting: AtomicU64,
    largest: AtomicU64,
    slowest_us: AtomicU64,
    stopped: AtomicBool,
    /// #7104: addressed words let go past [`WAITING`] while their proofs went unanswered.
    unproven: AtomicU64,
}

pub struct Runtime {
    store: Mutex<Store>,
    /// #7045: the kept words' writer, a thread of its own. The store syncs each file it writes to disk; a capture that
    /// wrote on the gateway's own threads held every socket's answers on a busy disk, and its queue filled. The writer
    /// keeps every word waiting at once, writes each changed file once after the store's lock is let go
    /// ([`Store::put_burst`]), then rings and notifies.
    writer: std::sync::mpsc::Sender<Job>,
    writing: Arc<Writing>,
    profiles: PathBuf,
    running: Mutex<BTreeSet<String>>,
    reads: Semaphore,
    changed: watch::Sender<u64>,
    bells: Mutex<Bells>,
    ringing: Mutex<BTreeSet<String>>,
    loopback: AtomicBool,
    grace_ms: AtomicU64,
    /// #7147: the folder's lock, held for this runtime's life. The writer holds the runtime through each burst it
    /// writes, so the lock is let go only after the last file this runtime writes is on disk.
    _held: File,
}
impl Runtime {
    /// Opens the kept-inbox folder, or is refused with [`HELD`] while another runtime holds it: never shared.
    pub fn open(path: PathBuf, profiles: PathBuf) -> io::Result<Arc<Self>> {
        let held = hold(&path)?;
        let bells = Mutex::new(Bells::open(path.join("bells"))?);
        let store = Mutex::new(Store::open(path)?);
        let (writer, jobs) = std::sync::mpsc::channel();
        let writing = Arc::new(Writing::default());
        let runtime = Arc::new(Self {
            bells,
            store,
            writer,
            writing: writing.clone(),
            profiles,
            running: Mutex::new(BTreeSet::new()),
            reads: Semaphore::new(4),
            changed: watch::channel(0).0,
            ringing: Mutex::new(BTreeSet::new()),
            loopback: AtomicBool::new(false),
            grace_ms: AtomicU64::new(30_000),
            _held: held,
        });
        let weak = Arc::downgrade(&runtime);
        std::thread::Builder::new()
            .name("kept-words".into())
            .spawn(move || {
                // Marks the writer stopped however it ends, a panic included: the gauge says so and a stopping
                // gateway does not wait for words nobody will write.
                struct Stopped(Arc<Writing>);
                impl Drop for Stopped {
                    fn drop(&mut self) {
                        self.0.stopped.store(true, Ordering::SeqCst);
                    }
                }
                let stopped = Stopped(writing);
                write_kept(weak, jobs, &stopped.0);
            })?;
        Ok(runtime)
    }
    /// #7147: opens the folder once the runtime that holds it has gone: an overlapping restart's new gateway waits
    /// for the old one to write its last words and end, and discards none. Each refusal is [`HELD`], said in `log`
    /// when it starts and every 30 s while it lasts; any other failure ends the wait.
    pub async fn open_when_free(
        path: PathBuf,
        profiles: PathBuf,
        log: &(dyn Fn(&str) + Send + Sync),
    ) -> io::Result<Arc<Self>> {
        let mut refused: u64 = 0;
        loop {
            match Self::open(path.clone(), profiles.clone()) {
                Err(e) if held(&e) => {
                    if refused.is_multiple_of(SAY_AGAIN) {
                        log(&format!(
                            "{HELD}: another gateway holds the kept inbox; waiting for it to end"
                        ));
                    }
                    refused += 1;
                    tokio::time::sleep(RETRY).await;
                }
                Err(e) => return Err(e),
                Ok(runtime) => {
                    if refused > 0 {
                        log("kept inbox: the other gateway has ended; taken");
                    }
                    return Ok(runtime);
                }
            }
        }
    }
    /// #7045: the kept-words writer's gauge, for the hub's line.
    pub fn gauge(&self) -> String {
        let w = &self.writing;
        format!(
            "kept words: {} writes waiting for the writer, largest burst {}, slowest flush {} ms, {} let go unproven{}",
            w.waiting.load(Ordering::SeqCst),
            w.largest.load(Ordering::SeqCst),
            w.slowest_us.load(Ordering::SeqCst) / 1000,
            w.unproven.load(Ordering::SeqCst),
            if w.stopped.load(Ordering::SeqCst) {
                ", the writer has STOPPED"
            } else {
                ""
            },
        )
    }
    /// #7045: how many writes (kept words and changed states) wait for the writer; a stopping gateway waits for none
    /// within its drain.
    pub fn waiting(&self) -> u64 {
        if self.writing.stopped.load(Ordering::SeqCst) {
            return 0;
        }
        self.writing.waiting.load(Ordering::SeqCst)
    }
    /// Tests: waits until the writer has done every write handed to it, so a test's folder can be removed.
    #[cfg(test)]
    pub(crate) fn settled(&self) {
        for _ in 0..10_000 {
            if self.waiting() == 0 {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        panic!("the kept-words writer did not finish within ten seconds");
    }
    /// Tests: once the writer has done every write handed to it, a copy of this runtime's folder `from` at `to`, for
    /// a second runtime to open as the next gateway would. A folder is never opened by two runtimes at once (#7147).
    #[cfg(test)]
    pub(crate) fn settled_copy(&self, from: &Path, to: &Path) -> PathBuf {
        fn copy(from: &Path, to: &Path) {
            std::fs::create_dir_all(to).unwrap();
            for f in std::fs::read_dir(from).unwrap() {
                let f = f.unwrap();
                if f.file_type().unwrap().is_dir() {
                    copy(&f.path(), &to.join(f.file_name()));
                } else {
                    std::fs::copy(f.path(), to.join(f.file_name())).unwrap();
                }
            }
        }
        self.settled();
        let _ = std::fs::remove_dir_all(to);
        copy(from, to);
        to.to_path_buf()
    }
    /// Hands a job to the writer. A writer that has stopped is an error, logged each time: its words are gaps.
    fn hand(&self, gw: &Gateway, job: Job) -> bool {
        self.writing.waiting.fetch_add(1, Ordering::SeqCst);
        if self.writer.send(job).is_ok() {
            return true;
        }
        self.writing.waiting.fetch_sub(1, Ordering::SeqCst);
        (gw.log)(
            "error: the kept-words writer has stopped; a kept word is lost and counted as a gap",
        );
        false
    }
    /// `--bell-loopback` (local tests only): plain `http` to this machine's loopback may be registered. `grace`: how
    /// long a kept word waits for the Soul's own machine before its bell rings.
    pub fn bell_options(&self, loopback: bool, grace: Duration) {
        self.loopback.store(loopback, Ordering::Relaxed);
        self.grace_ms.store(
            grace.as_millis().try_into().unwrap_or(u64::MAX),
            Ordering::Relaxed,
        );
    }
    fn bells(&self) -> std::sync::MutexGuard<'_, Bells> {
        self.bells.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn store(&self) -> std::sync::MutexGuard<'_, Store> {
        self.store.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn notify(&self) {
        self.changed.send_modify(|n| *n = n.wrapping_add(1));
    }
    pub fn changes(&self) -> watch::Receiver<u64> {
        self.changed.subscribe()
    }
    fn authorized(&self, gw: &Gateway, grant: Grant) -> bool {
        let state = self.store();
        let Some(e) = state.entries().get(&grant.to_text()) else {
            return false;
        };
        e.until > now()
            && gw
                .tokens
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .stored()
                .any(|(g, _)| g == grant)
    }
    fn valid(&self, gw: &Gateway, grant: Grant) -> bool {
        self.authorized(gw, grant) && matches!(self.profile(grant), Profile::Available(_))
    }
    /// Called only after the socket's token was checked. No caller-selected recipient is accepted.
    pub fn register(
        self: &Arc<Self>,
        gw: &Arc<Gateway>,
        grant: Grant,
        hash: [u8; 32],
    ) -> io::Result<()> {
        if !matches!(grant, Grant::Actor(Actor::Soul(_))) {
            return Ok(());
        }
        self.store().register(&grant.to_text(), hash, now())?;
        self.start(gw, grant);
        Ok(())
    }
    pub fn renew_after_disconnect(&self, gw: &Gateway, grant: Grant) {
        if gw.connected(grant) == Some(false) && self.valid(gw, grant) {
            let hash = self.store().entries().get(&grant.to_text()).map(|e| e.hash);
            if let Some(hash) = hash {
                let _ = self.store().register(&grant.to_text(), hash, now());
            }
        }
    }
    pub fn restore(self: &Arc<Self>, gw: &Arc<Gateway>) {
        let grants: Vec<_> = self
            .store()
            .entries()
            .keys()
            .filter_map(|s| Grant::parse(s))
            .collect();
        for grant in grants {
            self.start(gw, grant);
        }
    }
    fn start(self: &Arc<Self>, gw: &Arc<Gateway>, grant: Grant) {
        if !self
            .running
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(grant.to_text())
        {
            return;
        }
        let (runtime, gw) = (self.clone(), gw.clone());
        tokio::spawn(async move {
            runtime.capture(&gw, grant).await;
            runtime
                .running
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&grant.to_text());
        });
    }
    pub fn frame(&self, gw: &Gateway, grant: Grant) -> Option<String> {
        if !self.valid(gw, grant) {
            return None;
        }
        let (mut frame, waits) = {
            let mut store = self.store();
            let frame = store.frame(&grant.to_text(), now()).ok()?;
            (frame, store.waits_for_writer())
        };
        if waits {
            self.hand(gw, Job::Flush);
        }
        let bell = self.bells().view(&grant.to_text(), now());
        if let Json::Obj(top) = &mut frame
            && let Some((_, Json::Obj(inbox))) = top.iter_mut().find(|(k, _)| k == "inbox")
        {
            inbox.push(("bell".into(), bell));
        }
        Some(frame.to_json())
    }
    /// The Soul's own client registers (`{"bell":{"url","key"}}`) or removes (`{"bell":null}`) its endpoint. Bound to
    /// the socket's own grant. `None`: not a bell message. Otherwise the answer for that socket alone, at once:
    /// `{"bellAnswer":{"bell":<view or null>}}` or `{"bellAnswer":{"refused":<reason>}}`.
    pub fn bell(&self, gw: &Gateway, grant: Grant, raw: &str) -> Option<String> {
        let v = json::parse(raw).ok()?;
        let b = v.get("bell")?;
        let answer = |r: Result<Json, &str>| {
            Json::object([(
                "bellAnswer",
                match r {
                    Ok(view) => Json::object([("bell", view)]),
                    Err(why) => Json::object([("refused", Json::s(why))]),
                },
            )])
            .to_json()
        };
        if !self.valid(gw, grant) {
            return Some(answer(Err("bell-unavailable")));
        }
        let g = grant.to_text();
        let mut bells = self.bells();
        let mut refused = None;
        if matches!(b, Json::Null) {
            if bells.remove(&g, now()).is_err() {
                refused = Some("bell-store-failed");
            }
        } else {
            let url = b.get("url").and_then(Json::str).unwrap_or("");
            let key = b
                .get("key")
                .and_then(Json::str)
                .and_then(|k| from_hex(k).ok())
                .and_then(|k| <[u8; 32]>::try_from(k).ok());
            match (
                bell::check_url(url, self.loopback.load(Ordering::Relaxed)),
                key,
            ) {
                (Ok(()), Some(key)) => {
                    if bells.set(&g, url.to_owned(), key, now()).is_err() {
                        refused = Some("bell-store-failed");
                    }
                }
                (Err(why), _) => refused = Some(why),
                (_, None) => refused = Some("bell-key-invalid"),
            }
        }
        let view = bells.view(&g, now());
        drop(bells);
        if let Some(why) = refused {
            return Some(answer(Err(why)));
        }
        self.notify();
        Some(answer(Ok(view)))
    }
    /// A word was kept. If the Soul has a bell and its own machine is away, ring once after the grace, unless a ring
    /// is already waiting or in flight: words that arrive meanwhile join it.
    fn ring(self: &Arc<Self>, gw: &Arc<Gateway>, grant: Grant) {
        let g = grant.to_text();
        if self.bells().get(&g).is_none() || gw.connected(grant) == Some(true) {
            return;
        }
        if !self
            .ringing
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(g.clone())
        {
            return;
        }
        let (runtime, gw) = (self.clone(), gw.clone());
        tokio::spawn(async move {
            let grace = Duration::from_millis(runtime.grace_ms.load(Ordering::Relaxed));
            let mut closing = gw.closing.subscribe();
            let sent = tokio::select! {
                _ = closing.changed() => None,
                kept = async { tokio::time::sleep(grace).await; runtime.deliver(&gw, grant).await } => kept,
            };
            runtime
                .ringing
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .remove(&g);
            // Words kept after the notice was sent get their own, within the budget.
            if let Some(sent) = sent
                && runtime.store().kept(&g) > sent
            {
                runtime.ring(&gw, grant);
            }
        });
    }
    /// One notice, charged once, up to [`bell::ATTEMPTS`] attempts. Returns the count it announced.
    async fn deliver(&self, gw: &Gateway, grant: Grant) -> Option<usize> {
        let g = grant.to_text();
        // The owner's own machine answered, or the Soul is no longer this gateway's to hold words for.
        if gw.connected(grant) == Some(true) || !self.valid(gw, grant) {
            return None;
        }
        let kept = self.store().kept(&g);
        if kept == 0 {
            return None;
        }
        let at = now();
        let (url, body, signature) = {
            let mut bells = self.bells();
            let mut b = bells.get(&g)?.clone();
            if !b.charge(at) {
                b.state = "wake-budget-exhausted".into();
                b.at = at;
                let _ = bells.save(&g, b);
                drop(bells);
                self.notify();
                return None;
            }
            let mut nonce = [0u8; 8];
            let _ = getrandom::fill(&mut nonce);
            let body = Json::object([
                ("version", Json::Int(1)),
                ("soul", Json::s(&g)),
                ("kept", Json::Int(kept as i128)),
                ("at", Json::Int(at.into())),
                (
                    "id",
                    Json::s(&format!("b_{}", replica::encode::to_hex(&nonce))),
                ),
            ])
            .to_json();
            let signature = b.sign(&body);
            let url = b.url.clone();
            let _ = bells.save(&g, b);
            (url, body, signature)
        };
        let mut state = String::from("unreachable");
        for attempt in 0..bell::ATTEMPTS {
            if attempt > 0 {
                tokio::time::sleep(bell::BACKOFF[attempt - 1]).await;
                if gw.connected(grant) == Some(true) {
                    break;
                }
            }
            let (u, b, s) = (url.clone(), body.clone(), signature.clone());
            let loopback = self.loopback.load(Ordering::Relaxed);
            state = tokio::task::spawn_blocking(move || bell::post(&u, &b, &s, loopback))
                .await
                .unwrap_or_else(|_| "unreachable".into());
            // Only a missing or overloaded answer is tried again; a refusal is the endpoint's word.
            let again = state == "unreachable"
                || state == "refused 408"
                || state == "refused 429"
                || state.starts_with("refused 5");
            if !again {
                break;
            }
        }
        let mut bells = self.bells();
        // Removed or replaced while it rang: that registration's result is not this one's.
        if let Some(mut b) = bells.get(&g).filter(|b| b.url == url).cloned() {
            b.state = state;
            b.at = now();
            let _ = bells.save(&g, b);
        }
        drop(bells);
        self.notify();
        Some(kept)
    }
    pub fn ack(&self, gw: &Gateway, grant: Grant, raw: &str) -> bool {
        let Ok(v) = json::parse(raw) else {
            return false;
        };
        let Some(a) = v.get("inboxAck") else {
            return false;
        };
        if !self.valid(gw, grant) {
            return true;
        }
        let Some(ids) = a.get("ids").and_then(Json::arr) else {
            return true;
        };
        if ids.len() > 64 {
            return true;
        }
        let ids: Option<Vec<_>> = ids
            .iter()
            .map(|v| v.str().filter(|s| s.len() <= 80).map(str::to_owned))
            .collect();
        if let Some(ids) = ids {
            let _ = self
                .store()
                .ack(&grant.to_text(), &ids, a.get("lossId").and_then(Json::str));
        }
        true
    }
    fn profile(&self, grant: Grant) -> Profile {
        // Only an explicit retirement revokes retention. Missing or unreadable exports
        // cannot authorize capture/delivery, and cannot prove that the Soul retired.
        use std::io::Read;
        let Ok(f) = std::fs::File::open(&self.profiles) else {
            return Profile::Unavailable;
        };
        const LIMIT: u64 = 4 * 1024 * 1024;
        if f.metadata().map_or(true, |m| m.len() > LIMIT) {
            return Profile::Unavailable;
        }
        let mut raw = String::new();
        if f.take(LIMIT + 1).read_to_string(&mut raw).is_err() || raw.len() as u64 > LIMIT {
            return Profile::Unavailable;
        }
        let mut name = String::new();
        for line in raw.lines() {
            let words: Vec<_> = line.split_whitespace().collect();
            if words.get(1).copied() != Some(grant.to_text().as_str()) {
                continue;
            }
            if words.first() == Some(&"retired") {
                return Profile::Retired;
            }
            if words.first() == Some(&"words") {
                let Some(hex) = words.get(2) else {
                    return Profile::Unavailable;
                };
                if *hex != "-" {
                    let Some(decoded) = from_hex(hex).ok().and_then(|b| String::from_utf8(b).ok())
                    else {
                        return Profile::Unavailable;
                    };
                    if decoded.len() > 256 {
                        return Profile::Unavailable;
                    }
                    name = decoded;
                }
            }
        }
        Profile::Available(name)
    }
    fn gap(&self, grant: Grant) {
        let changed = self.store().gap(&grant.to_text()).unwrap_or(false);
        if changed {
            self.notify();
        }
    }
    async fn capture(self: &Arc<Self>, gw: &Arc<Gateway>, grant: Grant) {
        let mut subscription: Option<(u64, tokio::sync::mpsc::Receiver<Vec<u8>>)> = None;
        let mut recipient: Option<Recipient> = None;
        let mut subscribed_stream = None;
        // #7104: addressed words whose proof of ownership the world has not answered yet.
        let mut waiting: Vec<Vec<u8>> = Vec::new();
        let mut metadata_available = false;
        let mut closing = gw.closing.subscribe();
        let mut retry = tokio::time::interval(Duration::from_secs(2));
        loop {
            if gw.connected(grant) == Some(true) {
                let renewal = self
                    .store()
                    .entries()
                    .get(&grant.to_text())
                    .filter(|e| e.until.saturating_sub(now()) < super::store::TTL / 2)
                    .map(|e| e.hash);
                if let Some(hash) = renewal {
                    let _ = self.store().register(&grant.to_text(), hash, now());
                }
            }
            let profile = self.profile(grant);
            if !self.authorized(gw, grant) || matches!(profile, Profile::Retired) {
                if let Some((n, _)) = subscription.take() {
                    gw.views.end(n);
                }
                let _ = self.store().remove(&grant.to_text());
                let _ = self.bells().forget(&grant.to_text());
                break;
            }
            let available = matches!(profile, Profile::Available(_));
            if available && !metadata_available {
                self.notify(); // Retry delivery after an unavailable export recovers.
            }
            metadata_available = available;
            if !available {
                if let Some((n, _)) = subscription.take() {
                    gw.views.end(n);
                }
                recipient = None;
                waiting.clear();
                self.gap(grant);
            }
            tokio::select! {
                _ = closing.changed() => break,
                _ = retry.tick() => {
                    let owner = match self.profile(grant) { Profile::Available(name) => self.resolve(gw,grant,&name,0).await, _ => Owner::Refused };
                    match owner {
                        Owner::Proven(r,stream,sealed) => {
                            let same = recipient.as_ref().is_some_and(|old| old.body == r.body && old.name == r.name) && subscribed_stream == Some(stream);
                            // #7104: words that waited on an unanswered proof are kept once the world proves the body
                            // at or past the newest of them.
                            if same && waiting.iter().filter_map(|i| source_sequence(i)).max().is_some_and(|n| n <= sealed) && self.valid(gw,grant) {
                                self.hand_waiting(gw,grant,&r,&stream,&mut waiting);
                            }
                            if !same || subscription.is_none() {
                                if let Some((n,_)) = subscription.take() { gw.views.end(n); self.gap(grant); }
                                if !same && !waiting.is_empty() { waiting.clear(); self.gap(grant); }
                                subscription = Some(gw.views.subscribe_inbox(r.request(), &crate::views::audiences(grant)));
                                recipient = Some(r);
                                subscribed_stream = Some(stream);
                            }
                        },
                        // #7104: an ask the world did not answer is not a "no". The capture keeps its subscription;
                        // words said meanwhile wait for the next proof.
                        Owner::Unanswered => {}
                        Owner::Refused => {
                            if let Some((n,_)) = subscription.take() { gw.views.end(n); }
                            recipient = None; waiting.clear(); self.gap(grant);
                        }
                    }
                }
                frame = async { match &mut subscription { Some((_,rx)) => rx.recv().await, None => std::future::pending().await } } => {
                    // #7045: every item already queued is taken with it, and ownership is proven once for them all,
                    // at the newest one's sequence: a proof for each kept the queue waiting while it filled.
                    let mut frames: Vec<Vec<u8>> = frame.into_iter().collect();
                    let mut ended = frames.is_empty();
                    if let Some((_, rx)) = &mut subscription {
                        loop {
                            match rx.try_recv() {
                                Ok(f) => frames.push(f),
                                Err(tokio::sync::mpsc::error::TryRecvError::Empty) => break,
                                Err(tokio::sync::mpsc::error::TryRecvError::Disconnected) => { ended = true; break }
                            }
                        }
                    }
                    if let Some(r) = &recipient {
                        // First discard everything except addressed candidates; ordinary scene detail is never stored.
                        // One whose sequence cannot be read can never be proven at its version: it is a gap.
                        let dummy = Hash::of(Purpose::Header,b"candidate");
                        let before = waiting.len();
                        for frame in &frames {
                            let Some(item) = source_item(frame) else { self.gap(grant); continue };
                            if r.extract(&dummy,&item).is_some() {
                                if source_sequence(&item).is_some() { waiting.push(item); } else { self.gap(grant); }
                            }
                        }
                        if waiting.len() > before {
                            self.prove(gw,grant,r,subscribed_stream,&mut waiting).await;
                        }
                    }
                    if ended { subscription = None; recipient = None; waiting.clear(); self.gap(grant); }
                }
            }
        }
        if let Some((n, _)) = subscription {
            gw.views.end(n);
        }
    }
    /// Proves ownership once for every addressed word waiting, at the newest one's sequence, and hands them to the
    /// writer. #7104: when the world does not answer, they keep waiting for the next proof (this one's next word, or
    /// the 2 s recheck); when it answers that this body is not the Soul's, they are a gap.
    async fn prove(
        &self,
        gw: &Arc<Gateway>,
        grant: Grant,
        r: &Recipient,
        stream: Option<Hash>,
        waiting: &mut Vec<Vec<u8>>,
    ) {
        let Some(newest) = waiting.iter().filter_map(|i| source_sequence(i)).max() else {
            return;
        };
        let owner = self.resolve(gw, grant, &r.name, newest).await;
        if !self.valid(gw, grant) {
            waiting.clear();
            return;
        }
        match owner {
            Owner::Proven(checked, s, _) if checked.body == r.body && stream == Some(s) => {
                self.hand_waiting(gw, grant, &checked, &s, waiting);
            }
            Owner::Unanswered => self.let_go(gw, grant, waiting),
            _ => {
                waiting.clear();
                self.gap(grant);
            }
        }
    }
    /// #7104: past [`WAITING`], the oldest words waiting for a proof are let go, and recorded: as overflow for this Soul,
    /// which its client reads as words lost, and in the gauge.
    fn let_go(&self, gw: &Gateway, grant: Grant, waiting: &mut Vec<Vec<u8>>) {
        let over = waiting.len().saturating_sub(WAITING);
        if over == 0 {
            return;
        }
        waiting.drain(..over);
        self.writing
            .unproven
            .fetch_add(over as u64, Ordering::SeqCst);
        let waits = {
            let mut store = self.store();
            let _ = store.let_go(&grant.to_text(), over as u64);
            store.waits_for_writer()
        };
        if waits {
            self.hand(gw, Job::Flush);
        }
        self.notify();
    }
    fn hand_waiting(
        &self,
        gw: &Arc<Gateway>,
        grant: Grant,
        checked: &Recipient,
        stream: &Hash,
        waiting: &mut Vec<Vec<u8>>,
    ) {
        for item in waiting.drain(..) {
            if let Some(item) = checked.extract(stream, &item)
                && !self.hand(
                    gw,
                    Job::Word(gw.clone(), grant, item, tokio::runtime::Handle::current()),
                )
            {
                self.gap(grant);
            }
        }
    }
    /// Bounded metadata descent under this grant. No public speech stream is read. Ownership must be proven at
    /// least as recently as the candidate event before it can be retained; a stale seal fails closed.
    async fn resolve(&self, gw: &Gateway, grant: Grant, name: &str, minimum: u64) -> Owner {
        let unanswered = AtomicBool::new(false);
        match tokio::time::timeout(
            Duration::from_secs(5),
            self.resolve_inner(gw, grant, name, minimum, &unanswered),
        )
        .await
        {
            Ok(Some((r, stream, sealed))) => Owner::Proven(r, stream, sealed),
            Ok(None) if !unanswered.load(Ordering::Relaxed) => Owner::Refused,
            _ => Owner::Unanswered,
        }
    }
    /// `unanswered` is set when the world did not answer an ask: the `None` that follows is not a "no".
    async fn resolve_inner(
        &self,
        gw: &Gateway,
        grant: Grant,
        name: &str,
        minimum: u64,
        unanswered: &AtomicBool,
    ) -> Option<(Recipient, Hash, u64)> {
        let asked = |raw: Option<Vec<u8>>| {
            if raw.is_none() {
                unanswered.store(true, Ordering::Relaxed);
            }
            raw
        };
        let Ok(_permit) = self.reads.acquire().await else {
            unanswered.store(true, Ordering::Relaxed);
            return None;
        };
        let (cursor, hashes) = loop {
            let raw = asked(
                gw.link
                    .passive(grant, BTreeMap::from([(wire::IDS, Value::Array(vec![]))]))
                    .await,
            )?;
            let root = decode(&raw).ok()?.value;
            let root = map(&root)?;
            let cursor = crate::resume::Cursor::from_value(root.get(&1)?)?;
            if cursor.sequence < minimum {
                // The view tier may publish before the sync tier's next 250 ms seal. Retain the bounded candidate
                // while waiting for ownership at its version; the enclosing deadline still fails closed.
                tokio::time::sleep(Duration::from_millis(250)).await;
                continue;
            }
            let (_, hashes) = replica::sync::read_hashes(root).ok()?;
            break (cursor, hashes);
        };
        let stream = Hash::of(
            Purpose::Header,
            &encode(&Value::Array(vec![
                cursor.place.0,
                cursor.place.1,
                Value::Uint(cursor.epoch),
            ]))
            .ok()?,
        );
        let mut queue: VecDeque<_> = hashes.into_iter().flatten().collect();
        let mut seen = BTreeSet::new();
        let mut bytes = 0usize;
        let mut found = None;
        while !queue.is_empty() {
            if seen.len() > 16_384 || bytes > 16 * 1024 * 1024 {
                return None;
            }
            let mut batch = Vec::new();
            while batch.len() < 64
                && let Some(h) = queue.pop_front()
            {
                if seen.insert(h.clone()) {
                    batch.push(h);
                }
            }
            if batch.is_empty() {
                continue;
            }
            let raw = asked(
                gw.link
                    .passive(
                        grant,
                        BTreeMap::from([(
                            wire::RECORDS,
                            Value::Array(batch.iter().cloned().map(Value::Bytes).collect()),
                        )]),
                    )
                    .await,
            )?;
            let v = decode(&raw).ok()?.value;
            let records = replica::sync::read_records(map(&v)?).ok()?;
            if records.len() != batch.len() {
                return None;
            }
            for (hash, record) in batch.iter().zip(records) {
                bytes += record.len();
                if record.is_empty() {
                    continue;
                }
                let v = decode(&record).ok()?.value;
                let m = map(&v)?;
                // Only public body ownership can establish an inbox recipient.
                let public =
                    matches!(m.get(&5),Some(Value::Map(a)) if a.get(&1)==Some(&Value::Uint(1)));
                let purpose = if public {
                    Purpose::StatePublic
                } else {
                    Purpose::StatePrivate
                };
                if Hash::of(purpose, &record).to_bytes() != *hash {
                    return None;
                }
                if public && let Some(r) = Recipient::from_record(grant, name, &record) {
                    if found.is_some() {
                        return None;
                    }
                    found = Some(r);
                }
                if let Some(children) = m.get(&10).and_then(array) {
                    for child in children {
                        if let Value::Bytes(h) = child {
                            queue.push_back(h.clone());
                        } else {
                            return None;
                        }
                    }
                }
            }
        }
        found.map(|r| (r, stream, cursor.sequence))
    }
}
fn now() -> i64 {
    i64::try_from(crate::unix_ms()).unwrap_or(i64::MAX)
}
fn source_item(frame: &[u8]) -> Option<Vec<u8>> {
    let v = decode(frame).ok()?.value;
    match map(&v)?.get(&crate::views::ITEM)? {
        Value::Bytes(b) => Some(b.clone()),
        _ => None,
    }
}
/// The kept-words writer (#7045): takes every job waiting, keeps the words with one write and sync for each changed
/// file, after the store's lock is let go, then rings each recipient's bell (on the runtime its word came from) or
/// counts its gap, and tells the sockets.
fn write_kept(
    runtime: std::sync::Weak<Runtime>,
    jobs: std::sync::mpsc::Receiver<Job>,
    writing: &Writing,
) {
    while let Ok(first) = jobs.recv() {
        let burst: Vec<Job> = std::iter::once(first).chain(jobs.try_iter()).collect();
        let Some(runtime) = runtime.upgrade() else {
            return;
        };
        let jobs_in_burst = burst.len() as u64;
        let (mut kept, mut to) = (Vec::new(), Vec::new());
        for job in burst {
            if let Job::Word(gw, grant, item, handle) = job {
                kept.push((grant.to_text(), item));
                to.push((gw, grant, handle));
            }
        }
        let words = kept.len() as u64;
        writing.largest.fetch_max(words, Ordering::SeqCst);
        let started = crate::times::stamp();
        let (stored, flush) = runtime.store().put_burst(kept, now());
        let failed = flush.write();
        let took = crate::times::stamp().saturating_sub(started);
        writing.slowest_us.fetch_max(took, Ordering::SeqCst);
        if !failed.is_empty() {
            runtime.store().unwritten(failed.iter().cloned());
        }
        for ((gw, grant, handle), (recipient, ok)) in to.into_iter().zip(stored) {
            let _on = handle.enter();
            if ok && !failed.contains(&recipient) {
                runtime.ring(&gw, grant);
            } else {
                runtime.gap(grant);
            }
        }
        if words > 0 {
            runtime.notify();
        }
        writing.waiting.fetch_sub(jobs_in_burst, Ordering::SeqCst);
    }
}

fn source_sequence(item: &[u8]) -> Option<u64> {
    let v = decode(item).ok()?.value;
    let Value::Bytes(entry) = map(&v)?.get(&2)? else {
        return None;
    };
    let entry = decode(entry).ok()?.value;
    // The effect carries the envelope sequence directly in field 1.
    let m = map(&entry)?;
    match m.get(&1)? {
        Value::Uint(n) => Some(*n),
        _ => None,
    }
}

#[cfg(test)]
#[path = "inbox_bell_tests.rs"]
mod bell_tests;

#[cfg(test)]
mod retention_tests {
    use super::*;
    use crate::inbox::{Item, Kind};
    use crate::token::{Token, Tokens};
    use replica::ids::{Id, Scope};

    fn fixture(label: &str) -> (PathBuf, Arc<Runtime>, Arc<Gateway>, Grant, Token) {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../../.local/inbox-5751")
            .join(label);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        let grant = Grant::Actor(Actor::Soul(Id::new(Scope([5; 16]), 1).unwrap()));
        let token = Token::issue(grant).unwrap();
        let mut tokens = Tokens::default();
        tokens.add(grant, token.hash());
        let gw = Gateway::new(tokens, vec![], Arc::new(|_| {}));
        let runtime = Runtime::open(path.join("inbox"), path.join("profiles")).unwrap();
        std::fs::write(
            &runtime.profiles,
            format!("words {} 416461\n", grant.to_text()),
        )
        .unwrap();
        runtime
            .store()
            .register(&grant.to_text(), token.hash(), now())
            .unwrap();
        for (id, words) in [
            ("retained", "kept words".into()),
            ("overflow", "x".repeat(4097)),
        ] {
            runtime
                .store()
                .put(
                    &grant.to_text(),
                    Item {
                        id: id.into(),
                        kind: Kind::Whisper,
                        speaker: Id::new(Scope([6; 16]), 1).unwrap(),
                        words: Some(words),
                        said_at: now(),
                        invitation: None,
                    },
                    now(),
                )
                .unwrap();
        }
        (path, runtime, gw, grant, token)
    }
    /// #7147: one folder, two runtimes. The second is refused by name while the first holds it and waits; the first
    /// keeps writing words through its writer meanwhile; once it has gone, the second opens the folder and every word
    /// is kept.
    #[tokio::test]
    async fn a_second_runtime_is_refused_a_held_folder_then_opens_it_with_every_word_kept() {
        let (path, runtime, gw, grant, _token) = fixture("held-7147");
        let (inbox, profiles) = (path.join("inbox"), path.join("profiles"));
        let refused = Runtime::open(inbox.clone(), profiles.clone())
            .err()
            .expect("a second runtime is refused a held folder");
        assert!(held(&refused));
        assert_eq!(refused.to_string(), HELD);
        let said = Arc::new(Mutex::new(Vec::<String>::new()));
        let log = {
            let said = said.clone();
            move |line: &str| said.lock().unwrap().push(line.to_owned())
        };
        let second =
            tokio::spawn(async move { Runtime::open_when_free(inbox, profiles, &log).await });
        let word = |n: u64| Item {
            id: format!("w{n}"),
            kind: Kind::Whisper,
            speaker: Id::new(Scope([6; 16]), 1).unwrap(),
            words: Some(format!("word {n}")),
            said_at: now(),
            invitation: None,
        };
        for n in 0..40 {
            let job = Job::Word(
                gw.clone(),
                grant,
                word(n),
                tokio::runtime::Handle::current(),
            );
            assert!(runtime.hand(&gw, job));
            if n % 8 == 0 {
                tokio::time::sleep(Duration::from_millis(20)).await;
            }
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(
            !second.is_finished(),
            "the second waits while the first holds the folder"
        );
        assert_eq!(
            said.lock()
                .unwrap()
                .iter()
                .filter(|l| l.starts_with(HELD))
                .count(),
            1,
            "the refusal is said by name, once: {:?}",
            said.lock().unwrap()
        );
        // The first ends as a stopping gateway does: its writer finishes, then it is let go.
        runtime.settled();
        drop(runtime);
        let second = tokio::time::timeout(Duration::from_secs(5), second)
            .await
            .expect("the second opens once the first has gone")
            .unwrap()
            .unwrap();
        let (items, ..) = contents(&second.frame(&gw, grant).unwrap());
        let ids: BTreeSet<&str> = items
            .arr()
            .unwrap()
            .iter()
            .filter_map(|i| i.get("id").and_then(Json::str))
            .collect();
        for n in 0..40 {
            assert!(
                ids.contains(format!("w{n}").as_str()),
                "word w{n} is kept: {ids:?}"
            );
        }
        assert!(
            ids.contains("retained"),
            "the words kept before are kept: {ids:?}"
        );
        assert!(
            Runtime::open(path.join("inbox"), path.join("profiles")).is_err_and(|e| held(&e)),
            "the second now holds the folder"
        );
        second.settled();
        drop(second);
        std::fs::remove_dir_all(path).unwrap();
    }
    /// #7104: 70 words wait while their proofs go unanswered; the 6 past the bound are let go and recorded: as
    /// overflow in the Soul's kept inbox, on disk, and in the gauge.
    #[tokio::test]
    async fn words_let_go_past_the_waiting_bound_are_recorded_as_lost() {
        let (path, runtime, gw, grant, _token) = fixture("let-go-7104");
        let overflow = |frame: &str| match contents(frame).1.get("overflow") {
            Some(Json::Int(n)) => Some(*n),
            _ => None,
        };
        let before = overflow(&runtime.frame(&gw, grant).unwrap()).unwrap();
        let mut waiting: Vec<Vec<u8>> = (0..70u8).map(|n| vec![n]).collect();
        runtime.let_go(&gw, grant, &mut waiting);
        assert_eq!(waiting.len(), WAITING);
        assert_eq!(waiting[0], vec![6], "the oldest are let go");
        assert_eq!(
            overflow(&runtime.frame(&gw, grant).unwrap()),
            Some(before + 6),
            "the client reads the words let go as lost"
        );
        assert!(
            runtime.gauge().contains("6 let go unproven"),
            "{}",
            runtime.gauge()
        );
        let copy = runtime.settled_copy(&path.join("inbox"), &path.join("restarted"));
        let reopened = Runtime::open(copy, path.join("profiles")).unwrap();
        assert_eq!(
            overflow(&reopened.frame(&gw, grant).unwrap()),
            Some(before + 6),
            "the loss is on disk"
        );
        runtime.let_go(&gw, grant, &mut waiting);
        assert!(
            runtime.gauge().contains("6 let go unproven"),
            "within the bound, nothing more is let go"
        );
    }
    fn contents(frame: &str) -> (Json, Json, Json) {
        let value = json::parse(frame).unwrap();
        let inbox = value.get("inbox").unwrap();
        (
            inbox.get("items").unwrap().clone(),
            inbox.get("losses").unwrap().clone(),
            inbox.get("lossId").unwrap().clone(),
        )
    }
    #[tokio::test]
    async fn second_valid_token_preserves_recipient_replay_and_losses() {
        let (path, runtime, gw, grant, first) = fixture("rotation-regression");
        let before = runtime.frame(&gw, grant).unwrap();
        let second = Token::issue(grant).unwrap();
        gw.tokens.write().unwrap().add(grant, second.hash());
        runtime.register(&gw, grant, second.hash()).unwrap();
        let after = runtime.frame(&gw, grant).unwrap();
        let (items, losses, loss_id) = contents(&before);
        let (later_items, later_losses, later_id) = contents(&after);
        assert_eq!(
            later_items.arr().unwrap().len(),
            1,
            "second device must not discard retained words"
        );
        assert_eq!(
            later_items.arr().unwrap()[0].get("id"),
            items.arr().unwrap()[0].get("id")
        );
        assert_eq!((later_losses, later_id), (losses, loss_id));
        gw.tokens.write().unwrap().revoke(&second.hash());
        assert!(
            runtime.frame(&gw, grant).is_some(),
            "another valid token still authorizes the recipient"
        );
        let copy = runtime.settled_copy(&path.join("inbox"), &path.join("restarted"));
        let reopened = Runtime::open(copy, path.join("profiles")).unwrap();
        assert_eq!(
            contents(&reopened.frame(&gw, grant).unwrap())
                .0
                .arr()
                .unwrap()
                .len(),
            1
        );
        gw.tokens.write().unwrap().revoke(&first.hash());
        assert!(runtime.frame(&gw, grant).is_none());
        runtime.capture(&gw, grant).await;
        assert!(!runtime.store().entries().contains_key(&grant.to_text()));
        gw.closing.send_replace(true);
        tokio::task::yield_now().await;
        runtime.settled();
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test]
    async fn unavailable_profiles_pause_without_deleting_and_retirement_revokes() {
        let (path, runtime, gw, grant, _) = fixture("profile-regression");
        let before = contents(&runtime.frame(&gw, grant).unwrap());
        for invalid in [
            vec![b'x'; 4 * 1024 * 1024 + 1],
            format!("words {} invalid-hex\n", grant.to_text()).into_bytes(),
            vec![0xff],
        ] {
            std::fs::write(&runtime.profiles, invalid).unwrap();
            assert!(runtime.frame(&gw, grant).is_none());
            runtime.ack(&gw, grant, r#"{"inboxAck":{"ids":["retained"]}}"#);
            let capture = runtime.capture(&gw, grant);
            assert!(
                tokio::time::timeout(Duration::from_millis(20), capture)
                    .await
                    .is_err(),
                "unavailable metadata must pause the worker, not revoke registration"
            );
            assert!(runtime.store().entries().contains_key(&grant.to_text()));
            std::fs::write(
                &runtime.profiles,
                format!("words {} 416461\n", grant.to_text()),
            )
            .unwrap();
            let restored = contents(&runtime.frame(&gw, grant).unwrap());
            assert_eq!(restored.0.arr().unwrap().len(), 1);
            assert_eq!(
                (restored.1, restored.2),
                (before.1.clone(), before.2.clone())
            );
        }
        std::fs::remove_file(&runtime.profiles).unwrap();
        assert!(
            runtime.frame(&gw, grant).is_none(),
            "missing export is unavailable, not proof of non-retirement"
        );
        std::fs::write(&runtime.profiles, format!("retired {}\n", grant.to_text())).unwrap();
        assert!(runtime.frame(&gw, grant).is_none());
        runtime.capture(&gw, grant).await;
        assert!(!runtime.store().entries().contains_key(&grant.to_text()));
        runtime.settled();
        std::fs::remove_dir_all(path).unwrap();
    }
    #[tokio::test]
    async fn c1_another_soul_and_a_creator_never_read_or_acknowledge_kept_words() {
        let (path, runtime, gw, grant, _) = fixture("privacy-regression");
        let before = contents(&runtime.frame(&gw, grant).unwrap());
        let other = Grant::Actor(Actor::Soul(Id::new(Scope([5; 16]), 2).unwrap()));
        let creator = Grant::Actor(Actor::Creator(Id::new(Scope([5; 16]), 3).unwrap()));
        let other_token = Token::issue(other).unwrap();
        let creator_token = Token::issue(creator).unwrap();
        gw.tokens.write().unwrap().add(other, other_token.hash());
        gw.tokens
            .write()
            .unwrap()
            .add(creator, creator_token.hash());
        // A creator sign-in never registers retention; the other Soul has its own, empty, inbox.
        runtime
            .register(&gw, creator, creator_token.hash())
            .unwrap();
        assert!(!runtime.store().entries().contains_key(&creator.to_text()));
        assert!(runtime.frame(&gw, creator).is_none());
        let profiles = std::fs::read_to_string(&runtime.profiles).unwrap();
        std::fs::write(
            &runtime.profiles,
            format!("{profiles}words {} 4f616b\n", other.to_text()),
        )
        .unwrap();
        runtime
            .store()
            .register(&other.to_text(), other_token.hash(), now())
            .unwrap();
        runtime
            .store()
            .put(
                &other.to_text(),
                Item {
                    id: "other".into(),
                    kind: Kind::Whisper,
                    speaker: Id::new(Scope([6; 16]), 1).unwrap(),
                    words: Some("words for the other Soul".into()),
                    said_at: now(),
                    invitation: None,
                },
                now(),
            )
            .unwrap();
        let theirs = runtime.frame(&gw, other).unwrap();
        assert!(!theirs.contains("kept words") && theirs.contains("words for the other Soul"));
        let mine = runtime.frame(&gw, grant).unwrap();
        assert!(!mine.contains("words for the other Soul"));
        // An ack is bound to the socket's own grant: another recipient's ids or loss do nothing.
        let forged = format!(
            r#"{{"inboxAck":{{"ids":["retained"],"lossId":{}}}}}"#,
            before.2.to_json()
        );
        for g in [other, creator] {
            runtime.ack(&gw, g, &forged);
        }
        let ids = |items: &Json| -> Vec<Json> {
            let items = items.arr().unwrap();
            items.iter().map(|i| i.get("id").unwrap().clone()).collect()
        };
        let after = contents(&runtime.frame(&gw, grant).unwrap());
        assert_eq!(ids(&after.0), ids(&before.0));
        assert_eq!((after.1, after.2), (before.1, before.2));
        let theirs = contents(&runtime.frame(&gw, other).unwrap());
        assert_eq!(ids(&theirs.0), vec![Json::s("other")]);
        runtime.settled();
        std::fs::remove_dir_all(path).unwrap();
    }
}
