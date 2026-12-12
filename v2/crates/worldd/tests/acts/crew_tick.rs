//! #6501: the crew and its load at the controller's ticks, on #6300's panel and post ([`super`]).
//!
//! - Point 5: at a 100 ms world tick the controller ticks twice; a crew walking slantwise toward the post has its
//!   first tick admitted and its second refused within one world tick: the step admitted is written, the crew stops
//!   there, and no hand gets farther from its carrier.
//! - The restart: a world stopped while its crew holds a load refused its step starts again with the crew where it
//!   stood, and its next ticks take no step without the load.
//! - The tick time (A5, ignored: a measure run by hand): 200 lone walkers, and 50 crews of two, walking.
use super::*;

/// A crew of `w1` and `w2` with the panel lifted, by tick 40.
fn lifted(clock: &mut Clock) -> Id {
    let carry = p(&[(1, Value::Text(name(&fullname(CARRY))))]);
    let entries = clock.act(1, w1(), "activity:propose", ground(), carry);
    let activity = clock.run.created(&entries, CARRY);
    let role = |r: &str| p(&[(1, Value::Text(name(r)))]);
    clock.act(3, w1(), "activity:join", activity, role("test:front"));
    clock.act(5, w2(), "activity:join", activity, role("test:back"));
    clock.act(7, w1(), "activity:start", activity, BTreeMap::new());
    clock.act(
        9,
        w1(),
        "carry:lift",
        activity,
        p(&[(1, plank().to_value())]),
    );
    clock.to(40);
    activity
}

/// The leader walks the crew from tick 41 toward its place moved `dx` along and 2 m south: toward the post.
fn walk(clock: &mut Clock, activity: Id, dx: i64) -> Receiver<Vec<u8>> {
    let [(_, f), _] = positions();
    let mut destination = point(Vec3::new(f.x + dx, 0, f.z - 2_000_000));
    destination.insert(4, activity.to_value());
    clock.ask(41, w1(), "eden:walk", ground(), destination)
}

/// Each logged tick from 41 on: whether a move ended in it, and the carry's sample written in it, if any.
fn ticks(clock: &Clock, activity: Id) -> Vec<(u64, bool, Option<Vec3>)> {
    let bytes = clock.run.store.0.lock().unwrap().bytes.clone();
    let mut out = Vec::new();
    for record in recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let part = Part::read(&record).unwrap();
        let Some(Value::Uint(tick)) = part.rest.get(&answers::TICK) else {
            continue;
        };
        let (mut ended, mut sample) = (false, None);
        for e in &part.effects {
            ended |= e
                .events
                .iter()
                .flatten()
                .any(|v| v.name.as_str() == "souls:move-ended");
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Motion(h) = &c.change
                        && h.node == activity
                    {
                        sample = Some(h.pose.position);
                    }
                }
            }
        }
        if *tick >= 41 {
            out.push((*tick, ended, sample));
        }
    }
    out
}

/// Each carrier's hand farthest from it in the audit's words (`hand N um`), by Part: those past the reach.
fn past_reach(violations: &[String]) -> Vec<(usize, i64)> {
    violations
        .iter()
        .map(|v| {
            let part = v["Part ".len()..]
                .split(',')
                .next()
                .unwrap()
                .parse()
                .unwrap();
            let hand = v.split("hand ").nth(1).unwrap().split(' ').next().unwrap();
            (part, hand.parse().unwrap())
        })
        .collect()
}

/// Point 5: 2 m east as it goes 2 m south, the crew's first tick of the controller in the world's tick 42 is clear of
/// the post and its second is not. The step admitted is the load's, written in that tick; from there the crew stands:
/// no hand gets farther from its carrier. (The turn of that first step leaves the far hand 0.5 mm past the 700 mm
/// reach, which no carry step checks: the single reach rule is #6502's.)
#[test]
fn a_crew_admitted_at_one_tick_of_the_controller_and_held_at_the_next_stops_where_it_was_admitted()
{
    let mut clock = Clock::new(true, 100_000);
    let activity = lifted(&mut clock);
    let walked = walk(&mut clock, activity, 2_000_000);
    clock.to(100);
    assert_eq!(terminal(&walked), Err("souls:carry-blocked".into()));
    let ticks = ticks(&clock, activity);
    let stop = ticks.iter().position(|t| t.1).expect("the walk ends");
    let last = ticks[..stop]
        .iter()
        .rev()
        .find_map(|t| t.2)
        .expect("a sample before");
    let at = ticks[stop]
        .2
        .expect("the step taken at the first tick of the controller is written");
    assert!(
        at.z < last.z,
        "the crew and its load went on together: {last:?} to {at:?}"
    );
    let out = audit(&clock, true, activity);
    clock.run.world.stop();
    assert!(out.blocked && out.released);
    let past = past_reach(&out.violations);
    let first = past.first().map_or(0, |p| p.0);
    let most = past
        .iter()
        .filter(|p| p.0 == first)
        .map(|p| p.1)
        .max()
        .unwrap_or(0);
    assert!(
        most < 701_000,
        "within a millimetre of reach at the step admitted: {past:?}"
    );
    assert!(
        past.iter().all(|p| p.1 <= most),
        "no hand farther once held: {past:?}"
    );
}

/// The bodies on `world`'s ground where `placed` has them, else where `at` says.
fn bodies_of(
    world: &Replica,
    at: &[(Id, Vec3)],
    placed: &worldd::bodies::Placed,
) -> Result<Bodies, replica::effects::Refusal> {
    let g = ground();
    let doors = Doors::new(
        world.header().clone(),
        tree_rules(),
        world.tree().to_state().next,
    );
    let town = Town::new(world.tree().frozen(), g, doors).unwrap();
    let frame = Frame {
        node: g,
        slot: None,
    };
    let mut b = Bodies::new(town, 50_000)?;
    for &(body, p) in at {
        let (p, q) = placed.get(&body).map_or((p, Quat::IDENTITY), |(pose, _)| {
            (pose.position, pose.orientation)
        });
        let placed = b.town.surfaces[&g].place(body, frame, p, q).unwrap();
        b.add_body(humanoid(), placed)?;
    }
    Ok(b)
}

/// `world` started on `store` (its log replayed: a restart when it holds one) with its bodies `at`, the world's tick
/// `tick_us`, the crews' panel as [`super`]'s.
fn started(world: fn() -> Replica, at: Vec<(Id, Vec3)>, store: Mem, tick_us: u64) -> Clock {
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.measures = false;
    cfg.tick = Duration::from_micros(tick_us);
    cfg.bodies = Some(Box::new(move |placed| bodies_of(&world(), &at, placed)));
    cfg.engine = Some((
        tree_rules(),
        vec![activity(CARRY, ["test:front", "test:back"])],
    ));
    let Json::Obj(mut kinds) = entries() else {
        unreachable!()
    };
    kinds.iter_mut().find(|(k, _)| k == PLANK).unwrap().1 = panel();
    let rules = Rules {
        kinds: Json::Obj(kinds).into(),
        moves: Json::Obj(Vec::new()),
    };
    let world = answers::start(world(), rules, store.clone(), cfg).unwrap();
    Clock {
        run: Run {
            world,
            store,
            path: std::path::PathBuf::new(),
        },
        sequences: BTreeMap::new(),
    }
}

/// The world started again from `clock`'s log, its crew's bodies where the log had them.
fn restarted(clock: Clock, tick_us: u64) -> Clock {
    clock.run.world.stop();
    let mut again = started(
        || fixture(true),
        positions().to_vec(),
        clock.run.store,
        tick_us,
    );
    again.sequences = clock.sequences;
    again
}

/// Where the log last had each carrier by the end of `tick`.
fn carriers_at(clock: &Clock, tick: u64) -> BTreeMap<Id, Vec3> {
    let bytes = clock.run.store.0.lock().unwrap().bytes.clone();
    let mut at = BTreeMap::new();
    for record in recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let part = Part::read(&record).unwrap();
        if !matches!(part.rest.get(&answers::TICK), Some(Value::Uint(t)) if *t <= tick) {
            continue;
        }
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                at.insert(body, pose.position);
            }
        }
    }
    at
}

/// The restart: 2 m east as it goes 2 m south (as above, at 50 ms), the crew steps once with its load and is held at
/// its next step; stopped the tick after, the crew holding its load while its landing is judged, the world starts
/// again with the crew where it stood, and its next ticks take no step of the crew's without the load's: no hand gets
/// farther from its carrier, through the load's set-down.
#[test]
fn a_crew_held_by_a_refused_load_is_held_the_same_after_a_restart() {
    let mut clock = Clock::new(true, 50_000);
    let activity = lifted(&mut clock);
    let walked = walk(&mut clock, activity, 2_000_000);
    clock.to(44);
    assert_eq!(terminal(&walked), Err("souls:carry-blocked".into()));
    let ticks = ticks(&clock, activity);
    let stop = ticks.iter().find(|t| t.1).expect("the walk ends").0;
    assert!(stop < 44, "refused before the restart, at {stop}");
    let held = carriers_at(&clock, 44);
    let [(leader, from), _] = positions();
    assert_ne!(
        held[&leader], from,
        "its leader stepped with the load before it was held"
    );
    let clock = restarted(clock, 50_000);
    clock.to(47);
    let after = carriers_at(&clock, 47);
    for body in [w1(), w2()] {
        assert_eq!(after[&body], held[&body], "the crew stands where it stood");
    }
    clock.to(100);
    let out = audit(&clock, true, activity);
    clock.run.world.stop();
    assert!(out.released, "its load set down");
    let past = past_reach(&out.violations);
    let first = past.first().map_or(0, |p| p.0);
    let most = past
        .iter()
        .filter(|p| p.0 == first)
        .map(|p| p.1)
        .max()
        .unwrap_or(0);
    assert!(
        most < 701_000,
        "within a millimetre of reach at the step taken: {past:?}"
    );
    assert!(
        past.iter().all(|p| p.1 <= most),
        "no hand farther once held: {past:?}"
    );
}

/// How many crews of two, and lone walkers, the tick-time measure has.
const CREWS: u64 = 50;
const LONE: u64 = 200;

/// A flat ground 80 m by 70 m: `CREWS` crews of two, 7 m by 6 m apart, each with a panel between them, or `LONE`
/// walkers 3.5 m by 3 m apart. Each one's id, where it stands, and its panel's.
fn crowd(crews: bool) -> (Replica, Vec<(Id, Vec3)>, Vec<Id>) {
    let g = ground();
    let (_, mut floor) = create(g, OPEN_GROUND, zone_place(), Vec3::ZERO);
    if let Change::Create { fields, .. } = &mut floor {
        fields.insert(sim::ground::scene::F_TILE_SIZE, Value::Uint(10_000));
        let tiles = (0..8)
            .flat_map(|x| (0..7).map(move |z| (x, z)))
            .map(|(x, z)| {
                Value::Array(vec![
                    Value::Uint(x),
                    Value::Uint(z),
                    Value::Bytes(vec![0; 16]),
                    Value::Bytes(vec![0]),
                ])
            })
            .collect();
        fields.insert(sim::ground::scene::F_TILES, Value::Array(tiles));
    }
    let (mut changes, mut at, mut panels) = (vec![(zone_place(), floor)], Vec::new(), Vec::new());
    let solids = sim::ground::scene::solids_for_entry(&panel())
        .unwrap()
        .unwrap();
    for i in 0..if crews { CREWS } else { LONE } {
        let mut put = |n: u64, p: Vec3| {
            changes.push(create(id(n), WALKER, g, p));
            at.push((id(n), p));
        };
        if crews {
            let c = Vec3::new(
                5_000_000 + (i % 10) as i64 * 7_000_000,
                0,
                15_000_000 + (i / 10) as i64 * 6_000_000,
            );
            put(1000 + 2 * i, Vec3::new(c.x + 1_050_000, 0, c.z));
            put(1001 + 2 * i, Vec3::new(c.x - 1_050_000, 0, c.z));
            let (on, mut panel) = create(id(3000 + i), PLANK, g, c);
            if let Change::Create { fields, .. } = &mut panel {
                fields.insert(sim::ground::scene::F_SOLIDS, solids.clone());
            }
            changes.push((on, panel));
            panels.push(id(3000 + i));
        } else {
            put(
                1000 + i,
                Vec3::new(
                    3_000_000 + (i % 20) as i64 * 3_500_000,
                    0,
                    15_000_000 + (i / 20) as i64 * 3_000_000,
                ),
            );
        }
    }
    (world_of(zone_place(), changes), at, panels)
}

/// Each tick's time on the clock (a lockstep `RunTo` of one tick), µs, over 200 ticks (10 s) while every body walks
/// 20 m north: the crews lifted first, each walked by its front.
#[allow(clippy::disallowed_methods)]
fn tick_times(crews: bool) -> Vec<u128> {
    let (_, at, panels) = crowd(crews);
    let world: fn() -> Replica = if crews {
        || crowd(true).0
    } else {
        || crowd(false).0
    };
    let mut clock = started(world, at.clone(), Mem::default(), 50_000);
    let answered = |rxs: Vec<Receiver<Vec<u8>>>| -> Vec<Vec<u64>> {
        rxs.iter()
            .map(|rx| terminal(rx).expect("answered"))
            .collect()
    };
    let mut leaders: Vec<(Id, Option<Id>)> = at.iter().map(|(b, _)| (*b, None)).collect();
    let mut t = 1;
    if crews {
        let kind = p(&[(1, Value::Text(name(&fullname(CARRY))))]);
        let rxs = (0..panels.len())
            .map(|i| clock.ask(t, at[2 * i].0, "activity:propose", ground(), kind.clone()))
            .collect();
        clock.to(t + 1);
        let carries: Vec<Id> = answered(rxs)
            .iter()
            .map(|e| clock.run.created(e, CARRY))
            .collect();
        let role = |r: &str| p(&[(1, Value::Text(name(r)))]);
        for (k, verb, params) in [
            (0, "activity:join", role("test:front")),
            (1, "activity:join", role("test:back")),
            (0, "activity:start", BTreeMap::new()),
        ] {
            t += 2;
            let rxs = (0..carries.len())
                .map(|i| clock.ask(t, at[2 * i + k].0, verb, carries[i], params.clone()))
                .collect();
            clock.to(t + 1);
            answered(rxs);
        }
        t += 2;
        let rxs = (0..carries.len())
            .map(|i| {
                clock.ask(
                    t,
                    at[2 * i].0,
                    "carry:lift",
                    carries[i],
                    p(&[(1, panels[i].to_value())]),
                )
            })
            .collect();
        clock.to(t + 1);
        answered(rxs);
        t = 60;
        clock.to(t);
        leaders = (0..carries.len())
            .map(|i| (at[2 * i].0, Some(carries[i])))
            .collect();
    }
    let walks: Vec<_> = leaders
        .iter()
        .map(|&(body, carry)| {
            let from = at.iter().find(|a| a.0 == body).unwrap().1;
            let mut to = point(Vec3::new(from.x, 0, from.z + 20_000_000));
            if let Some(c) = carry {
                to.insert(4, c.to_value());
            }
            clock.ask(t + 1, body, "eden:walk", ground(), to)
        })
        .collect();
    let mut times = Vec::new();
    for tick in t + 2..t + 202 {
        let at = std::time::Instant::now();
        clock.to(tick);
        times.push(at.elapsed().as_micros());
    }
    let ended: Vec<_> = walks
        .iter()
        .filter_map(|w| w.try_iter().find(|f| answers::progress_of(f).is_none()))
        .map(|f| answer_in(&f))
        .collect();
    assert!(
        ended.is_empty(),
        "every walk still going through the window: {} {:?}",
        ended.len(),
        ended.first()
    );
    clock.run.world.stop();
    times.sort_unstable();
    times
}

/// #6501 A5: the tick time with 200 lone walkers and with 50 crews of two, each walking. A measure, not a check:
/// `cargo test --release -p worldd --test acts tick_time -- --ignored --nocapture`.
#[test]
#[ignore = "a measure, run by hand in release"]
fn tick_time_with_lone_walkers_and_with_crews() {
    for (crews, what) in [(false, "200 lone walkers"), (true, "50 crews of two")] {
        let t = tick_times(crews);
        let at = |q: usize| t[(t.len() - 1) * q / 100];
        println!(
            "tick time, {what}: median {} us, p90 {} us, p99 {} us",
            at(50),
            at(90),
            at(99)
        );
    }
}
