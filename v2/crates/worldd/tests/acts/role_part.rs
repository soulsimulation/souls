//! #6482: a role's part on a served world (lockstep, 50 ms a tick). Eden's dance floor says its `dancer` dances while
//! its `playing` is true, on the beat. The second walker plays the deck; the first joins the dance and sends nothing
//! more. The world starts the dance itself, as the dancer's own act, under an intent minted from its `dancer` link
//! (`worldd::parts::scope_of`), and keeps it going until the music stops, the Soul acts on its own, or it leaves.
//! `cargo test -p worldd --test acts role_part -- --nocapture`.
use super::*;
use replica::time::Micros;

/// Ticks a second.
const SECOND: i64 = 20;

/// One act the world started for a part: its intent, the body, and the world times it started and ended (if it has).
#[derive(Debug)]
struct PartRun {
    intent: Id,
    body: Id,
    started: Micros,
    ended: Option<(Micros, String)>,
}

/// Every act in the log whose intent a role link's part minted (`scope_of` one of `links`), in log order; and how many
/// entries those intents caused that are not a form's own start, move or end (none: nothing about parts is written
/// beyond the acts' own records).
fn part_runs(store: &Mem, links: &[Id]) -> (Vec<PartRun>, usize) {
    let scopes: Vec<_> = links.iter().map(|l| worldd::parts::scope_of(*l)).collect();
    let (mut runs, mut other) = (Vec::<PartRun>::new(), 0);
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Cause::Intent(intent) = e.envelope.cause else {
                continue;
            };
            if !scopes.contains(&intent.scope()) {
                continue;
            }
            for ev in e.events.iter().flatten() {
                match ev.name.as_str() {
                    "souls:form-started" => runs.push(PartRun {
                        intent,
                        body: ev
                            .fields
                            .get(&2)
                            .map(|v| replica::effects::read_id(v).unwrap())
                            .unwrap(),
                        started: e.envelope.at,
                        ended: None,
                    }),
                    "souls:form-ended" => {
                        // Field 3: how it ended, its name's bytes.
                        let how = match ev.fields.get(&3) {
                            Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
                            _ => None,
                        };
                        if let Some(r) = runs.iter_mut().find(|r| r.intent == intent) {
                            r.ended = Some((e.envelope.at, how.unwrap_or_default()));
                        }
                    }
                    "souls:form-move" => {}
                    _ => other += 1,
                }
            }
        }
    }
    (runs, other)
}

/// Whether `body` is in a part's act at world time `at`.
fn dancing(runs: &[PartRun], body: Id, at: Micros) -> bool {
    runs.iter()
        .any(|r| r.body == body && r.started <= at && r.ended.as_ref().is_none_or(|e| e.0 > at))
}

/// The links of `ty` on `thing` from `body`.
fn link_of(r: &Replica, thing: Id, ty: &str, body: Id) -> Option<Id> {
    let t = r.tree();
    t.links_at(thing)
        .iter()
        .find_map(|e| (t.ty(e).as_str().ends_with(ty) && e.other == body).then_some(e.link))
}

/// The world time at tick `tick`, read from the log's last record: its tick and its entries' time (lockstep: 50 ms a
/// tick, an entry at most a tick past its tick's start).
fn at_tick(store: &Mem, tick: i64) -> Micros {
    let mut base = None;
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        if let (Some(Value::Uint(k)), Some(e)) = (p.rest.get(&answers::TICK), p.effects.first()) {
            base = Some(e.envelope.at - *k as i64 * 50_000);
        }
    }
    base.expect("a record with entries") + tick * 50_000
}

/// The world time of the last entry that set the dance floor's `playing` to `on`.
fn music_at(store: &Mem, on: bool) -> Micros {
    let mut at = None;
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Body::Changes(cs) = &e.body else { continue };
            if cs.iter().any(|c| {
                matches!(&c.change, Change::Set { node, field: 28, to: Value::Uint(v), .. }
                    if *node == dance_floor() && (*v != 0) == on)
            }) {
                at = Some(e.envelope.at);
            }
        }
    }
    at.unwrap_or_else(|| panic!("the music never set {on}"))
}

/// The DJ (the second walker) plays the deck: the music is on.
fn music_on(world: &answers::World, n: u64, t: i64) -> i64 {
    let play = intent_bytes(
        w2(),
        n,
        "eden:play_the_deck",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(world, t + 900, Some((t + 1, play)));
    assert!(matches!(done, Some(Ok(_))), "the deck plays: {done:?}");
    t
}

#[test]
fn a_dancer_dances_until_the_music_stops_it_acts_or_it_leaves_and_again_after_a_restart() {
    let (world, store, initial, _) = hall_world(
        "part",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let t = music_on(&world, 1, 0);
    // A1: one join, and nothing more from its client.
    let (done, t, _) = join_the_dance(&world, w1(), 1, t);
    assert!(matches!(done, Some(Ok(_))), "joined: {done:?}");
    let r = replay(&initial, &store);
    let link = link_of(&r, dance_floor(), "dancer", w1()).expect("the dancer's link");
    let joined_at = at_tick(&store, t);
    // Five minutes of world time, the client present but silent.
    let mut t = t;
    for _ in 0..10 {
        tell(&world, vec![(w1(), true), (w2(), true)], false);
        t = run_to(&world, t + 30 * SECOND, None).1;
    }
    let now = at_tick(&store, t);
    let (runs, other) = part_runs(&store, &[link]);
    println!(
        "#6482 A1: joined at {joined_at}, now {now} ({} s later): part runs {runs:?}",
        (now - joined_at) / 1_000_000
    );
    assert!(now - joined_at >= 300_000_000, "five minutes of world time");
    assert!(dancing(&runs, w1(), now), "still dancing five minutes on");
    assert!(runs.iter().all(|r| r.body == w1()));
    assert_eq!(other, 0, "nothing but the acts' own records");
    // A2: the music stops; the dancer is still within a second.
    let stop = intent_bytes(
        w2(),
        2,
        "eden:stop_the_music",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 2 * SECOND, Some((t + 1, stop)));
    assert!(matches!(done, Some(Ok(_))), "the music stops: {done:?}");
    let (runs, _) = part_runs(&store, &[link]);
    let off_at = music_at(&store, false);
    let stilled = runs.last().and_then(|r| r.ended.clone());
    println!("#6482 A2: music off at {off_at}; the dance ended {stilled:?}");
    let (stilled, how) = stilled.expect("the dance ended");
    assert!(
        stilled - off_at <= 1_000_000,
        "still within a second: {} µs",
        stilled - off_at
    );
    assert!(how.contains("left"), "ended as a stop ends a run: {how}");
    // It stays still while the music is off.
    let (_, t, _) = run_to(&world, t + 5 * SECOND, None);
    let (quiet, _) = part_runs(&store, &[link]);
    assert_eq!(
        quiet.len(),
        runs.len(),
        "no part started while the music is off"
    );
    // The DJ steps off and plays again: the dancer dances again within a beat.
    let off = intent_bytes(
        w2(),
        3,
        "eden:stop_playing",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, off)));
    assert!(
        matches!(done, Some(Ok(_))),
        "the DJ stops playing: {done:?}"
    );
    let t = music_on(&world, 4, t);
    let on_at = music_at(&store, true);
    let (runs, _) = part_runs(&store, &[link]);
    let again = runs.last().expect("a run");
    println!("#6482 A2: music on at {on_at}; dancing again {again:?}");
    assert!(
        again.started >= on_at && again.ended.is_none(),
        "dancing again"
    );
    assert!(
        // A beat at 120 a minute, and the tick it falls in.
        again.started - on_at <= 550_000,
        "within a beat: {} µs",
        again.started - on_at
    );
    // A3: the Soul's own act replaces the part; when it is done, the part runs again.
    let wave = intent_bytes(w1(), 2, "test:wave", Some(w1()), BTreeMap::new());
    let sent = at_tick(&store, t + 1);
    let (done, _, _) = run_to(&world, t + 200, Some((t + 1, wave)));
    assert!(matches!(done, Some(Ok(_))), "it waves: {done:?}");
    let (runs, _) = part_runs(&store, &[link]);
    println!("#6482 A3: waved, sent at {sent}; part runs {runs:?}");
    let cut = runs
        .iter()
        .find(|r| r.started < sent && r.ended.as_ref().is_some_and(|e| e.0 >= sent))
        .expect("the wave ended the dance");
    assert!(cut.ended.as_ref().unwrap().1.contains("left"));
    let last = runs.last().unwrap();
    assert!(
        last.started > cut.ended.as_ref().unwrap().0 && last.ended.is_none(),
        "dancing again after the wave"
    );
    // A4: the world restarts in the middle; the dancer dances again within 2 s.
    world.stop();
    let (world, store, _, _) =
        hall_world("part", true, store, worldd::away::GONE_AFTER, None, true);
    let (_, now, _) = run_to(&world, 0, None);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let back = at_tick(&store, now);
    let (_, t, _) = run_to(&world, now + 2 * SECOND, None);
    let (runs, other) = part_runs(&store, &[link]);
    let last = runs.last().unwrap();
    println!("#6482 A4: restarted at tick {now} ({back}); last part run {last:?}");
    assert!(
        last.started >= back && last.ended.is_none(),
        "dancing again after the restart"
    );
    assert!(
        last.started - back <= 2_000_000,
        "within 2 s: {} µs",
        last.started - back
    );
    assert_eq!(other, 0);
    // A3: leave frees it at once, and nothing starts it again.
    let leave = intent_bytes(
        w1(),
        3,
        "eden:leave_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + SECOND, Some((t + 1, leave)));
    assert!(matches!(done, Some(Ok(_))), "left: {done:?}");
    let (_, _, _) = run_to(&world, t + 5 * SECOND, None);
    let (after, _) = part_runs(&store, &[link]);
    println!("#6482 A3: left; part runs {after:?}");
    assert!(after.iter().all(|r| r.ended.is_some()), "free");
    assert_eq!(after.len(), runs.len(), "never started again");
    world.stop();
}

/// A6: a dancer holding a thing (`dance` needs empty hands) is not danced, and nothing is written to it.
#[test]
fn a_dancer_holding_a_thing_is_not_danced_and_hears_no_refusal() {
    let (world, store, initial, _) = hall_world(
        "part-held",
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let take = intent_bytes(w1(), 1, "test:take", Some(vessel()), BTreeMap::new());
    let (done, t, _) = run_to(&world, 300, Some((1, take)));
    assert!(matches!(done, Some(Ok(_))), "holding the vessel: {done:?}");
    let t = music_on(&world, 1, t);
    let (tx, rx) = std::sync::mpsc::channel();
    let join = intent_bytes(
        w1(),
        2,
        "eden:join_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    world
        .events
        .send(answers::Event::ArrivalAt {
            tick: t + 1,
            bytes: join,
            reply: tx,
        })
        .unwrap();
    let ran = ran(&world, t + 900 + 10 * SECOND);
    let answers: Vec<_> = rx
        .try_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .map(|f| answer_in(&f))
        .collect();
    let r = replay(&initial, &store);
    let link = link_of(&r, dance_floor(), "dancer", w1()).expect("joined, holding it");
    let (runs, other) = part_runs(&store, &[link]);
    println!(
        "#6482 A6: by tick {} answers {answers:?}, part runs {runs:?}",
        ran.tick
    );
    assert_eq!(answers.len(), 1, "the join's own answer, and nothing else");
    assert!(answers[0].1.is_ok(), "joined: {answers:?}");
    assert!(runs.is_empty(), "not danced");
    assert_eq!(other, 0);
    // Its hands empty (the vessel used up), the world's next try, at most 2 s after its last, starts the dance.
    let discard = intent_bytes(w1(), 3, "test:discard", Some(vessel()), BTreeMap::new());
    let at = ran.tick;
    let (done, t, _) = run_to(&world, at + 60, Some((at + 1, discard)));
    assert!(matches!(done, Some(Ok(_))), "the vessel is gone: {done:?}");
    let (runs, _) = part_runs(&store, &[link]);
    let emptied = at_tick(&store, at + 1);
    println!("#6482 A6: hands empty from about {emptied}; by tick {t} part runs {runs:?}");
    let first = runs
        .first()
        .expect("the dance starts once its hands are empty");
    assert!(
        first.started - emptied <= 2_600_000,
        "within the 2 s back-off: {} µs",
        first.started - emptied
    );
    world.stop();
}

/// A7: the tick's time with 24 members of a role whose part runs, beside the same 24 members while its `while` is
/// false. A circle of the test world takes 24 `member`s, its part the walkers' own `dance` while its `on` is true; the
/// 24 walkers stand round it and each joins (a link, no walk). Lockstep, 50 ms a tick: the wall time of 400 ticks with
/// the part off, then of 400 ticks with it on (each walker started on the next beat, then dancing), printed. The
/// ticks' work is the same but for the parts (their derivation, each tick) and the dances they run.
#[test]
// A measure of the machine's own time, never the world's.
#[allow(clippy::disallowed_methods)]
fn twenty_four_members_dancing_cost_the_tick_this_much() {
    const N: usize = 24;
    let member = |k: usize| id(600 + k as u64);
    let around = |k: usize| {
        let a = (k as f64) * std::f64::consts::TAU / N as f64;
        let c = circle_at();
        Vec3::new(
            c.x + (4_000_000.0 * a.cos()) as i64,
            0,
            c.z + (4_000_000.0 * a.sin()) as i64,
        )
    };
    let circle_part = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:circle", "owner": "thing",
      "state": { "on": { "n": 28, "type": "bool", "default": false, "audience": { "rule": "everyone" } } },
      "links": { "member": { "n": 1, "from": "body", "most": 24, "audience": { "rule": "everyone" } } },
      "geometry": { "bounds_mm": [3000, 100, 3000] },
      "roles": { "member": { "need": "optional", "part": { "act": "dance", "while": { "field": "on", "is": true }, "on_beat": true } } },
      "forms": {
        "join": { "who": "anyone", "starts": "act", "needs": [{ "need": "unlinked", "link": "member", "end": "actor" }],
          "steps": [], "effects": [{ "change": "link", "link": "member", "from": "actor", "event": "joined" }] },
        "switch_on": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "set", "field": "on", "to": true, "event": "on" }] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = circle_part.clone();
        }
    }
    let g = ground();
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(circle(), CIRCLE, g, circle_at()),
    ];
    for k in 0..N {
        built.push(create(member(k), WALKER, g, around(k)));
    }
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for k in 0..N {
            placed.push(town.surfaces[&ground].place(
                member(k),
                frame,
                around(k),
                Quat::IDENTITY,
            )?);
        }
        let mut b = Bodies::new(town, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        world_of(zone_place(), built),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    let (tx, rx) = std::sync::mpsc::channel();
    for k in 0..N {
        let join = intent_bytes(member(k), 1, "test:join", Some(circle()), BTreeMap::new());
        world
            .events
            .send(answers::Event::ArrivalAt {
                tick: 1,
                bytes: join,
                reply: tx.clone(),
            })
            .unwrap();
    }
    let _ = ran(&world, 40);
    let joined = rx
        .try_iter()
        .filter(|f| answers::progress_of(f).is_none())
        .count();
    assert_eq!(joined, N, "every member joined");
    let timed = |from: i64| {
        let t0 = std::time::Instant::now();
        let _ = ran(&world, from + 400);
        t0.elapsed()
    };
    let off = timed(40);
    let on = intent_bytes(
        member(0),
        2,
        "test:switch_on",
        Some(circle()),
        BTreeMap::new(),
    );
    world
        .events
        .send(answers::Event::ArrivalAt {
            tick: 441,
            bytes: on,
            reply: tx,
        })
        .unwrap();
    let _ = ran(&world, 480);
    let with = timed(480);
    let mut started = BTreeSet::new();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:form-started"
                    && let Some(b) = ev.fields.get(&2)
                {
                    started.insert(replica::effects::read_id(b).unwrap());
                }
            }
        }
    }
    let per = |d: std::time::Duration| d.as_micros() / 400;
    println!(
        "#6482 A7: {N} members, 400 ticks each: part off {} µs a tick, part on ({} dancing) {} µs a tick",
        per(off),
        started.len(),
        per(with)
    );
    assert_eq!(started.len(), N, "every member dances");
    world.stop();
}

/// A test circle with one member, whose `member` role's part is the walker's own form `act`, with no `while` and not
/// on the beat: due for as long as the member holds the link. The walker's entry is the tests' own with two more body
/// forms: `tap`, no steps and one effect (it counts on the walker's own `taps`), and `nod`, a half-second wait and no
/// effect (a short act that finishes normally, as a cheer or a nod does). The member joins at tick 1 (a link, no walk)
/// and sends nothing more. Lockstep, 50 ms a tick. Returns the world, its log, and the member's role link.
fn one_member_part(act: &str) -> (answers::World, Mem, Id) {
    let member = id(600);
    let at = Vec3::new(circle_at().x + 4_000_000, 0, circle_at().z);
    let circle_part = parse(
        &r#"{ "format": "souls-entry/1", "kind": "test:circle", "owner": "thing",
      "links": { "member": { "n": 1, "from": "body", "most": 1, "audience": { "rule": "everyone" } } },
      "geometry": { "bounds_mm": [3000, 100, 3000] },
      "roles": { "member": { "need": "optional", "part": { "act": "ACT" } } },
      "forms": {
        "join": { "who": "anyone", "starts": "act", "needs": [{ "need": "unlinked", "link": "member", "end": "actor" }],
          "steps": [], "effects": [{ "change": "link", "link": "member", "from": "actor", "event": "joined" }] } } }"#
            .replace("ACT", act),
    )
    .unwrap();
    let walker = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:walker", "owner": "thing",
      "state": { "taps": { "n": 28, "type": "int", "default": 0, "min": 0, "audience": { "rule": "everyone" } } },
      "forms": {
        "tap": { "who": "anyone", "starts": "act", "steps": [],
          "effects": [{ "change": "set", "field": "taps", "by": 1, "event": "tapped" }] },
        "nod": { "who": "anyone", "starts": "act", "steps": [{ "step": "wait", "us": 500000 }], "effects": [] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = circle_part.clone();
        } else if kind == WALKER {
            *entry = walker.clone();
        }
    }
    let g = ground();
    let initial = world_of(
        zone_place(),
        vec![
            create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
            create(circle(), CIRCLE, g, circle_at()),
            create(member, WALKER, g, at),
        ],
    );
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let placed = town.surfaces[&ground].place(member, frame, at, Quat::IDENTITY)?;
        let mut b = Bodies::new(town, 50_000)?;
        b.add_body(humanoid(), placed)?;
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    let join = intent_bytes(member, 1, "test:join", Some(circle()), BTreeMap::new());
    let (done, _, _) = run_to(&world, 40, Some((1, join)));
    assert!(matches!(done, Some(Ok(_))), "joined: {done:?}");
    let r = replay(&initial, &store);
    let link = link_of(&r, circle(), "member", member).expect("the member's link");
    (world, store, link)
}

/// The starts of a part's runs, in order, and the gaps between them (µs).
fn starts_and_gaps(runs: &[PartRun]) -> (Vec<Micros>, Vec<Micros>) {
    let starts: Vec<_> = runs.iter().map(|r| r.started).collect();
    let gaps = starts.windows(2).map(|w| w[1] - w[0]).collect();
    (starts, gaps)
}

/// A part whose act has no steps and one effect ends as it starts. The member runs it again and again, no sooner than
/// 2 s after each start: about five runs in ten seconds, not one (its intent still known to the forms by its effect,
/// as the run's own end, would keep it) and not one each tick (an act that ends at once must wait as a refused start
/// does).
#[test]
fn a_part_whose_act_ends_at_once_runs_again_no_sooner_than_two_seconds() {
    let (world, store, link) = one_member_part("tap");
    let (_, t, _) = run_to(&world, 40 + 10 * SECOND, None);
    let (runs, _) = part_runs(&store, &[link]);
    let (starts, gaps) = starts_and_gaps(&runs);
    println!(
        "#6482 B1: by tick {t}, {} runs of `tap`, started at {starts:?}, gaps {gaps:?} µs; runs {runs:?}",
        runs.len()
    );
    assert!(
        (3..=7).contains(&runs.len()),
        "about five runs in ten seconds: {}",
        runs.len()
    );
    assert!(
        gaps.iter().all(|g| *g >= worldd::parts::AGAIN),
        "starts at least 2 s apart: {gaps:?}"
    );
    world.stop();
}

/// A part whose act is short and finishes normally (half a second, as a nod or a cheer) starts again as soon as it is
/// done: the 2 s wait is for an act refused, cut short or ended at once, never for one that finished.
#[test]
fn a_part_whose_short_act_finishes_runs_again_at_once() {
    let (world, store, link) = one_member_part("nod");
    let (_, t, _) = run_to(&world, 40 + 10 * SECOND, None);
    let (runs, _) = part_runs(&store, &[link]);
    let (starts, gaps) = starts_and_gaps(&runs);
    println!(
        "#6482 B2: by tick {t}, {} runs of `nod`, started at {starts:?}, gaps {gaps:?} µs, ended {:?}",
        runs.len(),
        runs.iter().map(|r| r.ended.clone()).collect::<Vec<_>>()
    );
    assert!(
        runs.iter()
            .rev()
            .skip(1)
            .all(|r| r.ended.as_ref().is_some_and(|e| e.1.ends_with("done"))),
        "each nod finished"
    );
    assert!(runs.len() >= 12, "a nod after a nod: {}", runs.len());
    assert!(
        gaps.iter().all(|g| *g < 1_000_000),
        "no 2 s wait between nods: {gaps:?}"
    );
    world.stop();
}

/// #7241: a role's part on a thing that stands on another thing (a toast on a table). A test circle stands on a counter
/// 1 m up, in the counter's frame. Two roles hold their place near it (`in: "here"`, within 10 m): one `lead`, who
/// switches its `on`, and up to five `member`s; each role's part is the walker's own `nod` while `on` is true. Five
/// walkers stand 3 to 4 m from it on the open ground and one 20 m away; one joins as `lead`, the rest as `member` (a
/// link, no walk within the roles' reach). The one 20 m away is beyond it, so its join walks it to the counter the
/// circle stands on first (#7914). Before `on` nobody nods; within a second of it each of the six does. Lockstep, 50 ms
/// a tick. Fails before #7241: no body's ancestor is the counter, so none was counted in its place.
#[test]
fn a_part_runs_for_members_near_a_thing_standing_on_another_thing() {
    const NEAR: u64 = 5;
    let member = |k: u64| id(600 + k);
    let at = |k: u64| {
        let c = circle_at();
        match k {
            0 => Vec3::new(c.x + 4_000_000, 0, c.z),
            1 => Vec3::new(c.x - 4_000_000, 0, c.z),
            2 => Vec3::new(c.x, 0, c.z + 3_000_000),
            3 => Vec3::new(c.x + 3_000_000, 0, c.z + 3_000_000),
            4 => Vec3::new(c.x - 3_000_000, 0, c.z + 3_000_000),
            _ => Vec3::new(c.x + 20_000_000, 0, c.z),
        }
    };
    let circle_part = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:circle", "owner": "thing",
      "state": { "on": { "n": 28, "type": "bool", "default": false, "audience": { "rule": "everyone" } } },
      "links": { "lead": { "n": 1, "from": "body", "most": 1, "audience": { "rule": "everyone" } },
        "member": { "n": 2, "from": "body", "most": 5, "audience": { "rule": "everyone" } } },
      "geometry": { "bounds_mm": [300, 100, 300] },
      "roles": {
        "lead": { "need": "optional", "part": { "act": "nod", "while": { "field": "on", "is": true } },
          "places": { "in": "here", "within_mm": 10000 } },
        "member": { "need": "optional", "part": { "act": "nod", "while": { "field": "on", "is": true } },
          "places": { "in": "here", "within_mm": 10000 } } },
      "forms": {
        "lead": { "who": "anyone", "starts": "act", "needs": [{ "need": "unlinked", "link": "lead", "end": "actor" }],
          "steps": [], "effects": [{ "change": "link", "link": "lead", "from": "actor", "event": "led" }] },
        "join": { "who": "anyone", "starts": "act", "needs": [{ "need": "unlinked", "link": "member", "end": "actor" }],
          "steps": [], "effects": [{ "change": "link", "link": "member", "from": "actor", "event": "joined" }] },
        "switch_on": { "who": { "link": "lead" }, "starts": "act", "steps": [],
          "effects": [{ "change": "set", "field": "on", "to": true, "event": "on" }] } } }"#,
    )
    .unwrap();
    let walker = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:walker", "owner": "thing",
      "forms": { "nod": { "who": "anyone", "starts": "act", "steps": [{ "step": "wait", "us": 500000 }], "effects": [] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = circle_part.clone();
        } else if kind == WALKER {
            *entry = walker.clone();
        }
    }
    let (g, counter) = (ground(), bar());
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(counter, BAR, g, circle_at()),
        // On the counter, 1 m up: its parent is the counter, not the ground the members stand on.
        create(circle(), CIRCLE, counter, Vec3::new(0, 1_000_000, 0)),
    ];
    for k in 0..=NEAR {
        built.push(create(member(k), WALKER, g, at(k)));
    }
    let initial = world_of(zone_place(), built);
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for k in 0..=NEAR {
            placed.push(town.surfaces[&ground].place(member(k), frame, at(k), Quat::IDENTITY)?);
        }
        let mut b = Bodies::new(town, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    let mut t = 0;
    for k in 0..=NEAR {
        let form = if k == 0 { "test:lead" } else { "test:join" };
        let join = intent_bytes(member(k), 1, form, Some(circle()), BTreeMap::new());
        // #7914: the walker beyond the roles' reach walks 20 m to the counter first.
        let ticks = if k == NEAR { 400 } else { 40 };
        let (done, now, _) = run_to(&world, t + ticks, Some((t + 1, join)));
        assert!(matches!(done, Some(Ok(_))), "walker {k} joined: {done:?}");
        t = now;
    }
    let r = replay(&initial, &store);
    assert_eq!(
        parent(&r, circle()).0,
        Some(counter),
        "the circle stands on the counter"
    );
    let far = at(NEAR);
    let came = super::at(&r, member(NEAR));
    assert!(
        (came.x - far.x).abs() > 10_000_000,
        "the walker 20 m away walked to the counter to join: {came:?}"
    );
    let links: Vec<Id> = (0..=NEAR)
        .map(|k| {
            let role = if k == 0 { "lead" } else { "member" };
            link_of(&r, circle(), role, member(k)).expect("the walker's role link")
        })
        .collect();
    // Two seconds with `on` false: no part is due.
    let (_, t, _) = run_to(&world, t + 2 * SECOND, None);
    let (off, _) = part_runs(&store, &links);
    assert!(off.is_empty(), "nobody nods while `on` is false: {off:?}");
    let on = intent_bytes(
        member(0),
        2,
        "test:switch_on",
        Some(circle()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 40, Some((t + 1, on)));
    assert!(matches!(done, Some(Ok(_))), "switched on: {done:?}");
    let on_at = switched_on_at(&store);
    let (_, t, _) = run_to(&world, t + 2 * SECOND, None);
    let (runs, other) = part_runs(&store, &links);
    let first = |k: u64| {
        runs.iter()
            .filter(|r| r.body == member(k))
            .map(|r| r.started)
            .min()
    };
    let firsts: Vec<_> = (0..=NEAR).map(first).collect();
    println!(
        "#7241: by tick {t}, `on` at {on_at}; each walker's first nod (the last walked from 20 m away): {firsts:?}"
    );
    for k in 0..=NEAR {
        let s =
            first(k).unwrap_or_else(|| panic!("walker {k}, near the thing on the counter, nods"));
        assert!(
            s - on_at <= 1_000_000,
            "walker {k} nods within a second of `on`: {} µs",
            s - on_at
        );
    }
    assert_eq!(other, 0, "nothing but the acts' own records");
    world.stop();
}

/// The world time of the entry that set the test circle's `on` (field 28).
fn switched_on_at(store: &Mem) -> Micros {
    let mut at = None;
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Body::Changes(cs) = &e.body else { continue };
            if cs.iter().any(|c| {
                matches!(&c.change, Change::Set { node, field: 28, to: Value::Uint(1), .. } if *node == circle())
            }) {
                at = Some(e.envelope.at);
            }
        }
    }
    at.expect("`on` was set")
}

/// #6487 A3 and A4: Eden's toast (`content/kinds/celebration/toast.json`, its own entry, read as written) on a counter,
/// with 2 and with 20 members, close round it (a small room's 4 m square, two of them on a sofa by it) and spread over a
/// hall's span (up to 14 m from it, two on the sofa). The walker's own `toast` is a two-second wait, as the body's
/// `raise_glass` takes two seconds. The proposer raises; within a second each member's part runs, the timer lowers it
/// after six seconds and every part ends with it, and no member moves: each body's pose (its frame and its point) after
/// the raise is the one it had before it. Then the proposer leaves its role, a guest takes it and raises, and the parts
/// run again for everyone but the one who left. Lockstep, 50 ms a tick.
#[test]
fn a_toast_raises_two_and_twenty_close_and_spread_and_moves_nobody() {
    for (n, spread) in [(2, false), (20, false), (2, true), (20, true)] {
        toast_with(n, spread);
    }
}

fn toast_with(n: usize, spread: bool) {
    const TOAST: &str = include_str!("../../../../../content/kinds/celebration/toast.json");
    let label = format!("{n} {}", if spread { "spread" } else { "close" });
    let member = |k: usize| id(700 + k as u64);
    let counter_at = Vec3::new(sofa_at().x, 0, sofa_at().z + 4_000_000);
    // Two of twenty sit (one of two); the rest stand.
    let seated = if n == 2 { 1 } else { 2 };
    let fronts = [
        Vec3::new(sofa_at().x - 500_000, 0, sofa_at().z + 740_000),
        Vec3::new(sofa_at().x + 500_000, 0, sofa_at().z + 740_000),
    ];
    let standing: Vec<Vec3> = if spread {
        let mut out = Vec::new();
        for dz in [-9_000_000, -3_000_000, 3_000_000, 9_000_000] {
            for dx in [
                -10_500_000,
                -7_000_000,
                -3_500_000,
                3_500_000,
                7_000_000,
                10_500_000,
            ] {
                out.push(Vec3::new(counter_at.x + dx, 0, counter_at.z + dz));
            }
        }
        out
    } else {
        let mut out = Vec::new();
        for dz in [-1_600_000, -800_000, 0, 800_000, 1_600_000] {
            for dx in [-1_900_000, -1_100_000, 1_100_000, 1_900_000] {
                out.push(Vec3::new(counter_at.x + dx, 0, counter_at.z + dz));
            }
        }
        out
    };
    let at = move |k: usize| {
        if k < seated {
            fronts[k]
        } else {
            standing[k - seated]
        }
    };
    let toast = parse(&TOAST.replace("\"eden:toast\"", "\"test:circle\"")).unwrap();
    let walker = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:walker", "owner": "thing",
      "forms": { "toast": { "who": "anyone", "starts": "act", "steps": [{ "step": "wait", "us": 2000000 }], "effects": [] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = toast.clone();
        } else if kind == WALKER {
            *entry = walker.clone();
        }
    }
    let (g, counter) = (ground(), bar());
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(counter, BAR, g, counter_at),
        create(sofa(), SOFA, g, sofa_at()),
        // On the counter, 1 m up, in its frame.
        create(circle(), CIRCLE, counter, Vec3::new(0, 1_000_000, 0)),
    ];
    for k in 0..n {
        built.push(create(member(k), WALKER, g, at(k)));
    }
    let initial = world_of(zone_place(), built);
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for k in 0..n {
            placed.push(town.surfaces[&ground].place(member(k), frame, at(k), Quat::IDENTITY)?);
        }
        let mut b = Bodies::new(town, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        for p in sofa_places(ground) {
            b.add_place(p)?;
        }
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    // Each intent arrives at `tick`; the world runs to `to`; the final answers, in arrival order of their Souls.
    let all = |sent: Vec<Vec<u8>>, tick: i64, to: i64| {
        let (tx, rx) = std::sync::mpsc::channel();
        let k = sent.len();
        for bytes in sent {
            world
                .events
                .send(answers::Event::ArrivalAt {
                    tick,
                    bytes,
                    reply: tx.clone(),
                })
                .unwrap();
        }
        let _ = ran(&world, to);
        let out: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
            .collect();
        assert_eq!(out.len(), k, "{label}: every intent answered: {out:?}");
        out
    };
    let ok = |out: Vec<Result<Vec<u64>, String>>, what: &str| {
        for a in out {
            assert!(a.is_ok(), "{label}: {what}: {a:?}");
        }
    };
    let sits = (0..seated)
        .map(|k| intent_bytes(member(k), 1, "test:sit", Some(sofa()), BTreeMap::new()))
        .collect();
    ok(all(sits, 1, 200), "sat");
    let joins = (0..n)
        .map(|k| {
            let form = if k == 0 {
                "test:join_proposer"
            } else {
                "test:join_guest"
            };
            intent_bytes(member(k), 2, form, Some(circle()), BTreeMap::new())
        })
        .collect();
    ok(all(joins, 201, 240), "joined");
    let r = replay(&initial, &store);
    let links: Vec<Id> = (0..n)
        .map(|k| {
            let role = if k == 0 { "proposer" } else { "guest" };
            link_of(&r, circle(), role, member(k)).expect("the member's role link")
        })
        .collect();
    let before = recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .len();
    let raise = intent_bytes(member(0), 3, "test:raise", Some(circle()), BTreeMap::new());
    ok(all(vec![raise], 241, 241 + 9 * SECOND), "raised");
    let raised = switched_on_at(&store);
    let lowered = toast_lowered_at(&store);
    assert_eq!(
        lowered - raised,
        6_000_000,
        "{label}: lowered six seconds after the raise"
    );
    let (runs, other) = part_runs(&store, &links);
    for k in 0..n {
        let mine: Vec<_> = runs.iter().filter(|r| r.body == member(k)).collect();
        let first = mine.iter().map(|r| r.started).min();
        let first = first.unwrap_or_else(|| panic!("{label}: member {k} raises"));
        assert!(
            first - raised <= 1_000_000,
            "{label}: member {k} raises within a second: {} µs",
            first - raised
        );
        for r in &mine {
            assert!(
                r.started < lowered,
                "{label}: member {k} starts nothing after the lower"
            );
            let end = r.ended.as_ref().map(|e| e.0);
            assert!(
                end.is_some_and(|e| e <= lowered + 100_000),
                "{label}: member {k}'s part ends with the lower: {end:?} (lowered {lowered})"
            );
        }
    }
    assert_eq!(other, 0, "{label}: nothing but the acts' own records");
    // Nobody moved: every pose the world wrote for a member after the raise is the one it last had before it.
    // (`after` counts those written.)
    let mut last: BTreeMap<Id, (Id, Vec3)> = BTreeMap::new();
    let (mut moved, mut after) = (Vec::new(), 0);
    let bytes = store.0.lock().unwrap().bytes.clone();
    for (offset, rec) in recover(&bytes).unwrap().records.iter().enumerate() {
        if sim::recorder::is_input(rec) {
            continue;
        }
        let p = Part::read(rec).unwrap();
        let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) else {
            continue;
        };
        for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
            let now = (pose.frame.node, pose.position);
            after += usize::from(offset >= before);
            if offset >= before
                && let Some(was) = last.get(&body)
                && *was != now
            {
                moved.push((body, *was, now));
            }
            if offset < before {
                last.insert(body, now);
            }
        }
    }
    assert_eq!(
        last.len(),
        n,
        "{label}: every member's pose written before the raise"
    );
    assert!(moved.is_empty(), "{label}: nobody moved: {moved:?}");
    // The world writes a body's pose when it changes (the sits wrote theirs: those members' frame is the sofa); none
    // written after the raise, or each the same, is nobody moved.
    for k in 0..seated {
        assert_eq!(
            last[&member(k)].0,
            sofa(),
            "{label}: member {k} sits on the sofa"
        );
    }
    // A4: the proposer leaves its role; a guest takes it and raises; the parts run again, not for the one who left.
    let t = 241 + 9 * SECOND;
    let leave = intent_bytes(
        member(0),
        4,
        "test:leave_proposer",
        Some(circle()),
        BTreeMap::new(),
    );
    ok(all(vec![leave], t + 1, t + 20), "the proposer left");
    let take = intent_bytes(
        member(1),
        3,
        "test:join_proposer",
        Some(circle()),
        BTreeMap::new(),
    );
    ok(
        all(vec![take], t + 21, t + 40),
        "a guest took the proposer's role",
    );
    let again = intent_bytes(member(1), 4, "test:raise", Some(circle()), BTreeMap::new());
    ok(
        all(vec![again], t + 41, t + 41 + 2 * SECOND),
        "the new proposer raised",
    );
    let r = replay(&initial, &store);
    let mut links = links;
    links.extend(link_of(&r, circle(), "proposer", member(1)));
    let second = switched_on_at(&store);
    let (runs, _) = part_runs(&store, &links);
    for k in 0..n {
        let again = runs
            .iter()
            .any(|r| r.body == member(k) && r.started >= second);
        assert_eq!(again, k != 0, "{label}: member {k} raises again: {again}");
    }
    println!(
        "#6487 {label}: raised at {raised}, lowered at {lowered}; {} part runs; {after} poses written after the raise, none moved",
        runs.len()
    );
    world.stop();
}

/// The world time of the last entry that set the test circle's field 28 (the toast's `raised`) false.
fn toast_lowered_at(store: &Mem) -> Micros {
    let mut at = None;
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Body::Changes(cs) = &e.body else { continue };
            if cs.iter().any(|c| {
                matches!(&c.change, Change::Set { node, field: 28, to: Value::Uint(0), .. } if *node == circle())
            }) {
                at = Some(e.envelope.at);
            }
        }
    }
    at.expect("the toast was lowered")
}

/// #7914 review: a role's join done with an argument (the act's own words, bound where the world binds arguments,
/// `acts.rs`'s `bind_with` path) from beyond the role's reach walks there first, as one with none does. A test circle
/// on the open ground whose `member` holds its place within 3 m; its `join_in` takes a value (the tune it hums) and
/// links the actor. A walker 20 m off joins with `tune=high`: the join is done, it walked to the circle, and it holds
/// the role. Lockstep, 50 ms a tick.
#[test]
fn i7914_a_join_with_an_argument_from_beyond_its_reach_walks_there_first() {
    let walker_id = id(640);
    let far = Vec3::new(circle_at().x + 20_000_000, 0, circle_at().z);
    let circle_part = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:circle", "owner": "thing",
      "state": { "tune": { "n": 28, "type": "enum", "values": ["none", "low", "high"], "default": "none",
        "audience": { "rule": "everyone" } } },
      "links": { "member": { "n": 2, "from": "body", "most": 5, "audience": { "rule": "everyone" } } },
      "geometry": { "bounds_mm": [300, 100, 300] },
      "roles": { "member": { "need": "optional", "places": { "in": "here", "within_mm": 3000 } } },
      "forms": {
        "join_in": { "who": "anyone", "starts": "act", "needs": [],
          "takes": { "tune": { "type": "value", "of": ["low", "high"] } }, "steps": [],
          "effects": [{ "change": "link", "link": "member", "from": "actor", "event": "joined" },
            { "change": "set", "field": "tune", "to": { "arg": "tune" }, "event": "tuned" }] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = circle_part.clone();
        }
    }
    let g = ground();
    let built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(circle(), CIRCLE, g, circle_at()),
        create(walker_id, WALKER, g, far),
    ];
    let initial = world_of(zone_place(), built);
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let placed = town.surfaces[&ground].place(walker_id, frame, far, Quat::IDENTITY)?;
        let mut b = Bodies::new(town, 50_000)?;
        b.add_body(humanoid(), placed)?;
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    let args = BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"tune".to_vec()),
            Value::Bytes(b"high".to_vec()),
        ])]),
    )]);
    let join = intent_bytes(walker_id, 1, "test:join_in", Some(circle()), args);
    let (done, _, _) = run_to(&world, 400, Some((1, join)));
    assert!(matches!(done, Some(Ok(_))), "joined: {done:?}");
    let r = replay(&initial, &store);
    let came = super::at(&r, walker_id);
    let c = circle_at();
    let d = (i128::from(came.x - c.x).pow(2) + i128::from(came.z - c.z).pow(2)).isqrt();
    assert!(
        d <= 3_000_000,
        "walked to within the role's reach first: {d} µm off"
    );
    assert!(
        link_of(&r, circle(), "member", walker_id).is_some(),
        "holds the role"
    );
    world.stop();
}

/// The form runs whose step out was named `way-out-blocked` and that ended at or after `since` (µs after `since`, how).
fn leaves_ended(store: &Mem, since: Micros) -> Vec<(Micros, String)> {
    let mut blocked = BTreeSet::new();
    let mut ended = Vec::new();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Cause::Intent(intent) = e.envelope.cause else {
                continue;
            };
            for ev in e.events.iter().flatten() {
                if ev.name.as_str().ends_with("way-out-blocked") {
                    blocked.insert(intent);
                }
                if ev.name.as_str() == "souls:form-ended"
                    && e.envelope.at >= since
                    && let Some(Value::Bytes(how)) = ev.fields.get(&3)
                {
                    ended.push((
                        intent,
                        e.envelope.at - since,
                        String::from_utf8_lossy(how).into_owned(),
                    ));
                }
            }
        }
    }
    ended
        .into_iter()
        .filter(|(i, ..)| blocked.contains(i))
        .map(|(_, at, how)| (at, how))
        .collect()
}

/// #7973: a dancer whose every way off its place is shut by a solid notice (one standing on its place, as a god's
/// event posted with no point stands at its room's origin) leaves the dance at once. The DJ (the second walker) plays
/// and the first walker joins the dance; the world is started again with the notice standing on the floor's first
/// place, where the dancer stands, and dances it again. Its leave is answered at once: its `dancer` link goes in that
/// tick and the world starts no dance for it again, while the body stays standing in its place, its step out named
/// `way-out-blocked`. The act ends `done` once that wait's bound passes, not at its intent's expiry; the body is still
/// in its place. The dance's roles are free to it: the DJ stops the music, steps off and walks away, and the dancer
/// that left takes the deck by its own `play_the_deck` once the notice is gone (a world started again without it).
#[test]
fn i7973_a_dancer_whose_way_off_is_shut_leaves_at_once_and_its_role_is_free() {
    way_shut("way-shut-floor", false);
}

/// #7973: as [`i7973_a_dancer_whose_way_off_is_shut_leaves_at_once_and_its_role_is_free`], the floor loaded by Eden's
/// dance hall's own entry (`content/kinds/together/dance_hall.json`), a second kind whose dancers the world keeps
/// dancing.
#[test]
fn i7973_a_dance_hall_dancer_whose_way_off_is_shut_leaves_at_once_and_its_role_is_free() {
    way_shut("way-shut-hall", true);
}

fn way_shut(tag: &str, hall: bool) {
    let (world, store, _, _) = hall_world_with(
        tag,
        true,
        Mem::default(),
        worldd::away::GONE_AFTER,
        None,
        true,
        Some(false),
        hall,
    );
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let t = music_on(&world, 1, 0);
    let (done, _, seated) = join_the_dance(&world, w1(), 1, t);
    assert!(matches!(done, Some(Ok(_))), "joined: {done:?}");
    assert!(seated.contains(&(w1(), dance_floor())), "{seated:?}");
    world.stop();
    // the notice stands on the dancer's place
    let (world, store, initial, _) = hall_world_with(
        tag,
        true,
        store,
        worldd::away::GONE_AFTER,
        None,
        true,
        Some(true),
        hall,
    );
    let (_, now, seated) = run_to(&world, 0, None);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    assert!(
        seated.contains(&(w1(), dance_floor())),
        "on the floor again: {seated:?}"
    );
    let (_, t, _) = run_to(&world, now + 2 * SECOND, None);
    let r = replay(&initial, &store);
    let link = link_of(&r, dance_floor(), "dancer", w1()).expect("the dancer's link");
    let (runs, _) = part_runs(&store, &[link]);
    assert!(
        dancing(&runs, w1(), at_tick(&store, t)),
        "dancing again: {runs:?}"
    );
    let leave = intent_bytes(
        w1(),
        3,
        "eden:leave_the_dance",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let asked = at_tick(&store, t + 1);
    let (answer, t, seated) = run_to(&world, t + SECOND, Some((t + 1, leave)));
    let r = replay(&initial, &store);
    println!(
        "#7973: a second after the leave: answer {answer:?}, seated {seated:?}, dancer links {}",
        linked(&r, dance_floor(), "dancer")
    );
    let blocked = recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .iter()
        .any(|rec| String::from_utf8_lossy(rec).contains("way-out-blocked"));
    assert!(blocked, "its step out named `way-out-blocked`");
    assert!(answer.is_none(), "not ended yet: its step out waits");
    assert_eq!(
        link_of(&r, dance_floor(), "dancer", w1()),
        None,
        "its role let go at once"
    );
    assert!(
        seated.contains(&(w1(), dance_floor())),
        "standing in its place"
    );
    let (_, t, _) = run_to(&world, t + 5 * SECOND, None);
    let (after, _) = part_runs(&store, &[link]);
    assert!(
        after.iter().all(|r| r.ended.is_some()),
        "no dance: {after:?}"
    );
    // while it waits, its place is still its own: the DJ steps off the deck, walks off and joins the dance, and is
    // not admitted to the place the one that left still holds (#7973 second read)
    let held = held_at(&replay(&initial, &store), w1());
    let stop = intent_bytes(
        w2(),
        2,
        "eden:stop_the_music",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 2 * SECOND, Some((t + 1, stop)));
    assert!(matches!(done, Some(Ok(_))), "the music stops: {done:?}");
    let off = intent_bytes(
        w2(),
        3,
        "eden:stop_playing",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, t, _) = run_to(&world, t + 300, Some((t + 1, off)));
    assert!(matches!(done, Some(Ok(_))), "the DJ steps off: {done:?}");
    let away = intent_bytes(w2(), 4, "eden:walk", Some(ground()), point(at2()));
    let (done, t, _) = run_to(&world, t + 900, Some((t + 1, away)));
    assert!(matches!(done, Some(Ok(_))), "the DJ walks off: {done:?}");
    let (joined, t, _) = join_the_dance(&world, w2(), 5, t);
    let r = replay(&initial, &store);
    let (on, slot, place) = held_at(&r, w2());
    println!(
        "#7973: the DJ joins while the place is held: {joined:?}; held {:?}, the DJ {:?}",
        held,
        (on, slot, place)
    );
    assert_eq!(held_at(&r, w1()), held, "the one that left keeps its place");
    assert!(matches!(joined, Some(Ok(_))), "the DJ joins: {joined:?}");
    assert_eq!(
        (on, slot),
        (Some(dance_floor()), held.1),
        "the DJ on the floor's dancer places"
    );
    {
        let (a, b) = (
            place.expect("a place").position,
            held.2.expect("a place").position,
        );
        let apart = (a.x - b.x).abs() + (a.z - b.z).abs();
        assert!(
            apart >= 900_000,
            "not admitted to its place: {apart} µm off"
        );
    }
    let (_, _, seated) = run_to(&world, t + 60 * SECOND, None);
    let ends = leaves_ended(&store, asked);
    println!("#7973: the leave ended {ends:?} (µs after it was asked); seated {seated:?}");
    let [(after_us, how)] = ends.as_slice() else {
        panic!("ended once: {ends:?}")
    };
    assert_eq!(how, "souls:done");
    assert!(
        (59_000_000..=62_000_000).contains(after_us),
        "by its step out's bound, not its expiry: {after_us} µs"
    );
    assert!(
        seated.contains(&(w1(), dance_floor())),
        "still in its place"
    );
    assert_eq!(
        part_runs(&store, &[link]).0.len(),
        after.len(),
        "never danced again"
    );
    world.stop();
    // the notice gone, the one that left takes the deck the DJ stepped off
    let (world, store, initial, _) = hall_world_with(
        tag,
        true,
        store,
        worldd::away::GONE_AFTER,
        None,
        true,
        Some(false),
        hall,
    );
    let (_, t, _) = run_to(&world, 0, None);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let play = intent_bytes(
        w1(),
        4,
        "eden:play_the_deck",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, _, seated) = run_to(&world, t + 900, Some((t + 1, play)));
    let r = replay(&initial, &store);
    println!("#7973: the one that left plays the deck: {done:?}, seated {seated:?}");
    assert!(matches!(done, Some(Ok(_))), "takes the deck: {done:?}");
    assert_eq!(linked(&r, dance_floor(), "dj"), 1);
    assert!(link_of(&r, dance_floor(), "dj", w1()).is_some(), "its own");
    world.stop();
}

/// #8133 A1: a dance party on Eden's dance floor, a DJ and six dancers, each a Soul that sends one form. The DJ plays
/// the deck and holds its place there; the world then runs its part (the walker's `play_music`, on the beat) while `playing`
/// is true, and each dancer's (`dance`, on the beat). Each part's act begins on a tick that crosses a whole beat of the
/// world's (120 a minute from world time 0), so at one world time the DJ and the six are all in their parts, each begun
/// on the same beat grid. The dancers join one after another, so they begin on different beats of it.
#[test]
fn a8133_a_dj_plays_and_six_dancers_dance_on_its_beat() {
    const N: usize = 6;
    /// A beat at 120 a minute, and the tick a start may fall in after it.
    const BEAT: Micros = 500_000;
    const TICK: Micros = 50_000;
    let dj = id(700);
    let dancer = |k: usize| id(701 + k as u64);
    let f = dance_floor_at();
    let dj_at = Vec3::new(f.x, 0, f.z - 8_000_000);
    let dancer_at =
        move |k: usize| Vec3::new(f.x - 2_500_000 + k as i64 * 1_000_000, 0, f.z + 8_000_000);
    let floor = || {
        vec![(
            dance_floor(),
            DANCE_FLOOR,
            dance_floor_at(),
            BTreeMap::new(),
        )]
    };
    let g = ground();
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(dj, WALKER, g, dj_at),
    ];
    for k in 0..N {
        built.push(create(dancer(k), WALKER, g, dancer_at(k)));
    }
    let old = world_of(zone_place(), built);
    let header = hall_header(&old);
    let mut initial = Replica::restored(header.clone(), old.tree().frozen(), old.version());
    initial
        .apply(&made_part(&header, initial.version(), g, floor(), false))
        .unwrap();
    let mut rules = tree_rules();
    rules.kinds.insert(
        pinned(DANCE_FLOOR),
        Kind {
            owner: "thing".into(),
            children: BTreeSet::new(),
            slots: BTreeMap::from([
                (1, BTreeSet::from(["body".to_owned()])),
                (2, BTreeSet::from(["body".to_owned()])),
            ]),
            hands: None,
            fields: Default::default(),
        },
    );
    let mut kinds = entries();
    let Json::Obj(loaded) = &mut kinds else {
        unreachable!()
    };
    for kind in KINDS {
        loaded.push((kind.into(), entry(kind)));
    }
    let store = Mem::default();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (mut base, ground) = town();
        let part = made_part(&header, base.tree.next(), ground, floor(), false);
        base.tree.apply(&header, &part)?;
        base.doors.header = header.clone();
        base.doors.next = base.tree.next();
        let mut town = Town::new(base.tree, ground, base.doors).expect("the town with the floor");
        // The floor's places as a served world registers them from its entry: the deck, and the floor's grid.
        let (places, ..) =
            worldd::places::register(&mut town, &[(DANCE_FLOOR.to_owned(), entry(DANCE_FLOOR))]);
        let planner = town.copy().expect("an independent planner town");
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = vec![town.surfaces[&ground].place(dj, frame, dj_at, Quat::IDENTITY)?];
        for k in 0..N {
            placed.push(town.surfaces[&ground].place(
                dancer(k),
                frame,
                dancer_at(k),
                Quat::IDENTITY,
            )?);
        }
        let mut b = Bodies::with_planner(town, planner, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        for p in places {
            b.add_place(p)?;
        }
        Ok(b)
    }));
    cfg.engine = Some((rules, Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: kinds.into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the party's world starts");
    let present: Vec<(Id, bool)> = std::iter::once(dj)
        .chain((0..N).map(dancer))
        .map(|b| (b, true))
        .collect();
    tell(&world, present.clone(), true);
    // The DJ plays the deck: one form.
    let play = intent_bytes(
        dj,
        1,
        "eden:play_the_deck",
        Some(dance_floor()),
        BTreeMap::new(),
    );
    let (done, mut t, _) = run_to(&world, 900, Some((1, play)));
    assert!(matches!(done, Some(Ok(_))), "the deck plays: {done:?}");
    let on_at = music_at(&store, true);
    // Six dancers join, one after another: one form each, and nothing more from their clients.
    for k in 0..N {
        tell(&world, present.clone(), true);
        let (done, next, _) = join_the_dance(&world, dancer(k), 1, t);
        assert!(matches!(done, Some(Ok(_))), "dancer {k} joined: {done:?}");
        t = next;
    }
    tell(&world, present.clone(), true);
    let (_, t, seated) = run_to(&world, t + 10 * SECOND, None);
    let now = at_tick(&store, t);
    let r = replay(&initial, &store);
    let dj_link = link_of(&r, dance_floor(), "dj", dj).expect("the DJ's link");
    let links: Vec<Id> = (0..N)
        .map(|k| link_of(&r, dance_floor(), "dancer", dancer(k)).expect("a dancer's link"))
        .collect();
    let (dj_runs, dj_other) = part_runs(&store, &[dj_link]);
    let (runs, other) = part_runs(&store, &links);
    println!(
        "#8133 A1: music on at {on_at}, now {now}; {} in their places",
        seated.len()
    );
    println!("#8133 A1: the DJ's part runs {dj_runs:?}");
    println!("#8133 A1: the dancers' part runs {runs:?}");
    // The DJ holds its place at the deck, the music is on, and the DJ plays: its part, begun on a beat.
    assert!(seated.contains(&(dj, dance_floor())), "{seated:?}");
    assert!(dancing(&dj_runs, dj, now), "the DJ plays");
    assert!(dj_runs.iter().all(|r| r.body == dj));
    assert_eq!(
        (dj_other, other),
        (0, 0),
        "nothing but the acts' own records"
    );
    // Every dancer dances now, and every part's act (the DJ's and the dancers') began on a whole beat.
    for k in 0..N {
        assert!(dancing(&runs, dancer(k), now), "dancer {k} dances");
    }
    let off: Vec<Micros> = dj_runs
        .iter()
        .chain(runs.iter())
        .map(|r| r.started.rem_euclid(BEAT))
        .collect();
    println!("#8133 A1: each start past its beat, µs: {off:?}");
    assert!(
        off.iter().all(|d| *d < TICK),
        "every part begins on a beat: {off:?}"
    );
    let firsts: BTreeSet<Micros> = (0..N)
        .filter_map(|k| runs.iter().find(|r| r.body == dancer(k)).map(|r| r.started))
        .collect();
    assert!(firsts.len() > 1, "the dancers joined on different beats");
    world.stop();
}

#[path = "shared_meal.rs"]
mod shared_meal;

#[path = "played_card.rs"]
mod played_card;
#[path = "table_leave.rs"]
mod table_leave;
