//! Narrow places taken in turns (Engine v2 N8, #2656) on N2's test world.
//!
//! `cargo test -p sim --release --test turns -- --nocapture` runs Step 0 (50 walkers each way on the building's 1.0 m
//! stair with no turns, ten seeded runs), the same swap with turns (A1 to A3, two seeds), the owner and the tick-late
//! read (A4) and a body staying on the stair (A5). The walkers run N7's walk skill through the host (T9c #3127).

mod common;

use common::{arrived, dist, humanoid, id, stand, walk};
use replica::ids::Id;
use replica::pose::{Frame, Quat, Support, Vec3};
use replica::time::Micros;
use replica::world_model::show;
use sim::host::{Runner, waiting};
use sim::links::Kind;
use sim::links::turns::{Facts, State, Turn, Turns};
use sim::unstick::{APART, Ladder, Rung};
use sim::walk::town::Town;
use skills::route::LEVEL;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs
const EACH_WAY: usize = 50;
const SLOW: i64 = 100_000; // µm a second: 0.1 m/s
const CLOSE: i64 = 420_000; // µm

fn town() -> (Town, BTreeMap<String, Id>) {
    common::town(b"souls/turns-test/1")
}

/// SplitMix64: the seeded shuffle.
struct Seed(u64);

impl Seed {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

fn shuffle<T>(v: &mut [T], s: &mut Seed) {
    for i in (1..v.len()).rev() {
        let j = (s.next() % (i as u64 + 1)) as usize;
        v.swap(i, j);
    }
}

/// Standing spots in the stair hall (`floor`), on a 0.8 m lattice at least 1.8 m to either side of the stair's line
/// (z = 0), in the building's frame: the room's inner faces are x -7.9 to -2.1 m and z -5.9 to 5.9 m.
fn spots(t: &Town, floor: Id) -> Vec<Vec3> {
    let mut out = Vec::new();
    for i in 0..7i64 {
        for j in 0..14i64 {
            let (x, z) = (-7_500_000 + i * 800_000, -5_400_000 + j * 800_000);
            if z.abs() < 1_800_000 {
                continue;
            }
            let frame = Frame {
                node: floor,
                slot: None,
            };
            if let Ok(b) =
                t.surfaces[&floor].place(id(0), frame, Vec3::new(x, 0, z), Quat::IDENTITY)
            {
                out.push(b.pose.position);
            }
        }
    }
    out
}

/// What a run of the swap measured.
struct Run {
    t: Town,
    c: Runner,
    stair: Id,
    arrived: usize,
    ticks: u64,
    /// The slowest speed of a walker inside the stair over a tick, µm a second.
    slowest: i64,
    /// The longest a walker stayed slower than 0.1 m/s inside, µs.
    longest_slow: i64,
    /// Walker-ticks inside the stair, and of them the ones with another centre inside closer than 0.42 m.
    inside: u64,
    close: u64,
    /// When each walker first marked itself waiting (the end of that tick), µs.
    first_mark: BTreeMap<Id, i64>,
    /// The body staying on the stair, if any, and the nearest any walker inside came to it, µm.
    stayer: Option<(Id, Vec3)>,
    nearest_stayer: i64,
    /// With the ladder: still bodies it stepped aside (#6178), and the most any stood inside the walk's room of another
    /// body on its level while it stepped, beyond how far inside it stood as it began, µm (0: never further).
    stepped: usize,
    intrudes: i64,
}

impl Run {
    fn state(&self) -> State {
        let l = self
            .t
            .buildings
            .iter()
            .find_map(|b| b.link(self.stair))
            .expect("the stair");
        self.t
            .turns
            .as_ref()
            .and_then(|x| x.state(l))
            .cloned()
            .unwrap_or_default()
    }

    fn line(&self, name: &str) -> String {
        format!(
            "{name}: {} of 100 arrived in {} ticks ({} s); slowest inside {} um/s, longest under 0.1 m/s {} ms; close \
             inside {} of {} walker-ticks ({}.{:02} %)",
            self.arrived,
            self.ticks,
            self.ticks as i64 * TICK / 1_000_000,
            self.slowest,
            self.longest_slow / 1000,
            self.close,
            self.inside,
            self.close * 100 / self.inside.max(1),
            self.close * 10_000 / self.inside.max(1) % 100
        )
    }
}

/// 50 walkers up and 50 down the building's 1.0 m stair, each to the spot one of the others starts from (a seeded
/// pairing). With `stay`, one more body stands still on the stair's middle by its own order (a scripted marker).
/// With `ladder`, the world's ladder (N10) keeps every walk, as Eden runs it: `Ladder::step` in place of the runner's
/// tick.
fn swap(seed: u64, turns: bool, stay: bool, ladder: bool) -> Run {
    let (mut t, nodes) = town();
    if !turns {
        t.turns = None;
    }
    let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
    let l = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Stairs)
        .expect("the stair")
        .clone();
    let stair = l.id;
    let (mut down, mut up) = (spots(&t, f0), spots(&t, f1));
    assert!(
        down.len() >= EACH_WAY && up.len() >= EACH_WAY,
        "room for 50 each way"
    );
    let mut s = Seed(seed);
    shuffle(&mut down, &mut s);
    shuffle(&mut up, &mut s);
    let mut c = Runner::new(TICK);
    let mut ladder = ladder.then(Ladder::new);
    for k in 0..EACH_WAY as u64 {
        for (who, from, to, at, goal) in [
            (id(1 + k), f0, f1, down[k as usize], up[k as usize]),
            (id(101 + k), f1, f0, up[k as usize], down[k as usize]),
        ] {
            let body = stand(&t, who, from, at);
            let legs = walk(&mut c, &mut t, body, SPEED, to, goal)
                .unwrap_or_else(|e| panic!("no plan: {}: {}", e.name, e.detail));
            if let Some(l) = ladder.as_mut() {
                l.add(who, who, SPEED, to, goal, legs);
            }
        }
    }
    let stayer = stay.then(|| {
        // Its body, put on the stair's middle: a point of the link's line, in the floors' (the building's) frame.
        let mid = Vec3::new(
            (l.line[0].x + l.line[l.line.len() - 1].x) / 2,
            (l.line[0].y + l.line[l.line.len() - 1].y) / 2,
            (l.line[0].z + l.line[l.line.len() - 1].z) / 2,
        );
        let mut body = stand(&t, id(999), f0, down[EACH_WAY]);
        body.pose.position = mid;
        c.add_body(humanoid(), body).expect("a body");
        c.stay(id(999));
        (id(999), mid)
    });
    let mut r = Run {
        t,
        c,
        stair,
        arrived: 0,
        ticks: 0,
        slowest: i64::MAX,
        longest_slow: 0,
        inside: 0,
        close: 0,
        first_mark: BTreeMap::new(),
        stayer,
        nearest_stayer: i64::MAX,
        stepped: 0,
        intrudes: 0,
    };
    let mut was: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut slow_since: BTreeMap<Id, i64> = BTreeMap::new();
    let (mut logged, mut began) = (0, BTreeMap::new());
    for _ in 0..12_000 {
        if ladder
            .as_ref()
            .map_or(r.c.runs.is_empty(), |l| l.done(&r.c))
        {
            break;
        }
        match ladder.as_mut() {
            Some(l) => l.step(&mut r.c, &mut r.t),
            None => r.c.tick(&mut r.t),
        }
        .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        r.ticks += 1;
        let now = r.c.now;
        // Each still body the ladder steps aside (#6178), each tick while it steps: how far it stands inside the walk's
        // room of another body on its level beyond how far inside it stood as it began.
        if let Some(l) = &ladder {
            for e in &l.log[logged..] {
                if let Rung::StepAside { body, .. } = e.rung
                    && l.stepping_aside(body)
                {
                    r.stepped += 1;
                    began.remove(&body);
                }
            }
            logged = l.log.len();
            began.retain(|&b, _| l.stepping_aside(b));
            for b in r.c.controller.bodies() {
                if !l.stepping_aside(b.id) {
                    continue;
                }
                let p = b.pose.position;
                let inside =
                    r.c.controller
                        .bodies()
                        .filter(|o| {
                            o.id != b.id
                                && sim::walk::node_of(o) == sim::walk::node_of(b)
                                && (o.pose.position.y - p.y).abs() < LEVEL
                        })
                        .map(|o| APART - dist(o.pose.position, p))
                        .max()
                        .unwrap_or(i64::MIN);
                let was = *began.entry(b.id).or_insert(inside.max(0));
                r.intrudes = r.intrudes.max(inside - was);
            }
        }
        for (who, f) in &r.c.fields {
            if waiting(Some(f)).is_some() {
                r.first_mark.entry(*who).or_insert(now);
            }
        }
        let inside: Vec<(Id, Vec3)> =
            r.c.controller
                .bodies()
                .filter(|b| r.c.controller.carrying(b.id) == Some(stair))
                .map(|b| (b.id, b.pose.position))
                .collect();
        for &(who, p) in &inside {
            r.inside += 1;
            if inside.iter().any(|&(o, q)| o != who && dist(p, q) < CLOSE) {
                r.close += 1;
            }
            if let Some((_, at)) = r.stayer {
                r.nearest_stayer = r.nearest_stayer.min(dist(p, at));
            }
            if let Some(&q) = was.get(&who) {
                let v = dist(p, q) * 1_000_000 / TICK;
                r.slowest = r.slowest.min(v);
                if v < SLOW {
                    let since = *slow_since.entry(who).or_insert(now - TICK);
                    r.longest_slow = r.longest_slow.max(now - since);
                } else {
                    slow_since.remove(&who);
                }
            }
        }
        was = inside.into_iter().collect();
        slow_since.retain(|k, _| was.contains_key(k));
    }
    r.arrived =
        r.c.controller
            .bodies()
            .filter(|b| !r.c.staying.contains(&b.id) && arrived(&r.c, b.id).is_some())
            .count();
    r
}

/// Step 0: the swap with N7 alone (no turns), ten seeded runs.
#[test]
#[ignore = "the Step 0 baseline: ten runs of 600 s, run in release with --ignored"]
fn step0_the_swap_with_n7_alone() {
    println!("Step 0: 50 walkers each way on the 1.0 m stair, no turns");
    for seed in 1..=10 {
        println!(
            "  {}",
            swap(seed, false, false, false).line(&format!("seed {seed}"))
        );
    }
}

/// A1 to A3: the same swap with turns, two seeds: every walker arrives, the direction changes while both sides wait,
/// and nobody inside is slower than 0.1 m/s for more than a second.
#[test]
#[ignore = "A2-3: one walker in seed 2 is walled in by bodies standing round it (no way round; make-way); since #6911: 96 of 100 (72 before)"]
fn a1_a2_a3_fifty_each_way_on_the_stair_in_turns() {
    for seed in 1..=2 {
        let r = swap(seed, true, false, false);
        println!("{}", r.line(&format!("turns, seed {seed}")));
        let mut times: Vec<i64> =
            r.c.controller
                .bodies()
                .filter_map(|b| arrived(&r.c, b.id))
                .collect();
        times.sort();
        if !times.is_empty() {
            println!(
                "  arrivals: first {} ms, median {} ms, last {} ms",
                times[0] / 1000,
                times[times.len() / 2] / 1000,
                times[times.len() - 1] / 1000
            );
        }
        let st = r.state();
        let (mut both, mut grants, mut line) = (0, 0, String::new());
        for e in &st.timeline {
            match *e {
                Turn::Change { at, to, waiting } => {
                    if !line.is_empty() {
                        line.push_str(&format!(" ({grants} in)"));
                    }
                    grants = 0;
                    both += usize::from(waiting[0] > 0 && waiting[1] > 0);
                    line.push_str(&format!(
                        "\n    {:>6} ms {} ({} waiting below, {} above)",
                        at / 1000,
                        if to == 0 { "up  " } else { "down" },
                        waiting[0],
                        waiting[1]
                    ));
                }
                Turn::Grant { .. } => grants += 1,
                Turn::TakenBack { at, .. } => {
                    line.push_str(&format!(" [a turn taken back at {} ms]", at / 1000))
                }
            }
        }
        line.push_str(&format!(" ({grants} in)"));
        println!("  timeline, the direction let in:{line}");
        println!("  direction changes while both sides wait: {both}");
        assert_eq!(r.arrived, 100, "A1: all 100 arrive");
        assert!(
            both >= 2,
            "A2: the direction changes at least twice while both sides wait"
        );
        assert!(
            r.longest_slow <= 1_000_000,
            "A3: none slower than 0.1 m/s inside for over a second"
        );
    }
}

/// #6178: the still bodies the ladder steps aside in the swap with turns (its 5 s rung) are guarded each tick: none
/// stands further inside another body's room than it began (#4215).
#[test]
fn still_bodies_stepped_aside_never_close_on_a_body() {
    for seed in 1..=2 {
        let r = swap(seed, true, false, true);
        println!(
            "{}; {} still bodies stepped aside, into another's room {} um",
            r.line(&format!("turns and ladder, seed {seed}")),
            r.stepped,
            r.intrudes
        );
        assert!(r.stepped > 0, "the ladder steps still bodies aside");
        assert!(
            r.intrudes <= 0,
            "a step aside never closes on another body's room"
        );
    }
}

/// A4: only the link's owning node writes the turn state, and a walker's mark is read a tick later.
#[test]
fn a4_only_the_owner_writes_and_reads_a_mark_a_tick_later() {
    let r = swap(1, true, false, false);
    let l =
        r.t.buildings
            .iter()
            .find_map(|b| b.link(r.stair))
            .unwrap()
            .clone();
    // Every state lies under the stair's owning node.
    let turns = r.t.turns.as_ref().unwrap();
    for (owner, links) in &turns.owners {
        for k in links.keys() {
            let lk = r.t.buildings.iter().find_map(|b| b.link(*k)).unwrap();
            assert_eq!(*owner, lk.owner, "a state under its link's owner");
        }
    }
    // Any other node is refused by name.
    let mut other = Turns::new();
    let not_owner = l.nodes.iter().copied().find(|n| *n != l.owner).unwrap();
    let e = other
        .write(not_owner, &l, &Facts::default(), 0)
        .unwrap_err();
    println!(
        "A4: a write by {} is refused: {}: {}",
        show(not_owner),
        e.name,
        e.detail
    );
    assert_eq!(e.name, "turn-not-owner");
    assert!(other.owners.is_empty(), "nothing written");
    // Each grant comes at least a tick after the walker first marked itself waiting.
    let st = r.state();
    let mut gaps = Vec::new();
    for e in &st.timeline {
        if let Turn::Grant { at, who, .. } = *e {
            let marked = r.first_mark[&who];
            assert!(at >= marked + TICK, "a grant reads the mark a tick later");
            gaps.push(at - marked);
        }
    }
    gaps.sort();
    println!(
        "A4: {} grants, each at least one tick after the walker's first mark (shortest {} ms, median {} ms)",
        gaps.len(),
        gaps[0] / 1000,
        gaps[gaps.len() / 2] / 1000
    );
}

/// A5: a body staying on the stair by its own order is left out of the turn state, and the walkers pass it.
#[test]
fn a5_a_body_staying_on_the_stair_is_left_out_and_passed() {
    let r = swap(1, true, true, false);
    let (who, at) = r.stayer.unwrap();
    println!("{}", r.line("A5, a body staying on the stair's middle"));
    let st = r.state();
    let named = st
        .timeline
        .iter()
        .any(|e| matches!(*e, Turn::Grant { who: g, .. } if g == who));
    let w = r.c.controller.body(who).unwrap();
    println!(
        "A5: the staying body stood at ({}, {}, {}) mm throughout: never granted ({named}), never marked waiting \
         ({}); the nearest a walker inside came to it {} mm; {} direction changes",
        at.x / 1000,
        at.y / 1000,
        at.z / 1000,
        r.first_mark.contains_key(&who),
        r.nearest_stayer / 1000,
        st.timeline
            .iter()
            .filter(|e| matches!(e, Turn::Change { .. }))
            .count()
    );
    assert_eq!(r.arrived, 100, "the walkers pass it");
    assert!(!named && !r.first_mark.contains_key(&who));
    assert_eq!(w.pose.position, at, "it stays");
}

/// #6263 A1 and A2: a crossing of a link taken in turns lands only on a free spot. A body stands still by its own order
/// where the stair lands a walker, and the stair's end has no other spot: the walker is not let in (the owner counts the
/// body in the end's room, review of #6263) and waits at the stair's foot, never carried; once that body walks off, the
/// walker crosses only when its landing is APART from every body, lands APART from every body, and arrives.
#[test]
fn c6263_a_crossing_in_turns_lands_only_on_a_free_spot() {
    let (t0, nodes) = town();
    let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
    let l = t0
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Stairs)
        .expect("the stair")
        .clone();
    let (from, goal, off) = (spots(&t0, f0)[0], spots(&t0, f1)[0], spots(&t0, f1)[20]);
    let (walker, blocker) = (id(1), id(2));
    let flat = |a: Vec3, b: Vec3| dist(Vec3::new(a.x, 0, a.z), Vec3::new(b.x, 0, b.z));
    // Where the stair lands the walker with nobody in the way.
    let landing = {
        let (mut t, _) = town();
        let mut c = Runner::new(TICK);
        let w = stand(&t, walker, f0, from);
        walk(&mut c, &mut t, w, SPEED, f1, goal).expect("a plan");
        (0..2_000)
            .find_map(|_| {
                c.tick(&mut t).expect("a tick");
                (c.controller.carrying(walker) == Some(l.id))
                    .then(|| c.controller.lands_at(walker))
                    .flatten()
            })
            .expect("the walker crosses the stair")
    };
    assert_eq!(landing.0, f1, "the stair lands it upstairs");
    let (mut t, _) = town();
    let mut c = Runner::new(TICK);
    let w = stand(&t, walker, f0, from);
    walk(&mut c, &mut t, w, SPEED, f1, goal).expect("a plan");
    c.add_body(humanoid(), stand(&t, blocker, f1, landing.1))
        .expect("a body");
    c.stay(blocker);
    let granted = |t: &Town| {
        t.turns
            .as_ref()
            .and_then(|x| x.state(&l))
            .and_then(|s| s.granted)
    };
    // 20 s with the body standing where the walker would land.
    let mut held_granted = 0;
    for _ in 0..400 {
        c.tick(&mut t).expect("a tick");
        assert_ne!(
            c.controller.carrying(walker),
            Some(l.id),
            "never carried onto the body standing where it lands"
        );
        if granted(&t) == Some(walker) {
            held_granted += 1;
        }
    }
    let grants = t.turns.as_ref().and_then(|x| x.state(&l)).map_or(0, |s| {
        s.timeline
            .iter()
            .filter(|e| matches!(**e, Turn::Grant { who, .. } if who == walker))
            .count()
    });
    let foot = c.controller.body(walker).expect("the walker").pose.position;
    println!(
        "#6263 A1: held 20 s at the stair's foot, {} mm from where it lands upstairs; let in {grants} times, granted on \
         {held_granted} of 400 ticks",
        flat(foot, landing.1) / 1000,
    );
    assert_eq!(
        grants, 0,
        "not let in while a staying body stands where it lands"
    );
    assert!(!c.ended.contains_key(&walker), "its walk goes on");
    // The body walks off; the walker crosses once its landing is free.
    c.staying.remove(&blocker);
    let b = *c.controller.body(blocker).expect("the body");
    walk(&mut c, &mut t, b, SPEED, f1, off).expect("a plan");
    let (mut began, mut landed) = (None, None);
    for _ in 0..2_000 {
        let was = c.controller.carrying(walker);
        c.tick(&mut t).expect("a tick");
        let now = c.controller.carrying(walker);
        if was.is_none() && now == Some(l.id) {
            let p = c.controller.body(blocker).expect("the body").pose.position;
            began = Some(flat(p, landing.1));
        }
        if was == Some(l.id) && now.is_none() {
            let w = *c.controller.body(walker).expect("the walker");
            landed = c
                .controller
                .bodies()
                .filter(|o| o.id != walker && sim::walk::node_of(o) == sim::walk::node_of(&w))
                .map(|o| flat(o.pose.position, w.pose.position))
                .min();
        }
        if arrived(&c, walker).is_some() {
            break;
        }
    }
    println!(
        "#6263 A1: the body walked off; the walker began to cross with it {:?} mm from the landing, landed {:?} mm \
         from the nearest body, arrived {:?}",
        began.map(|d| d / 1000),
        landed.map(|d| d / 1000),
        arrived(&c, walker)
    );
    let room = sim::host::LANDING_ROOM;
    assert!(
        began.is_some_and(|d| d >= room),
        "it crossed onto a free spot"
    );
    assert!(
        landed.is_none_or(|d| d >= room),
        "it landed APART from every body"
    );
    assert!(arrived(&c, walker).is_some(), "it arrives");
}

/// #6263, review: a carry taken in turns held at its end is never held without end. A body comes to stand where it
/// lands while it is under way. With no order of its own, the ladder asks it to make way and the walker lands APART
/// from every body and arrives; staying by its own order, the walker's order ends `goal-unreachable` at the ladder's
/// END and it is carried back down the stair to where it began, APART from the body.
#[test]
fn c6263_a_held_carry_climbs_the_ladder() {
    for staying in [false, true] {
        let (t0, nodes) = town();
        let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
        let l = t0
            .buildings
            .iter()
            .flat_map(|b| b.links.iter())
            .find(|l| l.kind == Kind::Stairs)
            .expect("the stair")
            .clone();
        let (from, goal) = (spots(&t0, f0)[0], spots(&t0, f1)[0]);
        let (walker, blocker) = (id(1), id(2));
        let flat = |a: Vec3, b: Vec3| dist(Vec3::new(a.x, 0, a.z), Vec3::new(b.x, 0, b.z));
        let (mut t, _) = town();
        let mut c = Runner::new(TICK);
        let mut ladder = Ladder::new();
        let w = stand(&t, walker, f0, from);
        let legs = walk(&mut c, &mut t, w, SPEED, f1, goal).expect("a plan");
        ladder.add(walker, walker, SPEED, f1, goal, legs);
        let lands = (0..2_000)
            .find_map(|_| {
                ladder.step(&mut c, &mut t).expect("a step");
                (c.controller.carrying(walker) == Some(l.id))
                    .then(|| c.controller.lands_at(walker))
                    .flatten()
            })
            .expect("the walker crosses the stair");
        c.add_body(humanoid(), stand(&t, blocker, lands.0, lands.1))
            .expect("a body");
        if staying {
            c.stay(blocker);
        }
        let start = c.now;
        let mut set_down = None;
        let mut carried = true;
        for _ in 0..1_000 {
            ladder.step(&mut c, &mut t).expect("a step");
            let now = c.controller.carrying(walker).is_some();
            if carried && !now {
                let w = *c.controller.body(walker).expect("the walker");
                let b = *c.controller.body(blocker).expect("the body");
                set_down = Some((c.now - start, flat(w.pose.position, b.pose.position)));
            }
            carried = now;
            if !now
                && (arrived(&c, walker).is_some() || c.ended.contains_key(&walker))
                && ladder.done(&c)
            {
                break;
            }
        }
        let ended = ladder.log.iter().find_map(|r| match r.rung {
            Rung::Ended { name, .. } if r.who == walker => Some((r.at - start, name)),
            _ => None,
        });
        let made_way = ladder
            .log
            .iter()
            .any(|r| matches!(r.rung, Rung::MakeWay { to } if to == blocker));
        let w = c.controller.body(walker).expect("the walker").pose.position;
        let b = c.controller.body(blocker).expect("the body").pose.position;
        println!(
            "#6263 held carry, the body {}: make-way {made_way}, set down {:?} (ms, mm from the body), ended {:?}, \
             arrived {:?}, now {} mm apart",
            if staying { "staying" } else { "with no order" },
            set_down.map(|(t, d)| (t / 1000, d / 1000)),
            ended.map(|(t, n)| (t / 1000, n)),
            arrived(&c, walker),
            flat(w, b) / 1000
        );
        assert!(!carried, "never held without end");
        if staying {
            assert!(!made_way, "a staying body is sent nothing");
            assert_eq!(ended.map(|e| e.1), Some("goal-unreachable"));
            // The ladder's END (15 s) after the carry reached its end and stood, a second's measure later.
            assert!(
                ended.is_some_and(|e| e.0 <= 20_000_000),
                "at the ladder's END"
            );
            assert!(flat(w, b) >= APART, "it stands APART from the body");
        } else {
            assert!(made_way, "the body is asked to make way");
            assert!(arrived(&c, walker).is_some(), "it lands and arrives");
            assert!(
                set_down.is_some_and(|(_, d)| d >= sim::host::LANDING_ROOM),
                "it lands APART from the body"
            );
        }
    }
}

/// #6263 A1, review: a body that comes to stand where a crossing taken in turns lands while it is under way holds it at
/// its end while it stands there, never set down on it after LANDING_WAIT (the stair's end has no free spot beside it),
/// up to HOLD_MAX; once the body walks off, it lands APART from every body and arrives.
#[test]
fn c6263_a_carry_in_turns_is_never_set_down_on_a_body_that_came_to_its_landing() {
    let (t0, nodes) = town();
    let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
    let l = t0
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Stairs)
        .expect("the stair")
        .clone();
    let (from, goal, off) = (spots(&t0, f0)[0], spots(&t0, f1)[0], spots(&t0, f1)[20]);
    let (walker, blocker) = (id(1), id(2));
    let flat = |a: Vec3, b: Vec3| dist(Vec3::new(a.x, 0, a.z), Vec3::new(b.x, 0, b.z));
    let (mut t, _) = town();
    let mut c = Runner::new(TICK);
    let w = stand(&t, walker, f0, from);
    walk(&mut c, &mut t, w, SPEED, f1, goal).expect("a plan");
    // As soon as it is carried, a body stands where it lands.
    let lands = (0..2_000)
        .find_map(|_| {
            c.tick(&mut t).expect("a tick");
            (c.controller.carrying(walker) == Some(l.id))
                .then(|| c.controller.lands_at(walker))
                .flatten()
        })
        .expect("the walker crosses the stair");
    c.add_body(humanoid(), stand(&t, blocker, lands.0, lands.1))
        .expect("a body");
    c.stay(blocker);
    let room = sim::host::LANDING_ROOM;
    let mut held = 0;
    for _ in 0..200 {
        c.tick(&mut t).expect("a tick");
        let p = c.controller.body(walker).expect("the walker").pose.position;
        if c.controller.carrying(walker).is_some() {
            held += 1;
        } else {
            assert!(flat(p, lands.1) >= room, "never set down on the body");
        }
    }
    println!("#6263 A1: a body came to the landing; the carry held at its end {held} of 200 ticks");
    assert_eq!(held, 200, "held while the body stands there");
    c.staying.remove(&blocker);
    let b = *c.controller.body(blocker).expect("the body");
    walk(&mut c, &mut t, b, SPEED, f1, off).expect("a plan");
    let mut landed = None;
    for _ in 0..2_000 {
        let was = c.controller.carrying(walker);
        c.tick(&mut t).expect("a tick");
        if was.is_some() && c.controller.carrying(walker).is_none() {
            let w = *c.controller.body(walker).expect("the walker");
            landed = c
                .controller
                .bodies()
                .filter(|o| o.id != walker && sim::walk::node_of(o) == sim::walk::node_of(&w))
                .map(|o| flat(o.pose.position, w.pose.position))
                .min();
        }
        if arrived(&c, walker).is_some() {
            break;
        }
    }
    println!(
        "#6263 A1: the body walked off; the walker landed {:?} mm from the nearest body, arrived {:?}",
        landed.map(|d| d / 1000),
        arrived(&c, walker)
    );
    assert!(
        landed.is_none_or(|d| d >= room),
        "it landed APART from every body"
    );
    assert!(arrived(&c, walker).is_some(), "it arrives");
}

/// #6263 review probes Q0–Q3: a carry taken in turns held at its end, a body staying where it lands, whatever then
/// happens to its order: ended 3 s in (Q0), told to stay 3 s in (Q1), a second staying body on the point it began at
/// (Q2), or one put there as it is carried back (Q3). Its hold has a bound: it ends on a surface, carried by nothing,
/// stepped out of every body's room.
#[test]
fn c6263_q0_q3_a_held_carry_ends_on_a_surface_whatever_its_order() {
    for mode in 0..4u32 {
        let (t0, nodes) = town();
        let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
        let l = t0
            .buildings
            .iter()
            .flat_map(|b| b.links.iter())
            .find(|l| l.kind == Kind::Stairs)
            .expect("the stair")
            .clone();
        let (from, goal) = (spots(&t0, f0)[0], spots(&t0, f1)[0]);
        let (walker, blocker, third) = (id(1), id(2), id(3));
        let flat = |a: Vec3, b: Vec3| dist(Vec3::new(a.x, 0, a.z), Vec3::new(b.x, 0, b.z));
        let (mut t, _) = town();
        let mut c = Runner::new(TICK);
        let mut ladder = Ladder::new();
        let w = stand(&t, walker, f0, from);
        let legs = walk(&mut c, &mut t, w, SPEED, f1, goal).expect("a plan");
        ladder.add(walker, walker, SPEED, f1, goal, legs);
        let mut began = from;
        let lands = (0..2_000)
            .find_map(|_| {
                let before = c.controller.body(walker).expect("the walker").pose.position;
                ladder.step(&mut c, &mut t).expect("a step");
                (c.controller.carrying(walker) == Some(l.id))
                    .then(|| {
                        began = before;
                        c.controller.lands_at(walker)
                    })
                    .flatten()
            })
            .expect("the walker crosses the stair");
        c.add_body(humanoid(), stand(&t, blocker, lands.0, lands.1))
            .expect("a body");
        c.stay(blocker);
        if mode == 2 {
            c.add_body(humanoid(), stand(&t, third, f0, began))
                .expect("a body");
            c.stay(third);
        }
        let start = c.now;
        let mut placed = false;
        for _ in 0..1_200 {
            if c.now - start == 3_000_000 {
                match mode {
                    0 => c.end_order(walker),
                    1 => c.stay(walker),
                    _ => {}
                }
            }
            ladder.step(&mut c, &mut t).expect("a step");
            let ended = ladder
                .log
                .iter()
                .any(|r| r.who == walker && matches!(r.rung, Rung::Ended { .. }));
            if mode == 3 && !placed && ended && c.controller.carrying(walker).is_some() {
                c.add_body(humanoid(), stand(&t, third, f0, began))
                    .expect("a body");
                c.stay(third);
                placed = true;
            }
        }
        let w = *c.controller.body(walker).expect("the walker");
        let node = sim::walk::node_of(&w);
        let nearest = c
            .controller
            .bodies()
            .filter(|o| o.id != walker && sim::walk::node_of(o) == node)
            .map(|o| flat(o.pose.position, w.pose.position))
            .min();
        println!(
            "#6263 Q{mode}: carried {}, held {}, on {}, support {:?}, nearest body {:?} mm",
            c.controller.carrying(walker).is_some(),
            c.controller.held(walker),
            if node == f1 {
                "f1"
            } else if node == f0 {
                "f0"
            } else {
                "?"
            },
            w.pose.support,
            nearest.map(|d| d / 1000)
        );
        assert!(
            c.controller.carrying(walker).is_none(),
            "Q{mode}: carried by nothing"
        );
        assert!(!c.controller.held(walker), "Q{mode}: not held");
        assert!(node == f0 || node == f1, "Q{mode}: on a floor");
        assert!(
            matches!(w.pose.support, Support::Surface { .. }),
            "Q{mode}: on a surface"
        );
        assert!(
            nearest.is_none_or(|d| d >= 2 * sim::ground::HUMAN_RADIUS * 1000),
            "Q{mode}: stepped out of every body's room"
        );
        if mode == 3 {
            assert!(placed, "Q3: the start is taken during the carry back");
        }
    }
}

/// A walker waits 1 m from link `l`'s end while, tick after tick, a newcomer comes to wait nearer it (0.3 m) and the
/// last one let in walks on inside: the grants its owner makes, up to the far waiter's.
fn out_gapped(l: &sim::links::Link) -> Vec<Option<Id>> {
    let mut turns = Turns::new();
    let far = id(500);
    let mut grants = Vec::new();
    let mut inside: Option<Id> = None;
    for k in 0..12u64 {
        let f = Facts {
            waiting: [vec![(1_000_000, far), (300_000, id(600 + k))], Vec::new()],
            inside: inside.map(|w| (0, 1_000_000, w)).into_iter().collect(),
            room: [true, true],
        };
        turns.write(l.owner, l, &f, k as i64 * TICK).unwrap();
        let g = turns.state(l).and_then(|s| s.granted);
        grants.push(g);
        if g == Some(far) {
            break;
        }
        inside = g;
    }
    println!(
        "A2-4 fair turns at {}: grants {:?}",
        show(l.id),
        grants
            .iter()
            .map(|g| g.map(show).unwrap_or_default())
            .collect::<Vec<_>>()
    );
    grants
}

/// 0.133 A2-4 (review of #4364): grants at a crowded wide doorway are fair. The nearest waiter is let in first, but a
/// far waiter passed over `PASSED` times by ones that came to wait after it goes next.
#[test]
fn a2_4_a_waiter_out_gapped_again_and_again_is_let_in() {
    use sim::links::turns::{PASSED, narrow};
    let (t, _) = town();
    let l = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.door.is_some() && !narrow(l) && l.ends.iter().all(Option::is_some))
        .expect("a wide doorway");
    let grants = out_gapped(l);
    assert_eq!(
        grants.iter().position(|g| *g == Some(id(500))),
        Some(PASSED as usize + 1),
        "the far waiter goes once passed over {PASSED} times by later ones"
    );
}

/// 0.133 A2-4 (review of #4364, Gene's rule: no Soul waits for ever): at a narrow place too, a waiter out-gapped
/// again and again by newcomers is let in once passed over `PASSED_NARROW` times.
#[test]
fn a2_4_a_waiter_out_gapped_at_a_narrow_place_is_let_in() {
    use sim::links::turns::{PASSED_NARROW, narrow};
    let (t, _) = town();
    let l = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Stairs)
        .expect("the stair");
    assert!(narrow(l));
    let grants = out_gapped(l);
    assert_eq!(
        grants.iter().position(|g| *g == Some(id(500))),
        Some(PASSED_NARROW as usize + 1),
        "the far waiter goes once passed over {PASSED_NARROW} times by later ones"
    );
}

/// #6911: a turn held by a walker that cannot move is taken back. At a 0.9 m doorway taken in turns, six wait at each
/// end; the first let in walks 0.4 s and is then walled in where it stands (it comes no nearer its end). `HELD` after
/// its last progress its grant is taken back; its run spent, the link turns to the other end, and when the turn comes
/// back the others at its end go before it. All eleven others cross.
#[test]
fn c6911_a_turn_held_by_a_walled_in_walker_is_taken_back() {
    use sim::links::turns::{HELD, NEARER, narrow};
    let (t, _) = town();
    let mut l = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Doorway)
        .expect("a doorway")
        .clone();
    l.width = 900_000;
    assert!(narrow(&l), "a 0.9 m doorway is taken in turns");
    const LENGTH: i64 = 600_000; // µm through the doorway
    let step = SPEED * TICK / 1_000_000;
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum At {
        Waiting(u8, i64),
        Inside(u8, i64),
        Out,
    }
    let walled = id(1);
    let mut walkers: BTreeMap<Id, At> = BTreeMap::new();
    for k in 0..6u64 {
        walkers.insert(id(1 + k), At::Waiting(0, 1_000_000 + k as i64 * 700_000));
        walkers.insert(id(11 + k), At::Waiting(1, 400_000 + k as i64 * 700_000));
    }
    let mut turns = Turns::new();
    let mut walled_since = None;
    let mut ticks = 0;
    for k in 0..4_000i64 {
        let at = k * TICK;
        // The facts of the last tick, then the owner's write.
        let mut f = Facts {
            room: [true, true],
            ..Facts::default()
        };
        for (&w, &a) in &walkers {
            match a {
                At::Waiting(e, gap) => f.waiting[usize::from(e)].push((gap, w)),
                At::Inside(from, along) => f.inside.push((from, along, w)),
                At::Out => {}
            }
        }
        turns.write(l.owner, &l, &f, at).unwrap();
        let granted = turns.state(&l).and_then(|s| s.granted);
        // The walled-in walker stops 0.4 s after it is first let in, and never moves again.
        if granted == Some(walled) && walled_since.is_none() {
            walled_since = Some(at);
        }
        for (&w, a) in walkers.iter_mut() {
            *a = match *a {
                At::Waiting(e, gap) if granted == Some(w) => {
                    let stuck = w == walled && walled_since.is_some_and(|s| at - s >= 400_000);
                    match (stuck, gap - step) {
                        (true, _) => At::Waiting(e, gap),
                        (false, g) if g <= 0 => At::Inside(e, 0),
                        (false, g) => At::Waiting(e, g),
                    }
                }
                At::Inside(_, along) if along + step >= LENGTH => At::Out,
                At::Inside(e, along) => At::Inside(e, along + step),
                a => a,
            };
        }
        ticks = k;
        if walkers.iter().all(|(&w, &a)| w == walled || a == At::Out) {
            break;
        }
    }
    let st = turns.state(&l).unwrap();
    let taken: Vec<Micros> = st
        .timeline
        .iter()
        .filter_map(|e| match *e {
            Turn::TakenBack { at, who, .. } if who == walled => Some(at),
            _ => None,
        })
        .collect();
    let out = walkers.values().filter(|a| **a == At::Out).count();
    let both = st
        .timeline
        .iter()
        .filter(|e| matches!(**e, Turn::Change { waiting, .. } if waiting[0] > 0 && waiting[1] > 0))
        .count();
    println!(
        "#6911 doorway: {out} of 11 crossed in {} ms; the walled-in walker let in at {:?} ms, its turn taken back at {:?} ms; \
         {both} direction changes while both ends waited",
        ticks * TICK / 1000,
        walled_since.map(|s| s / 1000),
        taken.iter().map(|t| t / 1000).collect::<Vec<_>>()
    );
    assert_eq!(out, 11, "the others at both ends cross");
    assert_ne!(
        walkers[&walled],
        At::Out,
        "the walled-in walker never moves"
    );
    let first = *taken.first().expect("its turn is taken back");
    // It came NEARER nearer its end in its first 0.4 s, then no nearer: taken back HELD after its last progress.
    let since = walled_since.unwrap();
    assert!(
        first >= since + HELD && first <= since + 400_000 + HELD,
        "taken back within HELD of its last progress, never before: let in {since}, taken {first}"
    );
    const {
        assert!(
            NEARER < SPEED * 400_000 / 1_000_000,
            "0.4 s of walking is progress"
        )
    };
    // Nobody else let in while it held the turn; then the others at its end, then the other end.
    let grants: Vec<(Micros, Id, u8)> = st
        .timeline
        .iter()
        .filter_map(|e| match *e {
            Turn::Grant { at, who, end } => Some((at, who, end)),
            _ => None,
        })
        .collect();
    assert!(
        !grants.iter().any(|g| g.0 > since && g.0 < first),
        "no other grant while the turn is held"
    );
    let after = grants.iter().find(|g| g.0 >= first).expect("a grant after");
    assert_eq!(
        after.2, 1,
        "the other end, waiting, has the turn next: {after:?}"
    );
    // Back at its end, the walled-in walker waits behind every other there.
    let again = grants
        .iter()
        .find(|g| g.0 > first && g.1 == walled)
        .map_or(Micros::MAX, |g| g.0);
    assert!(
        grants
            .iter()
            .filter(|g| g.2 == 0 && g.1 != walled)
            .all(|g| g.0 < again),
        "the others at its end are let in before it again"
    );
    assert!(both >= 1, "the direction changes while both ends wait");
}

/// #6911 (review of #6919): every walker let in at one end is walled in, and more such walkers keep coming there, one
/// every 15 s; walkers come to the other end too. A turn taken back counts against its run, so the other end, waiting,
/// is let in within `RUN_TIME` + `HELD` each time, and every walker there that came in time crosses.
#[test]
fn c6911_walled_in_walkers_at_one_end_never_hold_the_other_for_long() {
    use sim::links::turns::{HELD, RUN_TIME};
    let (t, _) = town();
    let mut l = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Doorway)
        .expect("a doorway")
        .clone();
    l.width = 900_000;
    const LENGTH: i64 = 600_000; // µm through the doorway
    const EVERY: i64 = 15_000_000; // µs between newcomers at each end
    const RUN_FOR: i64 = 600_000_000;
    let step = SPEED * TICK / 1_000_000;
    // End 0: walled in where they stand (`stuck`); end 1: free. Each: (end, gap or along, inside, out).
    let mut walkers: BTreeMap<Id, (u8, i64, bool, bool)> = BTreeMap::new();
    let mut stuck = std::collections::BTreeSet::new();
    for k in 0..2u64 {
        walkers.insert(id(1 + k), (0, 800_000 + k as i64 * 700_000, false, false));
        stuck.insert(id(1 + k));
    }
    for k in 0..4u64 {
        walkers.insert(id(201 + k), (1, 800_000 + k as i64 * 700_000, false, false));
    }
    let mut turns = Turns::new();
    let (mut came, mut longest, mut wait_since) = (0u64, 0i64, None::<i64>);
    let mut arrived_at: BTreeMap<Id, i64> = BTreeMap::new();
    for k in 0..RUN_FOR / TICK {
        let at = k * TICK;
        if at > 0 && at % EVERY == 0 {
            came += 1;
            walkers.insert(id(100 + came), (0, 1_500_000, false, false));
            stuck.insert(id(100 + came));
            walkers.insert(id(300 + came), (1, 1_500_000, false, false));
            arrived_at.insert(id(300 + came), at);
        }
        let mut f = Facts {
            room: [true, true],
            ..Facts::default()
        };
        for (&w, &(e, x, inside, out)) in &walkers {
            if out {
                continue;
            }
            if inside {
                f.inside.push((e, x, w));
            } else {
                f.waiting[usize::from(e)].push((x, w));
            }
        }
        let end1 = !f.waiting[1].is_empty();
        turns.write(l.owner, &l, &f, at).unwrap();
        let granted = turns.state(&l).and_then(|s| s.granted);
        // How long the free end waits with no grant to it.
        let to1 = granted.is_some_and(|g| walkers[&g].0 == 1);
        match (end1 && !to1, wait_since) {
            (true, None) => wait_since = Some(at),
            (true, Some(s)) => longest = longest.max(at - s),
            (false, _) => wait_since = None,
        }
        for (&w, x) in walkers.iter_mut() {
            let (e, g, inside, out) = *x;
            *x = if out {
                *x
            } else if inside {
                (e, g + step, g + step < LENGTH, g + step >= LENGTH)
            } else if granted == Some(w) && !stuck.contains(&w) {
                (e, (g - step).max(0), g - step <= 0, false)
            } else {
                *x
            };
        }
    }
    let crossed = walkers
        .iter()
        .filter(|(w, x)| x.0 == 1 && x.3 && !stuck.contains(*w))
        .count();
    let due = walkers
        .keys()
        .filter(|w| {
            walkers[*w].0 == 1 && arrived_at.get(*w).is_none_or(|&a| a < RUN_FOR - 60_000_000)
        })
        .count();
    let taken = turns
        .state(&l)
        .unwrap()
        .timeline
        .iter()
        .filter(|e| matches!(e, Turn::TakenBack { .. }))
        .count();
    println!(
        "#6911 walled in at one end: {came} newcomers each end; {taken} turns taken back; the free end waited at most {} \
         ms with no grant (bound {} ms); {crossed} crossed of {due} due",
        longest / 1000,
        (RUN_TIME + HELD) / 1000
    );
    assert!(taken >= 2, "turns are taken back");
    assert!(
        longest <= RUN_TIME + HELD + 2 * TICK,
        "the other end is let in within RUN_TIME + HELD: waited {longest} us"
    );
    assert!(
        crossed >= due,
        "every walker at the free end that came in time crosses"
    );
    assert!(
        walkers
            .iter()
            .all(|(w, x)| !stuck.contains(w) || !x.2 && !x.3),
        "the walled-in never move"
    );
}

/// Where `body` stands in the world's frame: a building's floor is in its building's frame, the open ground in the
/// world's (#7549: a body's moves are compared across a crossing from one frame to another).
fn in_world(t: &Town, body: Id, c: &Runner) -> Option<Vec3> {
    let b = c.controller.body(body)?;
    let (n, p) = (sim::walk::node_of(b), b.pose.position);
    match t.buildings.iter().find(|g| g.floors.contains_key(&n)) {
        Some(g) => g.place.point(p).ok(),
        None => Some(p),
    }
}

/// The longest of a body's moves in a tick, in the world's frame, one tick to the next (#7549: a crossing's last tick is a
/// step to where it stands, never a jump).
#[derive(Default)]
struct Steps {
    last: Option<Vec3>,
    longest: i64,
    at: u32,
}

impl Steps {
    fn see(&mut self, k: u32, now: Option<Vec3>) {
        if let (Some(p), Some(q)) = (self.last, now) {
            let d = dist(p, q);
            if d > self.longest {
                (self.longest, self.at) = (d, k);
            }
        }
        self.last = now;
    }
}

/// #7549: a crossing does not leave a body set down on one at rest. With no turns on the stair, a first walker crosses to
/// the stair's landing and stays there at rest; a second, sent to the same point, asks to cross from the stair's foot
/// while the first is carried, the world's never-stuck ladder keeping both walks as Eden runs them. The stair's end is
/// too narrow for another spot beside the landing, so after LANDING_WAIT the second lands on its track's end and is
/// stepped out of the body's room within `STEP_OUT` ticks, in steps no longer than a walk's (never a jump), and rests
/// out of it. On main it was set down on the body and rested there, 0 mm apart.
#[test]
fn c7549_a_crossing_onto_a_body_at_rest_is_stepped_out_of_its_room() {
    const STEP_OUT: u32 = 60; // 3 s
    let (t0, nodes) = town();
    let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
    let l = t0
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .find(|l| l.kind == Kind::Stairs)
        .expect("the stair")
        .clone();
    let (first, second) = (id(1), id(2));
    let (a, goal) = (spots(&t0, f0)[0], spots(&t0, f1)[20]);
    let flat = |a: Vec3, b: Vec3| dist(Vec3::new(a.x, 0, a.z), Vec3::new(b.x, 0, b.z));
    let quiet = || {
        let (mut t, _) = town();
        t.turns = None;
        t
    };
    // Where the stair takes the first walker from, and where it lands it, with nobody in the way.
    let (foot, landing) = {
        let mut t = quiet();
        let mut c = Runner::new(TICK);
        let w = stand(&t, first, f0, a);
        walk(&mut c, &mut t, w, SPEED, f1, goal).expect("a plan");
        (0..2_000)
            .find_map(|_| {
                let at = c.controller.body(first).expect("the walker").pose.position;
                c.tick(&mut t).expect("a tick");
                (c.controller.carrying(first) == Some(l.id))
                    .then(|| c.controller.lands_at(first).map(|p| (at, p)))
                    .flatten()
            })
            .expect("the walker crosses the stair")
    };
    let mut t = quiet();
    let mut c = Runner::new(TICK);
    let mut ladder = Ladder::new();
    // The first walks to the landing itself and rests there.
    let w = stand(&t, first, f0, a);
    let legs = walk(&mut c, &mut t, w, SPEED, f1, landing.1).expect("a plan");
    ladder.add(first, first, SPEED, f1, landing.1, legs);
    let room = sim::host::LANDING_ROOM;
    let apart = |c: &Runner| {
        let (p, q) = (
            c.controller.body(first).expect("the first"),
            c.controller.body(second).expect("the second"),
        );
        (sim::walk::node_of(p) == sim::walk::node_of(q))
            .then(|| flat(p.pose.position, q.pose.position))
    };
    let (mut carried, mut asked, mut landed, mut out, mut longest) = (0, None, None, None, 0i64);
    let mut steps = Steps::default();
    for k in 0..4_000u32 {
        // Half a second into the first's crossing, the second stands at the stair's foot and asks to go upstairs.
        if asked.is_none() && c.controller.carrying(first).is_some() {
            carried += 1;
            if carried == 10 {
                let w = stand(&t, second, f0, foot);
                let legs = walk(&mut c, &mut t, w, SPEED, f1, landing.1).expect("a plan");
                ladder.add(second, second, SPEED, f1, landing.1, legs);
                asked = Some(k);
                steps.see(k, in_world(&t, second, &c));
            }
        }
        let was = asked.and(c.controller.carrying(second));
        let before = asked
            .and_then(|_| c.controller.body(second))
            .map(|b| (sim::walk::node_of(b), b.pose.position));
        ladder
            .step(&mut c, &mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let now = asked.and(c.controller.carrying(second));
        if asked.is_some() {
            steps.see(k, in_world(&t, second, &c));
        }
        if was.is_some() && now.is_none() {
            landed = Some((k, apart(&c)));
        }
        // Once it stands, each tick's move is a step, never a jump.
        if let (Some((n, p)), None, Some(b)) = (before, now, c.controller.body(second))
            && was.is_none()
            && n == sim::walk::node_of(b)
        {
            longest = longest.max(flat(p, b.pose.position));
        }
        if let Some((at, _)) = landed
            && out.is_none()
            && apart(&c).is_some_and(|d| d >= room)
        {
            out = Some(k - at);
        }
        if landed.is_some_and(|(at, _)| k >= at + 400) {
            break;
        }
    }
    let end = apart(&c);
    println!(
        "#7549: the second asked at tick {asked:?}; landed at {:?} mm from the body at rest, stepped out of its room {:?} \
         ticks later; its longest step standing {} mm; at rest {:?} mm from it 20 s after landing; its walk {:?}",
        landed.map(|(k, d)| (k, d.map(|d| d / 1000))),
        out,
        longest / 1000,
        end.map(|d| d / 1000),
        c.ended.get(&second)
    );
    assert!(landed.is_some(), "the second crosses");
    assert!(
        out.is_some_and(|n| n <= STEP_OUT),
        "stepped out of the body's room within {STEP_OUT} ticks of landing"
    );
    assert!(
        longest <= 2 * SPEED * TICK / 1_000_000,
        "moved in steps, never a jump: {longest} µm in a tick"
    );
    assert!(
        steps.longest <= 2 * SPEED * TICK / 1_000_000,
        "from its ask on, every tick's move a step, its crossing's last too: {} µm at tick {}",
        steps.longest,
        steps.at
    );
    assert!(
        end.is_some_and(|d| d >= room),
        "it rests out of the body's room"
    );
}

/// #7549, review: with crossings of an ordinary link waiting at their start while another lands where they would, a crowd
/// at one stair crosses one after another. Six walkers sent up the building's stair at once (no turns), the world's
/// never-stuck ladder keeping every walk as Eden runs it: all six arrive, and none ends `goal-unreachable` at the ladder's
/// END while it waits its turn at the foot.
#[test]
fn c7549_six_sent_up_one_ordinary_stair_at_once_all_arrive() {
    let (mut t, nodes) = town();
    t.turns = None;
    let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
    let (down, up) = (spots(&t, f0), spots(&t, f1));
    let mut c = Runner::new(TICK);
    let mut ladder = Ladder::new();
    let who: Vec<Id> = (1..=6).map(id).collect();
    for (k, &w) in who.iter().enumerate() {
        let body = stand(&t, w, f0, down[k]);
        let goal = up[20 + k];
        let legs = walk(&mut c, &mut t, body, SPEED, f1, goal)
            .unwrap_or_else(|e| panic!("no plan: {}: {}", e.name, e.detail));
        ladder.add(w, w, SPEED, f1, goal, legs);
    }
    let mut ticks = 0;
    while !ladder.done(&c) && ticks < 6_000 {
        ladder
            .step(&mut c, &mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        ticks += 1;
    }
    let ends: Vec<_> = who
        .iter()
        .map(|w| (show(*w), c.ended.get(w).cloned()))
        .collect();
    println!(
        "#7549: six up one ordinary stair at once: done in {} s; {ends:?}",
        ticks * TICK / 1_000_000
    );
    for w in &who {
        assert!(
            arrived(&c, *w).is_some(),
            "{} arrives, not {:?}",
            show(*w),
            c.ended.get(w)
        );
    }
}

/// #7549, review: the free-spot path. With no turns, a first walker comes in from the ground through the town's widest
/// doorway (the hall's, wide as those of `a2_4`'s) and rests where the crossing landed it; a second, sent to the same
/// point, asks to cross while the first is carried. A body stands where its crossing lands, and the doorway's end has
/// room beside it, so it lands on a free spot along the end at once, out of the first's room (both radii; #7708: a spot
/// only `LANDING_ROOM` off was inside it), never held, never carried back. Its landing is a point of its own on the
/// hall's floor (`Track::arrive`): on main no spot along such an end was offered, so it was held `LANDING_WAIT`, set
/// down on the first and stepped out.
#[test]
fn c7549_a_crossing_onto_a_body_at_rest_lands_beside_it_at_a_wide_doorway() {
    use sim::links::turns::narrow;
    let (t0, _) = town();
    let l = t0
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .filter(|l| l.door.is_some() && !narrow(l) && l.ends.iter().all(Option::is_some))
        .max_by_key(|l| l.width)
        .expect("a wide doorway")
        .clone();
    let ground = t0.ground;
    let (out, inn) = {
        let e: Vec<_> = l.ends.iter().flatten().collect();
        if e[0].floor == ground {
            (*e[0], *e[1])
        } else {
            (*e[1], *e[0])
        }
    };
    let f0 = inn.floor;
    let (first, second) = (id(1), id(2));
    let flat = |a: Vec3, b: Vec3| dist(Vec3::new(a.x, 0, a.z), Vec3::new(b.x, 0, b.z));
    let quiet = || {
        let (mut t, _) = town();
        t.turns = None;
        t
    };
    // `by` µm square to an end's segment from its middle, to one side (`s`) or the other, in its floor's frame.
    let off = |e: &sim::links::End, s: i64, by: i64| {
        let (m, dx, dz) = (e.middle(), e.b.x - e.a.x, e.b.z - e.a.z);
        let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
        Vec3::new(m.x - s * dz * by / len, m.y, m.z + s * dx * by / len)
    };
    // A point 1.5 m out from the doorway on the ground and one 2 m in; where the doorway takes the first walker from, and
    // where it lands it, with nobody in the way.
    let (a, foot, landing) = [(1i64, 1i64), (1, -1), (-1, 1), (-1, -1)]
        .into_iter()
        .find_map(|(so, si)| {
            let mut t = quiet();
            let mut c = Runner::new(TICK);
            let place = |t: &Town, n: Id, p: Vec3| {
                t.surfaces[&n]
                    .place(
                        first,
                        Frame {
                            node: n,
                            slot: None,
                        },
                        p,
                        Quat::IDENTITY,
                    )
                    .ok()
            };
            let w = place(&t, ground, off(&out, so, 1_500_000))?;
            let goal = place(&t, f0, off(&inn, si, 2_000_000))?.pose.position;
            let a = w.pose.position;
            walk(&mut c, &mut t, w, SPEED, f0, goal).ok()?;
            (0..2_000).find_map(|_| {
                let at = c.controller.body(first).expect("the walker").pose.position;
                c.tick(&mut t).ok()?;
                (c.controller.carrying(first) == Some(l.id))
                    .then(|| c.controller.lands_at(first).map(|p| (a, at, p)))
                    .flatten()
            })
        })
        .expect("the walker crosses the doorway");
    let mut t = quiet();
    let mut c = Runner::new(TICK);
    let mut ladder = Ladder::new();
    let w = stand(&t, first, ground, a);
    let legs = walk(&mut c, &mut t, w, SPEED, f0, landing.1).expect("a plan");
    ladder.add(first, first, SPEED, f0, landing.1, legs);
    let room = 2 * sim::ground::HUMAN_RADIUS * 1000;
    let apart = |c: &Runner| {
        let (p, q) = (
            c.controller.body(first).expect("the first"),
            c.controller.body(second).expect("the second"),
        );
        (sim::walk::node_of(p) == sim::walk::node_of(q))
            .then(|| flat(p.pose.position, q.pose.position))
    };
    let (mut carried, mut asked, mut landed) = (0, None, None);
    let (mut held, mut again, mut moved) = (false, false, 0i64);
    let mut steps = Steps::default();
    for k in 0..4_000u32 {
        if asked.is_none() && c.controller.carrying(first).is_some() {
            carried += 1;
            if carried == 10 {
                let w = stand(&t, second, ground, foot);
                let legs = walk(&mut c, &mut t, w, SPEED, f0, landing.1).expect("a plan");
                ladder.add(second, second, SPEED, f0, landing.1, legs);
                asked = Some(k);
                steps.see(k, in_world(&t, second, &c));
            }
        }
        let was = asked.and(c.controller.carrying(second));
        let before = landed
            .and_then(|_| c.controller.body(second))
            .map(|b| b.pose.position);
        ladder
            .step(&mut c, &mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        held |= asked.is_some() && c.controller.held(second);
        if asked.is_some() {
            steps.see(k, in_world(&t, second, &c));
        }
        let now = asked.and(c.controller.carrying(second));
        if landed.is_some() && now.is_some() {
            again = true;
        }
        if let (Some(p), Some(b)) = (before, c.controller.body(second)) {
            moved = moved.max(flat(p, b.pose.position));
        }
        if was.is_some() && now.is_none() && landed.is_none() {
            landed = Some((k, apart(&c)));
        }
        if landed.is_some_and(|(at, _)| k >= at + 60) {
            break;
        }
    }
    println!(
        "#7549 wide doorway: the second asked at tick {asked:?}; landed at {:?} mm from the body at rest; held {held}; \
         carried again {again}; its longest move a tick in the 3 s after landing {} mm; from its ask on {} mm at tick {}",
        landed.map(|(k, d)| (k, d.map(|d| d / 1000))),
        moved / 1000,
        steps.longest / 1000,
        steps.at
    );
    assert!(landed.is_some(), "the second crosses");
    assert!(
        landed.is_some_and(|(_, d)| d.is_some_and(|d| d >= room)),
        "it lands out of the body at rest's room, {room} µm or more from it"
    );
    assert!(!held, "never held");
    assert!(!again, "never carried back");
    assert!(
        steps.longest <= 2 * SPEED * TICK / 1_000_000,
        "from its ask on, every tick's move a step, its crossing's last too: {} µm at tick {}",
        steps.longest,
        steps.at
    );
}

/// `p` moved `by` µm toward `to`, on the plan.
fn toward(p: Vec3, to: Vec3, by: i64) -> Vec3 {
    let (dx, dz) = (to.x - p.x, to.z - p.z);
    let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
    Vec3::new(p.x + dx * by / len, p.y, p.z + dz * by / len)
}

/// #7664: two bodies reach the stair's two ends in the same tick, one going up and one coming down, each started the
/// same way from its end (and a few millimetres either side of that). The one not let in stands exactly on its end (a
/// gap of 0): it steps back out of the mouth as one short of it does, so the one let in lands at least two radii from
/// it. On main it stood its ground and the crosser landed about 26 mm from it.
#[test]
fn i7664_two_reaching_a_links_two_ends_in_one_tick_land_two_radii_apart() {
    use sim::walk::World;
    let (mut t0, nodes) = town();
    let (f0, f1) = (nodes["building/floor-0"], nodes["building/floor-1"]);
    let (low, high) = (spots(&t0, f0)[0], spots(&t0, f1)[0]);
    // Each end of the stair, where a walk up and a walk down are taken to it.
    let from = stand(&t0, id(9), f0, low);
    let up = t0.plan(&from, f1, high).expect("a way up");
    let up = up.iter().find(|l| l.link.is_some()).expect("the stair").to;
    let from = stand(&t0, id(9), f1, high);
    let down = t0.plan(&from, f0, low).expect("a way down");
    let down = down
        .iter()
        .find(|l| l.link.is_some())
        .expect("the stair")
        .to;
    let (mut nearest, mut ends) = (Vec::new(), Vec::new());
    for lead in [-20_000, -10_000, 0, 10_000, 20_000] {
        let (mut t, _) = town();
        let mut c = Runner::new(TICK);
        let a = stand(&t, id(1), f0, toward(up, low, 2_000_000));
        let b = stand(&t, id(2), f1, toward(down, high, 2_000_000 + lead));
        walk(&mut c, &mut t, a, SPEED, f1, high).expect("the walk up");
        walk(&mut c, &mut t, b, SPEED, f0, low).expect("the walk down");
        // The nearest the two come once one has landed beside the other, on the same floor, and the tick.
        let mut near = (i64::MAX, 0);
        for tick in 0..1_200 {
            c.tick(&mut t)
                .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
            let (x, y) = (
                *c.controller.body(id(1)).expect("the one going up"),
                *c.controller.body(id(2)).expect("the one coming down"),
            );
            if c.controller.carrying(id(1)).is_none()
                && c.controller.carrying(id(2)).is_none()
                && sim::walk::node_of(&x) == sim::walk::node_of(&y)
            {
                let d = dist(
                    Vec3::new(x.pose.position.x, 0, x.pose.position.z),
                    Vec3::new(y.pose.position.x, 0, y.pose.position.z),
                );
                if d < near.0 {
                    near = (d, tick);
                }
            }
            if arrived(&c, id(1)).is_some() && arrived(&c, id(2)).is_some() {
                break;
            }
        }
        println!(
            "#7664 lead {lead} µm: nearest on one floor {near:?} (µm, tick); arrived {:?} {:?}",
            arrived(&c, id(1)),
            arrived(&c, id(2))
        );
        nearest.push((lead, near));
        // Each walk arrives, or ends by a name the world publishes, within the ticks: a frozen walker fails.
        ends.push((
            lead,
            [id(1), id(2)].map(|w| c.ended.get(&w).map(|e| e.1.clone())),
        ));
    }
    assert!(
        ends.iter().all(|(_, e)| e.iter().all(|p| matches!(
            p,
            Some(replica::host::Progress::Done | replica::host::Progress::Failed(_))
        ))),
        "both walks arrive or end by name: {ends:?}"
    );
    assert!(
        nearest
            .iter()
            .all(|(_, (d, _))| *d >= 2 * skills::route::ROOM),
        "two reaching the stair's two ends at once came within two radii: {nearest:?}"
    );
}
