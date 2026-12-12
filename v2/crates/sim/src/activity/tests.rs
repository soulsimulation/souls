//! B5's checks (#2724): two scripted Souls propose, join, start and leave, each step theirs in the log (A1); of 1,000
//! random moves aimed at a body outside the actor's activity none changes the target (A2); a leave is always accepted
//! and completes within the kind's bound (A3); after a restart mid-activity both members still belong, every claim
//! has a live holder, and either can leave (A4). `cargo test -p sim activity -- --nocapture` prints the logged run
//! and the leave times. No move is named here: the moves are B2's fixture files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use replica::activity::{ActivityKind, MEMBER};
use replica::bodies::{Class, Family};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Refusal, Rest,
    fixture_bytes, schema_hash,
};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Hash, Id, Minter, Purpose, Scope};
use replica::moves::{Effector, Move};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::time::Micros;
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, Kind};

use super::{Activities, Ask};
use crate::controller::Controller;
use crate::ground::Piece;
use crate::mover::Surface;
use crate::moves::{Moves, Reach, load};
use crate::timers::DueList;

const FAMILIES: &str = include_str!("../../../replica/fixtures/bodies/families.diag");
/// Pinned kind names (`namespace:name@hash`); the hash is a stand-in.
const GROUND: &str =
    "test:ground@12200000000000000000000000000000000000000000000000000000000000000001";
const WALKER: &str =
    "test:walker@12200000000000000000000000000000000000000000000000000000000000000002";
const PAIR: &str = "test:pair@12200000000000000000000000000000000000000000000000000000000000000003";
/// A conversation (E26), by its plain name as the engine knows it.
const TALK: &str =
    "souls:conversation@12200000000000000000000000000000000000000000000000000000000000000005";
/// A book a walker holds in one hand (0.133 R4's give).
const BOOK: &str = "test:book@12200000000000000000000000000000000000000000000000000000000000000004";
/// A chair whose one slot takes a body (P4b: a give to a seated taker).
const CHAIR: &str =
    "test:chair@12200000000000000000000000000000000000000000000000000000000000000006";
/// The pair's bound on a leave, µs: shorter than some phases of the fixture moves and longer than others.
const LEAVE_WITHIN: Micros = 400_000;

fn n(s: &str) -> Name {
    Name::new(s).expect("a name")
}

fn splitmix(x: u64) -> u64 {
    let mut z = x.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

fn family() -> Family {
    let Value::Array(fs) = decode(&fixture_bytes(FAMILIES).expect("bytes"))
        .expect("decodes")
        .value
    else {
        panic!("a list")
    };
    fs.iter()
        .map(|f| Family::from_value(f).expect("a family"))
        .find(|f| f.resources.iter().any(|r| r.class == Class::Manipulator))
        .expect("a family with hands")
}

fn moves() -> Vec<Move> {
    load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../replica/fixtures/moves")).expect("moves")
}

/// The pair: two roles, each holding its body's legs and eyes.
fn pair() -> ActivityKind {
    let want = |all: u64, class: u64| {
        Value::Map(BTreeMap::from([
            (1, Value::Uint(all)),
            (2, Value::Uint(class)),
        ]))
    };
    let role = |r: &str| {
        Value::Map(BTreeMap::from([
            (1, Value::Text(n(r))),
            (2, Value::Text(n(&format!("{r}-place")))),
            (3, Value::Array(vec![want(1, 1), want(2, 3)])),
        ]))
    };
    ActivityKind::from_value(&Value::Map(BTreeMap::from([
        (1, Value::Text(n(PAIR))),
        (2, Value::Uint(1)),
        (
            3,
            Value::Array(vec![role("test:first"), role("test:second")]),
        ),
        (4, Value::Uint(60_000_000)),
        (5, Value::Uint(LEAVE_WITHIN as u64)),
    ])))
    .expect("the pair")
}

/// The pair as a crew's carry (0.135 C5) says it as data (#6373): a third role, `test:side`, of `most - 2` places (its
/// link's `most`, on a kind of thing none of these activities is under, so nothing is bound and no link is written),
/// needing none to start, and no member turned to face the others.
fn crew(most: usize) -> ActivityKind {
    let mut k = pair();
    let mut side = k.roles[1].clone();
    side.name = n("test:side");
    side.link = Some(replica::activity::RoleLink {
        ty: n("test:side"),
        soul: false,
        on: "test:book".into(),
        most: Some(most as u64 - 2),
    });
    side.least = 0;
    k.roles.push(side);
    for r in &mut k.roles {
        r.turns = false;
    }
    k.most = most;
    k
}

/// The conversation: an opener and a member, each claiming one voice, as the engine's.
fn talk() -> ActivityKind {
    let role = |r: &str| {
        let voice = Value::Map(BTreeMap::from([(1, Value::Uint(2)), (2, Value::Uint(4))]));
        Value::Map(BTreeMap::from([
            (1, Value::Text(n(r))),
            (2, Value::Text(n("souls:here"))),
            (3, Value::Array(vec![voice])),
        ]))
    };
    ActivityKind::from_value(&Value::Map(BTreeMap::from([
        (1, Value::Text(n(TALK))),
        (2, Value::Uint(1)),
        (
            3,
            Value::Array(vec![role("souls:opener"), role("souls:member")]),
        ),
        (4, Value::Uint(60_000_000)),
        (5, Value::Uint(LEAVE_WITHIN as u64)),
    ])))
    .expect("the conversation")
}

fn header(zone: Id) -> Header {
    let kinds = [GROUND, WALKER, PAIR, BOOK, TALK, CHAIR]
        .iter()
        .map(|k| Value::Text(n(k)))
        .collect();
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/b5-activity/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(zone.scope().0.to_vec())),
        (4, zone.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(kinds)),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).expect("bytes")).expect("a header")
}

fn rules(souls: &[Id]) -> Rules {
    let kind = |owner: &str, children: &[&str]| Kind {
        owner: owner.into(),
        children: children.iter().map(|c| (*c).to_owned()).collect(),
        slots: BTreeMap::new(),
        hands: None,
        fields: Default::default(),
    };
    // A walker's hands hold things (the give, 0.133 R4); a book takes one hand.
    let mut walker = kind("family", &[]);
    for h in crate::slots::hands::hands(&family()) {
        walker
            .slots
            .insert(h.slot, BTreeSet::from(["thing".to_owned()]));
    }
    let mut book = kind("thing", &[]);
    book.hands = Some(1);
    let mut chair = kind("thing", &["thing"]);
    chair.slots.insert(1, BTreeSet::from(["body".to_owned()]));
    Rules {
        kinds: BTreeMap::from([
            (
                GROUND.to_owned(),
                kind(
                    "place",
                    &["body", "thing", "test:pair", "souls:conversation"],
                ),
            ),
            (WALKER.to_owned(), walker),
            (PAIR.to_owned(), kind("activity", &[])),
            (TALK.to_owned(), kind("activity", &[])),
            (BOOK.to_owned(), book),
            (CHAIR.to_owned(), chair),
        ]),
        souls: souls.iter().copied().collect(),
        audiences: BTreeMap::new(),
    }
}

/// A geometry where everything is a micrometre away: always within reach.
struct Near;

impl Reach for Near {
    fn distance(&self, _: Id, _: &Effector, _: Option<&Name>, _: Id, _: &Name) -> Option<i64> {
        Some(1)
    }
}

/// `k` bodies on one ground, each driven by its own Soul; their nodes made by the world's first entry.
struct World {
    root: Id,
    bodies: Vec<Id>,
    souls: Vec<Id>,
    tree: Tree,
    setup: Vec<Effect>,
    c: Controller,
    moves: Moves,
    due: DueList,
    mint: Minter,
    acts: Activities,
}

/// Where body `i` stands: a metre apart in rows of 40, so a hall of 300 (E8) fits the ground.
fn spot(i: usize) -> Vec3 {
    Vec3::new((i % 40) as i64 * 1_000_000, 0, (i / 40) as i64 * 1_000_000)
}

fn controller(root: Id, bodies: &[Id]) -> Controller {
    let corners = vec![
        [-50_000, 0, -50_000],
        [50_000, 0, -50_000],
        [50_000, 0, 50_000],
        [-50_000, 0, 50_000],
    ];
    let ground = Surface::new(
        root,
        vec![Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: crate::gaits::Ground::Dry,
        }],
    );
    let mut c = Controller::new();
    for (i, b) in bodies.iter().enumerate() {
        let at = spot(i);
        let frame = Frame {
            node: root,
            slot: None,
        };
        c.add(
            family(),
            ground.place(*b, frame, at, Quat::IDENTITY).expect("placed"),
        )
        .expect("added");
    }
    c
}

fn part(header: &Header, effects: &[Effect]) -> Part {
    let v = Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (
            2,
            Value::Array(effects.iter().map(Effect::to_value).collect()),
        ),
    ]));
    Part::read(&encode(&v).expect("bytes")).expect("a part")
}

fn world(k: usize, seed: u8) -> World {
    let mut mint = Minter::new(Scope([seed; 16]));
    let mut id = || mint.mint().expect("an id");
    let root = id();
    let bodies: Vec<Id> = (0..k).map(|_| id()).collect();
    let souls: Vec<Id> = (0..k).map(|_| id()).collect();
    let mut tree = Tree::start(root, n(GROUND));
    let header = header(root);
    let rules = rules(&souls);
    let creates = bodies
        .iter()
        .enumerate()
        .map(|(i, b)| ChangeRec {
            change: Change::Create {
                node: *b,
                kind: n(WALKER),
                pose: Pose {
                    frame: Frame {
                        node: root,
                        slot: None,
                    },
                    position: spot(i),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: root,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        })
        .collect();
    let setup = vec![Effect {
        envelope: Envelope {
            sequence: tree.to_state().next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: root,
        },
        body: Body::Changes(creates),
        events: None,
        rest: Rest::new(),
    }];
    tree.commit(&header, &part(&header, &setup), &rules)
        .expect("the bodies");
    let next = tree.to_state().next;
    World {
        root,
        c: controller(root, &bodies),
        bodies,
        souls,
        tree,
        setup,
        moves: Moves::new(),
        due: DueList::new(),
        acts: Activities::new(header, rules, next, vec![pair()]),
        mint,
    }
}

impl World {
    fn ask(&mut self, who: usize, at: Micros) -> Ask {
        Ask {
            soul: self.souls[who],
            intent: self.mint.mint().expect("an intent id"),
            at,
        }
    }

    /// Bodies `a` and `b` (indexes) in a started pair, proposed by `a`'s Soul.
    fn pair(&mut self, a: usize, b: usize, at: Micros) -> Id {
        self.pair_at(a, b, self.root, at)
    }

    /// [`World::pair`] under `place`.
    fn pair_at(&mut self, a: usize, b: usize, place: Id, at: Micros) -> Id {
        let ask = self.ask(a, at);
        let act = self
            .acts
            .propose(&mut self.tree, &mut self.mint, ask, &n(PAIR), place)
            .expect("proposed");
        for (who, role) in [(a, "test:first"), (b, "test:second")] {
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
                    &n(role),
                    1,
                )
                .expect("joined");
        }
        let ask = self.ask(a, at);
        self.acts
            .start(&mut self.tree, &mut self.c, ask, act)
            .expect("started");
        act
    }

    fn leave(&mut self, who: usize, act: Id, at: Micros) -> Micros {
        let ask = self.ask(who, at);
        let body = self.bodies[who];
        self.acts
            .leave(
                &mut self.tree,
                &mut self.c,
                &mut self.moves,
                &mut self.due,
                &mut self.mint,
                ask,
                body,
                act,
            )
            .expect("a leave is always accepted")
    }

    /// Runs every timer due before `before`: leaves first, then moves; then the activities settle.
    fn run(&mut self, before: Micros) -> Vec<(Id, Micros)> {
        let mut let_go = Vec::new();
        while let Some(t) = self.due.fire(before) {
            if let Some(x) = self
                .acts
                .fire(&mut self.c, &mut self.moves, &mut self.due, &t)
            {
                let_go.push(x);
            } else {
                self.moves
                    .fire(&mut self.c, &mut self.due, &mut self.mint, &Near, &t);
            }
            let refused = self.acts.settle(&mut self.c, &self.moves, &mut self.due);
            assert!(refused.is_empty(), "{refused:?}");
        }
        let_go
    }

    /// Whether `body` has no claim at all: nothing drives it.
    fn free(&self, body: Id) -> bool {
        self.c
            .claims(body)
            .is_some_and(|cl| cl.running().is_empty())
    }

    /// The membership links at `body`, as (link, activity).
    fn memberships(&self, body: Id) -> Vec<(Id, Id)> {
        self.tree
            .links_at(body)
            .iter()
            .filter(|e| self.tree.ty(e).as_str() == MEMBER)
            .map(|e| (e.link, e.other))
            .collect()
    }
}

fn line(e: &Effect, souls: &[Id]) -> String {
    let who = match e.envelope.actor {
        Actor::Soul(s) => format!(
            "soul {}",
            souls.iter().position(|x| *x == s).expect("a Soul")
        ),
        other => format!("{other:?}"),
    };
    let what = e
        .events
        .as_ref()
        .and_then(|ev| ev.first())
        .map_or("-", |ev| ev.name.as_str());
    format!(
        "#{} at {} µs, {who}: {what}",
        e.envelope.sequence, e.envelope.at
    )
}

#[test]
fn a1_two_souls_propose_join_start_and_leave_each_step_theirs() {
    let mut w = world(3, 0xb5);
    let (s0, s1) = (w.souls[0], w.souls[1]);
    let (b0, b1) = (w.bodies[0], w.bodies[1]);

    let propose = w.ask(0, 1_000);
    let act = w
        .acts
        .propose(&mut w.tree, &mut w.mint, propose, &n(PAIR), w.root)
        .expect("proposed");
    assert!(w.free(b0) && w.free(b1), "a proposal reserves nothing");

    let j0 = w.ask(0, 2_000);
    let l0 = w
        .acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            j0,
            b0,
            act,
            &n("test:first"),
            1,
        )
        .expect("joined");
    let stale = w.ask(1, 2_500);
    assert_eq!(
        w.acts
            .join(
                &mut w.tree,
                &mut w.mint,
                &mut w.c,
                stale,
                b1,
                act,
                &n("test:second"),
                2
            )
            .expect_err("stale")
            .name,
        "activity-revision-stale"
    );
    let early = w.ask(0, 2_600);
    assert_eq!(
        w.acts
            .start(&mut w.tree, &mut w.c, early, act)
            .expect_err("a role is open")
            .name,
        "roles-unfilled"
    );
    let j1 = w.ask(1, 3_000);
    let l1 = w
        .acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            j1,
            b1,
            act,
            &n("test:second"),
            1,
        )
        .expect("joined");
    // A resent join (the same intent) makes no second membership and writes nothing.
    let written = w.acts.stream.len();
    let again = w
        .acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            j1,
            b1,
            act,
            &n("test:second"),
            1,
        )
        .expect("answered");
    assert_eq!((again, w.acts.stream.len()), (l1, written));
    assert_eq!(w.memberships(b0), vec![(l0, act)]);
    assert_eq!(w.memberships(b1), vec![(l1, act)]);

    let start = w.ask(0, 4_000);
    w.acts
        .start(&mut w.tree, &mut w.c, start, act)
        .expect("started");
    assert!(
        !w.free(b0) && !w.free(b1),
        "the start took both bodies' claims"
    );

    // A second activity wanting a held body: the first to start has it, and the other is refused naming it.
    let other = w.ask(2, 4_500);
    let second = w
        .acts
        .propose(&mut w.tree, &mut w.mint, other, &n(PAIR), w.root)
        .expect("proposed");
    for (who, role) in [(2, "test:first"), (1, "test:second")] {
        let ask = w.ask(who, 4_600);
        let body = w.bodies[who];
        w.acts
            .join(
                &mut w.tree,
                &mut w.mint,
                &mut w.c,
                ask,
                body,
                second,
                &n(role),
                1,
            )
            .expect("joined");
    }
    let ask = w.ask(2, 4_700);
    let r = w
        .acts
        .start(&mut w.tree, &mut w.c, ask, second)
        .expect_err("held");
    assert_eq!(r.name, "body-in-activity");
    assert!(r.detail.contains(&replica::world_model::show(act)), "{r}");

    let leave1 = w.leave(1, act, 5_000);
    assert_eq!(leave1, 5_000);
    assert!(w.memberships(b1).iter().all(|(_, a)| *a != act));
    let leave0 = w.leave(0, act, 6_000);
    assert_eq!(leave0, 6_000);
    assert!(w.free(b0) && w.memberships(b0).is_empty());
    assert!(w.tree.handle(act).is_none(), "the activity ends when empty");

    // The log: the first activity's steps are each its Soul's, caused by its intent.
    let steps: Vec<(Id, Id, &str)> = vec![
        (s0, propose.intent, "souls:activity-proposed"),
        (s0, j0.intent, "souls:activity-joined"),
        (s1, j1.intent, "souls:activity-joined"),
        (s0, start.intent, "souls:activity-started"),
    ];
    let log = &w.acts.stream;
    for e in log {
        println!("{}", line(e, &w.souls));
    }
    for (e, (soul, intent, event)) in log.iter().zip(&steps) {
        assert_eq!(e.envelope.actor, Actor::Soul(*soul));
        assert_eq!(e.envelope.cause, Cause::Intent(*intent));
        assert_eq!(
            e.events.as_ref().expect("an event")[0].name.as_str(),
            *event
        );
    }
    let left: Vec<_> = log
        .iter()
        .filter(|e| e.events.as_ref().expect("an event")[0].name.as_str() == "souls:activity-left")
        .filter(|e| e.envelope.node == act)
        .map(|e| e.envelope.actor)
        .collect();
    assert_eq!(left, vec![Actor::Soul(s1), Actor::Soul(s0)]);
}

#[test]
fn a2_a_thousand_moves_at_a_body_outside_the_actors_activity_change_nothing() {
    // Bodies 0 and 1 in one started pair, 2 and 3 in another, 4 joined to a proposal, 5 in none.
    let mut w = world(6, 0xa2);
    let _ = w.pair(0, 1, 0);
    let _ = w.pair(2, 3, 0);
    let ask = w.ask(4, 0);
    let proposed = w
        .acts
        .propose(&mut w.tree, &mut w.mint, ask, &n(PAIR), w.root)
        .expect("proposed");
    let ask = w.ask(4, 0);
    let b4 = w.bodies[4];
    w.acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            ask,
            b4,
            proposed,
            &n("test:first"),
            1,
        )
        .expect("joined");
    let all = moves();
    let snap = |w: &World, t: Id| {
        let n = w
            .tree
            .node(w.tree.handle(t).expect("a node"))
            .expect("a node");
        format!(
            "{:?} {:?} {:?} {:?} {:?}",
            w.c.input(t),
            w.c.claims(t).map(|c| c.running().clone()),
            w.c.body(t),
            n.fields(),
            w.tree.links_at(t)
        )
    };
    let (written, mut tried, mut seed) = (w.acts.stream.len(), 0, 0xb5_u64);
    while tried < 1_000 {
        seed = splitmix(seed);
        let (a, t) = ((seed % 6) as usize, ((seed >> 8) % 6) as usize);
        let (actor, target) = (w.bodies[a], w.bodies[t]);
        let holder = w.acts.holder(actor);
        if a == t || (holder.is_some() && holder == w.acts.holder(target)) {
            continue;
        }
        let mv = &all[((seed >> 16) % all.len() as u64) as usize];
        let before = snap(&w, target);
        let r = w
            .acts
            .aim(
                &mut w.c,
                &mut w.moves,
                &mut w.due,
                &mut w.mint,
                &Near,
                actor,
                mv,
                target,
                (tried as i64) * 1_000,
            )
            .expect_err("outside the actor's activity");
        assert_eq!(r.name, "target-outside-activity");
        assert_eq!(snap(&w, target), before, "move {tried} changed its target");
        tried += 1;
    }
    assert!(w.moves.is_empty() && w.due.is_empty());
    assert_eq!(w.acts.stream.len(), written);
    // Inside the activity the same moves are accepted.
    let (b0, b1) = (w.bodies[0], w.bodies[1]);
    w.acts
        .aim(
            &mut w.c,
            &mut w.moves,
            &mut w.due,
            &mut w.mint,
            &Near,
            b0,
            &all[0],
            b1,
            0,
        )
        .expect("a move inside the activity");
    println!(
        "a2: {tried} moves aimed outside the actor's activity, all refused, no target changed"
    );
}

#[test]
fn a3_a_leave_is_always_accepted_and_completes_within_the_bound() {
    let all = moves();
    let (mut most, mut cases, mut mid_move) = (0, 0, 0);
    let mut seed = 0xa3_u64;
    for trial in 0..300_u64 {
        seed = splitmix(seed ^ trial);
        let mut w = world(2, 0xa3);
        let act = w.pair(0, 1, 0);
        let mv = &all[(seed % all.len() as u64) as usize];
        let (b0, b1) = (w.bodies[0], w.bodies[1]);
        w.acts
            .aim(
                &mut w.c,
                &mut w.moves,
                &mut w.due,
                &mut w.mint,
                &Near,
                b0,
                mv,
                b1,
                0,
            )
            .expect("aimed");
        let asked = ((seed >> 8) % (mv.length() as u64 + 200_000)) as Micros;
        let who = ((seed >> 40) % 2) as usize;
        let body = w.bodies[who];
        w.run(asked);
        let in_move = who == 0 && !w.moves.is_empty();
        let said = w.leave(who, act, asked);
        let mut done = if w.free(body) { Some(asked) } else { None };
        while done.is_none() {
            let Some(next) = w.due.next_due() else { break };
            w.run(next + 1);
            if w.free(body) {
                done = Some(next);
            }
        }
        let done = done.expect("the body is let go");
        assert!(
            done <= asked + LEAVE_WITHIN,
            "trial {trial}: {done} after {asked}"
        );
        assert_eq!(done, said, "trial {trial}: let go when the leave said");
        assert!(w.memberships(body).is_empty());
        most = most.max(done - asked);
        cases += 1;
        mid_move += usize::from(in_move);
    }
    // A leave of what one is not in, or of an activity that is gone, is accepted too.
    let mut w = world(3, 0xa4);
    let act = w.pair(0, 1, 0);
    assert_eq!(w.leave(2, act, 10), 10);
    let gone = w.mint.mint().expect("an id");
    assert_eq!(w.leave(0, gone, 20), 20);
    println!(
        "a3: {cases} leaves, {mid_move} mid-move; longest from ask to let go {most} µs, bound {LEAVE_WITHIN} µs"
    );
    assert!(mid_move > 0 && most <= LEAVE_WITHIN);
}

#[test]
fn a4_after_a_restart_mid_activity_both_still_belong_and_either_can_leave() {
    let mut w = world(2, 0xa4);
    let act = w.pair(0, 1, 0);
    let (b0, b1) = (w.bodies[0], w.bodies[1]);
    let mv = moves().remove(0);
    w.acts
        .aim(
            &mut w.c,
            &mut w.moves,
            &mut w.due,
            &mut w.mint,
            &Near,
            b0,
            &mv,
            b1,
            0,
        )
        .expect("aimed");
    w.run(mv.phases[0].length + 1);
    assert_eq!(w.moves.len(), 1, "stopped mid-move");

    // The restart: the tree from the log alone; a new controller, no moves, no timers.
    let header = w.acts.header.clone();
    let mut log = w.setup.clone();
    log.extend(w.acts.stream.iter().cloned());
    let mut tree = Tree::start(w.root, n(GROUND));
    tree.apply(&header, &part(&header, &log))
        .expect("the log replays");
    let mut c = controller(w.root, &w.bodies);
    let moves = Moves::new();
    let rules = w.acts.rules.clone();
    let acts = Activities::restore(header, rules, vec![pair()], &tree, &mut c).expect("restored");
    w.tree = tree;
    w.c = c;
    w.moves = moves;
    w.due = DueList::new();
    w.acts = acts;

    let members: BTreeSet<Id> = w
        .acts
        .members(act)
        .expect("the activity")
        .iter()
        .map(|m| m.body)
        .collect();
    assert_eq!(members, BTreeSet::from([b0, b1]));
    assert!(w.acts.started(act));
    for b in [b0, b1] {
        assert_eq!(w.memberships(b).len(), 1);
        assert_eq!(w.memberships(b)[0].1, act);
        let running = w.c.claims(b).expect("a body").running().clone();
        assert!(!running.is_empty(), "the activity took its claims again");
        for driver in running.keys() {
            assert!(
                w.acts.holds(&w.moves, b, *driver),
                "a claim on {b:?} without a live holder"
            );
        }
    }
    // Either can leave, at once: no move came back to wait for.
    let at = 5_000_000;
    assert_eq!(w.leave(1, act, at), at);
    assert!(w.free(b1) && w.memberships(b1).is_empty());
    assert_eq!(w.leave(0, act, at + 1), at + 1);
    assert!(w.free(b0) && w.tree.handle(act).is_none());
    println!("a4: restored mid-move; 2 members, every claim the activity's; both left at once");
}

/// The restart of [`World`]: a new controller holding `bodies` only, no moves, no timers; the activities read from the
/// tree, which is what the log replays to (as A4), with `kinds`. Returns what was not restored.
fn restart(w: &mut World, bodies: &[Id], kinds: Vec<ActivityKind>) -> Vec<(Id, Name, Refusal)> {
    let (header, rules) = (w.acts.header.clone(), w.acts.rules.clone());
    let mut c = controller(w.root, bodies);
    let mut acts = Activities::restore(header, rules, kinds, &w.tree, &mut c).expect("restored");
    w.c = c;
    w.moves = Moves::new();
    w.due = DueList::new();
    let out = acts.take_unrestored();
    w.acts = acts;
    out
}

/// #6370: of three started pairs, the second cannot take its claims again at a restart (one member's body is not
/// back). The first and third are restored with every claim held; the second holds nothing, is named, and ends alone
/// at the first tick: each member leaves by the ordinary leave caused by its own join, the node, memberships and the
/// role links on its thing go, and its members are free to join again.
#[test]
fn r6370_one_activity_that_cannot_take_its_claims_again_ends_alone_and_the_rest_go_on() {
    let mut w = world(7, 0x63);
    let b = w.bodies.clone();
    let board = roles::board(&mut w);
    let first = w.pair(0, 1, 0);
    let second = w.pair_at(2, 3, board, 0);
    let third = w.pair(4, 5, 0);
    assert_eq!(
        roles::linked(&w, board, "test:first"),
        BTreeSet::from([b[2]])
    );
    let members = w.acts.members(second).expect("the second").to_vec();

    // The restart: b3 is not back (its floor is gone), so the second's claims cannot all be taken again.
    let back: Vec<Id> = b.iter().copied().filter(|x| *x != b[3]).collect();
    let kinds = w.acts.kinds.values().cloned().collect();
    let unrestored = restart(&mut w, &back, kinds);
    assert_eq!(unrestored.len(), 1, "{unrestored:?}");
    assert_eq!(
        (unrestored[0].0, unrestored[0].1.clone()),
        (second, n(PAIR))
    );
    assert!(w.free(b[2]), "the claim taken before the refusal is let go");
    assert_eq!(w.acts.holder(b[2]), None, "nor is it held by the second");
    for (act, pair) in [(first, [b[0], b[1]]), (third, [b[4], b[5]])] {
        assert!(w.acts.started(act));
        for body in pair {
            assert_eq!(w.acts.holder(body), Some(act));
            let running = w.c.claims(body).expect("a body").running().clone();
            assert!(!running.is_empty(), "the activity took its claims again");
            for driver in running.keys() {
                assert!(w.acts.holds(&w.moves, body, *driver));
            }
        }
    }

    // The first tick ends the second alone; nobody's leave is refused, b3's included.
    let at = 1_000_000;
    let from = w.acts.stream.len();
    let refused = w.acts.finish(
        &mut w.tree,
        &mut w.c,
        &mut w.moves,
        &mut w.due,
        &mut w.mint,
        at,
    );
    assert!(refused.is_empty(), "{refused:?}");
    assert!(w.acts.members(second).is_none() && w.tree.handle(second).is_none());
    let left: Vec<&Effect> = w.acts.stream[from..]
        .iter()
        .filter(|e| {
            e.events
                .as_ref()
                .is_some_and(|ev| ev.iter().any(|x| x.name.as_str() == "souls:activity-left"))
        })
        .collect();
    assert_eq!(left.len(), members.len());
    for (e, m) in left.iter().zip(&members) {
        assert_eq!(
            e.envelope.cause,
            Cause::Intent(m.intent),
            "its own join's cause"
        );
        assert_eq!(e.envelope.actor, Actor::Soul(m.soul));
    }
    for body in [b[2], b[3]] {
        assert!(w.memberships(body).is_empty());
        assert_eq!(w.acts.holder(body), None);
    }
    assert!(w.free(b[2]) && w.c.claims(b[3]).is_none());
    assert!(roles::linked(&w, board, "test:first").is_empty());
    assert!(roles::linked(&w, board, "test:second").is_empty());
    for act in [first, third] {
        assert!(w.acts.started(act) && w.acts.members(act).expect("live").len() == 2);
    }
    // A member of the second joins again, at the same thing: its roles are not held by anyone.
    let again = w.pair_at(2, 6, board, at + 1);
    assert!(w.acts.started(again));
    println!(
        "r6370: 3 started, 1 not restored ({}), ended alone at the first tick; 2 go on",
        unrestored[0].2
    );
}

/// #6370: a started activity that cannot take its claims again but has a node under it (a thing riding it) is named
/// and holds nothing, and is not ended at the first tick: its end would take that node out of the tree with it.
#[test]
fn r6370_a_failed_activity_with_a_node_under_it_is_not_ended_with_that_node() {
    let mut w = world(4, 0x65);
    let b = w.bodies.clone();
    let kept = w.pair(0, 1, 0);
    let failed = w.pair(2, 3, 0);
    // A book riding the failed pair.
    for (k, kind) in w.acts.rules.kinds.iter_mut() {
        if k == PAIR {
            kind.children.insert("thing".into());
        }
    }
    let book = w.mint.mint().expect("an id");
    let header = w.acts.header.clone();
    let create = Effect {
        envelope: Envelope {
            sequence: w.tree.to_state().next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: failed,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Create {
                node: book,
                kind: n(BOOK),
                pose: Pose {
                    frame: Frame {
                        node: failed,
                        slot: None,
                    },
                    position: Vec3::new(0, 1_000_000, 0),
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: w.root,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    w.tree
        .commit(&header, &part(&header, &[create]), &w.acts.rules)
        .expect("the book");

    let back: Vec<Id> = b.iter().copied().filter(|x| *x != b[3]).collect();
    let kinds = w.acts.kinds.values().cloned().collect();
    let unrestored = restart(&mut w, &back, kinds);
    assert_eq!(unrestored.len(), 1, "{unrestored:?}");
    assert_eq!(unrestored[0].0, failed);
    assert!(w.free(b[2]) && w.acts.holder(b[2]).is_none());
    assert!(!w.acts.finishing(), "not ended at the first tick");
    assert!(w.acts.started(kept) && !w.free(b[0]) && !w.free(b[1]));
    assert!(w.tree.handle(book).is_some() && w.tree.handle(failed).is_some());
    println!(
        "r6370: a failed activity with a node under it is named, holds nothing, and keeps that node"
    );
}

/// #6370: a node that does not read as an activity, and an activity of a kind with no entry, are each named by the
/// restore and left in the tree; the other activities are restored. #7728: the unreadable one's members, as the tree
/// links them, are restored withdrawn: they take no claims, are each let go by the ordinary leave, and the last leave
/// takes the node and its memberships, as for a withdrawn kind. #7732: so are the unknown kind's, in the roles its node
/// gives them, told `souls:activity-kind-unknown`, and its kind is offered to nobody.
#[test]
fn r6370_an_unreadable_node_and_an_unknown_kind_are_named_and_the_rest_restored() {
    let mut w = world(6, 0x64);
    let b = w.bodies.clone();
    w.acts = Activities::new(
        w.acts.header.clone(),
        w.acts.rules.clone(),
        w.tree.to_state().next,
        vec![pair(), talk()],
    );
    let kept = w.pair(0, 1, 0);
    let broken = w.pair(2, 3, 0);
    // The conversation, started: its kind has no entry after the restart.
    let ask = w.ask(4, 0);
    let talking = w
        .acts
        .propose(&mut w.tree, &mut w.mint, ask, &n(TALK), w.root)
        .expect("proposed");
    for (who, role) in [(4, "souls:opener"), (5, "souls:member")] {
        let ask = w.ask(who, 0);
        let body = w.bodies[who];
        w.acts
            .join(
                &mut w.tree,
                &mut w.mint,
                &mut w.c,
                ask,
                body,
                talking,
                &n(role),
                1,
            )
            .expect("joined");
    }
    let ask = w.ask(4, 0);
    w.acts
        .start(&mut w.tree, &mut w.c, ask, talking)
        .expect("talking");
    // The broken pair's state is one no build reads.
    let header = w.acts.header.clone();
    let set = Effect {
        envelope: Envelope {
            sequence: w.tree.to_state().next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: broken,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node: broken,
                field: replica::activity::F_STATE,
                to: Value::Uint(9),
                by: None,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    w.tree
        .commit(&header, &part(&header, &[set]), &w.acts.rules)
        .expect("the broken state");

    let unrestored = restart(&mut w, &b, vec![pair()]);
    let named: BTreeMap<Id, (Name, &str)> = unrestored
        .iter()
        .map(|(id, k, r)| (*id, (k.clone(), r.name)))
        .collect();
    assert_eq!(
        named,
        BTreeMap::from([
            (broken, (n(PAIR), "not-an-activity")),
            (talking, (n(TALK), "activity-kind-unknown")),
        ])
    );
    assert!(w.acts.started(kept));
    for body in [b[0], b[1]] {
        assert_eq!(w.acts.holder(body), Some(kept));
        assert!(!w.free(body));
    }
    assert!(
        w.tree.handle(broken).is_some() && w.tree.handle(talking).is_some(),
        "left in the tree"
    );
    let members: Vec<(Id, Name)> = w
        .acts
        .members(talking)
        .expect("restored withdrawn")
        .iter()
        .map(|m| (m.body, m.role.clone()))
        .collect();
    assert_eq!(
        members,
        vec![(b[4], n("souls:opener")), (b[5], n("souls:member"))]
    );
    assert!(!w.acts.has_kind(&n(TALK)), "its kind is offered to nobody");
    let members: Vec<Id> = w
        .acts
        .members(broken)
        .expect("restored withdrawn")
        .iter()
        .map(|m| m.body)
        .collect();
    assert_eq!(members, vec![b[2], b[3]]);
    let withdrawing: BTreeSet<Id> = w.acts.withdrawing().iter().map(|(a, _)| *a).collect();
    assert_eq!(withdrawing, BTreeSet::from([broken, talking]));
    for body in [b[2], b[3], b[4], b[5]] {
        assert_eq!(w.acts.holder(body), None);
        assert!(w.free(body), "no claim taken for an unreadable activity");
    }
    for who in [2, 3] {
        w.leave(who, broken, 1);
    }
    w.acts
        .end_withdrawn(&mut w.tree, &mut w.c, broken, &[b[2], b[3]], 1);
    assert!(
        w.tree.handle(broken).is_none(),
        "its node goes with its last member"
    );
    for who in [4, 5] {
        w.leave(who, talking, 1);
    }
    w.acts
        .end_withdrawn(&mut w.tree, &mut w.c, talking, &[b[4], b[5]], 1);
    assert!(w.tree.handle(talking).is_none());
    assert!(w.acts.members(broken).is_none() && w.acts.members(talking).is_none());
    assert!(w.acts.withdrawing().is_empty());
    for body in [b[2], b[3], b[4], b[5]] {
        assert!(w.memberships(body).is_empty());
    }
    for (id, k, r) in &unrestored {
        println!("r6370: activity {id:?} of {} not restored: {r}", k.as_str());
    }
}

/// #7728: a member of an unreadable activity takes the role whose link it holds on the activity's thing, not the
/// kind's first: on a board both roles bind, the pair's second member is restored in `test:second`, and its leave takes
/// that role's link down, as the first member's takes `test:first`'s.
#[test]
fn an_unreadable_activitys_member_takes_the_role_whose_link_it_holds() {
    let mut w = world(4, 0x65);
    let b = w.bodies.clone();
    let board = roles::board(&mut w);
    let act = w.pair_at(0, 1, board, 0);
    assert_eq!(
        roles::linked(&w, board, "test:second"),
        BTreeSet::from([b[1]])
    );
    let header = w.acts.header.clone();
    let set = Effect {
        envelope: Envelope {
            sequence: w.tree.to_state().next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: act,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Set {
                node: act,
                field: replica::activity::F_STATE,
                to: Value::Uint(9),
                by: None,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    w.tree
        .commit(&header, &part(&header, &[set]), &w.acts.rules)
        .expect("the unreadable state");
    let kinds = w.acts.kinds.values().cloned().collect();
    let unrestored = restart(&mut w, &b, kinds);
    assert_eq!(unrestored.len(), 1, "{unrestored:?}");
    let roles: Vec<(Id, Name)> = w
        .acts
        .members(act)
        .expect("restored withdrawn")
        .iter()
        .map(|m| (m.body, m.role.clone()))
        .collect();
    assert_eq!(
        roles,
        vec![(b[0], n("test:first")), (b[1], n("test:second"))]
    );
    w.leave(1, act, 1);
    assert!(
        roles::linked(&w, board, "test:second").is_empty(),
        "its role's link goes with it"
    );
    assert_eq!(
        roles::linked(&w, board, "test:first"),
        BTreeSet::from([b[0]])
    );
    w.leave(0, act, 1);
    assert!(roles::linked(&w, board, "test:first").is_empty());
    assert!(w.tree.handle(act).is_none());
}

/// 0.135 G3: members take their places only when all stand on one node, each place in that node's axes. One seated
/// (on its seat's node) or on another floor leaves every member where it stands, placed; so does a member farther
/// from the middle than its role's `within`.
#[test]
fn g3_places_on_one_node_only_and_never_from_far_away() {
    let fresh = |within: Option<i64>| {
        let mut k = pair();
        k.roles[0].stands = vec![(Vec3::new(-250_000, 0, 0), 0)];
        k.roles[1].stands = vec![(Vec3::new(250_000, 0, 0), 0)];
        for r in &mut k.roles {
            r.within = within;
        }
        let mut w = world(2, 9);
        let next = w.tree.to_state().next;
        w.acts = Activities::new(header(w.root), rules(&w.souls), next, vec![k]);
        let act = w.pair(0, 1, 0);
        (w, act)
    };
    // On one node: both have a place there, 0.5 m apart about where they stood (1 m apart).
    let (mut w, act) = fresh(None);
    let root = w.root;
    let todo = w.acts.pending_places(
        |b| w.c.body(b).map(|m| (root, m.pose.position)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert_eq!(todo.len(), 2, "{todo:?}");
    assert!(todo.iter().all(|t| t.0 == act && t.3 == root));
    let apart = (todo[0].4.x - todo[1].4.x).abs() + (todo[0].4.z - todo[1].4.z).abs();
    assert!((apart - 500_000).abs() < 2_000, "{apart} µm apart");
    // One seated: its node is its seat's. Nobody walks, and both are placed.
    let (mut w, _) = fresh(None);
    let (root, b1, chair_node) = (w.root, w.bodies[1], w.mint.mint().expect("an id"));
    let todo = w.acts.pending_places(
        |b| {
            w.c.body(b)
                .map(|m| (if b == b1 { chair_node } else { root }, m.pose.position))
        },
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert!(todo.is_empty(), "{todo:?}");
    let again = w.acts.pending_places(
        |b| w.c.body(b).map(|m| (root, m.pose.position)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert!(again.is_empty(), "placed where they stand: {again:?}");
    // Each 0.5 m from the middle, farther than its role's 0.1 m: placed where it stands.
    let (mut w, _) = fresh(Some(100_000));
    let root = w.root;
    let todo = w.acts.pending_places(
        |b| w.c.body(b).map(|m| (root, m.pose.position)),
        |_| replica::kinds::sizes::Size::Standard,
        |_, _| Vec::new(),
        |_, _, _| true,
    );
    assert!(todo.is_empty(), "never walked from far away: {todo:?}");
    println!("g3: one node, two places 0.5 m apart; seated or far away, placed where they stand");
}

/// E8 (#2779): offers, accepted, declined and lapsed, on this file's world.
mod call;
mod give;
mod offers;
mod pairs;
mod places;
mod roles;
mod together;

/// worldd #5441: a carry set down because a carrier was off its place says so in its own word: the three fields of
/// `souls:carry-set-down` and the carrier (4), how far off its place (5) and what was in its way (6).
#[test]
fn a_carry_set_down_word_carries_who_was_off_its_place() {
    let mut w = world(2, 41);
    let act = w.pair(0, 1, 0);
    let (load, thing) = (w.bodies[1], w.root);
    let more = BTreeMap::from([
        (4, w.bodies[0].to_value()),
        (5, Value::Uint(1_100_000)),
        (6, thing.to_value()),
    ]);
    w.acts
        .carry_set_down_with(
            &mut w.tree,
            act,
            load,
            "souls:carriers-apart",
            (5, Actor::World, Cause::World),
            more,
        )
        .expect("said");
    let ev = w
        .acts
        .stream
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .rfind(|ev| ev.name.as_str() == "souls:carry-set-down")
        .expect("the word");
    let want = [
        (1, act.to_value()),
        (2, load.to_value()),
        (3, Value::Text(n("souls:carriers-apart"))),
        (4, w.bodies[0].to_value()),
        (5, Value::Uint(1_100_000)),
        (6, thing.to_value()),
    ];
    assert_eq!(ev.fields, BTreeMap::from(want));
}

/// #5734: a started parent authorizes member steps while child work alone owns body resources.
#[test]
fn member_scope_requires_start_restores_without_claims_and_leave_revokes_steps() {
    let mut w = world(2, 0x57);
    let ask = w.ask(0, 1_000);
    let root = w
        .acts
        .propose(&mut w.tree, &mut w.mint, ask, &n(PAIR), w.root)
        .unwrap();
    let first = w.ask(0, 2_000);
    w.acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            first,
            w.bodies[0],
            root,
            &n("test:first"),
            1,
        )
        .unwrap();
    assert_eq!(
        w.acts
            .start_members(&mut w.tree, &mut w.c, first, root)
            .unwrap_err()
            .name,
        "roles-unfilled"
    );
    assert_eq!(
        w.acts
            .member_step(
                &mut w.tree,
                first,
                root,
                w.bodies[0],
                "souls:walk",
                w.root,
                None
            )
            .unwrap_err()
            .name,
        "activity-not-started"
    );
    let second = w.ask(1, 3_000);
    w.acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            second,
            w.bodies[1],
            root,
            &n("test:second"),
            1,
        )
        .unwrap();
    w.acts
        .start_members(&mut w.tree, &mut w.c, first, root)
        .unwrap();
    assert!(w.acts.started(root));
    assert!(
        w.bodies
            .iter()
            .all(|b| w.free(*b) && w.acts.holder(*b).is_none())
    );
    w.acts
        .member_step(
            &mut w.tree,
            first,
            root,
            w.bodies[0],
            "souls:walk",
            w.root,
            None,
        )
        .unwrap();
    let published = w.acts.stream.last().expect("member step effect");
    assert_eq!(published.envelope.cause, Cause::Intent(first.intent));
    assert_eq!(published.envelope.actor, Actor::Soul(first.soul));
    let header = w.acts.header.clone();
    let rules = w.acts.rules.clone();
    w.c = controller(w.root, &w.bodies);
    w.acts = Activities::restore(header, rules, vec![pair()], &w.tree, &mut w.c).unwrap();
    assert!(w.acts.started(root));
    assert!(
        w.bodies
            .iter()
            .all(|b| w.free(*b) && w.acts.holder(*b).is_none())
    );
    let child = w.pair(0, 1, 4_000);
    assert_eq!(w.acts.holder(w.bodies[0]), Some(child));
    assert_eq!(w.leave(0, root, 5_000), 5_000);
    assert_eq!(
        w.acts.holder(w.bodies[0]),
        Some(child),
        "parent leave does not steal child's driver"
    );
    assert_eq!(
        w.acts
            .member_step(
                &mut w.tree,
                first,
                root,
                w.bodies[0],
                "souls:walk",
                w.root,
                None
            )
            .unwrap_err()
            .name,
        "not-a-member"
    );
    w.leave(0, child, 6_000);
    assert!(w.free(w.bodies[0]));
    // A later join to the started parent likewise reserves no body resources.
    let again = w.ask(0, 7_000);
    w.acts
        .join(
            &mut w.tree,
            &mut w.mint,
            &mut w.c,
            again,
            w.bodies[0],
            root,
            &n("test:first"),
            1,
        )
        .unwrap();
    assert!(w.free(w.bodies[0]));
    assert!(w.acts.holder(w.bodies[0]).is_none());
    // Leaving and rejoining does not revive authorization from the old join, even for the same body and Soul.
    assert_eq!(
        w.acts
            .member_step(
                &mut w.tree,
                first,
                root,
                w.bodies[0],
                "souls:walk",
                w.root,
                None
            )
            .unwrap_err()
            .name,
        "not-a-member"
    );
    w.acts
        .member_step(
            &mut w.tree,
            again,
            root,
            w.bodies[0],
            "souls:walk",
            w.root,
            Some(Vec3::new(1_000_000, 0, 0)),
        )
        .unwrap();
    let published = w.acts.stream.last().expect("new membership step effect");
    assert_eq!(published.envelope.cause, Cause::Intent(again.intent));
    assert_eq!(published.envelope.actor, Actor::Soul(again.soul));
    let mut forgotten = Activities::restore(
        w.acts.header.clone(),
        w.acts.rules.clone(),
        vec![pair()],
        &w.tree,
        &mut controller(w.root, &w.bodies),
    )
    .unwrap();
    assert!(forgotten.member_scopes.contains(&root));
    forgotten.forgotten(root);
    assert!(
        !forgotten.member_scopes.contains(&root),
        "forgotten activity releases its membership marker"
    );
    w.leave(0, root, 8_000);
    w.leave(1, root, 9_000);
    assert!(
        !w.acts.member_scopes.contains(&root),
        "last leave releases its membership marker"
    );
}

/// #7725: every field an activity's node carries, the node's own ([`replica::activity::NODE_FIELDS`]) and those the
/// runners here add on it (a crew's grips, goal, load and set-down; a members-only scope), takes its own number: a
/// runner's field on a node number its reader takes for another reads as a malformed node, and the activity is lost at
/// a restart.
#[test]
fn an_activity_nodes_fields_each_take_their_own_number() {
    let mut all: Vec<u64> = replica::activity::NODE_FIELDS.to_vec();
    all.extend([
        super::carry::grips::F_GRIPS,
        super::carry::F_GOAL,
        super::carry::F_LOAD,
        super::carry::F_SET_DOWN,
        super::F_MEMBER_SCOPE,
    ]);
    let mut seen = BTreeSet::new();
    let twice: Vec<u64> = all.iter().copied().filter(|f| !seen.insert(*f)).collect();
    assert_eq!(twice, Vec::<u64>::new(), "{all:?}");
    assert_eq!(crate::structure::F_KEPT, replica::activity::F_KEPT);
}
