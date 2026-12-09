//! Where a long child list's chunks end (#6689): chosen by the children's ids, not their places, so a child that
//! joins or leaves mid-list changes its own chunk and the chain above it, not every chunk after it. With #6675's
//! chunks of 64 by place, one child removed in the middle of 4,098 re-sent 70 records; on Eden's open ground (2,226
//! children) every pick-up and set-down re-sent about 80 KB to each follower.

use replica::apply::Replica;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, FIXTURE_HEADER, Refusal, Rest,
    fixture_bytes,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::sync::{Copy, Records, Served};
use replica::tree::{CHUNK, Tree};
use replica::world_model::Audience;
use std::collections::BTreeMap;

/// A world whose tree chunks its lists, a ground under its root, and a copy that follows it.
struct World {
    replica: Replica,
    header_hash: Vec<u8>,
    kind: Name,
    scope: Scope,
    seq: u64,
    root: Id,
    ground: Id,
    records: Records,
    copy: Copy,
}

impl World {
    /// A ground with a child for each of `counters` (in the root's scope), sealed and followed once.
    fn new(counters: impl IntoIterator<Item = u64>) -> World {
        let replica = Replica::start(&fixture_bytes(FIXTURE_HEADER).unwrap()).unwrap();
        let h = replica.header();
        let (root, kind, header_hash) = (h.zone, h.kinds[0].clone(), h.hash().to_bytes());
        let scope = root.scope();
        let mut w = World {
            replica,
            header_hash,
            kind,
            scope,
            seq: 0,
            root,
            ground: Id::new(scope, 10).unwrap(),
            records: Records::default(),
            copy: Copy::default(),
        };
        w.replica.tree_for_seal().chunk_children(true);
        w.create(root, w.ground);
        for c in counters {
            w.create(w.ground, w.id(c));
        }
        w.follow();
        w
    }

    fn id(&self, counter: u64) -> Id {
        Id::new(self.scope, counter).unwrap()
    }

    fn apply(&mut self, node: Id, change: Change) {
        let e = Effect {
            envelope: Envelope {
                sequence: self.seq,
                at: self.seq as i64 * 50_000,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node,
            },
            body: Body::Changes(vec![ChangeRec {
                change,
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        let v = Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header_hash.clone())),
            (2, Value::Array(vec![e.to_value()])),
        ]));
        self.replica.apply_bytes(&encode(&v).unwrap()).unwrap();
        self.seq += 1;
    }

    fn create(&mut self, parent: Id, node: Id) {
        let pose = Pose {
            frame: Frame {
                node: parent,
                slot: None,
            },
            position: Vec3::new(node.counter() as i64 * 1_000, 0, 0),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: parent,
                height: 0,
            },
        };
        let kind = self.kind.clone();
        self.apply(
            parent,
            Change::Create {
                node,
                kind,
                pose,
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        );
    }

    fn remove(&mut self, node: Id) {
        self.apply(node, Change::Remove { node });
    }

    /// Seals, checks the state hash against the seal's and the whole tree's, and syncs the copy: the records it
    /// fetched.
    fn follow(&mut self) -> usize {
        let sealed = self.replica.tree_for_seal().seal().unwrap();
        self.records.keep(&sealed);
        let t = self.replica.tree_for_seal();
        assert_eq!(t.state_hashes().unwrap(), t.state_hashes_whole().unwrap());
        assert_eq!(
            t.state_hashes()
                .unwrap()
                .into_iter()
                .collect::<BTreeMap<_, _>>(),
            sealed.hashes()
        );
        let s = self
            .copy
            .sync(
                &[self.root],
                &mut Served {
                    tree: self.replica.tree(),
                    records: &self.records,
                },
            )
            .unwrap();
        s.fetched
    }

    /// The ground's sealed record.
    fn ground_record(&self) -> Vec<u8> {
        let whole = self.replica.tree().seal_whole().unwrap();
        let k = whole
            .ids
            .iter()
            .position(|(id, n)| *id == self.ground && *n == 0)
            .unwrap();
        whole.nodes[k].1.clone()
    }

    /// The ground's field 10 in its sealed record: how many it lists (its children's hashes, or its chunks').
    fn ground_lists(&self) -> usize {
        let Value::Map(m) = replica::encode::decode(&self.ground_record())
            .unwrap()
            .value
        else {
            panic!("a record is a map")
        };
        match m.get(&10) {
            Some(Value::Array(a)) => a.len(),
            _ => 0,
        }
    }

    /// How many levels of chunks the ground lists: 0 when it lists its children.
    fn ground_levels(&self) -> usize {
        let whole = self.replica.tree().seal_whole().unwrap();
        let by_hash: BTreeMap<Vec<u8>, &Vec<u8>> =
            whole.nodes.iter().map(|(h, b)| (h.to_bytes(), b)).collect();
        // The first hash a record lists, if any.
        let first = |bytes: &[u8]| -> Option<Vec<u8>> {
            let Value::Map(m) = replica::encode::decode(bytes).unwrap().value else {
                panic!("a record is a map")
            };
            match m.get(&10) {
                Some(Value::Array(a)) => match a.first() {
                    Some(Value::Bytes(b)) => Some(b.clone()),
                    _ => None,
                },
                _ => None,
            }
        };
        let (mut levels, mut bytes) = (0, self.ground_record());
        loop {
            let Some(h) = first(&bytes) else {
                return levels;
            };
            let next = by_hash[&h].clone();
            let Value::Map(m) = replica::encode::decode(&next).unwrap().value else {
                panic!("a record is a map")
            };
            if m.contains_key(&1) {
                return levels;
            }
            (levels, bytes) = (levels + 1, next);
        }
    }

    /// A checkpoint's records read the tree back, chunks and all, to the same hashes and the same children.
    fn reads_back(&self) {
        let whole = self.replica.tree().seal_whole().unwrap();
        let mut all = BTreeMap::new();
        for (h, b) in &whole.nodes {
            all.insert(h.to_bytes(), b.clone());
        }
        for (_, h, b) in &whole.audiences {
            all.insert(h.to_bytes(), b.clone());
        }
        let audiences: Vec<_> = whole
            .audiences
            .iter()
            .map(|(a, h, _)| (*a, h.to_bytes()))
            .collect();
        let back = Tree::unseal(&audiences, &mut |h| {
            all.get(h).cloned().ok_or(Refusal {
                name: "checkpoint-missing",
                detail: String::new(),
            })
        })
        .unwrap();
        let t = self.replica.tree();
        assert_eq!(
            back.state_hashes_whole().unwrap(),
            t.state_hashes_whole().unwrap()
        );
        let kids = |t: &Tree| -> Vec<Id> {
            t.children(t.handle(self.ground).unwrap())
                .unwrap()
                .iter()
                .map(|c| t.node(*c).unwrap().id())
                .collect()
        };
        assert_eq!(kids(&back), kids(t));
    }
}

/// #6689's measure: at Eden's 2,226 children, one child removed from the middle, or one joining there, has its copy
/// re-fetch at most 4 records (the root's, the ground's and at most two chunks), wherever in the list it is. Every
/// 9th place of the list is tried, both ways. A body's step still fetches its own record, its chunk, the ground and
/// the root.
#[test]
fn a_child_joining_or_leaving_mid_list_re_sends_its_chunk_not_every_chunk_after_it() {
    const CHILDREN: u64 = 2_226;
    // Even counters, so a child can join between any two.
    let mut w = World::new((0..CHILDREN).map(|k| 1_000 + 2 * k));
    let lists = w.ground_lists();
    assert!(
        (20..=CHUNK).contains(&lists),
        "the ground lists {lists} chunks"
    );
    let (mut most_out, mut most_in, mut tried) = (0, 0, 0);
    for k in (1..CHILDREN - 1).step_by(9) {
        let leaving = w.id(1_000 + 2 * k);
        w.remove(leaving);
        let out = w.follow();
        let joining = w.id(1_000 + 2 * k + 1);
        w.create(w.ground, joining);
        // Less the joining child's own record: new, not re-fetched.
        let into = w.follow() - 1;
        // Back as it was: the left child returns, the joined one leaves.
        w.remove(joining);
        w.follow();
        w.create(w.ground, leaving);
        w.follow();
        assert!(out <= 4, "child {k} left: {out} records re-fetched");
        assert!(
            into <= 4,
            "a child joined after {k}: {into} records re-fetched"
        );
        (most_out, most_in, tried) = (most_out.max(out), most_in.max(into), tried + 1);
    }
    println!(
        "{tried} places of {CHILDREN}: at most {most_out} records re-fetched for one leaving, {most_in} for one joining"
    );
    w.reads_back();
}

/// The #6675 reviewer's edge cases, each with the state hash equal to the seal's and the whole tree's at every step,
/// the copy following, and a checkpoint read back: a list crossing 64 both ways (at 64 a node's record lists its
/// children, as before chunks), chunks of chunks (two levels), and the last chunk emptied.
#[test]
fn a_list_crosses_64_both_ways_grows_two_levels_and_empties_its_last_chunk() {
    let mut w = World::new((0..CHUNK as u64).map(|k| 1_000 + k));
    assert_eq!(
        w.ground_lists(),
        CHUNK,
        "at {CHUNK} children the ground lists them"
    );
    assert_eq!(w.ground_levels(), 0);
    let at_64 = w.ground_record();
    // Over 64: chunks; back to 64: the same record and hash as before.
    let extra = w.id(5_000);
    w.create(w.ground, extra);
    w.follow();
    assert!(w.ground_lists() < CHUNK);
    w.reads_back();
    w.remove(extra);
    w.follow();
    assert_eq!(w.ground_lists(), CHUNK);
    assert_eq!(w.ground_record(), at_64, "the ground's record at 64 again");
    // Past 64 chunks: chunks of chunks.
    for k in 0..(CHUNK as u64 * 90) {
        w.create(w.ground, w.id(10_000 + k));
    }
    w.follow();
    assert!(w.ground_lists() <= CHUNK);
    assert_eq!(w.ground_levels(), 2, "chunks of chunks");
    w.reads_back();
    // One leaving and one joining in the middle of two levels: the root, the ground, two levels of chunks.
    let mid = w.id(10_000 + 45 * CHUNK as u64);
    w.remove(mid);
    let out = w.follow();
    assert!(out <= 5, "{out} records re-fetched at two levels");
    w.create(w.ground, mid);
    w.follow();
    w.reads_back();
    // The last chunk emptied: its children leave from the end, one by one, until 64 are left.
    for k in (0..(CHUNK as u64 * 90)).rev() {
        w.remove(w.id(10_000 + k));
        if k % 97 == 0 {
            w.follow();
        }
    }
    w.follow();
    assert_eq!(w.ground_lists(), CHUNK);
    assert_eq!(w.ground_record(), at_64, "the ground's record at 64 again");
    w.reads_back();
}

/// A cut that moves (#6689 review) shifts every later chunk one place among its node's chunks, unchanged: the world's
/// records still serve each, however many seals later, so a new follower syncs the whole ground.
#[test]
fn a_chunk_one_place_over_is_still_served_to_a_new_follower() {
    let mut w = World::new((0..2_226u64).map(|k| 1_000 + 2 * k));
    let mut lists = w.ground_lists();
    let mut moved = false;
    for k in 1..400u64 {
        w.remove(w.id(1_000 + 2 * k));
        w.follow();
        moved = w.ground_lists() != lists;
        if moved {
            break;
        }
        lists = w.ground_lists();
    }
    assert!(moved, "a cut moved");
    // Seals with nothing changed, past the window replaced records are kept for.
    for _ in 0..(replica::sync::SMALL_SEALS + 2) {
        let sealed = w.replica.tree_for_seal().seal().unwrap();
        w.records.keep(&sealed);
    }
    let mut fresh = Copy::default();
    let s = fresh
        .sync(
            &[w.root],
            &mut Served {
                tree: w.replica.tree(),
                records: &w.records,
            },
        )
        .unwrap();
    assert!(s.fetched > 2_000, "{} records", s.fetched);
}
