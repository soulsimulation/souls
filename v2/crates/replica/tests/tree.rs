//! The tree in memory (Engine v2 K2, #2646). Each `aN_` test is one acceptance box (A2's memory and A3's times are
//! the `tree` bench, `v2/tools/bench`); each test prints what it saw.

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, FIXTURE_HEADER, FIXTURES, Header,
    Part, Rest, State, TimerRec, TransferRec, fixture_bytes,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{FIXTURE_SCOPE_A, Id};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::tree::{Rules, Tree};
use replica::world_model::{
    Audience, Draft, End, FIXTURE_KINDS, FIXTURE_SCOPE_SOULS, FIXTURES as WORLDS, check,
    parse_kinds, parse_world, show,
};
use std::collections::{BTreeMap, BTreeSet};

fn ee(n: u64) -> Id {
    Id::new(replica::ids::Scope([0xee; 16]), n).unwrap()
}

fn dd(n: u64) -> Id {
    Id::new(FIXTURE_SCOPE_SOULS, n).unwrap()
}

fn header() -> Header {
    Header::read(&fixture_bytes(FIXTURE_HEADER).unwrap()).unwrap()
}

fn part(name: &str) -> Part {
    let text = FIXTURES.iter().find(|(n, _)| *n == name).unwrap().1;
    Part::read(&fixture_bytes(text).unwrap()).unwrap()
}

/// T2's fixture kinds as `commit` checks them, and the Souls T6's fixtures name.
fn rules() -> Rules {
    Rules {
        kinds: parse_kinds(FIXTURE_KINDS).unwrap(),
        souls: [dd(100), dd(101)].into(),
        audiences: BTreeMap::new(),
    }
}

fn kind(h: &Header, plain: &str) -> Name {
    h.kinds
        .iter()
        .find(|k| k.as_str().starts_with(&format!("{plain}@")))
        .unwrap()
        .clone()
}

/// The base world of T6's fixtures in a tree: a room under the root, a body in it holding a cup, a key and a crate.
fn base() -> (Header, Tree) {
    let h = header();
    let mut t = Tree::start(h.zone, kind(&h, "souls:place"));
    t.commit(&h, &part("0-base"), &rules()).unwrap();
    (h, t)
}

fn sorted(d: &Draft) -> Draft {
    let mut d = d.clone();
    d.nodes.sort_by_key(|n| n.id);
    d.links.sort_by_key(|l| l.id);
    d
}

#[test]
fn a1_t2s_fixtures_load_and_pass_t2s_check() {
    let kinds = parse_kinds(FIXTURE_KINDS).unwrap();
    for (name, text) in WORLDS {
        let draft = parse_world(&kinds, text).unwrap();
        let (tree, rules) = Tree::load(&draft).unwrap_or_else(|r| panic!("{name}: {r}"));
        let back = tree.to_draft(&rules);
        let world = check(&back).unwrap_or_else(|r| panic!("{name}: {r}"));
        assert_eq!(
            back,
            sorted(&draft),
            "{name}: the tree holds the world as written"
        );
        println!(
            "A1: {name}: {} nodes and {} links loaded through commit; T2's check passes ({} nodes, {} links)",
            tree.counts().0,
            tree.counts().1,
            world.node_count(),
            world.link_count()
        );
    }
}

#[test]
fn t6s_fixtures_give_the_harness_state_hashes_through_the_tree() {
    let h = header();
    let start = State::start(h.zone, kind(&h, "souls:place"));
    let mut s0 = start.clone();
    s0.apply(&h, &part("0-base")).unwrap();
    for (name, _) in FIXTURES {
        let p = part(name);
        let mut s = if name == "0-base" {
            start.clone()
        } else {
            s0.clone()
        };
        s.apply(&h, &p).unwrap();
        let mut t = if name == "0-base" {
            Tree::start(h.zone, kind(&h, "souls:place"))
        } else {
            base().1
        };
        t.apply(&h, &p).unwrap();
        assert_eq!(t.to_state(), s, "{name}: the tree's state is the harness's");
        let mut c = if name == "0-base" {
            Tree::start(h.zone, kind(&h, "souls:place"))
        } else {
            base().1
        };
        let committed = c
            .commit(&h, &p, &rules())
            .map_or_else(|r| r.to_string(), |()| "commits".into());
        println!(
            "T6 {name}: state {} through the tree and the harness; {committed}",
            s.hash().unwrap()
        );
    }
}

fn pose(parent: Id, slot: Option<u64>) -> Pose {
    Pose {
        frame: Frame { node: parent, slot },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: if slot.is_some() {
            Support::Slot
        } else {
            Support::Surface {
                surface: parent,
                height: 0,
            }
        },
    }
}

fn effect(sequence: u64, node: Id, changes: Vec<Change>) -> Effect {
    Effect {
        envelope: Envelope {
            sequence,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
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
    }
}

/// A part of `effects`, through its bytes, naming the fixtures' header.
fn part_of(h: &Header, effects: Vec<Effect>) -> Part {
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(h.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    Part::read(&encode(&v).unwrap()).unwrap()
}

#[test]
fn a4_a_handle_to_a_reused_slot_fails_and_a_remove_takes_its_links_from_the_far_ends() {
    let (h, mut t) = base();
    let next = t.to_state().next;
    let (room, key, crate_) = (ee(1), ee(6), ee(7));
    let old = t.handle(key).unwrap();
    // The key, linked to the crate (owned by the key) and owned by Soul 101 (owned by the key's end).
    let link = |l, ends, owner| Change::Link {
        link: ee(l),
        ty: Name::new("souls:tied-to").unwrap(),
        ends,
        owner,
        audience: Audience::Everyone,
    };
    let p = part_of(
        &h,
        vec![effect(
            next,
            key,
            vec![
                link(20, [key, crate_], End::First),
                link(21, [dd(101), key], End::Second),
            ],
        )],
    );
    t.commit(&h, &p, &rules()).unwrap();
    let at = |t: &Tree, end: Id| {
        t.links_at(end)
            .iter()
            .map(|e| show(e.link))
            .collect::<Vec<_>>()
    };
    println!(
        "A4: before: links at the crate {:?}, at Soul 101 {:?}",
        at(&t, crate_),
        at(&t, dd(101))
    );
    assert_eq!(at(&t, crate_), ["ee:20"]);
    assert_eq!(at(&t, dd(101)), ["ee:21"]);

    t.commit(
        &h,
        &part_of(
            &h,
            vec![effect(next + 1, key, vec![Change::Remove { node: key }])],
        ),
        &rules(),
    )
    .unwrap();
    println!(
        "A4: the key removed: links at the crate {:?}, at Soul 101 {:?}",
        at(&t, crate_),
        at(&t, dd(101))
    );
    assert!(at(&t, crate_).is_empty() && at(&t, dd(101)).is_empty());
    assert!(t.link(ee(20)).is_none() && t.link(ee(21)).is_none());

    let create = Change::Create {
        node: ee(30),
        kind: kind(&h, "souls:cup"),
        pose: pose(room, None),
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    t.commit(
        &h,
        &part_of(&h, vec![effect(next + 2, room, vec![create])]),
        &rules(),
    )
    .unwrap();
    let new = t.handle(ee(30)).unwrap();
    println!("A4: old handle {old:?}, new node in the same slot {new:?}");
    assert_ne!(old, new, "the slot is reused under a new generation");
    assert!(t.node(old).is_none(), "the old handle fails");
    assert_eq!(t.node(new).unwrap().id(), ee(30));
}

#[test]
fn a3_listing_reads_one_node_and_no_link() {
    let (_, t) = base();
    let body = t.handle(ee(2)).unwrap();
    t.reset_reads();
    let links = t.links_of(body).unwrap();
    let children = t.children(body).unwrap();
    println!(
        "A3: the body's links {:?} and children {:?}: (node reads, link reads) = {:?}",
        links
            .iter()
            .map(|e| format!("{} {} {}", show(e.link), t.ty(e).as_str(), show(e.other)))
            .collect::<Vec<_>>(),
        children.len(),
        t.reads()
    );
    assert_eq!(t.reads(), (2, 0));
    t.reset_reads();
    let at_soul = t.links_at(dd(100));
    assert_eq!(at_soul.len(), 2);
    assert_eq!(
        t.reads(),
        (0, 0),
        "a Soul's links are read from its index alone"
    );
}

#[test]
fn a_refused_part_leaves_the_tree_as_it_was_and_commit_checks_each_change() {
    let (h, mut t) = base();
    let before = t.to_state();
    let next = before.next;
    let (room, body, crate_) = (ee(1), ee(2), ee(7));
    let set = |node, to: i64, by| Change::Set {
        node,
        field: 1,
        to: Value::Uint(to as u64),
        by: Some(by),
    };
    let cases: Vec<(&str, Vec<Effect>)> = vec![
        (
            "a create then a refusal",
            vec![
                effect(
                    next,
                    room,
                    vec![Change::Create {
                        node: ee(40),
                        kind: kind(&h, "souls:cup"),
                        pose: pose(room, None),
                        audience: Audience::Everyone,
                        fields: BTreeMap::new(),
                    }],
                ),
                effect(
                    next + 1,
                    room,
                    vec![
                        Change::Remove { node: room },
                        Change::Remove { node: crate_ },
                    ],
                ),
            ],
        ),
        (
            "a room in a hand",
            vec![effect(
                next,
                body,
                vec![Change::Create {
                    node: ee(41),
                    kind: kind(&h, "souls:room"),
                    pose: pose(body, Some(1)),
                    audience: Audience::Everyone,
                    fields: BTreeMap::new(),
                }],
            )],
        ),
        (
            "a self-link",
            vec![effect(
                next,
                body,
                vec![Change::Link {
                    link: ee(42),
                    ty: Name::new("souls:likes").unwrap(),
                    ends: [body, body],
                    owner: End::First,
                    audience: Audience::Everyone,
                }],
            )],
        ),
        (
            "a pour that does not balance",
            vec![effect(next, crate_, vec![set(crate_, 750, -250)])],
        ),
        (
            "a link to an end that is not here",
            vec![effect(
                next,
                body,
                vec![Change::Link {
                    link: ee(43),
                    ty: Name::new("souls:likes").unwrap(),
                    ends: [body, Id::new(FIXTURE_SCOPE_A, 9).unwrap()],
                    owner: End::First,
                    audience: Audience::Everyone,
                }],
            )],
        ),
    ];
    for (what, effects) in cases {
        let r = t.commit(&h, &part_of(&h, effects), &rules()).unwrap_err();
        println!("refused, {what}: {r}");
        assert_eq!(t.to_state(), before, "{what}: nothing changed");
    }
    let _: BTreeSet<Id> = BTreeSet::new();
}

#[test]
fn removing_a_node_drops_its_subtrees_timers_in_the_same_commit() {
    // K2b (#3132): no clears are written; the remove alone drops them, as the harness's state does.
    let (h, mut t) = base();
    let mut s = State::start(h.zone, kind(&h, "souls:place"));
    s.apply(&h, &part("0-base")).unwrap();
    let (room, body, cup) = (ee(1), ee(2), ee(4));
    let next = t.to_state().next;
    let timers = |sequence, node, timer, due| {
        let mut e = effect(sequence, node, vec![]);
        e.body = Body::Timers(vec![TimerRec::Set {
            timer,
            due,
            name: Name::new("souls:ring").unwrap(),
        }]);
        e
    };
    let set = part_of(
        &h,
        vec![
            timers(next, body, ee(50), 9),
            timers(next + 1, cup, ee(51), 3),
            timers(next + 2, room, ee(52), 5),
        ],
    );
    t.commit(&h, &set, &rules()).unwrap();
    s.apply(&h, &set).unwrap();
    let pending = t.to_state();

    // A refused part puts the dropped timers back.
    let refused = part_of(
        &h,
        vec![
            effect(next + 3, body, vec![Change::Remove { node: body }]),
            effect(next + 9, room, vec![]),
        ],
    );
    let r = t.commit(&h, &refused, &rules()).unwrap_err();
    assert_eq!(t.to_state(), pending, "refused ({r}): the timers are back");

    let remove = part_of(
        &h,
        vec![effect(next + 3, body, vec![Change::Remove { node: body }])],
    );
    t.commit(&h, &remove, &rules()).unwrap();
    s.apply(&h, &remove).unwrap();
    let after = t.to_state();
    assert_eq!(after, s, "the tree's state is the harness's");
    assert_eq!(
        after.timers.keys().copied().collect::<Vec<_>>(),
        [ee(52)],
        "the body's and the cup's timers went with them; the room's stays"
    );
    println!(
        "K2b: removing the body (holding the cup) dropped {} of {} timers, with no clears written",
        pending.timers.len() - after.timers.len(),
        pending.timers.len()
    );
}

/// souls#7956: a world restarted from a checkpoint read its pending timers back without their index by node, so every
/// node removed after the restart left its timers behind (Eden's audit: 28 `timer-orphan` faults each pass, a loose
/// thing's end timer each). Read back from its checkpoint, a tree's remove drops the subtree's timers as before it.
#[test]
fn a_remove_after_a_restart_from_a_checkpoint_drops_the_subtrees_timers() {
    let (h, mut t) = base();
    let (room, body, cup) = (ee(1), ee(2), ee(4));
    let next = t.to_state().next;
    let timers = |sequence, node, timer| {
        let mut e = effect(sequence, node, vec![]);
        e.body = Body::Timers(vec![TimerRec::Set {
            timer,
            due: 7,
            name: Name::new("souls:ring").unwrap(),
        }]);
        e
    };
    t.commit(
        &h,
        &part_of(
            &h,
            vec![
                timers(next, body, ee(50)),
                timers(next + 1, cup, ee(51)),
                timers(next + 2, room, ee(52)),
            ],
        ),
        &rules(),
    )
    .unwrap();
    // The checkpoint, and the tree read back from it, as a restart reads it.
    let whole = t.seal_whole().unwrap();
    let mut all = BTreeMap::new();
    for (hash, b) in &whole.nodes {
        all.insert(hash.to_bytes(), b.clone());
    }
    for (_, hash, b) in &whole.audiences {
        all.insert(hash.to_bytes(), b.clone());
    }
    let audiences: Vec<_> = whole
        .audiences
        .iter()
        .map(|(a, hash, _)| (*a, hash.to_bytes()))
        .collect();
    let mut back = Tree::unseal(&audiences, &mut |hash| {
        all.get(hash).cloned().ok_or(replica::effects::Refusal {
            name: "checkpoint-missing",
            detail: String::new(),
        })
    })
    .unwrap();
    assert_eq!(back.timers().len(), 3, "the checkpoint holds the timers");
    back.commit(
        &h,
        &part_of(
            &h,
            vec![effect(next + 3, body, vec![Change::Remove { node: body }])],
        ),
        &rules(),
    )
    .unwrap();
    let orphans: Vec<Id> = back
        .timers()
        .iter()
        .filter(|(_, s)| back.handle(s.node).is_none())
        .map(|(i, _)| *i)
        .collect();
    assert_eq!(orphans, Vec::<Id>::new(), "no timer is left on a node gone");
    assert_eq!(
        back.timers().keys().copied().collect::<Vec<_>>(),
        [ee(52)],
        "the body's and the cup's timers went with them; the room's stays"
    );
    assert_eq!(back.clear_orphan_timers(), Vec::new(), "nothing to clear");
}

/// souls#7956: a subtree that leaves for another zone and settles there is gone from this one, and its timers with it,
/// as a remove's are; the harness's state says the same.
#[test]
fn a_subtree_settled_elsewhere_ends_its_timers_here() {
    let (h, mut t) = base();
    let mut s = State::start(h.zone, kind(&h, "souls:place"));
    s.apply(&h, &part("0-base")).unwrap();
    let (room, body, cup) = (ee(1), ee(2), ee(4));
    let next = t.to_state().next;
    let mut timer = effect(next, cup, vec![]);
    timer.body = Body::Timers(vec![TimerRec::Set {
        timer: ee(51),
        due: 7,
        name: Name::new("souls:ring").unwrap(),
    }]);
    let mut room_timer = effect(next + 1, room, vec![]);
    room_timer.body = Body::Timers(vec![TimerRec::Set {
        timer: ee(52),
        due: 7,
        name: Name::new("souls:ring").unwrap(),
    }]);
    let transfer = ee(60);
    let mut leave = effect(next + 2, cup, vec![]);
    leave.body = Body::Transfer(TransferRec::Leave {
        transfer,
        node: cup,
        lineage: h.lineage,
        zone: ee(99),
        pose: pose(ee(99), None),
    });
    let mut settle = effect(next + 3, body, vec![]);
    settle.body = Body::Transfer(TransferRec::Settle { transfer });
    let p = part_of(&h, vec![timer, room_timer, leave]);
    t.commit(&h, &p, &rules()).unwrap();
    s.apply(&h, &p).unwrap();
    assert_eq!(t.timers().len(), 2, "in flight, the cup's timer waits");
    let p = part_of(&h, vec![settle]);
    t.commit(&h, &p, &rules()).unwrap();
    s.apply(&h, &p).unwrap();
    assert_eq!(
        t.timers().keys().copied().collect::<Vec<_>>(),
        [ee(52)],
        "the cup's timer went with it; the room's stays"
    );
    assert_eq!(t.to_state(), s, "the tree's state is the harness's");
}

/// T6's fixture header, for another zone of the same world: where a carried subtree lands.
fn header_of_zone(zone: Id) -> Header {
    let Value::Map(mut m) = replica::encode::decode(&fixture_bytes(FIXTURE_HEADER).unwrap())
        .unwrap()
        .value
    else {
        panic!("a header")
    };
    m.insert(4, zone.to_value());
    Header::read(&encode(&Value::Map(m)).unwrap()).unwrap()
}

/// souls#7987: a thing carried to another zone takes its pending timers with it. While in flight its flight names
/// them, a restart in flight included; the zone it lands in files them again with the same ids and due times, so
/// they fall due on the tick they would have at home; the zone it left drops them when it settles, and one taken
/// back keeps them. The reference state agrees with the tree throughout.
#[test]
fn a_carried_things_timers_travel_with_it_and_fall_due_as_at_home() {
    let (h, mut t) = base();
    let mut s = State::start(h.zone, kind(&h, "souls:place"));
    s.apply(&h, &part("0-base")).unwrap();
    let (room, cup) = (ee(1), ee(4));
    let due = 7_000_000;
    let next = t.to_state().next;
    let ring = Name::new("souls:ring").unwrap();
    let set = |sequence, node, timer| {
        let mut e = effect(sequence, node, vec![]);
        e.body = Body::Timers(vec![TimerRec::Set {
            timer,
            due,
            name: ring.clone(),
        }]);
        e
    };
    let commit = |t: &mut Tree, s: &mut State, effects: Vec<Effect>| {
        let p = part_of(&h, effects);
        t.commit(&h, &p, &rules()).unwrap();
        s.apply(&h, &p).unwrap();
        assert_eq!(t.to_state(), *s, "the tree's state is the reference's");
    };
    commit(
        &mut t,
        &mut s,
        vec![set(next, cup, ee(51)), set(next + 1, room, ee(52))],
    );
    let elsewhere = header_of_zone(ee(200));
    let leave = |sequence, transfer| {
        let mut e = effect(sequence, cup, vec![]);
        e.body = Body::Transfer(TransferRec::Leave {
            transfer,
            node: cup,
            lineage: elsewhere.lineage,
            zone: elsewhere.zone,
            pose: pose(elsewhere.zone, None),
        });
        e
    };
    let after = |sequence, transfer, rec: TransferRec| {
        let _ = transfer;
        let mut e = effect(sequence, ee(2), vec![]);
        e.body = Body::Transfer(rec);
        e
    };

    // Taken back: it lands with its timer, due as it was.
    commit(&mut t, &mut s, vec![leave(next + 2, ee(60))]);
    assert_eq!(
        t.flight(ee(60))
            .unwrap()
            .timers
            .keys()
            .copied()
            .collect::<Vec<_>>(),
        [ee(51)],
        "in flight, the flight names its timer"
    );
    commit(
        &mut t,
        &mut s,
        vec![after(
            next + 3,
            ee(60),
            TransferRec::Return {
                transfer: ee(60),
                reason: Name::new("souls:refused").unwrap(),
            },
        )],
    );
    assert_eq!(t.timers()[&ee(51)].due, due, "back, the timer is as it was");

    // Carried for good: the flight names its timer, across a restart in flight too.
    commit(&mut t, &mut s, vec![leave(next + 4, ee(61))]);
    let flight = t.flight(ee(61)).unwrap();
    assert_eq!(flight, s.in_flight[&ee(61)], "the reference's flight");
    let whole = t.seal_whole().unwrap();
    let mut all = BTreeMap::new();
    for (hash, b) in &whole.nodes {
        all.insert(hash.to_bytes(), b.clone());
    }
    for (_, hash, b) in &whole.audiences {
        all.insert(hash.to_bytes(), b.clone());
    }
    let audiences: Vec<_> = whole
        .audiences
        .iter()
        .map(|(a, hash, _)| (*a, hash.to_bytes()))
        .collect();
    let mut back = Tree::unseal(&audiences, &mut |hash| {
        all.get(hash).cloned().ok_or(replica::effects::Refusal {
            name: "checkpoint-missing",
            detail: String::new(),
        })
    })
    .unwrap();
    assert_eq!(
        back.flight(ee(61)),
        Some(flight.clone()),
        "restarted in flight"
    );

    // It lands in the other zone, which files its timer again: the same id, node and due time.
    let mut there = Tree::start(elsewhere.zone, kind(&elsewhere, "souls:place"));
    let mut there_s = State::start(elsewhere.zone, kind(&elsewhere, "souls:place"));
    let n = &flight.nodes[&cup];
    let first = there.to_state().next;
    let mut arrive = effect(first, elsewhere.zone, vec![]);
    arrive.body = Body::Transfer(TransferRec::Arrive {
        transfer: ee(61),
        carried: vec![ChangeRec {
            change: Change::Create {
                node: cup,
                kind: n.kind.clone(),
                pose: flight.pose,
                audience: n.audience,
                fields: n.fields.clone(),
            },
            rest: Rest::new(),
        }],
    });
    let mut entries = vec![arrive];
    for (node, audience, body) in flight.timers_again() {
        let mut e = effect(first + entries.len() as u64, node, vec![]);
        e.envelope.audience = audience;
        e.body = body;
        entries.push(e);
    }
    let p = part_of(&elsewhere, entries);
    there.commit(&elsewhere, &p, &rules()).unwrap();
    there_s.apply(&elsewhere, &p).unwrap();
    assert_eq!(
        there.to_state(),
        there_s,
        "there, the tree's state is the reference's"
    );
    assert_eq!(
        there
            .timers()
            .iter()
            .map(|(i, t)| (*i, t.node, t.due))
            .collect::<Vec<_>>(),
        [(ee(51), cup, due)],
        "filed again there, due when it was due at home"
    );

    // The zone it left settles it, restarted or not: its timer is gone from there, the room's stays.
    let settle = after(next + 5, ee(61), TransferRec::Settle { transfer: ee(61) });
    back.commit(&h, &part_of(&h, vec![settle.clone()]), &rules())
        .unwrap();
    commit(&mut t, &mut s, vec![settle]);
    assert_eq!(back.to_state(), t.to_state(), "restarted or not, the same");
    assert_eq!(t.timers().keys().copied().collect::<Vec<_>>(), [ee(52)]);
}

/// souls#7987: a view that did not hold a thing's leave (nor its timer's set) is handed the subtree as it was in
/// flight; it lands with its pending timer, and the view holds what the world holds.
#[test]
fn a_subtree_a_view_carries_in_lands_with_its_timers() {
    let (h, mut world) = base();
    let (_, mut view) = base();
    let mut s = State::start(h.zone, kind(&h, "souls:place"));
    s.apply(&h, &part("0-base")).unwrap();
    let (room, cup) = (ee(1), ee(4));
    let next = world.to_state().next;
    let mut set = effect(next, cup, vec![]);
    set.body = Body::Timers(vec![TimerRec::Set {
        timer: ee(51),
        due: 9_000_000,
        name: Name::new("souls:ring").unwrap(),
    }]);
    let mut leave = effect(next + 1, cup, vec![]);
    leave.body = Body::Transfer(TransferRec::Leave {
        transfer: ee(60),
        node: cup,
        lineage: h.lineage,
        zone: h.zone,
        pose: pose(room, None),
    });
    let mut arrive = effect(next + 2, room, vec![]);
    arrive.body = Body::Transfer(TransferRec::Arrive {
        transfer: ee(60),
        carried: Vec::new(),
    });
    s.apply(&h, &part_of(&h, vec![set.clone(), leave.clone()]))
        .unwrap();
    let flight = s.in_flight[&ee(60)].clone();
    assert_eq!(flight.timers.len(), 1, "the flight holds the cup's timer");
    world
        .commit(&h, &part_of(&h, vec![set, leave, arrive.clone()]), &rules())
        .unwrap();
    view.apply_view(
        &h,
        &part_of(&h, vec![arrive]),
        &[(next, 2)],
        &[(next + 2, flight)],
    )
    .unwrap();
    assert_eq!(
        view.timers(),
        world.timers(),
        "the view holds the timer the world holds"
    );
    assert_eq!(view.to_state(), world.to_state());
}

#[test]
fn k18d_paired_transaction_refusals_keep_both_writers_and_prior_fields_unchanged() {
    use std::cell::Cell;
    let (header, mut tree) = base();
    let room = ee(1);
    let prior = part_of(
        &header,
        vec![effect(
            tree.next(),
            room,
            vec![Change::Set {
                node: room,
                field: 99,
                to: Value::Uint(1),
                by: None,
            }],
        )],
    );
    tree.commit(&header, &prior, &rules()).unwrap();
    let before = tree.to_state();
    let changes = part_of(
        &header,
        vec![effect(
            tree.next(),
            room,
            vec![Change::Set {
                node: room,
                field: 98,
                to: Value::Uint(7),
                by: None,
            }],
        )],
    );
    let live = Cell::new(0);
    let error = tree
        .commit_then(&header, &changes, &rules(), || {
            assert_eq!(live.get(), 0);
            Err::<(), _>(replica::effects::Refusal {
                name: "paired-refusal",
                detail: "the live writer refused".into(),
            })
        })
        .unwrap_err();
    assert_eq!(error.name, "paired-refusal");
    assert_eq!(tree.to_state(), before);
    assert_eq!(live.get(), 0);
    let invalid = part_of(
        &header,
        vec![effect(
            tree.next(),
            room,
            vec![Change::Set {
                node: ee(999_999),
                field: 98,
                to: Value::Uint(8),
                by: None,
            }],
        )],
    );
    assert!(
        tree.commit_then(&header, &invalid, &rules(), || {
            live.set(1);
            Ok(())
        })
        .is_err()
    );
    assert_eq!(
        live.get(),
        0,
        "invalid staged tree input never reaches the live writer"
    );
    assert_eq!(tree.to_state(), before);
    let mut ordinary = tree.frozen();
    ordinary.commit(&header, &changes, &rules()).unwrap();
    let committed = tree
        .commit_then(&header, &changes, &rules(), || {
            live.set(1);
            Ok(42)
        })
        .unwrap();
    assert_eq!(committed, 42);
    assert_eq!(live.get(), 1);
    assert_eq!(
        tree.to_state(),
        ordinary.to_state(),
        "the normal run wrapper keeps identical behavior"
    );
    assert_eq!(
        tree.node(tree.handle(room).unwrap()).unwrap().fields()[&99],
        Value::Uint(1),
        "an independently opened field survives"
    );
}
