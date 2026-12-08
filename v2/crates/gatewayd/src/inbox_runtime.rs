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
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

enum Profile {
    Available(String),
    Retired,
    Unavailable,
}

/// How many of the latest ownership descents a record must have been read by to stay in [`Read`] (#7045): more than
/// the descents that may run at once ([`Runtime::reads`]'s four), so one under way never loses a record another
/// pruned.
const KEPT_DESCENTS: u64 = 8;

/// The world's public records the ownership descents have read and checked, by hash (#7045). A record is its hash's
/// bytes, so a descent asks the world only for the records it has not read yet: after the first, a small change costs
/// the records on its path, not the whole world. A private record is never kept: the world gives it to each actor. Each record keeps the number of the last descent that read it; one no
/// descent of the last [`KEPT_DESCENTS`] read is dropped: what is held is the world's public records and the recent
/// changes to them, at most [`KEPT_DESCENTS`] descents' own bound (16 MiB each) in the worst case.
#[derive(Default)]
struct Read {
    records: BTreeMap<Vec<u8>, (Arc<[u8]>, u64)>,
    descents: u64,
}

/// How often a capture checks again whose body its Soul has (the recipient it listens for), and how long a shared
/// [`Walk`] answers such a check.
const RECHECK: Duration = Duration::from_secs(2);

/// One walk of the world's public records at a version, shared by every capture (#7045). One event addressed to the
/// twelve members of a group reaches twelve captures at once; each proved its body with a walk of its own, and the
/// world's one sync thread answered twelve walks while the members' own syncs waited. Now the first walks and the
/// rest take its walk: what the world is asked for each event no longer grows with the Souls it reaches.
struct Walk {
    sequence: u64,
    stream: Hash,
    made: tokio::time::Instant,
    /// The public records with links, the only ones that can name a recipient. What the walker could not see (a
    /// closed container's contents) is not here: a Soul not found in the walk is looked for by a walk of its own.
    linked: Vec<Arc<[u8]>>,
}

pub struct Runtime {
    store: Mutex<Store>,
    profiles: PathBuf,
    running: Mutex<BTreeSet<String>>,
    reads: Semaphore,
    read: Mutex<Read>,
    /// The newest shared [`Walk`], and the turn to make the next one: one walk at a time.
    latest: Mutex<Option<Arc<Walk>>>,
    walking: tokio::sync::Mutex<()>,
    changed: watch::Sender<u64>,
    bells: Mutex<Bells>,
    ringing: Mutex<BTreeSet<String>>,
    loopback: AtomicBool,
    grace_ms: AtomicU64,
}
impl Runtime {
    pub fn open(path: PathBuf, profiles: PathBuf) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            bells: Mutex::new(Bells::open(path.join("bells"))?),
            store: Mutex::new(Store::open(path)?),
            profiles,
            running: Mutex::new(BTreeSet::new()),
            reads: Semaphore::new(4),
            read: Mutex::new(Read::default()),
            latest: Mutex::new(None),
            walking: tokio::sync::Mutex::new(()),
            changed: watch::channel(0).0,
            ringing: Mutex::new(BTreeSet::new()),
            loopback: AtomicBool::new(false),
            grace_ms: AtomicU64::new(30_000),
        }))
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
        let mut frame = self.store().frame(&grant.to_text(), now()).ok()?;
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
        let mut metadata_available = false;
        let mut closing = gw.closing.subscribe();
        let mut retry = tokio::time::interval(RECHECK);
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
                self.gap(grant);
            }
            tokio::select! {
                _ = closing.changed() => break,
                _ = retry.tick() => {
                    let name = self.profile(grant);
                    let fresh = match name { Profile::Available(name) => self.resolve(gw,grant,&name,0).await, _ => None };
                    match fresh {
                        Some((r,stream)) => {
                            if recipient.as_ref().is_none_or(|old| old.body != r.body || old.name != r.name) || subscription.is_none() || subscribed_stream != Some(stream) {
                                if let Some((n,_)) = subscription.take() { gw.views.end(n); self.gap(grant); }
                                subscription = Some(gw.views.subscribe_inbox(r.request(), &crate::views::audiences(grant)));
                                recipient = Some(r);
                                subscribed_stream = Some(stream);
                            }
                        },
                        None => {
                            if let Some((n,_)) = subscription.take() { gw.views.end(n); }
                            recipient = None; self.gap(grant);
                        }
                    }
                }
                frame = async { match &mut subscription { Some((_,rx)) => rx.recv().await, None => std::future::pending().await } } => {
                    // #7045: every item already queued is taken with it, and ownership is proven once for them all,
                    // at the newest one's sequence: a descent for each kept the queue waiting while it filled.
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
                        let dummy = Hash::of(Purpose::Header,b"candidate");
                        let mut candidates = Vec::new();
                        for frame in &frames {
                            let Some(item) = source_item(frame) else { self.gap(grant); continue };
                            if r.extract(&dummy,&item).is_some() { candidates.push(item); }
                        }
                        // One that names no sequence can never be proven: it alone is a gap, as before.
                        candidates.retain(|i| { let named = source_sequence(i).is_some(); if !named { self.gap(grant); } named });
                        let newest = candidates.iter().filter_map(|i| source_sequence(i)).max();
                        if let Some(sequence) = newest {
                            let fresh = self.resolve(gw,grant,&r.name,sequence).await;
                            if self.valid(gw,grant) {
                                if let Some((checked,stream)) = fresh && checked.body == r.body && subscribed_stream == Some(stream) {
                                    let kept: Vec<_> = candidates.iter().filter_map(|item| checked.extract(&stream,item)).collect();
                                    // #7045: the store syncs each write to disk. It waits on a thread kept for blocking
                                    // work, never on one of the gateway's own: a slow disk held every socket's answers.
                                    let n = kept.len();
                                    let (runtime, g) = (self.clone(), grant.to_text());
                                    let stored = tokio::task::spawn_blocking(move || {
                                        kept.into_iter().map(|item| runtime.store().put(&g,item,now()).is_ok()).collect::<Vec<_>>()
                                    }).await.unwrap_or_else(|_| vec![false; n]);
                                    for ok in stored {
                                        if ok { self.ring(gw,grant); } else { self.gap(grant); }
                                        self.notify();
                                    }
                                } else { self.gap(grant); }
                            }
                        }
                    }
                    if ended { subscription = None; recipient = None; self.gap(grant); }
                }
            }
        }
        if let Some((n, _)) = subscription {
            gw.views.end(n);
        }
    }
    /// Bounded metadata descent under this grant. No public speech stream is read. Ownership must be proven at
    /// least as recently as the candidate event before it can be retained; a stale seal fails closed.
    pub(super) async fn resolve(
        &self,
        gw: &Gateway,
        grant: Grant,
        name: &str,
        minimum: u64,
    ) -> Option<(Recipient, Hash)> {
        tokio::time::timeout(
            Duration::from_secs(5),
            self.resolve_inner(gw, grant, name, minimum),
        )
        .await
        .ok()?
    }
    async fn resolve_inner(
        &self,
        gw: &Gateway,
        grant: Grant,
        name: &str,
        minimum: u64,
    ) -> Option<(Recipient, Hash)> {
        let walk = self.walk(gw, grant, minimum).await?;
        let mut found = None;
        for record in &walk.linked {
            if let Some(r) = Recipient::from_record(grant, name, record) {
                if found.is_some() {
                    return None;
                }
                found = Some(r);
            }
        }
        match found {
            Some(r) => Some((r, walk.stream)),
            None => self.descend(gw, grant, name, minimum).await,
        }
    }
    /// The newest shared [`Walk`] if it is recent enough for this proof (at least `minimum`'s version; a recheck,
    /// `minimum` 0, takes one made within [`RECHECK`], or the newest while another walk is under way, which may be
    /// waiting for a version still to come), else a new one, walked as `grant`. One walk at a time: those asking
    /// meanwhile wait for it and take it.
    async fn walk(&self, gw: &Gateway, grant: Grant, minimum: u64) -> Option<Arc<Walk>> {
        let newest = || {
            self.latest
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .clone()
        };
        let fresh = |w: &Walk| {
            if minimum == 0 {
                w.made.elapsed() < RECHECK
            } else {
                w.sequence >= minimum
            }
        };
        let _turn = match self.walking.try_lock() {
            Ok(turn) => turn,
            Err(_) if minimum == 0 && newest().is_some() => return newest(),
            Err(_) => self.walking.lock().await,
        };
        if let Some(w) = newest()
            && fresh(&w)
        {
            return Some(w);
        }
        let descent = self.descent();
        let (cursor, stream, hashes) = self.root(gw, grant, minimum).await?;
        let mut walk = Walk {
            sequence: cursor,
            stream,
            made: tokio::time::Instant::now(),
            linked: Vec::new(),
        };
        let mut queue: VecDeque<_> = hashes.into_iter().collect();
        let mut seen = BTreeSet::new();
        let mut bytes = 0usize;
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
            for record in self.records(gw, grant, descent, &batch).await? {
                bytes += record.len();
                if record.is_empty() {
                    continue;
                }
                let v = decode(&record).ok()?.value;
                let m = map(&v)?;
                if !public(m) {
                    continue;
                }
                if m.get(&9)
                    .and_then(array)
                    .is_some_and(|links| !links.is_empty())
                {
                    walk.linked.push(record.clone());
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
        let walk = Arc::new(walk);
        *self.latest.lock().unwrap_or_else(|e| e.into_inner()) = Some(walk.clone());
        Some(walk)
    }
    /// The world's version (at least `minimum`), its stream and its root hashes, asked as `grant`.
    async fn root(
        &self,
        gw: &Gateway,
        grant: Grant,
        minimum: u64,
    ) -> Option<(u64, Hash, Vec<Vec<u8>>)> {
        let (cursor, hashes) = loop {
            let raw = gw
                .link
                .passive(grant, BTreeMap::from([(wire::IDS, Value::Array(vec![]))]))
                .await?;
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
        Some((
            cursor.sequence,
            stream,
            hashes.into_iter().flatten().collect(),
        ))
    }
    /// A walk of `grant`'s own, through the records only it may read too: for a Soul the shared [`Walk`] did not find.
    async fn descend(
        &self,
        gw: &Gateway,
        grant: Grant,
        name: &str,
        minimum: u64,
    ) -> Option<(Recipient, Hash)> {
        let _permit = self.reads.acquire().await.ok()?;
        let descent = self.descent();
        let (_, stream, hashes) = self.root(gw, grant, minimum).await?;
        let mut queue: VecDeque<_> = hashes.into_iter().collect();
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
            let records = self.records(gw, grant, descent, &batch).await?;
            for record in records {
                bytes += record.len();
                if record.is_empty() {
                    continue;
                }
                let v = decode(&record).ok()?.value;
                let m = map(&v)?;
                // Only public body ownership can establish an inbox recipient.
                if public(m)
                    && let Some(r) = Recipient::from_record(grant, name, &record)
                {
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
        found.map(|r| (r, stream))
    }
    /// A new descent's number; the records no descent of the last [`KEPT_DESCENTS`] read are dropped.
    fn descent(&self) -> u64 {
        let mut read = self.read.lock().unwrap_or_else(|e| e.into_inner());
        read.descents += 1;
        let n = read.descents;
        read.records
            .retain(|_, (_, used)| *used + KEPT_DESCENTS > n);
        n
    }
    /// The records of `batch` in its order, empty for one the world does not hold (#7045): those read before from
    /// [`Read`], the rest asked of the world in one request, each checked against its hash before it is kept.
    async fn records(
        &self,
        gw: &Gateway,
        grant: Grant,
        descent: u64,
        batch: &[Vec<u8>],
    ) -> Option<Vec<Arc<[u8]>>> {
        let mut out: Vec<Option<Arc<[u8]>>> = {
            let mut read = self.read.lock().unwrap_or_else(|e| e.into_inner());
            batch
                .iter()
                .map(|h| {
                    read.records.get_mut(h).map(|(record, used)| {
                        *used = (*used).max(descent);
                        record.clone()
                    })
                })
                .collect()
        };
        let missing: Vec<Value> = batch
            .iter()
            .zip(&out)
            .filter(|(_, r)| r.is_none())
            .map(|(h, _)| Value::Bytes(h.clone()))
            .collect();
        if !missing.is_empty() {
            let asked = missing.len();
            let raw = gw
                .link
                .passive(
                    grant,
                    BTreeMap::from([(wire::RECORDS, Value::Array(missing))]),
                )
                .await?;
            let v = decode(&raw).ok()?.value;
            let fetched = replica::sync::read_records(map(&v)?).ok()?;
            if fetched.len() != asked {
                return None;
            }
            let mut fetched = fetched.into_iter();
            let mut read = self.read.lock().unwrap_or_else(|e| e.into_inner());
            for (hash, slot) in batch.iter().zip(out.iter_mut()) {
                if slot.is_some() {
                    continue;
                }
                let record: Arc<[u8]> = fetched.next()?.into();
                // A private record is the world's to give each actor, so it is asked for every time.
                if !record.is_empty() && checked(hash, &record)? {
                    read.records.insert(hash.clone(), (record.clone(), descent));
                }
                *slot = Some(record);
            }
        }
        out.into_iter().collect()
    }
}
/// Whether a record is public: only public body ownership can establish an inbox recipient.
fn public(m: &BTreeMap<u64, Value>) -> bool {
    matches!(m.get(&5), Some(Value::Map(a)) if a.get(&1) == Some(&Value::Uint(1)))
}
/// Whether `record` is public, if it is the record `hash` names (read for its audience as the world hashed it).
fn checked(hash: &[u8], record: &[u8]) -> Option<bool> {
    let v = decode(record).ok()?.value;
    let public = public(map(&v)?);
    let purpose = if public {
        Purpose::StatePublic
    } else {
        Purpose::StatePrivate
    };
    (Hash::of(purpose, record).to_bytes() == *hash).then_some(public)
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
        let reopened = Runtime::open(path.join("inbox"), path.join("profiles")).unwrap();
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
        std::fs::remove_dir_all(path).unwrap();
    }
}
