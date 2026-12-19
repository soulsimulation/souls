//! #8297: players who leave content's card table (`content/kinds/games/card_table.json`, read as written, as
//! `test:wheel`, its hand a `test:can`) without its `leave`, on a served world (lockstep, 50 ms a tick). Three Souls sit
//! in, each dealt a hand. One who stands up by the body's own rise (and walks off), or by taking a cup from the ground (a
//! form of another thing, which walks it there), leaves the table as its own `leave` would, in the tick it leaves its
//! seat: its hand is taken back and `turn` and `top` go to the next player, so those who stay play on. Two, or all, who
//! stand up in one tick leave no link with one who has gone. When the world refuses to write such a leave, every link is
//! still taken down.
//! `cargo test -p worldd --test acts table_leave -- --nocapture`.
use super::*;

/// The table's links, by the name each has in the entry.
const LINKS: [&str; 3] = [":player", ":turn", ":top"];

pub(super) fn member(k: usize) -> Id {
    id(720 + k as u64)
}

fn table_at() -> Vec3 {
    Vec3::new(sofa_at().x, 0, sofa_at().z + 4_000_000)
}

/// Where each player starts, 2.5 m off the table.
fn start_of(k: usize) -> Vec3 {
    let t = table_at();
    match k {
        0 => Vec3::new(t.x, 0, t.z - 2_500_000),
        1 => Vec3::new(t.x + 2_500_000, 0, t.z),
        _ => Vec3::new(t.x, 0, t.z + 2_500_000),
    }
}

/// The table's hands `body` holds (things of the can's kind), by id.
pub(super) fn held_by(r: &Replica, body: Id) -> Vec<Id> {
    let t = r.tree();
    let hand = fullname(CAN);
    t.children(t.handle(body).expect("the body"))
        .unwrap_or(&[])
        .iter()
        .filter_map(|c| t.node(*c))
        .filter(|n| n.kind().as_str() == hand)
        .map(|n| n.id())
        .collect()
}

fn seated(r: &Replica, body: Id) -> bool {
    let t = r.tree();
    t.handle(body)
        .and_then(|h| t.node(h))
        .expect("the body")
        .parent()
        == Some(wheel())
}

/// Who holds the table's link `ty`, of the three players.
pub(super) fn holders(r: &Replica, ty: &str) -> Vec<usize> {
    (0..3)
        .filter(|k| link_of(r, wheel(), ty, member(*k)).is_some())
        .collect()
}

/// An act: who, what, at what, with what.
pub(super) type Sent<'a> = (usize, &'a str, Option<Id>, BTreeMap<u64, Value>);

/// The table's world, its three players seated.
pub(super) struct Game {
    pub(super) world: answers::World,
    initial: Replica,
    store: Mem,
    seq: [u64; 3],
    t: i64,
}

/// The table's world on `store`'s log, from `initial`.
fn opened(initial: &Replica, store: &Mem) -> answers::World {
    const TABLE: &str = include_str!("../../../../../content/kinds/games/card_table.json");
    const HAND: &str = include_str!("../../../../../content/kinds/games/table_hand.json");
    let at = table_at();
    let hand = fullname(CAN);
    let table = parse(
        &TABLE
            .replace("\"eden:card_table\"", "\"test:wheel\"")
            .replace(
                "\"create\", \"kind\": \"eden:table_hand\"",
                &format!("\"create\", \"kind\": \"{hand}\""),
            )
            .replace("\"eden:table_hand\"", "\"test:can\""),
    )
    .unwrap();
    let held = parse(&HAND.replace("\"eden:table_hand\"", "\"test:can\"")).unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, e) in &mut rules {
        if kind == WHEEL {
            *e = table.clone();
        } else if kind == CAN {
            *e = held.clone();
        }
    }
    // The table's `create` names the hand by its full name; all else in an entry names a kind plainly.
    rules.push((hand, held));
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for k in 0..3 {
            placed.push(town.surfaces[&ground].place(
                member(k),
                frame,
                start_of(k),
                Quat::IDENTITY,
            )?);
        }
        let mut b = Bodies::new(town, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        // The table's four seats (north, east, south, west: slots 1 to 4), as a served world registers them.
        for (slot, dx, dz) in [
            (1, 0, -620_000),
            (2, 620_000, 0),
            (3, 0, 620_000),
            (4, -620_000, 0),
        ] {
            b.add_place(sim::slots::PlaceAt {
                thing: wheel(),
                place: replica::moves::Place {
                    slot,
                    height: 460_000,
                    stand: [0, 640_000],
                },
                point: Vec3::new(at.x + dx, 460_000, at.z + dz),
                facing: Quat::IDENTITY,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            })?;
        }
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts")
}

impl Game {
    /// With `private_top`, the first player's card is on top from the start by a link in an audience of its own: the
    /// table's `leave` passes it on in an entry for everyone, which the world refuses (`audience-mismatch`).
    pub(super) fn new(private_top: bool) -> Game {
        let mut game = Game::empty(private_top);
        for k in 0..3 {
            game.ok(k, "test:sit_in", 200);
        }
        let r = game.now();
        for k in 0..3 {
            assert!(seated(&r, member(k)), "{k} sits at the table");
            assert_eq!(held_by(&r, member(k)).len(), 1, "{k} holds its hand");
        }
        game
    }

    /// The table with nobody at it yet, the three standing off it.
    pub(super) fn empty(private_top: bool) -> Game {
        let at = table_at();
        let g = ground();
        let mut built = vec![
            create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
            create(wheel(), WHEEL, g, at),
        ];
        for k in 0..3 {
            built.push(create(member(k), WALKER, g, start_of(k)));
        }
        // A cup on the ground, off the table.
        built.push(create(
            vessel(),
            VESSEL,
            g,
            Vec3::new(at.x - 1_000_000, 0, at.z - 3_500_000),
        ));
        let mut initial = world_of(zone_place(), built);
        if private_top {
            private_link(&mut initial);
        }
        let store = Mem::with(Vec::new());
        Game {
            world: opened(&initial, &store),
            initial,
            store,
            seq: [0; 3],
            t: 0,
        }
    }

    /// The world stopped, and started again on its own log.
    pub(super) fn reopen(self) -> Game {
        self.world.stop();
        Game {
            world: opened(&self.initial, &self.store),
            initial: self.initial,
            store: self.store,
            seq: self.seq,
            t: self.t + 5,
        }
    }

    /// `what` read on the world as built and after every part of its log (what is written in one step is in one part).
    pub(super) fn after_each_part<T>(&self, what: impl Fn(&Replica) -> T) -> Vec<T> {
        let mut r = self.initial.frozen();
        let mut out = vec![what(&r)];
        for rec in recover(&self.store.0.lock().unwrap().bytes)
            .unwrap()
            .records
        {
            if sim::recorder::is_input(&rec) {
                continue;
            }
            let p = Part::read(&rec).unwrap();
            if !p.effects.is_empty() {
                r.apply(&p).expect("the log replays");
                out.push(what(&r));
            }
        }
        out
    }

    /// The acts `sent` all arriving at the next tick, the world then run `ticks` on:
    /// their final answers.
    pub(super) fn all(&mut self, sent: Vec<Sent>, ticks: i64) -> Vec<Result<Vec<u64>, String>> {
        let (tx, rx) = std::sync::mpsc::channel();
        let n = sent.len();
        for (k, verb, target, args) in sent {
            self.seq[k] += 1;
            self.world
                .events
                .send(answers::Event::ArrivalAt {
                    tick: self.t + 1,
                    bytes: intent_bytes(member(k), self.seq[k], verb, target, args),
                    reply: tx.clone(),
                })
                .unwrap();
        }
        self.t += ticks;
        let _ = ran(&self.world, self.t);
        let out: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
            .collect();
        assert_eq!(out.len(), n, "every act answered: {out:?}");
        out
    }

    /// `k`'s act at the table, done.
    pub(super) fn ok(&mut self, k: usize, verb: &str, ticks: i64) {
        let a = self.all(vec![(k, verb, Some(wheel()), BTreeMap::new())], ticks);
        assert!(a[0].is_ok(), "{k} {verb}: {a:?}");
    }

    /// Every one of `who` stands up by its body's own rise, all asked in one tick.
    pub(super) fn rise(&mut self, who: &[usize]) {
        let sent = who
            .iter()
            .map(|k| (*k, "eden:rise", None, BTreeMap::new()))
            .collect();
        let a = self.all(sent, 200);
        assert!(a.iter().all(Result::is_ok), "stood up: {a:?}");
    }

    pub(super) fn now(&self) -> Replica {
        replay(&self.initial, &self.store)
    }

    /// The world time of the last entry that turned `what` from false to true.
    fn when(&self, what: impl Fn(&Replica) -> bool) -> Micros {
        let mut r = self.initial.frozen();
        let mut was = what(&r);
        let mut at = None;
        for rec in recover(&self.store.0.lock().unwrap().bytes)
            .unwrap()
            .records
        {
            if sim::recorder::is_input(&rec) {
                continue;
            }
            let p = Part::read(&rec).unwrap();
            if p.effects.is_empty() {
                continue;
            }
            r.apply(&p).expect("the log replays");
            let is = what(&r);
            if is && !was {
                at = p.effects.iter().map(|e| e.envelope.at).max();
            }
            was = is;
        }
        at.expect("it came to be")
    }
}

/// Writes the first player's `top` link on `r`, in an audience of its own.
fn private_link(r: &mut Replica) {
    let audience = Audience::Of(id(740));
    let effect = Effect {
        envelope: Envelope {
            sequence: r.version(),
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience,
            node: wheel(),
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Link {
                link: id(741),
                ty: name("test:top"),
                ends: [member(0), wheel()],
                owner: replica::world_model::End::Second,
                audience,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(r.header().hash().to_bytes())),
        (2, Value::Array(vec![effect.to_value()])),
    ])))
    .unwrap();
    r.apply(&Part::read(&part).unwrap())
        .expect("the card on top");
}

/// Four cards go 0, 1, 2, 0, so the first player's is on top, the pile is full and the turn with the second. The first
/// then goes: in the tick it leaves its seat its hand is gone and `top` is the second's, who takes the pile; a new round
/// is dealt, and the one who left sits in again with its hands free. Before, it kept its hand, `top` was only taken down
/// and the round stuck: `play_card` refused (the pile full) and `deal` refused (the turn held).
#[test]
fn i8297_a_player_who_rises_or_takes_a_thing_elsewhere_gives_its_hand_back_and_passes_the_card_on_top()
 {
    for how in ["rise", "take"] {
        let mut g = Game::new(false);
        g.ok(0, "test:deal", 20);
        for k in [0, 1, 2, 0] {
            g.ok(k, "test:play_card", 60);
        }
        let r = g.now();
        assert_eq!(holders(&r, ":top"), vec![0], "{how}: 0's card on top");
        assert_eq!(holders(&r, ":turn"), vec![1], "{how}: the turn with 1");
        let full = g.all(
            vec![(1, "test:play_card", Some(wheel()), BTreeMap::new())],
            20,
        );
        assert!(full[0].is_err(), "{how}: the pile is full: {full:?}");

        if how == "rise" {
            g.rise(&[0]);
            let off = (0, "eden:walk", Some(ground()), point(start_of(0)));
            let walked = g.all(vec![off], 400);
            assert!(walked[0].is_ok(), "walked off: {walked:?}");
        } else {
            let cup = (0, "test:take", Some(vessel()), BTreeMap::new());
            let took = g.all(vec![cup], 600);
            assert!(took[0].is_ok(), "took the cup: {took:?}");
        }
        let r = g.now();
        assert!(held_by(&r, member(0)).is_empty(), "{how}: its hand is back");
        for k in [1, 2] {
            assert_eq!(held_by(&r, member(k)).len(), 1, "{how}: {k} keeps its hand");
        }
        assert_eq!(holders(&r, ":player"), vec![1, 2], "{how}");
        assert_eq!(holders(&r, ":top"), vec![1], "{how}: on top is 1's");
        let off = g.when(|r| !seated(r, member(0)));
        let back = g.when(|r| !seated(r, member(0)) && held_by(r, member(0)).is_empty());
        let passed = g.when(|r| !seated(r, member(0)) && holders(r, ":top") == vec![1]);
        println!("#8297 {how}: off its seat at {off}, hand back at {back}, top passed at {passed}");
        assert_eq!((back, passed), (off, off), "{how}: in the tick it leaves");

        g.ok(1, "test:take_the_pile", 20);
        g.ok(2, "test:deal", 20);
        g.ok(0, "test:sit_in", 400);
        assert_eq!(held_by(&g.now(), member(0)).len(), 1, "{how}: a new hand");
        g.world.stop();
    }
}

/// The first player's card is on top and the turn is the second's. Both stand up in one tick: the third has both, plays
/// on alone, and once it has gone too the table is free for a new round.
#[test]
fn i8297_two_who_rise_in_one_tick_leave_the_turn_and_the_card_on_top_with_the_one_who_stays() {
    let mut g = Game::new(false);
    g.ok(0, "test:deal", 20);
    g.ok(0, "test:play_card", 60);
    g.rise(&[0, 1]);
    assert_eq!(
        g.when(|r| !seated(r, member(0))),
        g.when(|r| !seated(r, member(1))),
        "both left in one tick"
    );
    let r = g.now();
    for ty in LINKS {
        assert_eq!(holders(&r, ty), vec![2], "{ty} is with the one who stays");
    }
    for k in [0, 1] {
        assert!(held_by(&r, member(k)).is_empty(), "{k}'s hand is back");
    }
    g.ok(2, "test:play_card", 60);
    g.rise(&[2]);
    g.ok(0, "test:sit_in", 400);
    g.ok(0, "test:deal", 20);
    g.world.stop();
}

/// All three stand up in one tick, the turn and the card on top held: no link is left, and a new round can be dealt.
#[test]
fn i8297_all_who_rise_in_one_tick_leave_the_table_free() {
    let mut g = Game::new(false);
    g.ok(0, "test:deal", 20);
    g.ok(0, "test:play_card", 60);
    g.rise(&[0, 1, 2]);
    let r = g.now();
    for ty in LINKS {
        assert_eq!(holders(&r, ty), Vec::<usize>::new(), "{ty} is nobody's");
    }
    g.ok(1, "test:sit_in", 400);
    g.ok(1, "test:deal", 20);
    g.world.stop();
}

/// Two stand up in one tick and the world refuses to write the first one's leave: both are still out of the table, every
/// link they held taken down, and the one who stays can deal.
#[test]
fn i8297_a_leave_the_world_refuses_still_takes_every_link_down() {
    let mut g = Game::new(true);
    g.rise(&[0, 1]);
    let r = g.now();
    assert_eq!(holders(&r, ":player"), vec![2], "only the one who stays");
    assert_eq!(holders(&r, ":top"), Vec::<usize>::new(), "nobody's on top");
    assert_eq!(held_by(&r, member(0)).len(), 1, "the leave was not written");
    g.ok(2, "test:deal", 20);
    g.world.stop();
}
