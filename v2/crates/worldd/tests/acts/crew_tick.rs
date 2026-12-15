//! #6501: the crew and its load at the controller's ticks, on #6300's panel and post ([`super`]).
//!
//! - Point 5: at a 100 ms world tick the controller ticks twice; a crew walking slantwise toward the post has its
//!   first tick admitted and its second refused within one world tick: the step admitted is written, the crew stops
//!   there, and no hand gets farther from its carrier.
//! - The restart: a world stopped while its crew holds a load refused its step starts again with the crew where it
//!   stood, and its next ticks take no step without the load.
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

// Keep the standard radius but give the visitor room beneath the raised panel.
const VISITOR_MM: i64 = 700;
fn visitor() -> Id {
    id(94)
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
        let mut build = replica::kinds::sizes::Build::STANDARD;
        if body == visitor() {
            build.height_mm = VISITOR_MM;
        }
        b.add_body_built(humanoid(), placed, build)?;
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

#[test]
fn two_leaves_in_one_tick_wait_for_a_clear_landing_and_are_each_answered_once() {
    use worldd::engine::steps::pending_member_leave_answers;
    fn other() -> (Id, Vec3) {
        (visitor(), Vec3::new(origin().x, 0, origin().z - 3_000_000))
    }
    fn scene() -> Replica {
        built_with(false, true, Some(other()))
    }
    let start = |store| {
        let mut at = positions().to_vec();
        at.push(other());
        started(scene, at, store, 50_000)
    };
    for restart in [false, true] {
        let mut clock = start(Mem::default());
        let crew = lifted(&mut clock);
        let moving = walk(&mut clock, crew, 0);
        clock.to(100);
        terminal(&moving).expect("the carriers walk away from the stock site");
        let feet = carriers_at(&clock, 100);
        let (a, b) = (feet[&w1()], feet[&w2()]);
        let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
        assert!(center.z < origin().z - 1_000_000);
        let (third, away) = other();
        let underside = material_xform(clock.run.replay_on(scene()).tree()).pos.y;
        assert!(VISITOR_MM * 1000 < underside);
        assert!(underside < replica::kinds::sizes::Build::STANDARD.height_mm * 1000);
        // The walker's radius overlaps the landing even with its centre outside the panel.
        let edge = Vec3::new(center.x, 0, center.z - 650_000);
        let enter = clock.ask(101, third, "eden:walk", ground(), point(edge));
        clock.to(160);
        terminal(&enter).expect("the third walker stands under the raised panel");
        let at = carriers_at(&clock, 160)[&third];
        assert!(
            (at.x - center.x).abs() < 300_000
                && (at.z - center.z).abs() < 500_000 + sim::ground::HUMAN_RADIUS * 1000
        );
        let leaving =
            [w1(), w2()].map(|soul| clock.ask(161, soul, "activity:leave", crew, BTreeMap::new()));
        clock.to(161);
        let state = clock.run.replay_on(scene());
        // Read that tick, before a retry on the next tick can hide a lost write.
        let bytes = clock.run.store.0.lock().unwrap().bytes.clone();
        let mut expected = Vec::new();
        for record in recover(&bytes).unwrap().records {
            if sim::recorder::is_input(&record) {
                continue;
            }
            let part = Part::read(&record).unwrap();
            if part.rest.get(&answers::TICK) != Some(&Value::Uint(161)) {
                continue;
            }
            for e in &part.effects {
                let Body::Changes(changes) = &e.body else {
                    continue;
                };
                use worldd::engine::steps::F_PARKED_LEAVES;
                if changes.iter().any(|c| {
                    matches!(&c.change, Change::Set {
                    node, field: F_PARKED_LEAVES, ..
                } if *node == crew)
                }) {
                    let Cause::Intent(id) = e.envelope.cause else {
                        panic!("leave cause")
                    };
                    expected.push(id);
                }
            }
        }
        expected.sort();
        assert_eq!(expected.len(), 2, "one write per request on the same tick");
        assert_ne!(expected[0], expected[1]);
        let pending = pending_member_leave_answers(state.tree());
        assert_eq!(pending.len(), 2, "both leave contexts survive the tick");
        let mut actual: Vec<_> = pending.iter().map(|a| a.intent).collect();
        actual.sort();
        assert_eq!(actual, expected);
        for (soul, rx) in [w1(), w2()].into_iter().zip(&leaving) {
            let a = pending.iter().find(|a| a.body == soul).unwrap();
            assert_eq!(a.request.actor, Actor::Soul(soul));
            assert_eq!(a.request.target, Some(Target::Node(crew)));
            assert_eq!(a.request.sequence, clock.sequences[&soul]);
            assert!(rx.try_iter().all(|f| answers::is_progress(&f)));
        }
        let tree = state.tree();
        assert_eq!(
            tree.node(tree.handle(plank()).unwrap()).unwrap().parent(),
            Some(crew)
        );
        if restart {
            clock.run.world.stop();
            let mut reopened = start(clock.run.store);
            reopened.sequences = clock.sequences;
            clock = reopened;
        }
        let clear = clock.ask(162, third, "eden:walk", ground(), point(away));
        clock.to(280);
        terminal(&clear).expect("the stranger can step away");
        if !restart {
            for rx in &leaving {
                assert!(!terminal(rx).unwrap().is_empty());
            }
        }
        let state = clock.run.replay_on(scene());
        assert!(pending_member_leave_answers(state.tree()).is_empty());
        let tree = state.tree();
        assert_eq!(
            tree.node(tree.handle(plank()).unwrap()).unwrap().parent(),
            Some(ground())
        );
        assert!(state.tree().handle(crew).is_none());
        clock.run.world.stop();
        let later = start(clock.run.store);
        later.to(310);
        let bytes = later.run.store.0.lock().unwrap().bytes.clone();
        later.run.world.stop();
        let mut final_ids = Vec::new();
        for record in recover(&bytes).unwrap().records {
            if sim::recorder::is_input(&record) {
                continue;
            }
            let part = Part::read(&record).unwrap();
            let Some(Value::Array(rows)) = part.rest.get(&answers::ANSWERED) else {
                continue;
            };
            for row in rows {
                let Value::Map(m) = row else { panic!("answer") };
                let (Some(id), Some(Value::Bytes(frame))) = (m.get(&3), m.get(&4)) else {
                    continue;
                };
                if let Some(a) = pending.iter().find(|a| &a.intent.to_value() == id)
                    && !answers::is_progress(frame)
                {
                    let (seq, receipt) = answer_in(frame);
                    assert_eq!(seq, a.request.sequence);
                    assert!(!receipt.unwrap().is_empty());
                    final_ids.push(a.intent);
                }
            }
        }
        final_ids.sort();
        assert_eq!(final_ids, expected);
    }
}
