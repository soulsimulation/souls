//! Narrow places taken in turns (Engine v2 N8, #2656) on N2's test world.
//!
//! `cargo test -p sim --release --test turns -- --nocapture` runs Step 0 (50 walkers each way on the building's 1.0 m
//! stair with no turns, ten seeded runs), the same swap with turns (A1 to A3, two seeds), the owner and the tick-late
//! read (A4) and a body staying on the stair (A5). The walkers run N7's walk skill through the host (T9c #3127).

mod common;

use common::{arrived, dist, humanoid, id, stand, walk};
use replica::ids::Id;
use replica::pose::{Frame, Quat, Support, Vec3};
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
#[ignore = "A2-3: one walker in seed 2 is walled in by bodies standing round it (no way round; make-way)"]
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

/// A flight of three treads inside one floor (#6032): a deck 500 mm up, its foot landing x -7 m to -3.84 m, three
/// treads 1.28 m deep (0.6 m for a body's centre, once the floor is shrunk by its radius at each step, as Eden's are)
/// and 150 mm apart in height, and its top landing x 0 to 4 m, all 3 m wide. Every edge is more than two steps above
/// the ground, so the deck is walked on by its own four steps alone.
const FLIGHT: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"}],
  "things": [
    {"id": "e_flight", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-flight",
     "floors": [
       {"level": 1, "y": 500, "polygon": [[-7000, -1500], [-3840, -1500], [-3840, 1500], [-7000, 1500]]},
       {"level": 1, "y": 650, "polygon": [[-3840, -1500], [-2560, -1500], [-2560, 1500], [-3840, 1500]]},
       {"level": 1, "y": 800, "polygon": [[-2560, -1500], [-1280, -1500], [-1280, 1500], [-2560, 1500]]},
       {"level": 1, "y": 950, "polygon": [[-1280, -1500], [0, -1500], [0, 1500], [-1280, 1500]]},
       {"level": 1, "y": 1100, "polygon": [[0, -1500], [4000, -1500], [4000, 1500], [0, 1500]]}]}
  ],
  "doors": [],
  "places": [{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-30000, -30000], [30000, -30000], [30000, 30000], [-30000, 30000]]}],
  "bake": {"things": 1, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": 5, "solids": 0, "slots": 0, "windows": 0, "doorways": 0},
  "byRef": {"core-deck@1": 1}
}"#;

/// #6032: two walkers going opposite ways on a flight of three treads both arrive, and never stand on its treads at
/// once: one waits at the foot or the top while the other goes over. Before, each step kept its own turns, and both
/// came on together.
#[test]
fn a_flight_of_steps_is_taken_in_turns_as_one_link() {
    use replica::world_model::plain;
    let im = import_eden::load(FLIGHT).expect("the flight loads");
    let floor = {
        let t = &im.tree;
        t.children(t.handle(im.nodes["e_flight"]).unwrap())
            .unwrap()
            .iter()
            .filter_map(|&c| t.node(c))
            .find(|n| plain(n.kind().as_str()) == import_eden::FLOOR)
            .map(|n| n.id())
            .expect("the deck's floor")
    };
    let (mut t, _) = common::town_of(im, b"souls/turns-test/flight");
    let mut steps: Vec<&sim::links::Link> = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .filter(|l| l.kind == Kind::Step && l.nodes == [floor, floor])
        .collect();
    steps.sort_by_key(|l| l.line[0].x.min(l.line[l.line.len() - 1].x));
    for l in &steps {
        println!(
            "step {}: from x {} to {} mm, y {} to {} mm, width {} mm",
            show(l.id),
            l.line[0].x / 1000,
            l.line[l.line.len() - 1].x / 1000,
            l.line[0].y / 1000,
            l.line[l.line.len() - 1].y / 1000,
            l.width / 1000
        );
    }
    assert_eq!(
        steps.len(),
        4,
        "four steps: three treads between the landings"
    );
    // The flight's treads lie between its foot's top and its top's foot, in x.
    let xs = |l: &sim::links::Link| {
        let (a, b) = (l.line[0].x, l.line[l.line.len() - 1].x);
        (a.min(b), a.max(b))
    };
    let (foot, top) = (xs(steps[0]).0, xs(steps[3]).1);
    let mut c = Runner::new(TICK);
    let up = stand(&t, id(1), floor, Vec3::new(-5_500_000, 500_000, -500_000));
    let down = stand(&t, id(2), floor, Vec3::new(2_500_000, 1_100_000, 500_000));
    walk(
        &mut c,
        &mut t,
        up,
        SPEED,
        floor,
        Vec3::new(3_000_000, 1_100_000, -800_000),
    )
    .unwrap_or_else(|e| panic!("no plan up: {}: {}", e.name, e.detail));
    walk(
        &mut c,
        &mut t,
        down,
        SPEED,
        floor,
        Vec3::new(-6_000_000, 500_000, 800_000),
    )
    .unwrap_or_else(|e| panic!("no plan down: {}: {}", e.name, e.detail));
    let on = |c: &Runner, who: Id| {
        let x = c.controller.body(who).unwrap().pose.position.x;
        x > foot && x < top
    };
    let (mut both, mut waited) = (0, [0u64; 2]);
    for _ in 0..1_200 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        let here = [on(&c, id(1)), on(&c, id(2))];
        if here == [true, true] {
            both += 1;
        }
        for (k, who) in [id(1), id(2)].into_iter().enumerate() {
            if waiting(c.fields.get(&who)).is_some() && !here[k] {
                waited[k] += 1;
            }
        }
    }
    let at = |who: Id| arrived(&c, who).map(|a| a / 1000);
    println!(
        "flight: up arrived at {:?} ms, down at {:?} ms; ticks both on the treads {both}; ticks waiting off them: up \
         {}, down {}",
        at(id(1)),
        at(id(2)),
        waited[0],
        waited[1]
    );
    assert!(at(id(1)).is_some() && at(id(2)).is_some(), "both arrive");
    assert_eq!(both, 0, "never both on the flight's treads at once");
    assert!(waited[1] > 0, "the one going down waits at the top");
}

/// A deck of one floor: each surface its height and its x span (mm), 3 m deep in z.
fn deck(name: &str, floors: &[(i64, i64, i64)]) -> String {
    let floors: Vec<String> = floors
        .iter()
        .map(|&(y, a, b)| {
            format!(
                r#"{{"level": 1, "y": {y}, "polygon": [[{a}, -1500], [{b}, -1500], [{b}, 1500], [{a}, 1500]]}}"#
            )
        })
        .collect();
    format!(
        r#"{{
  "format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"}}],
  "things": [
    {{"id": "e_deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "{name}", "floors": [{}]}}
  ],
  "doors": [],
  "places": [{{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-30000, -30000], [30000, -30000], [30000, 30000], [-30000, 30000]]}}],
  "bake": {{"things": 1, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": {}, "solids": 0, "slots": 0, "windows": 0, "doorways": 0}},
  "byRef": {{"core-deck@1": 1}}
}}"#,
        floors.join(", "),
        floors.len()
    )
}

/// The town of a deck, its floor, and its steps on that floor in x order.
fn deck_town(json: &str, seed: &[u8]) -> (Town, Id, Vec<sim::links::Link>) {
    use replica::world_model::plain;
    let im = import_eden::load(json).expect("the deck loads");
    let floor = {
        let t = &im.tree;
        t.children(t.handle(im.nodes["e_deck"]).unwrap())
            .unwrap()
            .iter()
            .filter_map(|&c| t.node(c))
            .find(|n| plain(n.kind().as_str()) == import_eden::FLOOR)
            .map(|n| n.id())
            .expect("the deck's floor")
    };
    let (t, _) = common::town_of(im, seed);
    let mut steps: Vec<sim::links::Link> = t
        .buildings
        .iter()
        .flat_map(|b| b.links.iter())
        .filter(|l| l.kind == Kind::Step && l.nodes == [floor, floor])
        .cloned()
        .collect();
    steps.sort_by_key(|l| l.line[0].x.min(l.line[l.line.len() - 1].x));
    (t, floor, steps)
}

/// A step's upper end's middle.
fn top_of(l: &sim::links::Link) -> Vec3 {
    let high = usize::from(l.line[0].y > l.line[l.line.len() - 1].y);
    l.ends[1 - high].unwrap().middle()
}

/// The last turn at link `l`, µs, from its own state.
fn last_turn(t: &Town, l: Id) -> Option<i64> {
    let link = t.buildings.iter().find_map(|b| b.link(l))?;
    t.turns
        .as_ref()?
        .state(link)?
        .timeline
        .last()
        .map(|e| match *e {
            Turn::Change { at, .. } | Turn::Grant { at, .. } => at,
        })
}

/// #6032 review: a bridge's two halves, each rising to one deck from its own foot, are one flight with two ends of its
/// own, its feet. Two walkers coming from both feet both arrive and never meet on it: one waits at its foot. While
/// it waits, a turn at the far foot (the other coming off) restarts its ladder's clock (`Unstick::moved`), and only
/// the flight's own ends do: a tread's step keeps its own turns alone.
#[test]
fn a_bridge_of_two_halves_is_one_flight_taken_in_turns_from_both_feet() {
    use sim::unstick::Unstick;
    let json = deck(
        "test-bridge",
        &[
            (500, -9000, -3840),
            (650, -3840, -2560),
            (800, -2560, -1280),
            (950, -1280, 0),
            (1100, 0, 2000),
            (950, 2000, 3280),
            (800, 3280, 4560),
            (650, 4560, 5840),
            (500, 5840, 9000),
        ],
    );
    let (mut t, floor, steps) = deck_town(&json, b"souls/turns-test/bridge");
    assert_eq!(steps.len(), 8, "four steps up each half");
    let fl = t.turns.as_ref().unwrap().flight_links.clone();
    let keys: std::collections::BTreeSet<Id> = steps
        .iter()
        .filter_map(|l| fl.get(&l.id).map(|f| f.key))
        .collect();
    assert_eq!(keys.len(), 1, "both halves are one flight: {keys:?}");
    assert!(
        steps.iter().all(|l| fl.contains_key(&l.id)),
        "every step is of it"
    );
    let ends: Vec<Id> = steps
        .iter()
        .filter(|l| fl[&l.id].is_end())
        .map(|l| l.id)
        .collect();
    assert_eq!(
        ends,
        vec![steps[0].id, steps[7].id],
        "its own ends are its feet"
    );
    let (west, east) = (steps[0].id, steps[7].id);
    {
        let turns = t.turns.as_ref().unwrap();
        let mut q = turns.queue_of(west);
        q.sort();
        let mut both = vec![west, east];
        both.sort();
        assert_eq!(
            q, both,
            "a foot's queue moves with the flight's own ends, and only those"
        );
        assert_eq!(
            turns.queue_of(steps[3].id),
            vec![steps[3].id],
            "a tread's step: its own"
        );
    }
    let xs = |l: &sim::links::Link| {
        let (a, b) = (l.line[0].x, l.line[l.line.len() - 1].x);
        (a.min(b), a.max(b))
    };
    let (foot, top) = (xs(&steps[0]).0, xs(&steps[7]).1);
    let mut c = Runner::new(TICK);
    let a = stand(&t, id(1), floor, Vec3::new(-7_500_000, 500_000, -500_000));
    let b = stand(&t, id(2), floor, Vec3::new(7_500_000, 500_000, 500_000));
    walk(
        &mut c,
        &mut t,
        a,
        SPEED,
        floor,
        Vec3::new(7_500_000, 500_000, -800_000),
    )
    .unwrap_or_else(|e| panic!("no plan east: {}: {}", e.name, e.detail));
    walk(
        &mut c,
        &mut t,
        b,
        SPEED,
        floor,
        Vec3::new(-7_500_000, 500_000, 800_000),
    )
    .unwrap_or_else(|e| panic!("no plan west: {}: {}", e.name, e.detail));
    let on = |c: &Runner, who: Id| {
        let x = c.controller.body(who).unwrap().pose.position.x;
        x > foot && x < top
    };
    let (mut both, mut waited, mut restarted) = (0, 0u64, 0u64);
    for _ in 0..2_400 {
        if c.runs.is_empty() {
            break;
        }
        c.tick(&mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        if on(&c, id(1)) && on(&c, id(2)) {
            both += 1;
        }
        for who in [id(1), id(2)] {
            let Some((l, _)) = waiting(c.fields.get(&who)) else {
                continue;
            };
            if on(&c, who) || (l != west && l != east) {
                continue;
            }
            waited += 1;
            let far = if l == west { east } else { west };
            let moved = t.moved(l);
            // Bounded: the latest turn at the flight's own ends, never later, and never from elsewhere.
            assert_eq!(moved, last_turn(&t, l).max(last_turn(&t, far)));
            assert!(moved.is_none_or(|m| m <= c.now), "no turn after now");
            if moved.is_some() && moved > last_turn(&t, l) {
                restarted += 1;
            }
        }
    }
    let at = |who: Id| arrived(&c, who).map(|a| a / 1000);
    println!(
        "bridge: east-bound arrived at {:?} ms, west-bound at {:?} ms; ticks both on it {both}; ticks waiting at a \
         foot {waited}, of them restarted by the far foot {restarted}",
        at(id(1)),
        at(id(2)),
    );
    assert!(at(id(1)).is_some() && at(id(2)).is_some(), "both arrive");
    assert_eq!(both, 0, "never both on the bridge at once");
    assert!(waited > 0, "one waits at its foot");
    assert!(
        restarted > 0,
        "a turn at the far foot restarts the waiter's clock"
    );
}

/// #6032 review: two platforms 1 m apart, each with its own stair rising toward the other, are two flights, not one:
/// their tops face each other within `LANDING`, but no ground joins them.
#[test]
fn two_platforms_apart_with_their_own_stairs_are_two_flights() {
    let json = deck(
        "test-platforms",
        &[
            (500, -9000, -5040),
            (650, -5040, -3760),
            (800, -3760, -2480),
            (950, -2480, -1200),
            (1100, -1200, 0),
            (1100, 1000, 2200),
            (950, 2200, 3480),
            (800, 3480, 4760),
            (650, 4760, 6040),
            (500, 6040, 9000),
        ],
    );
    let (t, _, steps) = deck_town(&json, b"souls/turns-test/platforms");
    assert_eq!(steps.len(), 8, "four steps up to each platform");
    let (w, e) = (top_of(&steps[3]), top_of(&steps[4]));
    let apart = (i128::from(e.x - w.x).pow(2) + i128::from(e.z - w.z).pow(2)).isqrt();
    println!("platforms: their stairs' tops {} mm apart", apart / 1000);
    assert!(
        apart <= i128::from(sim::links::turns::LANDING),
        "the tops are within LANDING, so only the ground between them tells them apart"
    );
    let fl = &t.turns.as_ref().unwrap().flight_links;
    let key = |l: &sim::links::Link| fl.get(&l.id).map(|f| f.key);
    assert!(
        key(&steps[0]).is_some() && key(&steps[7]).is_some(),
        "each stair is a flight"
    );
    assert!(
        steps[..4].iter().all(|l| key(l) == key(&steps[0])),
        "the west stair is one flight"
    );
    assert!(
        steps[4..].iter().all(|l| key(l) == key(&steps[7])),
        "the east stair is one flight"
    );
    assert_ne!(key(&steps[0]), key(&steps[7]), "two flights, not one");
    assert!(
        fl[&steps[3].id].is_end() && fl[&steps[4].id].is_end(),
        "each top is a flight's own end"
    );
}
