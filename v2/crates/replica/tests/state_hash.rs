//! The incremental state hash (Engine v2 K20, #3395): `Tree::state_hashes` hashes again only the nodes a part changed
//! and their ancestors, and gives what hashing the whole tree gives (`Tree::state_hashes_whole`) and what K5's seal
//! gives, at every tick of a generated run.

use replica::apply::Replica;
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, FIXTURE_HEADER, Rest, TransferRec,
    fixture_bytes,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Id, Scope};
use replica::pose::{Frame, HandOff, Owner, Pose, Quat, Support, Vec3};
use replica::world_model::{Audience, End};
use std::collections::BTreeMap;

/// splitmix64: the same run from the same seed on every machine.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }

    fn int(&mut self, span: i64) -> i64 {
        (self.next() % (2 * span as u64 + 1)) as i64 - span
    }

    fn pick<T: Copy>(&mut self, list: &[T]) -> T {
        list[self.below(list.len())]
    }
}

/// Valid parts against its own world, one generic change or two each (as `tools/bench/replica-equal`'s generator,
/// with private nodes besides).
struct Gen {
    rng: Rng,
    replica: Replica,
    header_hash: Vec<u8>,
    kinds: Vec<Name>,
    scope: Scope,
    counter: u64,
    seq: u64,
    nodes: Vec<Id>,
    links: Vec<Id>,
    /// Some fields large enough that their nodes' heads are kept.
    big: bool,
}

impl Gen {
    fn new(seed: u64) -> Gen {
        let replica = Replica::start(&fixture_bytes(FIXTURE_HEADER).unwrap()).unwrap();
        let h = replica.header();
        let root = h.zone;
        Gen {
            rng: Rng(seed),
            header_hash: h.hash().to_bytes(),
            kinds: h.kinds.clone(),
            scope: root.scope(),
            counter: 1_000,
            seq: 0,
            nodes: vec![root],
            links: Vec::new(),
            big: false,
            replica,
        }
    }

    fn id(&mut self) -> Id {
        self.counter += 1;
        Id::new(self.scope, self.counter).unwrap()
    }

    fn soul(&mut self) -> Id {
        Id::new(Scope([0xdd; 16]), 100 + self.rng.below(5) as u64).unwrap()
    }

    fn value(&mut self) -> Value {
        // A large field now and then, when asked: its node's record up to its children is kept (`Tree::head`).
        if self.big && self.rng.below(8) == 0 {
            let n = 4_096 + self.rng.below(2_048);
            return Value::Bytes(vec![self.rng.next() as u8; n]);
        }
        match self.rng.below(3) {
            0 => Value::Uint(self.rng.next() >> 20),
            1 => Value::Text(Name::new(&format!("souls:v{}", self.rng.below(50))).unwrap()),
            _ => Value::Bytes(
                (0..self.rng.below(8))
                    .map(|_| self.rng.next() as u8)
                    .collect(),
            ),
        }
    }

    fn pose(&mut self, parent: Id, slot: Option<u64>) -> Pose {
        Pose {
            frame: Frame { node: parent, slot },
            position: Vec3::new(self.rng.int(5_000_000), 0, self.rng.int(5_000_000)),
            orientation: Quat::IDENTITY,
            support: match slot {
                Some(_) => Support::Slot,
                None => Support::Surface {
                    surface: parent,
                    height: self.rng.below(1_000) as i64,
                },
            },
        }
    }

    fn slot(&mut self) -> Option<u64> {
        (self.rng.below(10) < 3).then(|| self.rng.below(4) as u64)
    }

    fn at(&self, id: Id) -> (Id, Option<u64>, u32) {
        let t = self.replica.tree();
        let n = t.node(t.handle(id).unwrap()).unwrap();
        (n.parent().unwrap(), n.slot(), n.depth())
    }

    fn entry(&mut self) -> (Id, Vec<Change>) {
        let n = self.nodes.len();
        let non_root = |g: &mut Gen| g.nodes[1 + g.rng.below(g.nodes.len() - 1)];
        // create, remove, reparent, set, link, unlink, motion
        let create = if n < 20 {
            1_000
        } else if n < 100 {
            30
        } else {
            4
        };
        let weights = [create, 4, 10, 20, 12, 6, 12];
        let mut op = self.rng.below(weights.iter().sum());
        let mut which = 0;
        while n > 1 && op >= weights[which] {
            op -= weights[which];
            which += 1;
        }
        match which {
            0 => {
                let parent = loop {
                    // With large fields, half the nodes go under the root, as Eden's things under its ground.
                    if self.big && self.rng.below(2) == 0 {
                        break self.nodes[0];
                    }
                    let p = self.rng.pick(&self.nodes);
                    if p == self.nodes[0] || self.at(p).2 < 20 {
                        break p;
                    }
                };
                let slot = self.slot();
                let fields = (0..self.rng.below(4))
                    .map(|_| (1 + self.rng.below(6) as u64, self.value()))
                    .collect::<BTreeMap<_, _>>();
                let node = self.id();
                let kind = self.kinds[self.rng.below(self.kinds.len())].clone();
                let pose = self.pose(parent, slot);
                // One node in eight is private: a top of its own audience, hashed apart (T3 rule 11).
                let audience = if self.rng.below(8) == 0 {
                    Audience::Of(self.soul())
                } else {
                    Audience::Everyone
                };
                self.nodes.push(node);
                let create = Change::Create {
                    node,
                    kind,
                    pose,
                    audience,
                    fields,
                };
                (parent, vec![create])
            }
            1 => {
                let node = non_root(self);
                (node, vec![Change::Remove { node }])
            }
            2 => {
                let node = non_root(self);
                let (parent, slot, _) = self.at(node);
                let to = self.slot();
                let pose = self.pose(parent, to);
                let from = Frame { node: parent, slot };
                (node, vec![Change::Reparent { node, from, pose }])
            }
            4 if self.links.len() < 2 * n => {
                let owner = self.rng.pick(&self.nodes);
                let other = if self.rng.below(3) == 0 {
                    self.soul()
                } else {
                    self.rng.pick(&self.nodes)
                };
                let (ends, end) = if self.rng.below(2) == 0 {
                    ([owner, other], End::First)
                } else {
                    ([other, owner], End::Second)
                };
                let link = self.id();
                self.links.push(link);
                let ty = Name::new(["souls:near", "souls:owns"][self.rng.below(2)]).unwrap();
                let change = Change::Link {
                    link,
                    ty,
                    ends,
                    owner: end,
                    audience: self.audience_of(owner),
                };
                (owner, vec![change])
            }
            5 if !self.links.is_empty() => {
                let link = self.rng.pick(&self.links);
                let (_, ends, owner, _) = self.replica.tree().link(link).unwrap();
                (
                    ends[usize::from(owner == End::Second)],
                    vec![Change::Unlink { link }],
                )
            }
            6 => {
                let node = non_root(self);
                let (parent, slot, _) = self.at(node);
                if slot.is_some() {
                    return (node, vec![self.set(node)]);
                }
                let at = self.seq as i64 * 50_000;
                let pose = self.pose(parent, None);
                let linear = Vec3::new(self.rng.int(2_000_000), 0, self.rng.int(2_000_000));
                let m = HandOff {
                    node,
                    at,
                    from: Owner::Mover,
                    to: Owner::Mover,
                    pose,
                    linear,
                    angular: Vec3::ZERO,
                };
                (node, vec![Change::Motion(m)])
            }
            _ => {
                let node = self.rng.pick(&self.nodes);
                (node, vec![self.set(node)])
            }
        }
    }

    fn set(&mut self, node: Id) -> Change {
        let field = 1 + self.rng.below(8) as u64;
        let to = self.value();
        Change::Set {
            node,
            field,
            to,
            by: None,
        }
    }

    /// The audience a node here has.
    fn audience_of(&self, id: Id) -> Audience {
        let t = self.replica.tree();
        t.node(t.handle(id).unwrap()).unwrap().audience()
    }

    /// The audience of the entry that makes a change: that of the node or link it writes (T6).
    fn audience(&self, c: &Change) -> Audience {
        match c {
            Change::Create { audience, .. } | Change::Link { audience, .. } => *audience,
            Change::Remove { node }
            | Change::Reparent { node, .. }
            | Change::Set { node, .. }
            | Change::Rows { node, .. } => self.audience_of(*node),
            Change::Motion(m) => self.audience_of(m.node),
            Change::Unlink { link } => self.replica.tree().link(*link).unwrap().3,
        }
    }

    /// The next part, applied to the generator's world.
    fn part(&mut self) {
        let (node, changes) = self.entry();
        let audience = self.audience(&changes[0]);
        let e = Effect {
            envelope: Envelope {
                sequence: self.seq,
                at: self.seq as i64 * 50_000,
                cause: Cause::World,
                actor: Actor::World,
                audience,
                node,
            },
            body: Body::Changes(
                changes
                    .into_iter()
                    .map(|change| ChangeRec {
                        change,
                        rest: Rest::new(),
                    })
                    .collect(),
            ),
            events: None,
            rest: Rest::new(),
        };
        let v = Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header_hash.clone())),
            (2, Value::Array(vec![e.to_value()])),
        ]));
        self.replica
            .apply_bytes(&encode(&v).unwrap())
            .unwrap_or_else(|r| panic!("entry {}: {r}", self.seq));
        self.seq += 1;
        let t = self.replica.tree();
        self.nodes.retain(|id| t.handle(*id).is_some());
        self.links.retain(|id| t.link(*id).is_some());
    }
}

/// A1: over 10,000 ticks of one to three generated parts each, the state hash worked out from what changed equals the
/// whole tree's at every tick, and K5's seal's at every 100th (the seal and the state hash share the marks a change
/// clears). In all it hashes a small share of what hashing the whole tree each tick would.
#[test]
fn a1_the_state_hash_from_what_changed_equals_the_whole_trees_on_every_tick() {
    let mut g = Gen::new(3395);
    let (mut whole, mut parts, mut private) = (0u64, 0u64, 0usize);
    for tick in 0..10_000u64 {
        for _ in 0..1 + g.rng.below(3) {
            g.part();
            parts += 1;
        }
        let tree = g.replica.tree_for_seal();
        let got = tree.state_hashes().unwrap();
        assert_eq!(got, tree.state_hashes_whole().unwrap(), "tick {tick}");
        // A tree untouched since gives the same hashes, hashing nothing.
        let before = tree.rehashed();
        assert_eq!(tree.state_hashes().unwrap(), got, "tick {tick}, again");
        assert_eq!(
            tree.rehashed(),
            before,
            "tick {tick}: hashed again unchanged"
        );
        if tick % 100 == 99 {
            assert_eq!(
                tree.seal()
                    .unwrap()
                    .hashes()
                    .into_iter()
                    .collect::<Vec<_>>(),
                got,
                "tick {tick}, seal"
            );
        }
        whole += tree.counts().0 as u64;
        private = private.max(got.len() - 1);
    }
    let rehashed = g.replica.tree().rehashed();
    println!(
        "{parts} parts in 10,000 ticks: {rehashed} nodes hashed again, against {whole} for the whole tree each tick; \
         up to {private} private audiences"
    );
    assert!(private > 0, "the run held private nodes");
    assert!(rehashed * 5 < whole, "{rehashed} of {whole}");
}

/// A1: a change to one node hashes again that node and its ancestors, no other; nothing changed hashes nothing.
#[test]
fn a1_one_change_hashes_its_node_and_its_ancestors_only() {
    let mut g = Gen::new(7);
    while g.nodes.len() < 80 {
        g.part();
    }
    g.replica.tree_for_seal().state_hashes().unwrap();
    // The deepest node: a set on it marks it and every ancestor up to the root.
    let deep = *g.nodes.iter().max_by_key(|id| g.at_depth(**id)).unwrap();
    let depth = g.at_depth(deep);
    assert!(depth >= 3, "a deep enough tree: {depth}");
    let audience = {
        let t = g.replica.tree();
        t.node(t.handle(deep).unwrap()).unwrap().audience()
    };
    let before = g.replica.tree().rehashed();
    let set = g.set(deep);
    g.apply(deep, set);
    let tree = g.replica.tree_for_seal();
    assert_eq!(
        tree.state_hashes().unwrap(),
        tree.state_hashes_whole().unwrap()
    );
    // Its ancestors are hashed again each under its own audience; a node is hashed once.
    assert_eq!(
        tree.rehashed() - before,
        u64::from(depth) + 1,
        "a node at depth {depth} ({audience:?})"
    );
}

impl Gen {
    fn at_depth(&self, id: Id) -> u32 {
        let t = self.replica.tree();
        t.node(t.handle(id).unwrap()).unwrap().depth()
    }

    /// One change by `node`'s entry, applied.
    fn apply(&mut self, node: Id, change: Change) {
        let audience = self.audience(&change);
        let e = Effect {
            envelope: Envelope {
                sequence: self.seq,
                at: self.seq as i64 * 50_000,
                cause: Cause::World,
                actor: Actor::World,
                audience,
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

    /// A part that sets a large field on a node, then removes a node that is not there: refused whole, its set
    /// undone. Whether it was refused.
    fn refused_part(&mut self) -> bool {
        let node = self.nodes[1 + self.rng.below(self.nodes.len() - 1)];
        let mut set = self.set(node);
        while !matches!(&set, Change::Set { to: Value::Bytes(b), .. } if b.len() >= 4_096) {
            set = self.set(node);
        }
        let missing = Id::new(self.scope, 999_999_999).unwrap();
        let e = Effect {
            envelope: Envelope {
                sequence: self.seq,
                at: self.seq as i64 * 50_000,
                cause: Cause::World,
                actor: Actor::World,
                audience: self.audience_of(node),
                node,
            },
            body: Body::Changes(
                [set, Change::Remove { node: missing }]
                    .into_iter()
                    .map(|change| ChangeRec {
                        change,
                        rest: Rest::new(),
                    })
                    .collect(),
            ),
            events: None,
            rest: Rest::new(),
        };
        let v = Value::Map(BTreeMap::from([
            (1, Value::Bytes(self.header_hash.clone())),
            (2, Value::Array(vec![e.to_value()])),
        ]));
        self.replica.apply_bytes(&encode(&v).unwrap()).is_err()
    }
}

/// How often the generated run below hashes the whole tree: every tick when optimised, every sixth in a debug build
/// (CI's workspace run), where hashing the large fields whole at every tick took most of a minute.
const WHOLE_EVERY: u64 = if cfg!(debug_assertions) { 6 } else { 1 };

/// #1960: with large fields, a node's record up to its children is kept between ticks (`Tree::head`) and only its
/// children's hashes are taken again while nodes below it change (the root, with a large field, has dozens of
/// children attached and taken out). Over 3,000 ticks of generated parts, refused parts that set and undo a large
/// field among them, the state hash so worked out equals the whole tree's, hashed with no mark and nothing kept, at
/// every tick (every sixth in a debug build, [`WHOLE_EVERY`]), and K5's seal's at every 100th.
#[test]
fn a_kept_head_gives_the_whole_trees_state_hash_on_every_tick() {
    // A head is large here by one large field kept in place: with fields held apart (#6687), a field of
    // `FIELD_APART` bytes or more is a record of its own and no head grows past `HEAD_KEPT` by one field.
    large_fields_give_the_whole_trees_state_hash_on_every_tick(false);
}

/// The same run with the large fields held apart, as worlds hold them (#7165): each is a record of its own, and the
/// state hash still equals the whole tree's and the seal's.
#[test]
fn fields_held_apart_give_the_whole_trees_state_hash_on_every_tick() {
    large_fields_give_the_whole_trees_state_hash_on_every_tick(true);
}

fn large_fields_give_the_whole_trees_state_hash_on_every_tick(apart: bool) {
    let mut g = Gen::new(1960);
    g.big = true;
    g.replica.tree_for_seal().hold_fields_apart(apart);
    // The root's own large field: its head is kept while its many children change.
    let root = g.nodes[0];
    let mut set = g.set(root);
    while !matches!(&set, Change::Set { to: Value::Bytes(b), .. } if b.len() >= 4_096) {
        set = g.set(root);
    }
    g.apply(root, set);
    let (mut kept, mut refused, mut children) = (0usize, 0u64, 0usize);
    for tick in 0..3_000u64 {
        for _ in 0..1 + g.rng.below(3) {
            g.part();
        }
        if tick % 7 == 3 && g.nodes.len() > 1 && g.refused_part() {
            refused += 1;
        }
        let tree = g.replica.tree_for_seal();
        let got = tree.state_hashes().unwrap();
        // The whole tree at every tick in a release build; every sixth in a debug one (CI's workspace run).
        if tick % WHOLE_EVERY == 0 {
            assert_eq!(got, tree.state_hashes_whole().unwrap(), "tick {tick}");
        }
        kept = kept.max(tree.heads_kept());
        children = children.max(tree.children(tree.root()).map_or(0, <[_]>::len));
        if tick % 100 == 99 {
            assert_eq!(
                tree.seal()
                    .unwrap()
                    .hashes()
                    .into_iter()
                    .collect::<Vec<_>>(),
                got,
                "tick {tick}, seal"
            );
        }
    }
    println!(
        "up to {kept} heads kept, the root's children up to {children}; {refused} refused parts"
    );
    if !apart {
        assert!(kept >= 5, "heads kept: {kept}");
    }
    assert!(children >= 48, "the root's children: {children}");
    assert!(refused > 300, "refused parts: {refused}");
}

impl Gen {
    /// One transfer record by `by`'s entry, applied.
    fn transfer(&mut self, by: Id, t: TransferRec) {
        let e = Effect {
            envelope: Envelope {
                sequence: self.seq,
                at: self.seq as i64 * 50_000,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: by,
            },
            body: Body::Transfer(t),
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

    /// The state hash from what changed equals the whole tree's.
    fn same_as_whole(&mut self, when: &str) {
        let tree = self.replica.tree_for_seal();
        let got = tree.state_hashes().unwrap();
        assert_eq!(got, tree.state_hashes_whole().unwrap(), "{when}");
    }
}

/// #1960: a node with a kept head (a 5 KiB field) that leaves and lands again, by an arrive in its own zone under
/// another parent and by a return to the node it left, has its head let go as it lands: the state hash equals the
/// whole tree's after every step, its head kept again once it is hashed.
#[test]
fn a_kept_head_is_let_go_when_its_node_leaves_and_lands() {
    let mut g = Gen::new(4080);
    // The 5 KiB field kept in place, so the node's head is large (fields apart, #6687, would make it a record).
    g.replica.tree_for_seal().hold_fields_apart(false);
    let (root, lineage) = (g.nodes[0], g.replica.header().lineage);
    let kind = g.kinds[0].clone();
    let create = |g: &mut Gen, fields: BTreeMap<u64, Value>| {
        let node = g.id();
        let c = Change::Create {
            node,
            kind: kind.clone(),
            pose: g.pose(root, None),
            audience: Audience::Everyone,
            fields,
        };
        g.apply(root, c);
        node
    };
    let big = BTreeMap::from([(1, Value::Bytes(vec![7; 5_120]))]);
    let (a, b) = (
        create(&mut g, BTreeMap::new()),
        create(&mut g, BTreeMap::new()),
    );
    let node = create(&mut g, big);
    g.same_as_whole("created");
    assert_eq!(
        g.replica.tree().heads_kept(),
        1,
        "the large node's head kept"
    );
    let mut transfer = 9_000;
    let mut leave = |g: &mut Gen, to: Id, zone: Id| {
        transfer += 1;
        let t = Id::new(g.scope, transfer).unwrap();
        let pose = g.pose(to, None);
        g.transfer(
            node,
            TransferRec::Leave {
                transfer: t,
                node,
                lineage,
                zone,
                pose,
            },
        );
        g.same_as_whole("left");
        t
    };
    // An arrive here under `a`, then under `b`: a new parent each time.
    for to in [a, b] {
        let t = leave(&mut g, to, root);
        g.transfer(
            to,
            TransferRec::Arrive {
                transfer: t,
                carried: Vec::new(),
            },
        );
        g.same_as_whole("arrived");
        assert_eq!(g.replica.tree().heads_kept(), 1, "kept again once hashed");
    }
    // To another zone, and returned to `b`, the node it left.
    let elsewhere = Id::new(g.scope, 8_888).unwrap();
    let t = leave(&mut g, a, elsewhere);
    g.transfer(
        b,
        TransferRec::Return {
            transfer: t,
            reason: Name::new("souls:refused").unwrap(),
        },
    );
    g.same_as_whole("returned");
    assert_eq!(g.replica.tree().heads_kept(), 1);
}

/// #6675: Eden's open ground lists 2,226 children, and its record held every one's hash: each step a body took on it
/// re-sent 80 KB to every Soul that follows. Past `tree::CHUNK` children a node lists its chunks' hashes, so one body's
/// step changes its own record, its chunk's and its parent's below the root, whatever the number of its siblings. The
/// copy follows it by fetching those and the root's, the state hash is the seal's and the whole tree's, and a
/// checkpoint's records read the tree back.
#[test]
fn one_step_among_many_siblings_changes_its_chunk_not_every_siblings_hash() {
    use replica::effects::Refusal;
    use replica::sync::{Copy, Records, Served};
    use replica::tree::{CHUNK, Tree};
    const SIBLINGS: usize = 5 * CHUNK + 7;
    let mut g = Gen::new(6675);
    g.replica.tree_for_seal().chunk_children(true);
    let root = g.nodes[0];
    let create = |g: &mut Gen, parent: Id| {
        let node = g.id();
        let pose = g.pose(parent, None);
        let kind = g.kinds[0].clone();
        g.apply(
            parent,
            Change::Create {
                node,
                kind,
                pose,
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
        );
        g.nodes.push(node);
        node
    };
    let ground = create(&mut g, root);
    let bodies: Vec<Id> = (0..SIBLINGS).map(|_| create(&mut g, ground)).collect();
    let mut records = Records::default();
    records.keep(&g.replica.tree_for_seal().seal().unwrap());
    let mut copy = Copy::default();
    copy.sync(
        &[root],
        &mut Served {
            tree: g.replica.tree(),
            records: &records,
        },
    )
    .unwrap();
    for (round, body) in [bodies[0], bodies[SIBLINGS / 2], bodies[SIBLINGS - 1]]
        .into_iter()
        .enumerate()
    {
        let (parent, slot, _) = g.at(body);
        let pose = g.pose(parent, slot);
        let step = HandOff {
            node: body,
            at: g.seq as i64 * 50_000,
            from: Owner::Mover,
            to: Owner::Mover,
            pose,
            linear: Vec3::new(1_000_000, 0, 0),
            angular: Vec3::ZERO,
        };
        g.apply(body, Change::Motion(step));
        let sealed = g.replica.tree_for_seal().seal().unwrap();
        records.keep(&sealed);
        let s = copy
            .sync(
                &[root],
                &mut Served {
                    tree: g.replica.tree(),
                    records: &records,
                },
            )
            .unwrap();
        // The root's record, then below it the ground's, the body's chunk's and the body's own.
        assert_eq!(s.fetched, 4, "round {round}: {} records fetched", s.fetched);
        assert!(
            s.got < 8 * 1024,
            "round {round}: a step fetched {} B among {SIBLINGS} siblings",
            s.got
        );
        let t = g.replica.tree_for_seal();
        assert_eq!(t.state_hashes().unwrap(), t.state_hashes_whole().unwrap());
        assert_eq!(
            t.state_hashes()
                .unwrap()
                .into_iter()
                .collect::<BTreeMap<_, _>>(),
            sealed.hashes()
        );
    }
    // A checkpoint's records read the tree back, chunks and all.
    let whole = g.replica.tree().seal_whole().unwrap();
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
    // Read back chunked, as it was written.
    assert_eq!(
        back.state_hashes_whole().unwrap(),
        g.replica.tree().state_hashes_whole().unwrap()
    );
    assert_eq!(
        back.children(back.handle(ground).unwrap()).unwrap().len(),
        SIBLINGS
    );
}

/// #6687: the zone's root held its fields in its own record (Eden's calendar offsets, about 5 KB), so every step
/// below it re-sent them to each Soul that follows. A field of `tree::FIELD_APART` bytes or more is a record of its
/// own: a step below changes its node's short record, never the field's. The rule reads the field alone: a private
/// child under a public node leaves the public record as it was. The state hash is the seal's and the whole tree's at
/// each step, the copy reads the field through key 0, and a checkpoint's records read the tree back with its fields
/// apart.
#[test]
fn a_step_below_a_node_does_not_resend_its_larger_fields() {
    use replica::effects::Refusal;
    use replica::encode::decode;
    use replica::sync::{Copy, Records, Served};
    use replica::tree::{FIELD_APART, Tree};
    const WIDE: u64 = 62;
    const SMALL: u64 = 66;
    let wide = Value::Bytes(vec![7; 4 * FIELD_APART]);
    let mut g = Gen::new(6687);
    g.replica.tree_for_seal().hold_fields_apart(true);
    let root = g.nodes[0];
    for (field, to) in [(WIDE, wide.clone()), (SMALL, Value::Uint(3))] {
        g.apply(
            root,
            Change::Set {
                node: root,
                field,
                to,
                by: None,
            },
        );
    }
    let create = |g: &mut Gen, parent: Id, audience: Audience, fields: BTreeMap<u64, Value>| {
        let node = g.id();
        let pose = g.pose(parent, None);
        let kind = g.kinds[0].clone();
        g.apply(
            parent,
            Change::Create {
                node,
                kind,
                pose,
                audience,
                fields,
            },
        );
        g.nodes.push(node);
        node
    };
    // A node's record as a whole seal gives it.
    let record_of = |g: &mut Gen, node: Id| -> Vec<u8> {
        let sealed = g.replica.tree_for_seal().seal_whole().unwrap();
        sealed
            .ids
            .iter()
            .zip(&sealed.nodes)
            .find(|((id, n), _)| *id == node && *n == 0)
            .map(|(_, (_, b))| b.clone())
            .unwrap()
    };
    let ground = create(
        &mut g,
        root,
        Audience::Everyone,
        BTreeMap::from([(WIDE, wide.clone())]),
    );
    g.same_as_whole("the ground made");
    let Value::Map(m) = decode(&record_of(&mut g, ground)).unwrap().value else {
        panic!("a record is a map")
    };
    assert!(
        m.contains_key(&0) && !matches!(m.get(&6), Some(Value::Map(f)) if f.contains_key(&WIDE)),
        "a node's wide field is apart, children or none"
    );
    let public = record_of(&mut g, ground);
    let someone = g.id();
    create(&mut g, ground, Audience::Of(someone), BTreeMap::new());
    g.same_as_whole("a private child");
    assert_eq!(
        record_of(&mut g, ground),
        public,
        "a private child leaves the public record as it was"
    );
    let body = create(&mut g, ground, Audience::Everyone, BTreeMap::new());
    g.same_as_whole("a public child");
    let mut records = Records::default();
    records.keep(&g.replica.tree_for_seal().seal().unwrap());
    let mut copy = Copy::default();
    copy.sync(
        &[root],
        &mut Served {
            tree: g.replica.tree(),
            records: &records,
        },
    )
    .unwrap();
    for round in 0..3 {
        let (parent, slot, _) = g.at(body);
        let pose = g.pose(parent, slot);
        let step = HandOff {
            node: body,
            at: g.seq as i64 * 50_000,
            from: Owner::Mover,
            to: Owner::Mover,
            pose,
            linear: Vec3::new(1_000_000, 0, 0),
            angular: Vec3::ZERO,
        };
        g.apply(body, Change::Motion(step));
        let sealed = g.replica.tree_for_seal().seal().unwrap();
        records.keep(&sealed);
        let s = copy
            .sync(
                &[root],
                &mut Served {
                    tree: g.replica.tree(),
                    records: &records,
                },
            )
            .unwrap();
        // The root's record, the ground's and the body's: no field's record.
        assert_eq!(s.fetched, 3, "round {round}: {} records fetched", s.fetched);
        assert!(
            s.got < 3 * FIELD_APART as u64,
            "round {round}: a step fetched {} B beside two nodes' {} B fields",
            s.got,
            4 * FIELD_APART
        );
        let t = g.replica.tree_for_seal();
        assert_eq!(t.state_hashes().unwrap(), t.state_hashes_whole().unwrap());
        assert_eq!(
            t.state_hashes()
                .unwrap()
                .into_iter()
                .collect::<BTreeMap<_, _>>(),
            sealed.hashes()
        );
    }
    // The copy reads the root's fields where they are: the small one in its record, the wide one through key 0.
    let held = copy.record(&copy.roots()[&root]).unwrap();
    let Value::Map(m) = decode(held).unwrap().value else {
        panic!("a record is a map")
    };
    assert_eq!(copy.field(&m, WIDE), Some(wide.clone()));
    assert_eq!(copy.field(&m, SMALL), Some(Value::Uint(3)));
    // A checkpoint's records read the tree back with its fields apart, as written.
    let whole = g.replica.tree().seal_whole().unwrap();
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
    let mut back = Tree::unseal(&audiences, &mut |h| {
        all.get(h).cloned().ok_or(Refusal {
            name: "checkpoint-missing",
            detail: String::new(),
        })
    })
    .unwrap();
    assert_eq!(
        back.state_hashes().unwrap(),
        back.state_hashes_whole().unwrap()
    );
    assert_eq!(
        back.state_hashes_whole().unwrap(),
        g.replica.tree().state_hashes_whole().unwrap()
    );
}
