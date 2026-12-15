//! #6491: pairs inside a group. A kind whose role stands in `pairs` pairs its members on its node in joining order
//! (0 and 1, 2 and 3; `replica::activity::F_PAIRS`), stands each pair at its own two places facing each other, and aims
//! each member's move at its partner on the beat. A held move (holding a hand) lasts while both stay; when one leaves,
//! only its partner's hold is let go, and the partner keeps its place, waiting; the next to join takes the free place
//! facing it and the two hold on the next beat. The same rule runs a move that ends by itself (a bow), not only a
//! dance. `cargo test -p sim pairs -- --nocapture`.

use std::collections::BTreeMap;

use replica::activity::{F_PAIRS, Node, RoleLink};
use replica::arrange::{Arrange, Facing, Shape};
use replica::bodies::{Class, Want};
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Rest};
use replica::ids::Id;
use replica::moves::Move;
use replica::pose::{Quat, Vec3};
use replica::time::{Mapping, Micros, Tempo, TickRate, Timeline};
use replica::world_model::Audience;

use super::{Near, PAIR, World, moves, n, part, world};

/// How far apart a pair's places stand, and its columns, µm.
const APART: i64 = 800_000;
/// A body's clearance across, µm: two standard radii.
const CLEAR: i64 = 2 * 280_000;

/// A one-hand move as content's, named `name`; held at its last phase when `held` (B's `hold_hand`).
fn one_hand(name: &str, held: bool) -> Move {
    let mut mv = moves()
        .into_iter()
        .find(|m| m.claims == vec![Want::One(Class::Manipulator)])
        .expect("a move of one hand");
    mv.name = n(name);
    mv.contact = n("souls:hand-left");
    mv.phases.last_mut().expect("a phase").held = held;
    mv
}

/// The pair as a group on the beat whose second role, of `most` places, stands in pairs facing each other; its first,
/// a lead with no place of its own, stands in them too. Each role's move is `mv`.
fn paired(w: &mut World, mv: &str, most: u64) {
    let k = w.acts.kinds.get_mut(&n(PAIR)).expect("the pair");
    k.most = usize::try_from(most).unwrap() + 1;
    k.beat = true;
    k.roles[1].shape = Some(Arrange {
        shape: Shape::Pairs,
        apart: Some(APART),
        row: None,
        facing: Facing::Partner,
    });
    k.roles[1].link = Some(RoleLink {
        ty: n("test:second"),
        soul: false,
        on: "test:book".into(),
        most: Some(most),
    });
    for r in &mut k.roles {
        r.mv = Some(n(mv));
    }
}

type At = BTreeMap<Id, Vec3>;

impl World {
    /// Body 0 proposes the group, joins it as its lead, bodies `1..k` join any place, and it starts.
    fn group_of(&mut self, k: usize, at: Micros) -> Id {
        let ask = self.ask(0, at);
        let act = self
            .acts
            .propose(&mut self.tree, &mut self.mint, ask, &n(PAIR), self.root)
            .expect("proposed");
        for who in 0..k {
            self.join_any(
                who,
                act,
                if who == 0 { "test:first" } else { "souls:any" },
                at,
            );
        }
        let ask = self.ask(0, at);
        self.acts
            .start(&mut self.tree, &mut self.c, ask, act)
            .expect("started");
        act
    }

    fn join_any(&mut self, who: usize, act: Id, place: &str, at: Micros) {
        let ask = self.ask(who, at);
        let body = self.bodies[who];
        self.acts
            .join(
                &mut self.tree,
                &mut self.mint,
                &mut self.c,
                ask,
                body,
                act,
                &n(place),
                1,
            )
            .expect("joined");
    }

    /// The places still to take, each taken at once: the bodies given one, with the facing each was given.
    fn take_pairs(&mut self, at: &mut At) -> BTreeMap<Id, Quat> {
        let root = self.root;
        let todo = self.acts.pending_places(
            |b| at.get(&b).map(|p| (root, *p)),
            |_| replica::kinds::sizes::Size::Standard,
            |_, _| Vec::new(),
            |_, _, _| true,
        );
        let mut out = BTreeMap::new();
        for t in &todo {
            at.insert(t.1, t.4);
            self.acts.placed(t.0, t.1);
            out.insert(t.1, t.5);
        }
        out
    }

    /// The roles' moves on the beat at `at`, with `library`.
    fn on_beat(&mut self, library: &[Move], at: Micros) {
        let refused = self.acts.begin_moves(
            &mut self.tree,
            &mut self.c,
            &mut self.moves,
            &mut self.due,
            &mut self.mint,
            library,
            &Near,
            &Timeline::start(
                Mapping::new(0, 0, 1, 1).expect("rate one"),
                TickRate::new(0, 0, 20).expect("20 a second"),
                Tempo::per_minute(0, 0, 120).expect("120 a minute"),
            )
            .expect("a line"),
            at,
        );
        assert!(refused.is_empty(), "{refused:?}");
    }

    /// Each member's move running now: its target and its start, by body.
    fn aimed(&self, act: Id) -> BTreeMap<Id, (Id, Micros)> {
        self.acts.live[&act]
            .moves
            .iter()
            .filter_map(|(b, i)| self.moves.record(*i).map(|r| (*b, (r.target, r.start))))
            .collect()
    }

    /// `who`'s membership link of `act` goes from the tree and nothing else changes, as a log that lost it would
    /// leave it: the node still names it a member and a partner.
    fn drop_membership(&mut self, who: usize, act: Id, at: Micros) {
        let link = self.acts.live[&act]
            .node
            .members
            .iter()
            .find(|m| m.body == self.bodies[who])
            .expect("a member")
            .link;
        let header = self.acts.header.clone();
        let e = Effect {
            envelope: Envelope {
                sequence: self.tree.to_state().next,
                at,
                cause: Cause::World,
                actor: Actor::World,
                audience: Audience::Everyone,
                node: act,
            },
            body: Body::Changes(vec![ChangeRec {
                change: Change::Unlink { link },
                rest: Rest::new(),
            }]),
            events: None,
            rest: Rest::new(),
        };
        self.tree
            .commit(&header, &part(&header, &[e]), &self.acts.rules)
            .expect("unlinked");
    }

    /// The activity's node as the tree holds it.
    fn node_of(&self, act: Id) -> Node {
        Node::from_fields(&self.tree.to_state().nodes[&act].fields).expect("an activity node")
    }
}

fn apart(a: Vec3, b: Vec3) -> i64 {
    let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    i64::try_from((dx * dx + dz * dz).isqrt()).unwrap()
}

/// Whether a body standing at `p` turned by `q` faces `to` (a body faces its +x turned by its facing).
fn faces(p: Vec3, q: Quat, to: Vec3) -> bool {
    let f = q.rotate(Vec3::new(1_000_000, 0, 0)).expect("a turn");
    let (dx, dz) = (to.x - p.x, to.z - p.z);
    let dot = i128::from(f.x) * i128::from(dx) + i128::from(f.z) * i128::from(dz);
    let cross = i128::from(f.x) * i128::from(dz) - i128::from(f.z) * i128::from(dx);
    dot > 0 && cross.abs() * 50 < dot
}

/// A1 and A2. Eight join and stand as four pairs, partners facing across `APART`, each pair apart from the others, and
/// on one beat each holds its partner's hand (its move aimed at its partner, held). One leaves: only its partner's
/// hand is let go, at once, and that partner keeps its place, waiting, while the other three pairs hold on. A ninth
/// joins, takes the free place facing it, and on the next beat the two hold hands. The node says who is whose partner
/// at every step.
#[test]
fn i6491_eight_stand_as_four_facing_pairs_holding_hands_and_one_left_waits_for_a_joiner() {
    let mut w = world(9, 0x91);
    paired(&mut w, "souls:hold_hand", 11);
    let hold = [one_hand("souls:hold_hand", true)];
    let b = w.bodies.clone();
    let mut at: At = b
        .iter()
        .map(|x| (*x, w.c.body(*x).expect("a body").pose.position))
        .collect();
    let act = w.group_of(8, 1_000);
    let pairs: Vec<_> = (0..4)
        .map(|k| [Some(b[2 * k]), Some(b[2 * k + 1])])
        .collect();
    assert_eq!(
        w.acts.live[&act].node.pairs, pairs,
        "paired in joining order"
    );
    assert_eq!(
        w.node_of(act).pairs,
        pairs,
        "the pairs are a fact on the node"
    );
    assert!(w.tree.to_state().nodes[&act].fields.contains_key(&F_PAIRS));

    // Four facing pairs.
    let facing = w.take_pairs(&mut at);
    assert_eq!(facing.len(), 8, "every member takes its place");
    for k in 0..4 {
        let (p, q) = (b[2 * k], b[2 * k + 1]);
        assert!((apart(at[&p], at[&q]) - APART).abs() <= 2_000, "pair {k}");
        assert!(
            faces(at[&p], facing[&p], at[&q]),
            "pair {k}: the first faces its partner"
        );
        assert!(
            faces(at[&q], facing[&q], at[&p]),
            "pair {k}: the second faces its partner"
        );
    }
    for (i, x) in b[..8].iter().enumerate() {
        for y in &b[i + 1..8] {
            assert!(apart(at[x], at[y]) >= CLEAR, "two members too near");
        }
    }

    // On one beat each holds its partner's hand.
    w.on_beat(&hold, 2_000);
    let aimed = w.aimed(act);
    assert_eq!(aimed.len(), 8, "{aimed:?}");
    let start = aimed[&b[0]].1;
    for (body, (target, s)) in &aimed {
        assert_eq!(Some(*target), w.acts.live[&act].node.partner(*body));
        assert_eq!(*s, start, "one beat for all");
    }
    // Held: the next beats begin nothing new.
    w.on_beat(&hold, 3_000_000);
    assert_eq!(w.aimed(act), aimed, "the holds hold");

    // Body 3 leaves: body 2's hand is free at once; the others hold on; body 2 keeps its place, with no partner.
    let place_of_3 = at[&b[3]];
    let left = 4_000_000;
    assert_eq!(w.leave(3, act, left), left, "let go at once");
    let aimed = w.aimed(act);
    assert!(
        !aimed.contains_key(&b[2]) && !aimed.contains_key(&b[3]),
        "{aimed:?}"
    );
    assert_eq!(aimed.len(), 6, "the other three pairs hold on");
    assert_eq!(w.acts.members(act).expect("live").len(), 7, "body 2 stays");
    assert_eq!(w.node_of(act).partner(b[2]), None);
    assert_eq!(w.node_of(act).pairs[1], [Some(b[2]), None]);
    assert!(
        w.take_pairs(&mut at).is_empty(),
        "nobody is walked by a leave"
    );
    w.on_beat(&hold, 5_000_000);
    assert!(!w.aimed(act).contains_key(&b[2]), "body 2 waits");

    // Body 8 joins: it takes the free place facing body 2, and on the next beat the two hold hands.
    w.join_any(8, act, "souls:any", 6_000_000);
    assert_eq!(w.node_of(act).pairs[1], [Some(b[2]), Some(b[8])]);
    let moved = w.take_pairs(&mut at);
    assert_eq!(
        moved.keys().copied().collect::<Vec<_>>(),
        vec![b[8]],
        "only the joiner walks"
    );
    assert_eq!(at[&b[8]], place_of_3, "to the free place");
    assert!(faces(at[&b[8]], moved[&b[8]], at[&b[2]]));
    w.on_beat(&hold, 7_000_000);
    let aimed = w.aimed(act);
    assert_eq!(aimed.len(), 8);
    assert_eq!(aimed[&b[2]].0, b[8]);
    assert_eq!(aimed[&b[8]].0, b[2]);
    assert_eq!(aimed[&b[2]].1, aimed[&b[8]].1, "the new pair on one beat");
    println!(
        "i6491: four pairs held hands on one beat; one left, its partner waited, and a ninth paired with it"
    );
}

/// Not only a dance: a move that ends by itself (a bow) in pairs is aimed at each member's partner, and begins again
/// on a later beat once it has ended; an odd member has no partner and makes none.
#[test]
fn i6491_a_bow_in_pairs_is_aimed_at_each_partner_and_an_odd_member_waits() {
    let mut w = world(3, 0x92);
    paired(&mut w, "souls:bow", 11);
    let bow = [one_hand("souls:bow", false)];
    let b = w.bodies.clone();
    let mut at: At = b
        .iter()
        .map(|x| (*x, w.c.body(*x).expect("a body").pose.position))
        .collect();
    let act = w.group_of(3, 1_000);
    assert_eq!(
        w.node_of(act).pairs,
        vec![[Some(b[0]), Some(b[1])], [Some(b[2]), None]]
    );
    assert_eq!(w.take_pairs(&mut at).len(), 3);
    w.on_beat(&bow, 2_000);
    let aimed = w.aimed(act);
    assert_eq!(aimed.len(), 2, "{aimed:?}");
    assert_eq!(aimed[&b[0]].0, b[1]);
    assert_eq!(aimed[&b[1]].0, b[0]);
    // Once the bows have ended, the pair bows again on a later beat.
    let first = aimed[&b[0]].1;
    let _ = w.run(first + 60_000_000);
    w.on_beat(&bow, first + 60_000_000);
    let again = w.aimed(act);
    assert_eq!(again.len(), 2, "{again:?}");
    assert!(again[&b[0]].1 > first);
    assert!(!again.contains_key(&b[2]), "the odd one waits");
    println!(
        "i6491: a bow in pairs, aimed at each partner, again on a later beat; the odd one waited"
    );
}

/// Two left alone pair up: of three pairs, one member of the first and one of the third leave. The third's member
/// takes the free place facing the first's, walks to it (nobody else moves), and on the next beat the two hold hands.
#[test]
fn i6491_two_left_alone_pair_up_and_the_later_walks_to_the_earlier() {
    let mut w = world(6, 0x93);
    paired(&mut w, "souls:hold_hand", 11);
    let hold = [one_hand("souls:hold_hand", true)];
    let b = w.bodies.clone();
    let mut at: At = b
        .iter()
        .map(|x| (*x, w.c.body(*x).expect("a body").pose.position))
        .collect();
    let act = w.group_of(6, 1_000);
    assert_eq!(w.acts.place_partner(act, b[5], &[]), None);
    let mut aimed = hold.clone();
    aimed[0].effector = replica::moves::Effector::Aim;
    assert_eq!(w.acts.place_partner(act, b[5], &aimed), None);
    assert_eq!(w.acts.place_partner(act, b[5], &hold), Some(b[4]));
    assert_eq!(w.take_pairs(&mut at).len(), 6);
    assert_eq!(w.acts.place_partner(act, b[5], &hold), None);
    w.on_beat(&hold, 2_000);
    assert_eq!(w.aimed(act).len(), 6);
    let place_of_1 = at[&b[1]];
    w.leave(1, act, 3_000_000);
    w.leave(4, act, 3_500_000);
    assert_eq!(
        w.node_of(act).pairs,
        vec![[Some(b[0]), Some(b[5])], [Some(b[2]), Some(b[3])]],
        "the third's member takes the first's free place"
    );
    assert_eq!(w.acts.place_partner(act, b[4], &hold), None);
    assert_eq!(w.acts.place_partner(act, b[5], &hold), Some(b[0]));
    // The clock runs on: the released holds end, and on the beat nobody begins while body 5 walks.
    let _ = w.run(3_600_000);
    w.on_beat(&hold, 3_600_000);
    assert!(!w.aimed(act).contains_key(&b[0]), "body 0 waits for it");
    let moved = w.take_pairs(&mut at);
    assert_eq!(
        moved.keys().copied().collect::<Vec<_>>(),
        vec![b[5]],
        "only it walks"
    );
    assert_eq!(at[&b[5]], place_of_1, "to the free place");
    assert!(faces(at[&b[5]], moved[&b[5]], at[&b[0]]));
    w.on_beat(&hold, 4_000_000);
    let aimed = w.aimed(act);
    assert_eq!(aimed.len(), 4, "{aimed:?}");
    assert_eq!((aimed[&b[0]].0, aimed[&b[5]].0), (b[5], b[0]));
    assert_eq!(aimed[&b[0]].1, aimed[&b[5]].1, "on one beat");
    println!(
        "i6491: two left alone paired up; the later walked to the earlier and they held hands"
    );
}

/// A restart reads the node back: a member whose membership did not come back is no one's partner. Its partner waits
/// with a free place, holding nothing, and the other pair holds on as before.
#[test]
fn i6491_a_restart_frees_the_place_of_a_member_not_restored() {
    let mut w = world(4, 0x94);
    paired(&mut w, "souls:hold_hand", 11);
    let hold = [one_hand("souls:hold_hand", true)];
    let b = w.bodies.clone();
    let mut at: At = b
        .iter()
        .map(|x| (*x, w.c.body(*x).expect("a body").pose.position))
        .collect();
    let act = w.group_of(4, 1_000);
    assert_eq!(w.take_pairs(&mut at).len(), 4);
    w.on_beat(&hold, 2_000);
    w.drop_membership(3, act, 3_000_000);
    assert_eq!(
        w.node_of(act).partner(b[2]),
        Some(b[3]),
        "the node as written"
    );
    w.restart();
    let node = &w.acts.live[&act].node;
    assert_eq!(node.members.len(), 3);
    assert_eq!(
        node.pairs,
        vec![[Some(b[0]), Some(b[1])], [Some(b[2]), None]]
    );
    assert_eq!(node.partner(b[2]), None, "not the one gone");
    w.on_beat(&hold, 4_000_000);
    let aimed = w.aimed(act);
    assert_eq!(aimed.len(), 2, "{aimed:?}");
    assert_eq!((aimed[&b[0]].0, aimed[&b[1]].0), (b[1], b[0]));
    assert!(!aimed.contains_key(&b[2]), "it waits");
    println!(
        "i6491: after a restart the one whose partner did not come back waits; the other pair holds on"
    );
}
