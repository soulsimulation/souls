//! Narrow places taken in turns (Engine v2 N8, #2656) on N2's test world.
//!
//! `cargo test -p sim --release --test turns -- --nocapture` runs Step 0 (50 walkers each way on the building's 1.0 m
//! stair with no turns, ten seeded runs), the same swap with turns (A1 to A3, two seeds), the owner and the tick-late
//! read (A4) and a body staying on the stair (A5). The walkers run N7's walk skill through the host (T9c #3127).

mod common;

use common::{arrived, dist, humanoid, id, stand, walk};
use replica::ids::Id;
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::show;
use sim::host::{Runner, waiting};
use sim::links::Kind;
use sim::links::turns::{Facts, State, Turn, Turns};
use sim::walk::town::Town;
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
fn swap(seed: u64, turns: bool, stay: bool) -> Run {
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
    for k in 0..EACH_WAY as u64 {
        let a = stand(&t, id(1 + k), f0, down[k as usize]);
        walk(&mut c, &mut t, a, SPEED, f1, up[k as usize])
            .unwrap_or_else(|e| panic!("no plan up: {}: {}", e.name, e.detail));
        let b = stand(&t, id(101 + k), f1, up[k as usize]);
        walk(&mut c, &mut t, b, SPEED, f0, down[k as usize])
            .unwrap_or_else(|e| panic!("no plan down: {}: {}", e.name, e.detail));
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
    };
    let mut was: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut slow_since: BTreeMap<Id, i64> = BTreeMap::new();
    for _ in 0..12_000 {
        if r.c.runs.is_empty() {
            break;
        }
        r.c.tick(&mut r.t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        r.ticks += 1;
        let now = r.c.now;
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
            swap(seed, false, false).line(&format!("seed {seed}"))
        );
    }
}

/// A1 to A3: the same swap with turns, two seeds: every walker arrives, the direction changes while both sides wait,
/// and nobody inside is slower than 0.1 m/s for more than a second.
#[test]
#[ignore = "A2-3: one walker in seed 2 is walled in by bodies standing round it (no way round; make-way)"]
fn a1_a2_a3_fifty_each_way_on_the_stair_in_turns() {
    for seed in 1..=2 {
        let r = swap(seed, true, false);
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

/// A4: only the link's owning node writes the turn state, and a walker's mark is read a tick later.
#[test]
fn a4_only_the_owner_writes_and_reads_a_mark_a_tick_later() {
    let r = swap(1, true, false);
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
    let r = swap(1, true, true);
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
