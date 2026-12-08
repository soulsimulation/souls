//! #5605: 40 walkers sent to one point in a served world (lockstep `answers::start` with worldd's full freeing ladder),
//! 10 seeds with the point on a 16 m square's line ("edge") and 10 with it inside a square ("inland"). For every
//! walker: its first walk's answer and the tick it came, its `souls:move-ended` word, field 7 and field 11, the world's
//! ladder entries on it, where it stands at rest (the log's last body row, every record read, never `logged()`), and
//! the bodies nearer than two radii. Then each walker is sent to a point of its own 15 m out from the crowd's point,
//! and the same is read: can it walk away. Written by the #5605 measuring lane; asserted here: every walk is answered,
//! every walker not walked away walks when sent again, and no two bodies at rest stand nearer than two radii less
//! [`TOL`].
use super::*;

thread_local! {
    /// The crowd's size: 40 unless a test sets it.
    static SIZE: std::cell::Cell<usize> = const { std::cell::Cell::new(40) };
    /// Ticks between the crowd's sends, walker 0 first (below 0: the last walker first); 0 sends all in one tick.
    static STAGGER: std::cell::Cell<i64> = const { std::cell::Cell::new(0) };
}
fn n() -> usize {
    SIZE.with(|s| s.get())
}
const TICK_US: i64 = 50_000;
/// The crowd's walks: sent at tick 1, read at 5 simulated minutes.
const CROWD_TICKS: i64 = 6_000;
/// The walk away: sent at the next tick, read 2 simulated minutes later.
const AWAY_TICKS: i64 = 2_400;
const R: i64 = 280_000; // a standard body's radius, µm (`Size::Standard`)
/// Two bodies at rest stand at least two radii apart, less this, µm: spot places keep a body's room from each other
/// (#5605); this covers the mover's rounding and a slide along a ground edge.
const TOL: i64 = 20_000;

fn edge_point() -> Vec3 {
    Vec3::new(16_000_000, 0, -8_000_000) // on the line x = 16 m between two ground squares
}
/// 0.5 m west of the face of the test world's ring, a solid block 22 m across round (75, 0) m: half the ways in are shut.
fn ring_face() -> Vec3 {
    Vec3::new(63_500_000, 0, 0)
}
fn inland_point() -> Vec3 {
    Vec3::new(8_000_000, 0, -8_000_000) // the middle of the square [0, 16] x [-16, 0] m
}

fn walker(k: usize) -> Id {
    id(500 + k as u64)
}

pub(super) struct Mix(pub(super) u64);
impl Mix {
    pub(super) fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    pub(super) fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

/// Integer sine and cosine of `mdeg` millidegrees, scaled by 1e6 (f64 only to make the start points; fixed per seed).
fn dir(mdeg: u64) -> (i64, i64) {
    let a = (mdeg as f64 / 1000.0).to_radians();
    ((a.cos() * 1e6) as i64, (a.sin() * 1e6) as i64)
}

fn dist(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// Forty starts 3 to 10 m round `target`, each at least 0.9 m from every other, all where a body may be placed.
fn starts(seed: u64, target: Vec3) -> Vec<Vec3> {
    let (town, ground) = town();
    let frame = Frame {
        node: ground,
        slot: None,
    };
    // Edge and inland draw their own starts (run 1 drew the same for both, only moved by 8 m).
    let mut rng = Mix(seed
        .wrapping_mul(1_000_003)
        .wrapping_add(5605)
        .wrapping_add(target.x as u64));
    let mut out: Vec<Vec3> = Vec::new();
    while out.len() < n() {
        let r = 3_000_000 + rng.below(7_000_001) as i64;
        let (c, s) = dir(rng.below(360_000));
        let p = Vec3::new(
            target.x + r * c / 1_000_000,
            0,
            target.z + r * s / 1_000_000,
        );
        if out.iter().any(|q| dist(*q, p) < 900_000) {
            continue;
        }
        if town.surfaces[&ground]
            .place(walker(out.len()), frame, p, Quat::IDENTITY)
            .is_err()
        {
            continue;
        }
        out.push(p);
    }
    out
}

fn crowd_world(at: &[Vec3]) -> Replica {
    let g = ground();
    let mut built = vec![create(g, OPEN_GROUND, zone_place(), Vec3::ZERO)];
    for (k, p) in at.iter().enumerate() {
        built.push(create(walker(k), WALKER, g, *p));
    }
    world_of(zone_place(), built)
}

fn crowd_run(at: Vec<Vec3>) -> Run {
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    let starts = at.clone();
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for (k, p) in starts.iter().enumerate() {
            placed.push(town.surfaces[&ground].place(walker(k), frame, *p, Quat::IDENTITY)?);
        }
        let mut b = Bodies::new(town, TICK_US)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        Ok(b)
    }));
    cfg.engine = Some((
        tree_rules(),
        vec![
            activity(PAIR, ["test:first", "test:second"]),
            activity(CARRY, ["test:front", "test:back"]),
        ],
    ));
    let rules = Rules {
        kinds: entries().into(),
        moves: Json::Obj(Vec::new()),
    };
    let world =
        answers::start(crowd_world(&at), rules, store.clone(), cfg).expect("the world starts");
    let path = std::env::temp_dir().join(format!("c5605-{}.sock", std::process::id()));
    Run { world, store, path }
}

pub(super) fn run_to(run: &Run, tick: i64) -> answers::Ran {
    let (done, ran) = std::sync::mpsc::channel();
    run.world
        .events
        .send(answers::Event::RunTo { tick, done })
        .unwrap();
    ran.recv().unwrap()
}

/// Each walker's last body row, reading every record of the log (no record left out for having no effects).
fn last_rows(run: &Run) -> BTreeMap<Id, (Vec3, i64)> {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut at = BTreeMap::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        let tick = match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => *t as i64,
            _ => -1,
        };
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                at.insert(b, (pose.position, tick));
            }
        }
    }
    at
}

/// The closest any two bodies came, pair by pair, over the whole log (positions carried from row to row), and the
/// tick: pairs nearer than two radii only.
fn closest_pairs(run: &Run, start: &[Vec3]) -> Vec<(usize, usize, i64, i64)> {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut pos: Vec<Vec3> = start.to_vec();
    let mut best: BTreeMap<(usize, usize), (i64, i64)> = BTreeMap::new();
    let index = |b: Id| (0..n()).find(|k| walker(*k) == b);
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        let tick = match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => *t as i64,
            _ => -1,
        };
        let mut moved = Vec::new();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if let Some(k) = index(b) {
                    pos[k] = pose.position;
                    moved.push(k);
                }
            }
        }
        for &k in &moved {
            for j in 0..n() {
                if j == k {
                    continue;
                }
                let d = dist(pos[k], pos[j]);
                if d < 2 * R {
                    let key = (k.min(j), k.max(j));
                    let e = best.entry(key).or_insert((d, tick));
                    if d < e.0 {
                        *e = (d, tick);
                    }
                }
            }
        }
    }
    best.into_iter()
        .map(|((a, b), (d, t))| (a, b, d, t))
        .collect()
}

#[derive(Default, Debug, Clone)]
pub(super) struct Ladder {
    pub(super) reroute: u32,
    pub(super) make_way: u32,
    pub(super) shoulder: u32,
    pub(super) moved_aside: u32,
    pub(super) asked_aside: u32,
    pub(super) order_ended: Vec<String>,
    pub(super) walk_out: u32,
    pub(super) ended: Vec<(i64, String, Option<i64>, String)>,
}

fn text_of(v: Option<&Value>) -> String {
    match v {
        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
        Some(Value::Text(t)) => t.as_str().to_owned(),
        Some(Value::Uint(n)) => n.to_string(),
        Some(other) => format!("{other:?}"),
        None => "-".to_owned(),
    }
}

/// The world's ladder entries and move-ends for each walker, from tick `from` on. A step-aside counts on field 3 (the
/// body moved), never field 1.
pub(super) fn ladders(run: &Run, from_us: i64) -> BTreeMap<Id, Ladder> {
    let log = run.store.0.lock().unwrap().bytes.clone();
    let mut out: BTreeMap<Id, Ladder> = BTreeMap::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            if e.envelope.at < from_us {
                continue;
            }
            for v in e.events.iter().flatten() {
                let n = v.name.as_str();
                let node = e.envelope.node;
                match n {
                    "souls:reroute" => out.entry(node).or_default().reroute += 1,
                    "souls:make-way" => out.entry(node).or_default().make_way += 1,
                    "souls:shoulder-turn" => out.entry(node).or_default().shoulder += 1,
                    "souls:walk-out" | "souls:walked-out" => {
                        out.entry(node).or_default().walk_out += 1
                    }
                    "souls:order-ended" => out.entry(node).or_default().order_ended.push(format!(
                        "{}: {}@{}",
                        text_of(v.fields.get(&3)),
                        text_of(v.fields.get(&4)),
                        e.envelope.at / TICK_US
                    )),
                    "souls:step-aside" => {
                        let moved = v
                            .fields
                            .get(&3)
                            .and_then(|x| replica::effects::read_id(x).ok());
                        assert_eq!(
                            moved,
                            Some(node),
                            "a step-aside is written on the body moved"
                        );
                        out.entry(node).or_default().moved_aside += 1;
                        println!("DBG6185 aside tick {} body {:?} by {:?} from {:?} to {:?}", e.envelope.at / TICK_US, node, v.fields.get(&1), v.fields.get(&4), v.fields.get(&5));
                        if let Some(w) = v
                            .fields
                            .get(&1)
                            .and_then(|x| replica::effects::read_id(x).ok())
                        {
                            out.entry(w).or_default().asked_aside += 1;
                        }
                    }
                    _ if n == answers::MOVE_ENDED => {
                        let f7 = match v.fields.get(&7) {
                            Some(Value::Uint(x)) => Some(*x as i64),
                            _ => None,
                        };
                        let f11 = v
                            .fields
                            .get(&11)
                            .and_then(|x| replica::effects::read_id(x).ok())
                            .map_or("-".to_owned(), |b| format!("{}", b.counter()));
                        // A move's end is written on the zone; its field 1 is the body (`answers::note`).
                        let body = v
                            .fields
                            .get(&1)
                            .and_then(|x| replica::effects::read_id(x).ok())
                            .unwrap_or(node);
                        out.entry(body).or_default().ended.push((
                            e.envelope.at / TICK_US,
                            text_of(v.fields.get(&2)),
                            f7,
                            f11,
                        ));
                    }
                    _ => {}
                }
            }
        }
    }
    out
}

/// [`intent_bytes`]' walk with its expiry a day ahead (that one's 60 s would end a crowd's slow walks
/// `act.timed-out` and refuse the walk away sent at 5 simulated minutes, a harness limit, not the world's).
fn long_intent(soul: Id, sequence: u64, parameters: BTreeMap<u64, Value>) -> Vec<u8> {
    intent_until(soul, sequence, parameters, answers::now() + 86_400_000_000)
}

/// [`long_intent`]'s walk expiring at `expiry`, µs of world time (a lockstep world's time starts at 0).
fn intent_until(soul: Id, sequence: u64, parameters: BTreeMap<u64, Value>, expiry: i64) -> Vec<u8> {
    let i = Intent {
        actor: Actor::Soul(soul),
        verb: name("test:walk"),
        target: Some(Target::Node(ground())),
        parameters,
        sequence,
        basis: Version {
            lineage: LINEAGE,
            zone: Id::new(LINEAGE, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// A walk's final answer, if any: its sequence, done or refused by name, and the tick.
type Answer = Option<(u64, Result<Vec<u64>, String>, Option<i64>)>;
type Answers = Vec<Answer>;

/// Sends walker k's walk (sequence `seq`) to `to[k]` at `tick`, runs to `until`, and collects each final answer.
fn walks(
    run: &Run,
    seq: u64,
    tick: i64,
    to: &[Option<Vec3>],
    until: i64,
) -> (Answers, answers::Ran) {
    let mut rx: Vec<Option<_>> = (0..to.len()).map(|_| None).collect();
    // The crowd's own walks (sequence 1) may be staggered; every later walk is sent in one tick.
    let stagger = if seq == 1 {
        STAGGER.with(|s| s.get())
    } else {
        0
    };
    let order: Vec<usize> = if stagger < 0 {
        (0..to.len()).rev().collect()
    } else {
        (0..to.len()).collect()
    };
    for (i, k) in order.into_iter().enumerate() {
        let Some(p) = to[k] else {
            continue;
        };
        let (tx, r) = std::sync::mpsc::channel();
        let bytes = long_intent(walker(k), seq, point(p));
        run.world
            .events
            .send(answers::Event::ArrivalAt {
                tick: tick + i as i64 * stagger.abs(),
                bytes,
                reply: tx,
            })
            .unwrap();
        rx[k] = Some(r);
    }
    let ran = run_to(run, until);
    let out = rx
        .into_iter()
        .map(|r| {
            let r = r?;
            let ends: Vec<_> = r
                .try_iter()
                .filter(|f| answers::progress_of(f).is_none())
                .collect();
            assert!(ends.len() <= 1, "at most one final answer");
            let f = ends.first()?;
            let (s, a) = answer_in(f);
            Some((s, a, None))
        })
        .collect();
    (out, ran)
}

fn word(a: &Answer) -> String {
    match a {
        None => "NO-ANSWER".to_owned(),
        Some((_, Ok(_), t)) => format!("ok@{}", t.unwrap_or(-1)),
        Some((_, Err(e), t)) => format!("refused:{e}@{}", t.unwrap_or(-1)),
    }
}

fn crowd(label: &str, seed: u64, target: Vec3) {
    let nn = n();
    let at = starts(seed, target);
    let run = crowd_run(at.clone());
    let to: Vec<_> = (0..n()).map(|_| Some(target)).collect();
    let (first, ran1) = walks(&run, 1, 1, &to, CROWD_TICKS);
    let rows1 = last_rows(&run);
    let ran1b = run_to(&run, CROWD_TICKS + 40);
    let rows1b = last_rows(&run);
    let lad1 = ladders(&run, 0);
    let mut rest_moves = 0;
    let mut plain = 0;
    let mut short = 0;
    let mut other = Vec::new();
    for k in 0..n() {
        let w = walker(k);
        let (p, _) = rows1.get(&w).copied().unwrap_or((at[k], -1));
        let (pb, _) = rows1b.get(&w).copied().unwrap_or((at[k], -1));
        if p != pb {
            rest_moves += 1;
        }
        let l = lad1.get(&w).cloned().unwrap_or_default();
        let end = l
            .ended
            .last()
            .map(|e| e.1.clone())
            .unwrap_or_else(|| "-".to_owned());
        let ok = matches!(first[k], Some((_, Ok(_), _)));
        if ok && end == "done" {
            plain += 1;
        } else if ok && end == answers::DONE_SHORT {
            short += 1;
        }
        let d = dist(p, target);
        if !(ok && (end == "done" || end == answers::DONE_SHORT)) || p != pb {
            other.push(k);
        }
        // Every walker, one line: answer, end word, field 7, field 11, distance to the point, ladder.
        println!(
            "C5605 {label} seed {seed} w{k:02} first {} end {:?} d_point_mm {} rest_agree {} ladder r{} mw{} sh{} asked_aside{} moved_aside{} out{} order_ended {:?}",
            word(&first[k]),
            l.ended,
            d / 1000,
            p == pb,
            l.reroute,
            l.make_way,
            l.shoulder,
            l.asked_aside,
            l.moved_aside,
            l.walk_out,
            l.order_ended
        );
    }
    // Bodies nearer than two radii: at rest after the crowd, and the closest ever per pair.
    let mut rest_overlaps = Vec::new();
    for a in 0..n() {
        for b in a + 1..n() {
            let pa = rows1b.get(&walker(a)).map_or(at[a], |r| r.0);
            let pb = rows1b.get(&walker(b)).map_or(at[b], |r| r.0);
            let d = dist(pa, pb);
            if d < 2 * R {
                rest_overlaps.push((a, b, d / 1000));
            }
        }
    }
    // A refused walker's neighbourhood at rest: the point and every body within 2.5 m, mm from it (#5711).
    for k in (0..n()).filter(|&k| matches!(first[k], Some((_, Err(_), _)))) {
        let p = rows1b.get(&walker(k)).map_or(at[k], |r| r.0);
        let rel = |q: Vec3| ((q.x - p.x) / 1000, (q.z - p.z) / 1000);
        let near: Vec<_> = (0..n())
            .filter(|&j| j != k)
            .map(|j| rows1b.get(&walker(j)).map_or(at[j], |r| r.0))
            .filter(|&q| dist(p, q) < 2_500_000)
            .map(rel)
            .collect();
        println!(
            "C5605 {label} seed {seed} w{k:02} REFUSED_AT {:?} point {:?} near {near:?}",
            (p.x / 1000, p.z / 1000),
            rel(target)
        );
    }
    let min_rest1 = closest_at_rest(&rows1b, &at, None);
    let min_done1 = closest_at_rest(&rows1b, &at, Some(&first));
    let refused1 = refusals(&first);
    let ever = closest_pairs(&run, &at);
    let worst = ever.iter().map(|e| e.2).min();
    let silent = first.iter().filter(|a| a.is_none()).count();
    let refused = first
        .iter()
        .filter(|a| matches!(a, Some((_, Err(_), _))))
        .count();
    let sum = |f: fn(&Ladder) -> usize| {
        (0..n())
            .map(|k| lad1.get(&walker(k)).map_or(0, f))
            .sum::<usize>()
    };
    println!(
        "C5605 {label} seed {seed} RUNGS1 reroute {} make_way {} shoulder {} stepped_aside {} order_ended {} walk_out {}",
        sum(|l| l.reroute as usize),
        sum(|l| l.make_way as usize),
        sum(|l| l.shoulder as usize),
        sum(|l| l.moved_aside as usize),
        sum(|l| l.order_ended.len()),
        sum(|l| l.walk_out as usize)
    );
    println!(
        "C5605 {label} seed {seed} SUMMARY1 no_answer {silent} refused {refused} plain_done {plain} done_short {short} other {:?} moved_after_rest {rest_moves} rest_overlaps_mm {:?} pairs_ever_under_560 {} closest_ever_mm {:?} faults {} panicked {} faults_b {}",
        other,
        rest_overlaps,
        ever.len(),
        worst.map(|w| w / 1000),
        ran1.faults,
        ran1.panicked,
        ran1b.faults
    );
    for (a, b, d, t) in &ever {
        if *d < 2 * R - 100_000 {
            println!(
                "C5605 {label} seed {seed} PAIR w{a:02} w{b:02} closest_mm {} at_tick {t}",
                d / 1000
            );
        }
    }

    // The walk away: every walker, to a point 15 m from the crowd's point along its own bearing from it.
    let t2 = CROWD_TICKS + 41;
    let mut away = Vec::new();
    let mut from = Vec::new();
    for (k, start) in at.iter().enumerate() {
        let p = rows1b.get(&walker(k)).map_or(*start, |r| r.0);
        from.push(p);
        let (mut dx, mut dz) = (p.x - target.x, p.z - target.z);
        if (dx as f64).hypot(dz as f64) < 300_000.0 {
            // On the point itself (run 2's walker 0): its bearing is its start's.
            (dx, dz) = (start.x - target.x, start.z - target.z);
        }
        let l = ((dx as f64).hypot(dz as f64)).max(1.0);
        away.push(Some(Vec3::new(
            target.x + (dx as f64 / l * 15_000_000.0) as i64,
            0,
            target.z + (dz as f64 / l * 15_000_000.0) as i64,
        )));
    }
    let (second, ran2) = walks(&run, 2, t2, &away, t2 + AWAY_TICKS);
    let rows2 = last_rows(&run);
    let ran2b = run_to(&run, t2 + AWAY_TICKS + 40);
    let rows2b = last_rows(&run);
    let lad2 = ladders(&run, t2 * TICK_US);
    let mut out_n = 0;
    let mut not_out = Vec::new();
    let (mut away_n, mut not_away, mut aside_n) = (0, Vec::new(), 0);
    for k in 0..n() {
        let w = walker(k);
        let p = rows2.get(&w).map_or(from[k], |r| r.0);
        let pb = rows2b.get(&w).map_or(from[k], |r| r.0);
        let l = lad2.get(&w).cloned().unwrap_or_default();
        let ok = matches!(second[k], Some((_, Ok(_), _)));
        let moved = dist(pb, from[k]);
        let off = dist(pb, away[k].unwrap());
        // Walked away: its own walk answered done, at rest (two reads agree), at least 0.9 m from where it stood.
        // Out (strict, P-COMMON): that, and no move by the world (no step-aside of it) during the walk away.
        let walked = ok && p == pb && moved >= 900_000;
        let is_out = walked && l.moved_aside == 0;
        if walked {
            away_n += 1;
        } else {
            not_away.push(k);
        }
        if l.moved_aside > 0 {
            aside_n += 1;
        }
        if is_out {
            out_n += 1;
        } else {
            not_out.push(k);
        }
        if !walked || other.contains(&k) {
            // The nearest other body at rest, how far, and how far it stands from this walker's away point.
            let (j, dj) = (0..n())
                .filter(|j| *j != k)
                .map(|j| (j, dist(pb, rows2b.get(&walker(j)).map_or(from[j], |r| r.0))))
                .min_by_key(|e| e.1)
                .unwrap();
            let jp = rows2b.get(&walker(j)).map_or(from[j], |r| r.0);
            println!(
                "C5605 {label} seed {seed} w{k:02} NEAREST w{j:02} at_mm {} it_from_my_goal_mm {} its_goal_from_mine_mm {}",
                dj / 1000,
                dist(jp, away[k].unwrap()) / 1000,
                dist(away[j].unwrap(), away[k].unwrap()) / 1000
            );
            println!(
                "C5605 {label} seed {seed} w{k:02} AWAY {} end {:?} moved_mm {} off_away_mm {} rest_agree {} ladder r{} mw{} sh{} moved_aside{} order_ended {:?}",
                word(&second[k]),
                l.ended,
                moved / 1000,
                off / 1000,
                p == pb,
                l.reroute,
                l.make_way,
                l.shoulder,
                l.moved_aside,
                l.order_ended
            );
        }
    }
    println!(
        "C5605 {label} seed {seed} SUMMARY2 walked_away {away_n}/{nn} not_away {:?} stepped_aside_by_world {aside_n} strict_out {out_n}/{nn} not_out {:?} faults {} panicked {} faults_b {}",
        not_away, not_out, ran2.faults, ran2.panicked, ran2b.faults
    );
    // Overlaps at rest after the walk away, each with whether either body is one not walked away.
    let mut rest2 = Vec::new();
    for a in 0..n() {
        for b in a + 1..n() {
            let pa = rows2b.get(&walker(a)).map_or(from[a], |r| r.0);
            let pb = rows2b.get(&walker(b)).map_or(from[b], |r| r.0);
            let d = dist(pa, pb);
            if d < 2 * R {
                rest2.push((a, b, d / 1000));
            }
        }
    }
    println!("C5605 {label} seed {seed} REST2 overlaps_mm {rest2:?}");
    // Each body of a pair at rest nearer than two radii: how its walk away ended, and how far from its point.
    for &(a, b, _) in &rest2 {
        for k in [a, b] {
            let pk = rows2b.get(&walker(k)).map_or(from[k], |r| r.0);
            let l = lad2.get(&walker(k)).cloned().unwrap_or_default();
            println!(
                "C5605 {label} seed {seed} w{k:02} PAIR2 {} end {:?} off_away_mm {} away_points_apart_mm {}",
                word(&second[k]),
                l.ended,
                dist(pk, away[k].unwrap()) / 1000,
                dist(away[a].unwrap(), away[b].unwrap()) / 1000
            );
        }
    }
    let min_rest2 = closest_at_rest(&rows2b, &from, None);
    let min_done2 = closest_at_rest(&rows2b, &from, Some(&second));
    let silent2 = second.iter().filter(|a| a.is_none()).count();
    let refused2 = refusals(&second);
    let (mut plain2, mut short2) = (0, 0);
    for (k, a) in second.iter().enumerate() {
        let ok = matches!(a, Some((_, Ok(_), _)));
        let end = lad2
            .get(&walker(k))
            .and_then(|l| l.ended.last().map(|e| e.1.clone()))
            .unwrap_or_default();
        if ok && end == "done" {
            plain2 += 1;
        } else if ok && end == answers::DONE_SHORT {
            short2 += 1;
        }
    }
    let mut third_walked = 0;
    // Phase 3: each walker not walked away is sent 5 m further on along its bearing; can it walk then?
    let t3 = t2 + AWAY_TICKS + 41;
    let mut on: Vec<Option<Vec3>> = vec![None; n()];
    for &k in &not_away {
        let p = rows2b.get(&walker(k)).map_or(from[k], |r| r.0);
        let (dx, dz) = (p.x - target.x, p.z - target.z);
        let l = ((dx as f64).hypot(dz as f64)).max(1.0);
        on[k] = Some(Vec3::new(
            p.x + (dx as f64 / l * 5_000_000.0) as i64,
            0,
            p.z + (dz as f64 / l * 5_000_000.0) as i64,
        ));
    }
    if !not_away.is_empty() {
        let before: Vec<Vec3> = (0..n())
            .map(|k| rows2b.get(&walker(k)).map_or(from[k], |r| r.0))
            .collect();
        let (third, _) = walks(&run, 3, t3, &on, t3 + AWAY_TICKS);
        let rows3 = last_rows(&run);
        run_to(&run, t3 + AWAY_TICKS + 40);
        let rows3b = last_rows(&run);
        let lad3 = ladders(&run, t3 * TICK_US);
        for &k in &not_away {
            let w = walker(k);
            let p = rows3.get(&w).map_or(before[k], |r| r.0);
            let pb = rows3b.get(&w).map_or(before[k], |r| r.0);
            let l = lad3.get(&w).cloned().unwrap_or_default();
            if matches!(third[k], Some((_, Ok(_), _))) && p == pb && dist(pb, before[k]) >= 900_000
            {
                third_walked += 1;
            }
            println!(
                "C5605 {label} seed {seed} w{k:02} THIRD {} end {:?} moved_mm {} off_mm {} rest_agree {}",
                word(&third[k]),
                l.ended,
                dist(pb, before[k]) / 1000,
                dist(pb, on[k].unwrap()) / 1000,
                p == pb
            );
        }
    }
    run.world.stop();
    println!(
        "C5605 {label} seed {seed} TOTALS p1 done {plain} short {short} refused {refused1:?} unanswered {silent} min_rest_mm {} min_done_mm {} | p2 done {plain2} short {short2} refused {refused2:?} unanswered {silent2} min_rest_mm {} min_done_mm {} | p3 walked {third_walked}/{}",
        min_rest1 / 1000,
        min_done1 / 1000,
        min_rest2 / 1000,
        min_done2 / 1000,
        not_away.len()
    );
    assert_eq!((silent, silent2), (0, 0), "every walk is answered");
    assert_eq!(
        third_walked,
        not_away.len(),
        "every walker not walked away walks when sent again"
    );
    // Every body at rest, a walk refused `goal-unreachable` too: it steps back out of a body's room (#5711).
    assert!(
        min_rest1 >= 2 * R - TOL && min_rest2 >= 2 * R - TOL,
        "no two bodies at rest nearer than two radii less {TOL} µm: {min_rest1} and {min_rest2} µm"
    );
}

/// The nearest two bodies at rest are, µm, as the rows give them (a body with no row stands where it was); with
/// `answers`, only bodies whose walk was not refused.
fn closest_at_rest(
    rows: &BTreeMap<Id, (Vec3, i64)>,
    was: &[Vec3],
    answers: Option<&Answers>,
) -> i64 {
    let at = |k: usize| rows.get(&walker(k)).map_or(was[k], |r| r.0);
    let counted = |k: usize| answers.is_none_or(|a| !matches!(a[k], Some((_, Err(_), _))));
    (0..n())
        .flat_map(|a| (a + 1..n()).map(move |b| (a, b)))
        .filter(|&(a, b)| counted(a) && counted(b))
        .map(|(a, b)| dist(at(a), at(b)))
        .min()
        .unwrap_or(i64::MAX)
}

/// The refusals among `answers`, by name, and how many of each.
fn refusals(got: &Answers) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for a in got.iter().flatten() {
        if let (_, Err(e), _) = a {
            *out.entry(e.clone()).or_insert(0) += 1;
        }
    }
    out
}

/// The reader's known case: one walker, alone, 5 m east on clear ground. Its answer is a done, its last row is within
/// a spot's reach of the point, two reads 2 s apart agree, and the replayed tree has it at the same point.
#[test]
fn c5605_known_case_one_walker() {
    let target = inland_point();
    let start = Vec3::new(target.x - 5_000_000, 0, target.z);
    let mut at = vec![start];
    // The rest of the forty stand far off, 30 m south, out of the way.
    for k in 1..n() {
        at.push(Vec3::new(
            target.x - 20_000_000 + k as i64 * 1_000_000,
            0,
            target.z - 12_000_000,
        ));
    }
    let run = crowd_run(at.clone());
    let mut to: Vec<Option<Vec3>> = vec![None; n()];
    to[0] = Some(target);
    let (a, _) = walks(&run, 1, 1, &to, 400);
    let r1 = last_rows(&run)[&walker(0)].0;
    run_to(&run, 440);
    let r2 = last_rows(&run)[&walker(0)].0;
    let tree = at_of(&run.replay_on(crowd_world(&at)), walker(0));
    println!(
        "C5605 KNOWN {} last_row {:?} again {:?} tree {:?} off_um {}",
        word(&a[0]),
        r1,
        r2,
        tree,
        dist(r1, target)
    );
    let lad = ladders(&run, 0);
    let ended = lad
        .get(&walker(0))
        .map(|l| l.ended.clone())
        .unwrap_or_default();
    println!(
        "C5605 KNOWN move-ended {ended:?}; others' ends {}",
        lad.len()
    );
    assert!(matches!(a[0], Some((1, Ok(_), _))));
    assert_eq!(
        ended.len(),
        1,
        "one move-ended, read on the walker by its field 1"
    );
    assert_eq!(ended[0].1, "done");
    assert_eq!(r1, r2, "at rest, two reads agree");
    assert!(
        dist(r1, target) <= skills::route::AT_SPOT,
        "the reader sees it at its point"
    );
    assert_eq!(r1, tree, "the log's last row and the replayed tree agree");
    run.world.stop();
}

fn at_of(r: &Replica, n: Id) -> Vec3 {
    let t = r.tree();
    t.node(t.handle(n).expect("the node"))
        .expect("the node")
        .place()
        .expect("a place")
        .position
}

macro_rules! crowds {
    ($($name:ident: $label:literal, $seed:literal, $pt:ident;)*) => {
        $(
            #[test]
            fn $name() {
                crowd($label, $seed, $pt());
            }
        )*
    };
}

crowds! {
    c5605_edge_0: "edge", 0, edge_point;
    c5605_edge_1: "edge", 1, edge_point;
    c5605_edge_2: "edge", 2, edge_point;
    c5605_edge_3: "edge", 3, edge_point;
    c5605_edge_4: "edge", 4, edge_point;
    c5605_edge_5: "edge", 5, edge_point;
    c5605_edge_6: "edge", 6, edge_point;
    c5605_edge_7: "edge", 7, edge_point;
    c5605_edge_8: "edge", 8, edge_point;
    c5605_edge_9: "edge", 9, edge_point;
    c5605_inland_0: "inland", 0, inland_point;
    c5605_inland_1: "inland", 1, inland_point;
    c5605_inland_2: "inland", 2, inland_point;
    c5605_inland_3: "inland", 3, inland_point;
    c5605_inland_4: "inland", 4, inland_point;
    c5605_inland_5: "inland", 5, inland_point;
    c5605_inland_6: "inland", 6, inland_point;
    c5605_inland_7: "inland", 7, inland_point;
    c5605_inland_8: "inland", 8, inland_point;
    c5605_inland_9: "inland", 9, inland_point;
}

/// A crowd of `size` whose walks are sent `stagger` ticks apart (see [`STAGGER`]).
fn crowd_with(size: usize, stagger: i64, label: &str, seed: u64, target: Vec3) {
    SIZE.with(|s| s.set(size));
    STAGGER.with(|s| s.set(stagger));
    crowd(label, seed, target);
}

/// Crowds that left two bodies at rest nearer than two radii in a served world (#5605): 60 or 80 walkers sent to a
/// point 0.5 m from the ring's solid face, or a crowd whose walks are sent one at a time, the last walker first; and
/// the same staggered crowds sent first walker first. Fixed by #6040: a place is granted only where the walker's way
/// in is open, a walker held on its way with its way in shut is granted again, a body stepped aside never lands on a
/// place granted to another, and a walk its act's deadline stops steps back out of any body's room.
macro_rules! overlap_repros {
    ($($name:ident: $size:literal, $stagger:literal, $label:literal, $seed:literal, $pt:ident;)*) => {
        $(
            #[test]
            fn $name() {
                crowd_with($size, $stagger, $label, $seed, $pt());
            }
        )*
    };
}

overlap_repros! {
    // Two `done` walks 391 mm apart; the earlier one was stepped aside by the world after it ended.
    c5605r_ring_face_n60_2: 60, 0, "ring_face-n60", 2, ring_face;
    // A walk refused `goal-unreachable` against the face, 171 mm from a `done` walk.
    c5605r_ring_face_n80_1: 80, 0, "ring_face-n80", 1, ring_face;
    // Sent last walker first, 0.5 s apart: 30 pairs nearer than 540 mm, the nearest 209 mm.
    c5605r_ring_face_n80_down_0: 80, -10, "ring_face-n80-down", 0, ring_face;
    // Open ground, sent last walker first: a `goal-unreachable` 323 mm from the walker that took the point.
    c5605r_edge_down_0: 40, -10, "edge-down", 0, edge_point;
    // The two staggered crowds again, sent first walker first (#6040): the order the walks are sent in decides nothing.
    c5605r_ring_face_n80_up_0: 80, 10, "ring_face-n80-up", 0, ring_face;
    c5605r_edge_up_0: 40, 10, "edge-up", 0, edge_point;
}

/// #5605's crowd probe, as a sweep (#6040): each crowd's `TOTALS` line is printed and a failed check is printed as
/// `FAILED`, so a build is compared with main crowd by crowd. Ignored: run by hand, `--ignored --nocapture c5605s_`.
/// Every crowd the #5605 report ran but its ring corner (its point is not in the tree) and the one-tick crowds sent
/// last walker first (the world orders a tick's walks itself: they were byte-identical to first walker first).
fn sweep(crowds: &[(usize, i64, &str, u64, Vec3)]) {
    for (size, stagger, label, seed, at) in crowds {
        let label = format!(
            "{label}-n{size}{}",
            match stagger.signum() {
                1 => "-up",
                -1 => "-down",
                _ => "",
            }
        );
        let r = std::panic::catch_unwind(|| crowd_with(*size, *stagger, &label, *seed, *at));
        if r.is_err() {
            println!("C5605 {label} seed {seed} FAILED");
        }
    }
}

macro_rules! sweeps {
    ($($name:ident: $sizes:expr, $stagger:literal, $label:literal, $seeds:expr, $pt:ident;)*) => {
        $(
            #[test]
            #[ignore = "a sweep, run by hand (#6040)"]
            fn $name() {
                let mut crowds = Vec::new();
                for size in $sizes {
                    for seed in $seeds {
                        crowds.push((size, $stagger, $label, seed, $pt()));
                    }
                }
                sweep(&crowds);
            }
        )*
    };
}

sweeps! {
    c5605s_edge_40: [40], 0, "edge", 0..30, edge_point;
    c5605s_inland_40: [40], 0, "inland", 0..30, inland_point;
    c5605s_edge_sizes: [10, 20, 60, 80], 0, "edge", 0..3, edge_point;
    c5605s_face_40: [40], 0, "ring_face", 0..10, ring_face;
    c5605s_face_small: [10, 20], 0, "ring_face", 0..3, ring_face;
    c5605s_face_60: [60], 0, "ring_face", 0..10, ring_face;
    c5605s_face_80: [80], 0, "ring_face", 0..10, ring_face;
    c5605s_face_up: [60, 80], 10, "ring_face", 0..2, ring_face;
    c5605s_edge_up: [40], 10, "edge", 0..2, edge_point;
    c5605s_face_down: [60, 80], -10, "ring_face", 0..2, ring_face;
    c5605s_edge_down: [40], -10, "edge", 0..2, edge_point;
}

/// A refusal's detail (its answer's field 8), when it has one.
fn detail_in(frame: &[u8]) -> Option<String> {
    let Value::Map(m) = decode(frame).ok()?.value else {
        return None;
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        return None;
    };
    match a.get(&8) {
        Some(Value::Text(t)) => Some(t.as_str().to_owned()),
        Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
        _ => None,
    }
}

/// #6040 A3: forty walkers sent to the ring's face with 8 s to get there. The walks still going at the deadline end
/// `act.timed-out`, naming what to do next, and each such walker steps back out of any body's room it stopped in: once
/// every walker has landed, no two bodies at rest stand nearer than two radii less [`TOL`].
#[test]
fn c6040_walks_timed_out_in_a_crowd_name_a_next_step_and_keep_a_body_s_room() {
    SIZE.with(|s| s.set(40));
    STAGGER.with(|s| s.set(0));
    let target = ring_face();
    let at = starts(0, target);
    let run = crowd_run(at.clone());
    let mut rx = Vec::new();
    for k in 0..n() {
        let (tx, r) = std::sync::mpsc::channel();
        run.world
            .events
            .send(answers::Event::ArrivalAt {
                tick: 1,
                bytes: intent_until(walker(k), 1, point(target), TICK_US + 8_000_000),
                reply: tx,
            })
            .unwrap();
        rx.push(r);
    }
    // A minute of world time: every walk answered and every step back landed.
    run_to(&run, 1_200);
    let mut timed_out = 0;
    for r in &rx {
        for f in r.try_iter().filter(|f| answers::progress_of(f).is_none()) {
            if answer_in(&f).1 == Err(answers::TIMED_OUT.to_owned()) {
                timed_out += 1;
                assert_eq!(
                    detail_in(&f).as_deref(),
                    Some(answers::TIMED_OUT_NEXT),
                    "names a next step"
                );
            }
        }
    }
    let closest = closest_at_rest(&last_rows(&run), &at, None);
    println!(
        "C6040 timed out {timed_out} of {}; closest at rest {closest} µm",
        n()
    );
    assert!(timed_out > 0, "some walks ran out of time in the crowd");
    assert!(
        closest >= 2 * R - TOL,
        "two bodies at rest {closest} µm apart"
    );
    run.world.stop();
}

/// #6040 review: only the deadline steps a stopped walk back. A walker passing a body at rest is stopped inside its
/// room: stopped by `cancel` (a Soul's `souls:cancel`, a blocked way, the wind-down's stop and an agent taking control
/// all stop a walk so) it stays where it stopped (#5774: the world does not walk it back); timed out
/// (`Bodies::time_out`) it steps back out of the other's room.
#[test]
fn c6040_only_a_timed_out_walk_steps_back_a_cancelled_one_stays() {
    use worldd::bodies::{Ask, Asked};
    for timed_out in [false, true] {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let still = inland_point();
        let from = Vec3::new(still.x - 2_500_000, 0, still.z);
        let to = Vec3::new(still.x + 2_500_000, 0, still.z);
        let placed = [
            town.surfaces[&ground]
                .place(walker(0), frame, still, Quat::IDENTITY)
                .unwrap(),
            town.surfaces[&ground]
                .place(walker(1), frame, from, Quat::IDENTITY)
                .unwrap(),
        ];
        let mut b = Bodies::new(town, TICK_US).unwrap();
        for p in placed {
            b.add_body(humanoid(), p).unwrap();
        }
        let intent = Id::new(Scope([0x60; 16]), 6040).unwrap();
        let asked = Asked {
            body: walker(1),
            actor: Actor::Soul(walker(1)),
            ask: Ask::Walk {
                node: ground,
                point: Some(to),
                gait: None,
            },
            fallbacks: Vec::new(),
        };
        let mut now = 0;
        let mut started = b.start(vec![(intent, asked)]);
        while started.is_empty() {
            now += TICK_US;
            b.step(now);
            started = b.start(Vec::new());
        }
        assert!(started[0].1.is_ok(), "{started:?}");
        let at = |b: &Bodies| b.pose(walker(1)).expect("the walker").1;
        // Walk on until it is inside the still body's room.
        while dist(at(&b), still) >= 2 * R - TOL {
            now += TICK_US;
            b.step(now);
            assert!(now < 20_000_000, "never passed inside the room");
        }
        let stopped = at(&b);
        let cut = match timed_out {
            true => b.time_out(intent),
            false => b.cancel(intent),
        };
        assert_eq!(cut, Some(worldd::bodies::Cut::Stopped));
        for _ in 0..100 {
            now += TICK_US;
            b.step(now);
        }
        let end = at(&b);
        println!(
            "C6040 timed out {timed_out}: stopped {} µm from the still body, ended {} µm",
            dist(stopped, still),
            dist(end, still)
        );
        match timed_out {
            true => assert!(
                dist(end, still) >= 2 * R - TOL,
                "stepped back out of its room: {} µm",
                dist(end, still)
            ),
            false => assert!(
                dist(end, stopped) <= 1_000,
                "stays where it stopped: moved {} µm",
                dist(end, stopped)
            ),
        }
    }
}
