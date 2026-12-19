//! What a closed container holds stays with its audience (hide-and-seek parity, #3915; SA-F8 section 9, E22's rule
//! for a sync). A kind whose entry declares `closed` (`{"audience": rule, "fields": [...]}`) keeps its children
//! out of every other Soul's copy: the sync thread answers a record under one with empty bytes, as for a node not
//! granted, so the asker's copy never holds its id, kind, name or place.
//!
//! - **Who sees in.** The rule's audience, resolved at the container now: `owner` the Souls at the far end of its
//!   `souls:owns` links, `{linked, link: L}` those of its `<namespace>:L` links (a body end counted as its Soul by
//!   `souls:body-of`), `creator` the world's creator. Also the Soul that put the thing in (the hider), and the world's
//!   creator always. A thing deeper inside (a ring in a bag in the stump) goes with the child of the container that
//!   holds it.
//! - **A body hidden inside** (#7375): a body in a place of a closed thing (a standing slot inside its bounds, entered
//!   by the kind's own form) is its child, so it is kept from everyone else as a thing is. Its own Soul always sees
//!   it and what it holds, and is sent its entries: the hand-off into the place is the world's entry, not the Soul's.
//! - **Who put it in** is read from the log as the sync copy applies it: a Soul's entry that moves a node so that it
//!   lands in a closed container. Only this process's run is known: after a restart the hider sees it again once it
//!   takes it out, and until then it is withheld from the hider too (closed, never open, on a doubt).
//! - **The rule never reads a kind's words or a clock,** only the entries' `closed` sections, the tree and the log.
//!
//! The public stream on disk (V1, #3948) asks as nobody: what is in a closed container is out of its state
//! ([`Closed::hidden`], [`Closed::hides`]) and its entries ([`Inside`]) until it is taken out (`view_out`).

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use replica::effects::{Actor, Body, Change, Part, TransferRec, read_id};
use replica::encode::{Value, decode, encode};
use replica::ids::{Hash, Id, Purpose};
use replica::rules::json::Value as Json;
use replica::tree::Tree;
use replica::world_model::plain;

/// The `souls:body-of` link that names a body's Soul.
const BODY_OF: &str = "souls:body-of";
/// The one owner relation (T8 rule 2).
const OWNS: &str = "souls:owns";

/// Who sees into a closed container besides the hider and the creator.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Rule {
    /// Nobody else (the world's creator).
    Creator,
    /// The Souls at the far end of `souls:owns` at the container.
    Owner,
    /// The Souls at the far end of this link type at the container.
    Linked(String),
}

/// The closed kinds of a world's entries, by plain kind (`namespace:name`).
#[derive(Clone, Debug, Default)]
pub struct Closed {
    kinds: BTreeMap<String, Rule>,
}

impl Closed {
    /// The closed sections of `entries` (`(kind, entry)`); an entry with none, or an audience rule outside the
    /// closed list, adds nothing.
    pub fn of(entries: &[(String, Json)]) -> Closed {
        let mut kinds = BTreeMap::new();
        for (kind, entry) in entries {
            let Some(a) = entry.get("closed").and_then(|c| c.get("audience")) else {
                continue;
            };
            let rule = match a.get("rule").and_then(Json::str) {
                Some("creator") => Rule::Creator,
                Some("owner") => Rule::Owner,
                Some("linked") => match a.get("link").and_then(Json::str) {
                    Some(l) => {
                        let ns = kind.split(':').next().unwrap_or(kind);
                        Rule::Linked(format!("{ns}:{l}"))
                    }
                    None => continue,
                },
                // `everyone` keeps nothing apart.
                _ => continue,
            };
            kinds.insert(kind.clone(), rule);
        }
        Closed { kinds }
    }

    pub fn is_empty(&self) -> bool {
        self.kinds.is_empty()
    }

    /// The closed kinds by plain name, for the public event index (`replica::history::events`, #8801).
    pub fn names(&self) -> replica::history::events::ClosedKinds {
        std::sync::Arc::new(self.kinds.keys().cloned().collect())
    }

    /// Whether `entry`'s kind is a closed container, as [`Closed::of`] reads it: what is in it is kept from the public.
    pub fn closes(entry: &Json) -> bool {
        !Closed::of(&[(String::from("k:k"), entry.clone())]).is_empty()
    }

    fn rule(&self, tree: &Tree, id: Id) -> Option<&Rule> {
        let n = tree.node(tree.handle(id)?)?;
        self.kinds.get(plain(n.kind().as_str()))
    }

    /// The closed container `id` is in, and the child of it that holds `id` (`id` itself when directly in it).
    fn container_of(&self, tree: &Tree, id: Id) -> Option<(Id, Id)> {
        let mut child = id;
        let mut at = tree.node(tree.handle(id)?)?.parent();
        while let Some(p) = at {
            if self.rule(tree, p).is_some() {
                return Some((p, child));
            }
            child = p;
            at = tree.node(tree.handle(p)?)?.parent();
        }
        None
    }

    /// Whether `id` is in a closed container: what [`Withhold::withheld`] answers an asker who is nobody, the public.
    pub fn hides(&self, tree: &Tree, id: Id) -> bool {
        !self.kinds.is_empty() && self.container_of(tree, id).is_some()
    }

    /// Whether the places of `thing` are inside a closed container, itself one or in one at any depth, whose rule's
    /// audience leaves out `soul` (#8745). The hider and the world's creator, whom only the sync thread knows
    /// ([`Withhold`]), are left out too: closed, never open, on a doubt.
    pub(crate) fn keeps_places_from(&self, tree: &Tree, thing: Id, soul: Id) -> bool {
        if self.kinds.is_empty() {
            return false;
        }
        let up = |id: &Id| tree.node(tree.handle(*id)?)?.parent();
        std::iter::successors(Some(thing), up).any(|id| {
            self.rule(tree, id)
                .is_some_and(|r| !Closed::in_audience(tree, id, r, soul))
        })
    }

    /// Whether `id` is in a closed container whose rule's audience leaves out the Soul of body `body` (#8812): for that
    /// body, a thing that is not there. Every closed container above it counts, whichever it is directly in; the one who
    /// put it there is left out as in [`Closed::keeps_places_from`].
    pub(crate) fn hides_from(&self, tree: &Tree, id: Id, body: Id) -> bool {
        self.hides(tree, id)
            && tree
                .handle(id)
                .and_then(|h| tree.node(h)?.parent())
                .is_none_or(|up| self.keeps_places_from(tree, up, soul_of(tree, body)))
    }

    /// Every node of `tree` in a closed container, at any depth: those [`Closed::hides`].
    pub fn hidden(&self, tree: &Tree) -> BTreeSet<Id> {
        let mut out = BTreeSet::new();
        if self.kinds.is_empty() {
            return out;
        }
        let mut todo = vec![(tree.root(), false)];
        while let Some((h, under)) = todo.pop() {
            let Some(n) = tree.node(h) else { continue };
            if under {
                out.insert(n.id());
            }
            let container = self.kinds.contains_key(plain(n.kind().as_str()));
            for &c in tree.children(h).unwrap_or_default() {
                todo.push((c, under || container));
            }
        }
        out
    }

    /// Whether `soul` is in the container's rule's audience now.
    fn in_audience(tree: &Tree, container: Id, rule: &Rule, soul: Id) -> bool {
        let ty = match rule {
            Rule::Creator => return false,
            Rule::Owner => OWNS,
            Rule::Linked(l) => l.as_str(),
        };
        tree.links_at(container)
            .iter()
            .filter(|e| plain(tree.ty(e).as_str()) == ty)
            .any(|e| soul_of(tree, e.other) == soul)
    }
}

/// A body's Soul by its `souls:body-of` link; any other id (a Soul, which is no node of the tree) is its own.
fn soul_of(tree: &Tree, id: Id) -> Id {
    if tree.handle(id).is_none() {
        return id;
    }
    tree.links_at(id)
        .iter()
        .find(|e| plain(tree.ty(e).as_str()) == BODY_OF)
        .map_or(id, |e| e.other)
}

/// The most records of askers' past redactions kept, oldest let go first: for a descent that spans versions. A Soul's
/// current redaction keeps its own records, which nothing lets go while it is current.
pub(crate) const MADE_MOST: usize = 4096;

/// One asker's view of the sealed tree with the closed contents it may not see left out: each container that holds
/// some has a record without their hashes, and so has each ancestor up to its top, each with its own hash, so the
/// asker's copy checks every record against the hash that named it and never holds a withheld child's hash.
#[derive(Default)]
pub(crate) struct Redaction {
    /// Each rewritten node's hash for this asker.
    hashes: BTreeMap<Id, Hash>,
    /// The real hashes of the rewritten records: never served to this asker.
    replaced: BTreeSet<Vec<u8>>,
    /// The rewritten records by their hash.
    records: BTreeMap<Vec<u8>, Vec<u8>>,
}

/// The sync thread's side: the closed kinds, who put each thing in, and the records rewritten for askers.
#[derive(Default)]
pub(crate) struct Withhold {
    closed: Closed,
    /// A thing directly in a closed container, and the Soul whose entry put it there.
    put_by: BTreeMap<Id, Id>,
    /// The closed containers of the tree at a version.
    containers: Option<(u64, Vec<Id>)>,
    /// Each Soul's redaction at a version.
    redactions: BTreeMap<Id, (u64, Redaction)>,
    /// Rewritten records by their hash, as made for any asker (a record with less in it shows no one more), and the
    /// order they were made in.
    made: BTreeMap<Vec<u8>, Vec<u8>>,
    made_order: VecDeque<Vec<u8>>,
}

impl Withhold {
    pub(crate) fn new(closed: Closed) -> Withhold {
        Withhold {
            closed,
            ..Withhold::default()
        }
    }

    /// After `part` applied to `tree`: each node a Soul's entry moved into a closed container is that Soul's.
    pub(crate) fn applied(&mut self, tree: &Tree, part: &Part) {
        if self.closed.is_empty() {
            return;
        }
        for e in &part.effects {
            let Actor::Soul(soul) = e.envelope.actor else {
                continue;
            };
            let moved: Vec<Id> = match &e.body {
                Body::Transfer(TransferRec::Leave { node, .. }) => vec![*node],
                Body::Changes(cs) => cs
                    .iter()
                    .filter_map(|c| match &c.change {
                        Change::Reparent { node, .. } | Change::Create { node, .. } => Some(*node),
                        _ => None,
                    })
                    .collect(),
                _ => continue,
            };
            for node in moved {
                if let Some((_, child)) = self.closed.container_of(tree, node) {
                    self.put_by.insert(child, soul);
                }
            }
        }
        // A thing no longer in a closed container is forgotten.
        let closed = &self.closed;
        self.put_by
            .retain(|n, _| closed.container_of(tree, *n).is_some_and(|(_, c)| c == *n));
    }

    /// Whether `asker` (the gateway's actor key) may not see node `id`.
    pub(crate) fn withheld(&self, tree: &Tree, asker: Option<Actor>, id: Id) -> bool {
        let Some((container, child)) = self.closed.container_of(tree, id) else {
            return false;
        };
        let soul = match asker {
            Some(Actor::Creator(_) | Actor::World) => return false,
            Some(Actor::Soul(s)) => s,
            None => return true,
        };
        // The hider, and a body in the container's own place (a Soul hiding inside it, #7375) with what it holds: never
        // withheld from that body's own Soul, whoever's entry handed it in.
        if self.put_by.get(&child) == Some(&soul) || soul_of(tree, child) == soul {
            return false;
        }
        let Some(rule) = self.closed.rule(tree, container) else {
            return true;
        };
        !Closed::in_audience(tree, container, rule, soul)
    }

    /// Whether the record's node (its field 1) is withheld from `asker`: closed, never open, on a doubt, so a record
    /// that does not read, or one of a node no longer in the tree (a past place), is withheld too.
    pub(crate) fn withholds_record(
        &self,
        tree: &Tree,
        asker: Option<Actor>,
        record: &[u8],
    ) -> bool {
        if self.closed.is_empty() {
            return false;
        }
        let (id, chunk) = match decode(record).map(|d| d.value) {
            Ok(Value::Map(m)) => (
                m.get(&1).and_then(|v| read_id(v).ok()),
                !m.contains_key(&1) && m.contains_key(&10),
            ),
            _ => (None, false),
        };
        match id {
            // A chunk of a node's children (#6675, `tree::CHUNK`) holds only their hashes: each child is withheld or
            // not when it is asked for, and a closed container's chunks are rewritten for an asker it withholds from
            // (`rewritten`), the real ones never served to it.
            None => !chunk,
            Some(id) if tree.handle(id).is_none() => true,
            Some(id) => self.withheld(tree, asker, id),
        }
    }

    /// The closed containers of `tree` at `version`, found once a version.
    fn containers(&mut self, tree: &Tree, version: u64) -> Vec<Id> {
        if let Some((v, c)) = &self.containers
            && *v == version
        {
            return c.clone();
        }
        let mut out = Vec::new();
        let mut todo = vec![tree.root()];
        while let Some(h) = todo.pop() {
            todo.extend(tree.children(h).unwrap_or_default());
            if let Some(n) = tree.node(h)
                && self.closed.kinds.contains_key(plain(n.kind().as_str()))
            {
                out.push(n.id());
            }
        }
        self.containers = Some((version, out.clone()));
        out
    }

    /// Makes `asker`'s redaction of `tree` at `version` once a version, reading records from `records`.
    pub(crate) fn prepare(
        &mut self,
        tree: &Tree,
        version: u64,
        asker: Option<Actor>,
        records: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
    ) {
        if self.closed.is_empty() {
            return;
        }
        let Some(Actor::Soul(soul)) = asker else {
            return;
        };
        if self
            .redactions
            .get(&soul)
            .is_none_or(|(v, _)| *v != version)
        {
            let r = self.redact(tree, version, asker, records);
            if let Some((_, old)) = self.redactions.insert(soul, (version, r)) {
                self.keep_past(old.records);
            }
        }
    }

    /// `asker`'s redaction as last made ([`Withhold::prepare`]).
    pub(crate) fn redaction(&self, asker: Option<Actor>) -> Option<&Redaction> {
        let Some(Actor::Soul(soul)) = asker else {
            return None;
        };
        self.redactions.get(&soul).map(|(_, r)| r)
    }

    fn redact(
        &mut self,
        tree: &Tree,
        version: u64,
        asker: Option<Actor>,
        records: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
    ) -> Redaction {
        let mut out = Redaction::default();
        // The hashes to leave out, and the nodes whose records change: each container holding some, and its
        // ancestors that share its audience (whose hashes cover it), by depth.
        let mut gone: BTreeSet<Vec<u8>> = BTreeSet::new();
        let mut changed: BTreeMap<Id, u32> = BTreeMap::new();
        for c in self.containers(tree, version) {
            let Some(ch) = tree.handle(c) else { continue };
            let Some(cn) = tree.node(ch) else { continue };
            let mut any = false;
            for &k in tree.children(ch).unwrap_or_default() {
                let Some(kn) = tree.node(k) else { continue };
                if kn.audience() == cn.audience() && self.withheld(tree, asker, kn.id()) {
                    if let Some(h) = kn.sealed() {
                        gone.insert(h.to_bytes());
                    }
                    any = true;
                }
            }
            if !any {
                continue;
            }
            let mut at = Some(cn);
            while let Some(n) = at {
                changed.insert(n.id(), n.depth());
                at = n
                    .parent()
                    .and_then(|p| tree.node(tree.handle(p)?))
                    .filter(|p| p.audience() == n.audience());
            }
        }
        let mut order: Vec<(u32, Id)> = changed.into_iter().map(|(id, d)| (d, id)).collect();
        order.sort_by(|a, b| b.cmp(a));
        let mut new_of: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
        for (_, id) in order {
            let Some(old) = tree
                .handle(id)
                .and_then(|h| tree.node(h))
                .and_then(|n| n.sealed())
            else {
                continue;
            };
            let old = old.to_bytes();
            let Some(Ok(Value::Map(mut m))) = records(&old).map(|b| decode(&b).map(|d| d.value))
            else {
                continue;
            };
            if let Some(Value::Array(kids)) = m.get(&10) {
                let kids = rewritten(kids, &gone, &new_of, records, &mut out);
                m.insert(10, Value::Array(kids));
            }
            let public =
                matches!(m.get(&5), Some(Value::Map(a)) if a.get(&1) == Some(&Value::Uint(1)));
            let Ok(bytes) = encode(&Value::Map(m)) else {
                continue;
            };
            let purpose = if public {
                Purpose::StatePublic
            } else {
                Purpose::StatePrivate
            };
            let h = Hash::of(purpose, &bytes);
            let hb = h.to_bytes();
            out.records.insert(hb.clone(), bytes);
            new_of.insert(old.clone(), hb);
            out.replaced.insert(old);
            out.hashes.insert(id, h);
        }
        out
    }

    /// Keeps a past redaction's records, at most [`MADE_MOST`], oldest let go first.
    fn keep_past(&mut self, records: BTreeMap<Vec<u8>, Vec<u8>>) {
        for (h, b) in records {
            if self.made.insert(h.clone(), b).is_none() {
                self.made_order.push_back(h);
            }
        }
        while self.made_order.len() > MADE_MOST {
            if let Some(k) = self.made_order.pop_front() {
                self.made.remove(&k);
            }
        }
    }

    /// A record made for `asker`, by its hash: from its current redaction, which is never let go while current, else
    /// from the past ones kept.
    pub(crate) fn made(&self, asker: Option<Actor>, hash: &[u8]) -> Option<&Vec<u8>> {
        self.redaction(asker)
            .and_then(|r| r.records.get(hash))
            .or_else(|| self.made.get(hash))
    }

    /// Fills the store of past records with `n` records no asker needs (tests).
    #[cfg(test)]
    pub(crate) fn fill_past(&mut self, n: usize) {
        let filler = (0..n)
            .map(|i| (format!("filler {i}").into_bytes(), vec![0u8]))
            .collect();
        self.keep_past(filler);
    }
}

/// A record's child list (field 10) for a redaction: each withheld hash left out, each rewritten one named by its new
/// hash. A list of chunks (#6675: `{5: audience, 10: [hash, ...]}`, no id) has each chunk that holds either rewritten
/// the same way, its new record kept with the redaction's. A list is all chunks or none: its first record tells which.
fn rewritten(
    list: &[Value],
    gone: &BTreeSet<Vec<u8>>,
    new_of: &BTreeMap<Vec<u8>, Vec<u8>>,
    records: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
    out: &mut Redaction,
) -> Vec<Value> {
    let chunks = match list.first() {
        Some(Value::Bytes(b)) if !gone.contains(b) && !new_of.contains_key(b) => {
            chunk_of(records, b).is_some()
        }
        _ => false,
    };
    if !chunks {
        return list
            .iter()
            .filter_map(|k| match k {
                Value::Bytes(b) if gone.contains(b) => None,
                Value::Bytes(b) => Some(Value::Bytes(new_of.get(b).unwrap_or(b).clone())),
                other => Some(other.clone()),
            })
            .collect();
    }
    let mut kept = Vec::with_capacity(list.len());
    for k in list {
        let chunk = match k {
            Value::Bytes(b) => chunk_of(records, b).map(|m| (b, m)),
            _ => None,
        };
        let Some((b, mut m)) = chunk else {
            kept.push(k.clone());
            continue;
        };
        let Some(Value::Array(inner)) = m.get(&10) else {
            kept.push(k.clone());
            continue;
        };
        let inner_new = rewritten(inner, gone, new_of, records, out);
        if &inner_new == inner {
            kept.push(k.clone());
            continue;
        }
        m.insert(10, Value::Array(inner_new));
        let public = matches!(m.get(&5), Some(Value::Map(a)) if a.get(&1) == Some(&Value::Uint(1)));
        let Ok(bytes) = encode(&Value::Map(m)) else {
            kept.push(k.clone());
            continue;
        };
        let purpose = if public {
            Purpose::StatePublic
        } else {
            Purpose::StatePrivate
        };
        let hb = Hash::of(purpose, &bytes).to_bytes();
        out.records.insert(hb.clone(), bytes);
        out.replaced.insert(b.clone());
        kept.push(Value::Bytes(hb));
    }
    kept
}

/// The chunk record (no id) `hash` names, decoded; none for a node's record or one not held.
fn chunk_of(
    records: &mut dyn FnMut(&[u8]) -> Option<Vec<u8>>,
    hash: &[u8],
) -> Option<BTreeMap<u64, Value>> {
    match decode(&records(hash)?).ok()?.value {
        Value::Map(m) if !m.contains_key(&1) => Some(m),
        _ => None,
    }
}

impl Redaction {
    /// The node's hash for this asker, where its record was rewritten.
    pub(crate) fn hash(&self, id: Id) -> Option<Hash> {
        self.hashes.get(&id).copied()
    }

    /// Whether `hash` is the real hash of a record rewritten for this asker.
    pub(crate) fn replaced(&self, hash: &[u8]) -> bool {
        self.replaced.contains(hash)
    }
}

/// The actor a gateway's key names (`gatewayd::token::actor_key`): `{1: 1, 2: soul}`, `{1: 2, 2: creator}` or
/// `{1: 3}`.
pub(crate) fn actor_of_key(key: &Value) -> Option<Actor> {
    let Value::Bytes(b) = key else { return None };
    let Value::Map(m) = decode(b).ok()?.value else {
        return None;
    };
    match m.get(&1)? {
        Value::Uint(1) => Some(Actor::Soul(read_id(m.get(&2)?).ok()?)),
        Value::Uint(2) => Some(Actor::Creator(read_id(m.get(&2)?).ok()?)),
        Value::Uint(3) => Some(Actor::World),
        _ => None,
    }
}

/// What the view tier's hub needs to keep a hiding place's contents to their audience in its streams (#3915): which
/// nodes are closed containers, and each node's parent, from the world as built and then the log. A node is in a
/// closed container when one is above it, at any depth (#7471): a thing a hidden Soul holds, a bag's contents put in a
/// stump. What leaves one, with everything under it, is seen as usual again. The same rule as the sync copy's and the
/// public state's ([`Closed::hidden`]).
#[derive(Default)]
pub struct Inside {
    kinds: BTreeSet<String>,
    containers: BTreeSet<Id>,
    /// Each node's parent, and each parent's children (for a removal's subtree), as the log has them: the frame of a
    /// create's pose, and of a transfer's leave (a reparent keeps its parent).
    parent: BTreeMap<Id, Id>,
    children: BTreeMap<Id, BTreeSet<Id>>,
    /// Each transfer in flight, the node it moves and the parent it left: its arrival is kept to the same readers when
    /// it lands in a closed container, a returned one goes back where it was, and a settled one is gone from here.
    transfers: BTreeMap<Id, (Id, Option<Id>)>,
}

impl Inside {
    pub fn new(closed: &Closed) -> Inside {
        Inside {
            kinds: closed.kinds.keys().cloned().collect(),
            ..Inside::default()
        }
    }

    /// How many nodes are between `node` (counted) and the closed container above it; `None` when none is.
    fn depth(&self, node: Id) -> Option<usize> {
        let mut at = node;
        // A parent chain is the tree's, so it ends; the bound only guards against a log that loops.
        for n in 1..=4096 {
            let p = *self.parent.get(&at)?;
            if self.containers.contains(&p) {
                return Some(n);
            }
            at = p;
        }
        None
    }

    /// Whether `node` is in a closed container now, at any depth: hidden from a Soul standing by, as [`Closed::hides`].
    pub fn hides(&self, node: Id) -> bool {
        self.depth(node).is_some()
    }

    /// Adds `node` and each node above it below the closed container that holds it, nearest first, to `about`;
    /// whether a closed container is above it. Nothing is gathered for a node in the open.
    fn under(&self, node: Id, about: &mut Vec<Id>) -> bool {
        let Some(n) = self.depth(node) else {
            return false;
        };
        let mut at = node;
        about.push(at);
        for _ in 1..n {
            at = self.parent[&at];
            about.push(at);
        }
        true
    }

    fn set_parent(&mut self, node: Id, parent: Option<Id>) {
        if let Some(old) = self.parent.remove(&node)
            && let Some(c) = self.children.get_mut(&old)
        {
            c.remove(&node);
            if c.is_empty() {
                self.children.remove(&old);
            }
        }
        if let Some(p) = parent {
            self.parent.insert(node, p);
            self.children.entry(p).or_default().insert(node);
        }
    }

    /// Lets go of `node` and everything under it.
    fn forget(&mut self, node: Id) {
        let mut todo = vec![node];
        while let Some(n) = todo.pop() {
            todo.extend(self.children.remove(&n).into_iter().flatten());
            if let Some(p) = self.parent.remove(&n)
                && let Some(c) = self.children.get_mut(&p)
            {
                c.remove(&n);
                if c.is_empty() {
                    self.children.remove(&p);
                }
            }
            self.containers.remove(&n);
        }
    }

    /// The closed containers of a world as built, and every node's parent.
    pub fn seed(&mut self, tree: &Tree) {
        if self.kinds.is_empty() {
            return;
        }
        let mut todo = vec![tree.root()];
        while let Some(h) = todo.pop() {
            let Some(n) = tree.node(h) else { continue };
            if self.kinds.contains(plain(n.kind().as_str())) {
                self.containers.insert(n.id());
            }
            for &c in tree.children(h).unwrap_or_default() {
                if let Some(child) = tree.node(c) {
                    self.set_parent(child.id(), Some(n.id()));
                }
                todo.push(c);
            }
        }
    }

    /// Follows one entry of the log: whether it puts a thing into a closed container or touches one in it, so that
    /// only its actor is sent it.
    pub fn apply(&mut self, e: &replica::effects::Effect) -> bool {
        self.apply_about(e).is_some()
    }

    /// [`Inside::apply`], naming the nodes in a closed container the entry moves or touches, each with the nodes above
    /// it below the container (`None`: none). A body among them is its own Soul's to be told of as well as the actor's
    /// (#7375): the world's hand-off of a Soul's body into a closed thing's place is the world's entry, not the Soul's,
    /// and a thing it holds there is kept to the same readers as the body (#7471).
    pub fn apply_about(&mut self, e: &replica::effects::Effect) -> Option<Vec<Id>> {
        if self.kinds.is_empty() {
            return None;
        }
        let mut about = Vec::new();
        let mut hit = false;
        match &e.body {
            Body::Changes(cs) => {
                for c in cs {
                    hit |= self.change(&c.change, &mut about);
                }
            }
            Body::Transfer(TransferRec::Leave {
                transfer,
                node,
                pose,
                ..
            }) => {
                // Into a closed container: kept to the same readers. Taken out, with what it holds: from here on it is
                // seen as usual, unless it comes back (a return).
                let from = self.parent.get(node).copied();
                self.set_parent(*node, Some(pose.frame.node));
                self.transfers.insert(*transfer, (*node, from));
                hit |= self.under(*node, &mut about);
            }
            Body::Transfer(TransferRec::Arrive { transfer, carried }) => {
                // From this log's leave, or from another zone with its subtree as creates (root first).
                if let Some((node, _)) = self.transfers.remove(transfer) {
                    hit |= self.under(node, &mut about);
                }
                for c in carried {
                    hit |= self.change(&c.change, &mut about);
                }
            }
            Body::Transfer(TransferRec::Settle { transfer }) => {
                // The other zone has it: the subtree is gone from here.
                if let Some((node, _)) = self.transfers.remove(transfer) {
                    hit |= self.under(node, &mut about);
                    self.forget(node);
                }
            }
            Body::Transfer(TransferRec::Return { transfer, .. }) => {
                // The arrive was refused: the subtree is back where it was, in a closed container if it left one.
                if let Some((node, from)) = self.transfers.remove(transfer) {
                    self.set_parent(node, from);
                    hit |= self.under(node, &mut about);
                }
            }
            _ => {}
        }
        hit.then_some(about)
    }

    /// Follows one change: whether it touches a node in a closed container, whose chain it adds to `about`.
    fn change(&mut self, c: &Change, about: &mut Vec<Id>) -> bool {
        match c {
            Change::Create {
                node, kind, pose, ..
            } => {
                if self.kinds.contains(plain(kind.as_str())) {
                    self.containers.insert(*node);
                }
                self.set_parent(*node, Some(pose.frame.node));
                self.under(*node, about)
            }
            Change::Remove { node } => {
                let hit = self.under(*node, about);
                self.forget(*node);
                hit
            }
            Change::Reparent { node, .. }
            | Change::Set { node, .. }
            | Change::Rows { node, .. } => self.under(*node, about),
            Change::Motion(m) => self.under(m.node, about),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use replica::effects::{
        Cause, ChangeRec, Effect, Envelope, FIXTURE_HEADER, FIXTURES, Header, Rest, fixture_bytes,
    };
    use replica::encode::Name;
    use replica::ids::Scope;
    use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Vec3};
    use replica::world_model::{Audience, End};

    /// The fixture's generic container, made closed here: any enclosed place a body may stand in (a wardrobe, a tent).
    const BOX: &str =
        "souls:crate@122090fbc4c3f786f2765b16b6014480381b4618c4ff6a429d4873ef92cf68440426";
    const BODY: &str =
        "souls:body@1220ee1ad75a34f067112ef6d2a095fe5bd3e121a75611a1a95ba85198efcb131cb2";
    const THING: &str =
        "souls:key@1220781d89e0ae5ff74f79e61f020201f2128268af10ffa77355868f6c8497442ae1";

    fn header() -> Header {
        Header::read(&fixture_bytes(FIXTURE_HEADER).unwrap()).unwrap()
    }

    fn pose(frame: Id, slot: Option<u64>) -> Pose {
        Pose {
            frame: Frame { node: frame, slot },
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: match slot {
                Some(_) => Support::Slot,
                None => Support::Surface {
                    surface: frame,
                    height: 0,
                },
            },
        }
    }

    fn entry(node: Id, body: Body) -> Effect {
        Effect {
            envelope: Envelope {
                sequence: 0,
                at: 0,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node,
            },
            body,
            events: None,
            rest: Rest::new(),
        }
    }

    fn changes(node: Id, cs: Vec<Change>) -> Effect {
        entry(
            node,
            Body::Changes(
                cs.into_iter()
                    .map(|change| ChangeRec {
                        change,
                        rest: Rest::new(),
                    })
                    .collect(),
            ),
        )
    }

    /// A part of `effects` numbered on from `first`.
    fn part(h: &Header, first: u64, effects: Vec<Effect>) -> Part {
        let mut effects = effects;
        for (i, e) in effects.iter_mut().enumerate() {
            e.envelope.sequence = first + i as u64;
        }
        let v = Value::Map(
            [
                (1, Value::Bytes(h.hash().to_bytes())),
                (
                    2,
                    Value::Array(effects.iter().map(Effect::to_value).collect()),
                ),
            ]
            .into(),
        );
        Part::read(&encode(&v).unwrap()).unwrap()
    }

    #[test]
    /// #7375: a body in a closed thing's place, handed in by the world (not by its Soul), is withheld from every other
    /// Soul and the public, never from its own Soul; a thing in the same container stays withheld from that Soul. The
    /// view tier's rule names the body, so its own Soul is told of the hand-off as well.
    fn a_body_hidden_in_a_closed_place_is_withheld_from_all_but_its_own_soul() {
        let h = header();
        let root = h
            .kinds
            .iter()
            .find(|k| k.as_str().starts_with("souls:place@"))
            .unwrap()
            .clone();
        let mut tree = Tree::start(h.zone, root);
        let base = Part::read(
            &fixture_bytes(FIXTURES.iter().find(|(n, _)| *n == "0-base").unwrap().1).unwrap(),
        )
        .unwrap();
        tree.apply(&h, &base).unwrap();
        let id = |n: u64| Id::new(h.zone.scope(), 7_375_000 + n).unwrap();
        let (place, body, thing, link) = (id(1), id(2), id(3), id(4));
        let (hider, seeker) = (
            Id::new(Scope([9; 16]), 1).unwrap(),
            Id::new(Scope([9; 16]), 2).unwrap(),
        );
        let create = |node, kind: &str, pose| Change::Create {
            node,
            kind: Name::new(kind).unwrap(),
            pose,
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let zone = h.zone;
        tree.apply(
            &h,
            &part(
                &h,
                tree.next(),
                vec![changes(
                    zone,
                    vec![
                        create(place, BOX, pose(zone, None)),
                        create(body, BODY, pose(zone, None)),
                        create(thing, THING, pose(place, Some(1))),
                        Change::Link {
                            link,
                            ty: Name::new("souls:body-of").unwrap(),
                            ends: [body, hider],
                            owner: End::First,
                            audience: Audience::Everyone,
                        },
                    ],
                )],
            ),
        )
        .unwrap();
        let entry_json = replica::rules::json::parse(
            r#"{"closed": {"audience": {"rule": "creator"}, "fields": []}}"#,
        )
        .unwrap();
        let closed = Closed::of(&[("souls:crate".to_owned(), entry_json)]);
        let mut inside = Inside::new(&closed);
        inside.seed(&tree);
        let w = Withhold::new(closed.clone());
        let soul = |s| Some(Actor::Soul(s));
        assert!(
            !w.withheld(&tree, soul(seeker), body),
            "a body standing free is seen"
        );
        // The world's hand-off of the body into the box's place: a leave and an arrive, the world's entries.
        let transfer = id(5);
        let leave = entry(
            body,
            Body::Transfer(TransferRec::Leave {
                transfer,
                node: body,
                lineage: h.lineage,
                zone,
                pose: pose(place, Some(2)),
            }),
        );
        let arrive = entry(
            place,
            Body::Transfer(TransferRec::Arrive {
                transfer,
                carried: Vec::new(),
            }),
        );
        assert_eq!(inside.apply_about(&leave), Some(vec![body]));
        assert_eq!(
            inside.apply_about(&arrive),
            Some(vec![body]),
            "the arrive names the body its leave moved"
        );
        let first = tree.next();
        tree.apply(&h, &part(&h, first, vec![leave, arrive]))
            .unwrap();
        let in_place = tree.node(tree.handle(body).unwrap()).unwrap().parent();
        assert_eq!(
            in_place,
            Some(place),
            "the body is the closed thing's child"
        );
        assert!(closed.hides(&tree, body), "kept from the public");
        assert!(w.withheld(&tree, None, body), "kept from nobody's ask");
        assert!(
            w.withheld(&tree, soul(seeker), body),
            "kept from another Soul"
        );
        assert!(
            !w.withheld(&tree, soul(hider), body),
            "never from its own Soul"
        );
        assert!(
            w.withheld(&tree, soul(hider), thing),
            "what else the box holds stays the box's audience's"
        );
        let motion = changes(
            body,
            vec![Change::Motion(HandOff {
                node: body,
                at: 0,
                from: Owner::Mover,
                to: Owner::Mover,
                pose: pose(place, Some(2)),
                linear: Vec3::ZERO,
                angular: Vec3::ZERO,
            })],
        );
        assert_eq!(inside.apply_about(&motion), Some(vec![body]));
        let elsewhere = changes(zone, vec![Change::Unlink { link: id(99) }]);
        assert_eq!(
            inside.apply_about(&elsewhere),
            None,
            "nothing hidden touched"
        );
    }

    #[test]
    /// #7471: a subtree that arrives from another zone into a closed container (its creates carried) is hidden at any
    /// depth; one that leaves for another zone and settles there is let go of, with everything under it.
    fn an_arrival_from_another_zone_is_hidden_and_a_settled_one_let_go() {
        let id = |n| Id::new(Scope([0x71; 16]), n).unwrap();
        let (room, crate_, bag, ring) = (id(1), id(2), id(3), id(4));
        let entry_json = replica::rules::json::parse(
            r#"{"closed": {"audience": {"rule": "creator"}, "fields": []}}"#,
        )
        .unwrap();
        let mut inside = Inside::new(&Closed::of(&[("souls:crate".to_owned(), entry_json)]));
        let create = |node: Id, kind: &str, parent: Id| ChangeRec {
            change: Change::Create {
                node,
                kind: Name::new(kind).unwrap(),
                pose: pose(parent, None),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        };
        assert_eq!(
            inside.apply_about(&changes(room, vec![create(crate_, BOX, room).change])),
            None
        );
        let arrive = entry(
            crate_,
            Body::Transfer(TransferRec::Arrive {
                transfer: id(9),
                carried: vec![create(bag, THING, crate_), create(ring, THING, bag)],
            }),
        );
        assert_eq!(inside.apply_about(&arrive), Some(vec![bag, ring, bag]));
        let set = |node| {
            changes(
                node,
                vec![Change::Set {
                    node,
                    field: 40,
                    to: Value::Uint(1),
                    by: None,
                }],
            )
        };
        assert_eq!(inside.apply_about(&set(ring)), Some(vec![ring, bag]));
        // The bag leaves for another zone and settles there: nothing of it is kept.
        let h = header();
        let leave = entry(
            bag,
            Body::Transfer(TransferRec::Leave {
                transfer: id(10),
                node: bag,
                lineage: h.lineage,
                zone: id(50),
                pose: pose(id(51), None),
            }),
        );
        assert_eq!(inside.apply_about(&leave), None, "taken out: seen as usual");
        let settle = entry(
            bag,
            Body::Transfer(TransferRec::Settle { transfer: id(10) }),
        );
        assert_eq!(inside.apply_about(&settle), None);
        assert!(!inside.parent.contains_key(&bag) && !inside.parent.contains_key(&ring));
        assert!(!inside.children.contains_key(&bag) && !inside.children.contains_key(&id(51)));
        assert!(inside.transfers.is_empty());
    }
}
