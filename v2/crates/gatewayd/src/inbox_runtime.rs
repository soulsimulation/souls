//! Authenticated capture has no hub session, presence update, intent, or wake request.
use super::{Recipient, array, map, store::Store};
use crate::{Gateway, token::Grant};
use replica::effects::Actor;
use replica::encode::{Value, decode, encode, from_hex};
use replica::ids::{Hash, Purpose};
use replica::rules::json::{self, Value as Json};
use replica::sync::wire;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{Semaphore, watch};

pub struct Runtime {
    store: Mutex<Store>,
    profiles: PathBuf,
    running: Mutex<BTreeSet<String>>,
    reads: Semaphore,
    changed: watch::Sender<u64>,
}
impl Runtime {
    pub fn open(path: PathBuf, profiles: PathBuf) -> io::Result<Arc<Self>> {
        Ok(Arc::new(Self {
            store: Mutex::new(Store::open(path)?),
            profiles,
            running: Mutex::new(BTreeSet::new()),
            reads: Semaphore::new(4),
            changed: watch::channel(0).0,
        }))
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
    fn valid(&self, gw: &Gateway, grant: Grant) -> bool {
        let state = self.store();
        let Some(e) = state.entries.get(&grant.to_text()) else {
            return false;
        };
        e.until > now()
            && self.profile(grant).is_some()
            && gw
                .tokens
                .read()
                .unwrap_or_else(|e| e.into_inner())
                .stored()
                .any(|(g, h)| g == grant && *h == e.hash)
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
            let hash = self.store().entries.get(&grant.to_text()).map(|e| e.hash);
            if let Some(hash) = hash {
                let _ = self.store().register(&grant.to_text(), hash, now());
            }
        }
    }
    pub fn restore(self: &Arc<Self>, gw: &Arc<Gateway>) {
        let grants: Vec<_> = self
            .store()
            .entries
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
        self.store()
            .frame(&grant.to_text(), now())
            .ok()
            .map(|v| v.to_json())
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
    fn profile(&self, grant: Grant) -> Option<String> {
        // The directory already atomically exports owner-controlled names and retirements beside the tokens file.
        // A missing profile permits private addressed speech, but never guesses a name from a client Follow.
        use std::io::Read;
        let f = match std::fs::File::open(&self.profiles) {
            Ok(f) => f,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Some(String::new()),
            Err(_) => return None,
        };
        if f.metadata().ok()?.len() > 4 * 1024 * 1024 {
            return None;
        }
        let mut raw = String::new();
        f.take(4 * 1024 * 1024).read_to_string(&mut raw).ok()?;
        let mut name = String::new();
        for line in raw.lines() {
            let words: Vec<_> = line.split_whitespace().collect();
            if words.get(1).copied() != Some(grant.to_text().as_str()) {
                continue;
            }
            if words.first() == Some(&"retired") {
                return None;
            }
            if words.first() == Some(&"words")
                && let Some(hex) = words.get(2)
                && *hex != "-"
            {
                name = String::from_utf8(from_hex(hex).ok()?).ok()?;
                if name.len() > 256 {
                    return None;
                }
            }
        }
        Some(name)
    }
    fn gap(&self, grant: Grant) {
        let changed = self.store().gap(&grant.to_text()).unwrap_or(false);
        if changed {
            self.notify();
        }
    }
    async fn capture(&self, gw: &Gateway, grant: Grant) {
        let mut subscription: Option<(u64, tokio::sync::mpsc::Receiver<Vec<u8>>)> = None;
        let mut recipient: Option<Recipient> = None;
        let mut subscribed_stream = None;
        let mut closing = gw.closing.subscribe();
        let mut retry = tokio::time::interval(Duration::from_secs(2));
        loop {
            if gw.connected(grant) == Some(true) {
                let renewal = self
                    .store()
                    .entries
                    .get(&grant.to_text())
                    .filter(|e| e.until.saturating_sub(now()) < super::store::TTL / 2)
                    .map(|e| e.hash);
                if let Some(hash) = renewal {
                    let _ = self.store().register(&grant.to_text(), hash, now());
                }
            }
            if !self.valid(gw, grant) {
                if let Some((n, _)) = subscription.take() {
                    gw.views.end(n);
                }
                let _ = self.store().remove(&grant.to_text());
                break;
            }
            tokio::select! {
                _ = closing.changed() => break,
                _ = retry.tick() => {
                    let name = self.profile(grant);
                    let fresh = match name { Some(name) => self.resolve(gw,grant,&name,0).await, None => None };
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
                    let Some(frame) = frame else { subscription = None; recipient = None; self.gap(grant); continue };
                    let Some(r) = &recipient else { continue };
                    let Some(item) = source_item(&frame) else { self.gap(grant); continue };
                    // First discard everything except addressed candidates; ordinary scene detail is never stored.
                    let dummy = Hash::of(Purpose::Header,b"candidate");
                    let Some(_) = r.extract(&dummy,&item) else { continue };
                    let sequence = source_sequence(&item).unwrap_or(u64::MAX);
                    let fresh = self.resolve(gw,grant,&r.name,sequence).await;
                    if !self.valid(gw,grant) { continue; }
                    if let Some((checked,stream)) = fresh && checked.body == r.body && subscribed_stream == Some(stream) {
                        if let Some(item) = checked.extract(&stream,&item) {
                            let stored = self.store().put(&grant.to_text(),item,now());
                            if stored.is_err() { self.gap(grant); }
                            self.notify();
                        }
                    } else { self.gap(grant); }
                }
            }
        }
        if let Some((n, _)) = subscription {
            gw.views.end(n);
        }
    }
    /// Bounded metadata descent under this grant. No public speech stream is read. Ownership must be proven at
    /// least as recently as the candidate event before it can be retained; a stale seal fails closed.
    async fn resolve(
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
        let _permit = self.reads.acquire().await.ok()?;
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
            let raw = gw
                .link
                .passive(
                    grant,
                    BTreeMap::from([(
                        wire::RECORDS,
                        Value::Array(batch.iter().cloned().map(Value::Bytes).collect()),
                    )]),
                )
                .await?;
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
        found.map(|r| (r, stream))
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
