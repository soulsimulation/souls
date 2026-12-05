//! #5735: a pending safe release outlives the ordinary act deadline and a restart.
//! Registered by the fixture owner after the member fixture dependency is integrated.
use super::*;
use replica::activity::F_MEMBERS;
use replica::effects::{Cause, Part, read_id};
use sim::activity::carry::grips::{GRIPS, Holds, RELEASED};
use worldd::engine::steps::{F_MEMBER_ACTIVITY, F_MEMBER_LEAVE, F_MEMBER_LEAVE_ANSWER};

fn field_values(part: &Part, crew: Id, field: u64) -> Vec<&Value> {
    part.effects
        .iter()
        .flat_map(|e| match &e.body {
            replica::effects::Body::Changes(changes) => changes.as_slice(),
            _ => &[],
        })
        .filter_map(|c| match &c.change {
            replica::effects::Change::Set {
                node, field: f, to, ..
            } if *node == crew && *f == field => Some(to),
            _ => None,
        })
        .collect()
}

// Unlike the older fixture's logged(), retain answer-only and idle records.
fn all_parts(w: &Seeded) -> Vec<Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(&r).unwrap())
        .collect()
}

fn tick(w: &Seeded) -> u64 {
    all_parts(w)
        .iter()
        .filter_map(|p| match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => Some(*t),
            _ => None,
        })
        .max()
        .unwrap()
}

fn terminal(w: &Seeded, intent: Id) -> Vec<Got> {
    terminal_parts(&all_parts(w), intent)
}

fn terminal_parts(parts: &[Part], intent: Id) -> Vec<Got> {
    parts
        .iter()
        .flat_map(|p| match p.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => rows.clone(),
            _ => Vec::new(),
        })
        .filter_map(|r| {
            let Value::Map(row) = r else {
                return None;
            };
            if row.get(&3) != Some(&intent.to_value()) {
                return None;
            }
            let Some(Value::Bytes(frame)) = row.get(&4) else {
                panic!("stored answer frame");
            };
            if answers::is_progress(frame) {
                return None;
            }
            Some(read_answer(&decode(frame).unwrap().value))
        })
        .collect()
}

// Keep this poll local to this fixture; the injected reader makes append interleavings deterministic.
fn release_poll(mut read: impl FnMut() -> Vec<Part>, crew: Id, intent: Id) -> (bool, Vec<Got>) {
    let parts = read();
    let released_record = parts.iter().position(|part| {
        part.effects
            .iter()
            .flat_map(|e| e.events.iter().flatten())
            .any(|ev| {
                ev.name.as_str() == GRIPS
                    && ev.fields.get(&1) == Some(&crew.to_value())
                    && Holds::read(&Value::Map(ev.fields.clone()))
                        .is_some_and(|h| h.phase == RELEASED)
            })
    });
    let released = released_record.is_some();
    let receipts = terminal_parts(&parts, intent);
    assert!(
        receipts.len() <= 1,
        "one final answer for the original leave"
    );
    if let Some(receipt_record) = parts
        .iter()
        .position(|part| !terminal_parts(std::slice::from_ref(part), intent).is_empty())
    {
        assert!(
            released_record.is_some_and(|record| record <= receipt_record),
            "receipt cannot precede physical release"
        );
    }
    (released, receipts)
}

fn release_poll_fixture(crew: Id, intent: Id, released: bool, receipt: bool) -> Part {
    use replica::effects::{Body, Effect, Envelope, Event};
    let effects = if released {
        vec![Effect {
            envelope: Envelope {
                sequence: 0,
                at: 0,
                cause: Cause::Intent(intent),
                actor: Actor::World,
                audience: Audience::Everyone,
                node: crew,
            },
            body: Body::Changes(Vec::new()),
            events: Some(vec![Event {
                name: Name::new(GRIPS).unwrap(),
                fields: Holds {
                    load: crew,
                    phase: RELEASED.into(),
                    since: 0,
                    until: None,
                    holds: Vec::new(),
                }
                .fields(crew)
                .unwrap(),
                changes: Vec::new(),
                rest: BTreeMap::new(),
            }]),
            rest: BTreeMap::new(),
        }]
    } else {
        Vec::new()
    };
    let header = replica::effects::Header::read(
        &replica::effects::fixture_bytes(replica::effects::FIXTURE_HEADER).unwrap(),
    )
    .unwrap();
    let mut part = Part::of_effects(header.hash().to_bytes(), effects).unwrap();
    if receipt {
        let frame = encode(&Value::Map(BTreeMap::from([
            (1, Value::Array(vec![Value::Uint(0); 4])),
            (2, Value::Map(BTreeMap::from([(3, Value::Uint(1))]))),
        ])))
        .unwrap();
        part.rest.insert(
            answers::ANSWERED,
            Value::Array(vec![Value::Map(BTreeMap::from([
                (3, intent.to_value()),
                (4, Value::Bytes(frame)),
            ]))]),
        );
    }
    part
}

#[test]
fn release_poll_uses_one_snapshot_when_completion_is_appended_between_reads() {
    let crew = Id::new(Scope([42; 16]), 1).unwrap();
    let intent = Id::new(Scope([42; 16]), 2).unwrap();
    let completed = release_poll_fixture(crew, intent, true, true);
    let mut reads = 0;
    let mut read = || {
        reads += 1;
        if reads == 1 {
            Vec::new()
        } else {
            vec![completed.clone()]
        }
    };
    let (released, receipts) = release_poll(&mut read, crew, intent);
    assert!(
        !released && receipts.is_empty(),
        "the first snapshot predates completion"
    );
    let (released, receipts) = release_poll(&mut read, crew, intent);
    assert!(released && receipts.len() == 1);
    assert_eq!(reads, 2, "one immutable journal snapshot per poll");
}

#[test]
fn release_poll_accepts_release_before_receipt_and_same_record() {
    let crew = Id::new(Scope([42; 16]), 1).unwrap();
    let intent = Id::new(Scope([42; 16]), 2).unwrap();
    let released = release_poll_fixture(crew, intent, true, false);
    let receipt = release_poll_fixture(crew, intent, false, true);
    let together = release_poll_fixture(crew, intent, true, true);
    for parts in [
        vec![released.clone(), receipt.clone()],
        vec![together.clone()],
    ] {
        let (released, receipts) = release_poll(|| parts.clone(), crew, intent);
        assert!(released && receipts.len() == 1);
    }
}

#[test]
fn release_poll_rejects_early_and_duplicate_receipts() {
    let crew = Id::new(Scope([42; 16]), 1).unwrap();
    let intent = Id::new(Scope([42; 16]), 2).unwrap();
    let released = release_poll_fixture(crew, intent, true, false);
    let receipt = release_poll_fixture(crew, intent, false, true);
    let together = release_poll_fixture(crew, intent, true, true);
    for parts in [
        vec![receipt.clone()],
        vec![receipt.clone(), released],
        vec![together, receipt],
    ] {
        assert!(
            std::panic::catch_unwind(|| release_poll(|| parts.clone(), crew, intent)).is_err(),
            "early or duplicate receipts must still fail"
        );
    }
}

fn await_fact<T>(seconds: u64, what: &str, mut read: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(value) = read() {
            return value;
        }
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

fn members(w: &Seeded, activity: Id) -> Vec<Id> {
    let (r, _) = served_copy(w);
    let Some(n) = r.tree().handle(activity).and_then(|h| r.tree().node(h)) else {
        return Vec::new();
    };
    let Some(Value::Array(ms)) = n.fields().get(&F_MEMBERS) else {
        panic!("members");
    };
    ms.iter()
        .map(|m| {
            let Value::Array(m) = m else {
                panic!("member");
            };
            read_id(&m[1]).unwrap()
        })
        .collect()
}

fn pending(w: &Seeded, crew: Id) -> Option<Id> {
    let (r, _) = served_copy(w);
    let node = r.tree().node(r.tree().handle(crew)?)?;
    let Value::Array(ids) = node.fields().get(&F_MEMBER_LEAVE)? else {
        return None;
    };
    ids.first().and_then(|id| read_id(id).ok())
}

fn waiting_for_helper(w: &Seeded, activity: Id, from: u64) -> bool {
    all_parts(w)
        .iter()
        .flat_map(|p| &p.effects)
        .filter(|e| e.envelope.sequence >= from)
        .flat_map(|e| e.events.iter().flatten())
        .any(|ev| {
            ev.name.as_str() == "souls:member-waiting"
                && ev.fields.get(&1) == Some(&activity.to_value())
                && ev.fields.get(&2) == Some(&Value::Bytes(b"raise.crew-too-small".to_vec()))
        })
}

/// Wait for the served clock itself to advance beyond the default deadline, not merely for a quiet socket.
fn past_deadline(w: &Seeded, intent: Id, crew: Id, observer: &mut Hand) {
    let cfg = answers::Config::new(w.root.scope(), 1);
    let ticks = u64::try_from(cfg.deadline).unwrap() / cfg.tick.as_micros() as u64 + 2;
    let from = tick(w);
    let mut next_probe = Instant::now();
    await_fact(
        30,
        "the live clock passes the ordinary act deadline",
        || {
            // Idle ticks need no durable record. A refused unrelated verb publishes the live tick without
            // moving a body, joining the activity, or replaying the accepted leave.
            if Instant::now() >= next_probe {
                let probe = observer.act("test:clock-probe", w.ground, BTreeMap::new());
                assert_eq!(probe.kind, 2, "the clock probe changes no world state");
                next_probe = Instant::now() + Duration::from_secs(1);
            }
            let ended = terminal(w, intent);
            assert!(
                ended.is_empty(),
                "pending leave must not time out or finish early; advanced {} ticks of {ticks}, terminal {ended:?}",
                tick(w).saturating_sub(from)
            );
            assert_eq!(pending(w, crew), Some(intent));
            (tick(w) > from + ticks).then_some(())
        },
    );
}

#[test]
fn last_holder_leave_survives_deadline_restart_and_helper_lowering_once() {
    let mut c = super::member_steps::Case::build("leave-held", "deck_bay", Some("upright_a"), 2);
    c.join();
    c.filled(60);
    let load = c.parts["upright_a"];
    let (crew, parent) = await_fact(20, "a real child crew holds the seated frame", || {
        let (r, _) = served_copy(&c.w);
        let tree = r.tree();
        tree.children(tree.handle(load)?)
            .unwrap_or(&[])
            .iter()
            .find_map(|h| {
                let crew = tree.node(*h)?;
                Some((
                    crew.id(),
                    read_id(crew.fields().get(&F_MEMBER_ACTIVITY)?).ok()?,
                ))
            })
    });
    let (_, holders) = grips_said(&c.w, crew, |phase, bodies| {
        phase == "souls:held" && bodies.len() == 1
    });
    let holder = c
        .hands
        .iter()
        .position(|h| body_of(&c.w, h.soul) == holders[0])
        .unwrap();
    let helper = 1 - holder;
    let leaving_body = holders[0];
    let leave_other = c.hands[helper].act("activity:leave", parent, BTreeMap::new());
    assert_eq!(leave_other.kind, 1, "the spare parent member leaves first");
    assert_eq!(members(&c.w, parent), vec![leaving_body]);

    // Send once; durable F_MEMBER_LEAVE is acceptance, not a terminal success receipt.
    let from = served_copy(&c.w).0.tree().next();
    let holder_soul = c.hands[holder].soul;
    let helper_soul = c.hands[helper].soul;
    c.hands[holder].send("activity:leave", parent, BTreeMap::new());
    let sequence = c.hands[holder].sequence;
    let intent = await_fact(10, "the original leave is durably pending", || {
        pending(&c.w, crew)
    });
    let accepted = all_parts(&c.w);
    let accepted = accepted.iter().find(|p| field_values(p, crew, F_MEMBER_LEAVE).iter().any(|v| {
        matches!(v, Value::Array(ids) if ids.first() == Some(&intent.to_value()) && ids.last() == Some(&parent.to_value()))
    })).expect("accepted original leave");
    assert!(
        field_values(accepted, crew, F_MEMBER_LEAVE_ANSWER)
            .iter()
            .any(|v| **v != Value::Array(Vec::new())),
        "pending leave and its answer context are durable in the same tick"
    );
    await_fact(10, "pending release names the missing helper", || {
        waiting_for_helper(&c.w, parent, from).then_some(())
    });
    past_deadline(&c.w, intent, crew, &mut c.hands[helper]);
    let helper_sequence = c.hands[helper].sequence;
    assert!(members(&c.w, parent).contains(&leaving_body));
    assert!(members(&c.w, crew).contains(&leaving_body));

    // Stop only this synthetic world, then reconnect without replaying joins or inventing a new leave.
    let socket = c.w.dir.parent().unwrap().join("s");
    c.hands.clear();
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    let server = serve_with(&c.w, &socket, None);
    server.line("listening ", 120);
    c.server = server;
    assert_eq!(pending(&c.w, crew), Some(intent));
    let mut returning = Hand::new(&socket, &c.w, helper_soul);
    // Preserve the helper's sequence, including its refused clock probes, across restart.
    returning.sequence = helper_sequence;
    past_deadline(&c.w, intent, crew, &mut returning);
    assert!(members(&c.w, parent).contains(&leaving_body));
    assert!(terminal(&c.w, intent).is_empty());
    let joined = returning.act("activity:join", parent, BTreeMap::new());
    assert_eq!(joined.kind, 1, "the helper rejoins the parent once");
    let lowering_started = Instant::now();
    loop {
        let (released, receipts) = release_poll(|| all_parts(&c.w), crew, intent);
        if released && receipts.len() == 1 {
            break;
        }
        assert!(
            lowering_started.elapsed() < Duration::from_secs(60),
            "lawful lowering completion: released={released}, receipts={receipts:?}, pending={}, holder_in_parent={}, holder_in_crew={}",
            pending(&c.w, crew).is_some(),
            members(&c.w, parent).contains(&leaving_body),
            members(&c.w, crew).contains(&leaving_body)
        );
        std::thread::sleep(Duration::from_millis(50));
    }
    let receipts = terminal(&c.w, intent);
    assert_eq!(
        receipts[0].kind, 1,
        "the original leave finishes successfully"
    );
    assert_eq!(pending(&c.w, crew), None);
    assert!(!members(&c.w, parent).contains(&leaving_body));
    assert!(!members(&c.w, crew).contains(&leaving_body));
    let (r, _) = served_copy(&c.w);
    let placed = r.tree().node(r.tree().handle(load).unwrap()).unwrap();
    assert_eq!(placed.parent(), Some(c.w.ground));
    assert_eq!(placed.slot(), None);
    let up = placed
        .place()
        .unwrap()
        .orientation
        .rotate(Vec3::new(0, M, 0))
        .unwrap();
    assert!(
        up.y.abs() < 20_000,
        "the frame rests lying, never abandoned upright"
    );
    let ground = c.w.ground;
    let lowering: Vec<_> = all_parts(&c.w)
        .into_iter()
        .flat_map(|p| p.effects)
        .filter(|e| e.envelope.cause == Cause::Intent(intent))
        .flat_map(|e| match e.body {
            replica::effects::Body::Changes(cs) => cs,
            _ => Vec::new(),
        })
        .filter_map(|c| match c.change {
            replica::effects::Change::Motion(m)
                if m.node == crew && m.pose.frame.node == ground =>
            {
                Some(m)
            }
            _ => None,
        })
        .collect();
    assert!(
        lowering.len() > 20,
        "release retains physical lowering samples with the original leave cause"
    );
    for pair in lowering.windows(2) {
        assert!(
            pair[1].at >= pair[0].at,
            "lowering samples advance on the clock"
        );
    }
    assert!(
        lowering.last().unwrap().at > lowering.first().unwrap().at,
        "lowering takes time rather than collapsing to one tick"
    );
    let parts = all_parts(&c.w);
    let released_record = parts
        .iter()
        .position(|p| {
            p.effects
                .iter()
                .flat_map(|e| e.events.iter().flatten())
                .any(|ev| {
                    ev.name.as_str() == GRIPS
                        && ev.fields.get(&1) == Some(&crew.to_value())
                        && Holds::read(&Value::Map(ev.fields.clone()))
                            .is_some_and(|h| h.phase == RELEASED)
                })
        })
        .unwrap();
    let receipt_record = parts
        .iter()
        .position(|p| match p.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => rows.iter().any(|row| {
                let Value::Map(r) = row else {
                    return false;
                };
                r.get(&3) == Some(&intent.to_value())
                    && matches!(r.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame))
            }),
            _ => false,
        })
        .unwrap();
    assert!(
        receipt_record >= released_record,
        "durable release precedes the final receipt"
    );
    for field in [F_MEMBER_LEAVE, F_MEMBER_LEAVE_ANSWER] {
        assert!(
            field_values(&parts[receipt_record], crew, field).contains(&&Value::Array(Vec::new())),
            "pending identity and answer context clear with the final answer"
        );
    }

    // The final answer and its original validated intent survive a second restart. Retrying that exact
    // sequence returns the retained frame, without another leave or physical lowering.
    let Value::Array(rows) = &parts[receipt_record].rest[&answers::ANSWERED] else {
        panic!("answer rows");
    };
    let row = rows.iter().find_map(|row| match row {
        Value::Map(row) if row.get(&3) == Some(&intent.to_value())
            && matches!(row.get(&4), Some(Value::Bytes(frame)) if !answers::is_progress(frame)) => Some(row),
        _ => None,
    }).unwrap();
    assert_eq!(row.get(&2), Some(&Value::Uint(sequence)));
    let original = encode(&row[&5]).unwrap();
    let Value::Bytes(expected_frame) = &row[&4] else {
        panic!("terminal frame");
    };
    drop(returning);
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    c.server = serve_with(&c.w, &socket, None);
    c.server.line("listening ", 120);
    let mut retry = Hand::new(&socket, &c.w, holder_soul);
    for _ in 0..2 {
        retry
            .s
            .write_all(&(original.len() as u32).to_be_bytes())
            .unwrap();
        retry.s.write_all(&original).unwrap();
        let mut len = [0; 4];
        retry.s.read_exact(&mut len).unwrap();
        let mut frame = vec![0; u32::from_be_bytes(len) as usize];
        retry.s.read_exact(&mut frame).unwrap();
        // The socket adds per-delivery timing in outer field 3; version and answer remain the exact
        // retained durable frame. Timing is not part of receipt identity and is never logged.
        let Value::Map(mut delivered) = decode(&frame).unwrap().value else {
            panic!("answer frame");
        };
        delivered.remove(&3);
        let frame = encode(&Value::Map(delivered)).unwrap();
        assert_eq!(
            &frame, expected_frame,
            "retry returns the exact durable final receipt"
        );
    }
    assert_eq!(pending(&c.w, crew), None);
    assert_eq!(terminal(&c.w, intent).len(), 1);

    // A later ordinary walk proves that the original Soul was released. It must not add another leave receipt.
    let mut released = Hand::new(&socket, &c.w, holder_soul);
    released.sequence = sequence;
    let to = Vec3::new(
        (testworld::SITE_X - 4_000) * 1000,
        0,
        (testworld::YARD_Z - 5_000) * 1000,
    );
    released.walk_to(c.w.ground, to);
    assert_eq!(socket_end(&mut released.s).kind, 1);
    assert_eq!(terminal(&c.w, intent).len(), 1);
}

#[test]
fn an_ordinary_act_still_times_out_without_a_checker() {
    use std::sync::atomic::{AtomicI64, Ordering};
    use worldd::checkers::toggles;

    // Hold the free-running clock until Arrival has crossed its FIFO service barrier,
    // then make overdue ticks catch up without depending on machine speed.
    struct HeldClock(Arc<AtomicI64>);
    impl sim::clock::Clock for HeldClock {
        fn now(&mut self) -> i64 {
            self.0.load(Ordering::SeqCst)
        }
        fn sleep_until(&mut self, at: i64) {
            let wait = at - self.now();
            if wait > 0 {
                std::thread::sleep(Duration::from_micros(wait as u64));
            }
        }
    }
    let fixture = toggles::World::build(1, 4, 0);
    let lineage = fixture.replica.header().lineage;
    let zone = fixture.replica.header().zone;
    let (body, thing) = fixture.pairs[3];
    let mut cfg = answers::Config::new(lineage, 1);
    cfg.tick = Duration::from_millis(10);
    let origin = i64::try_from(cfg.tick.as_micros()).unwrap();
    let clock = Arc::new(AtomicI64::new(origin));
    cfg.checkers = 0;
    cfg.deadline = 100_000;
    cfg.rate = None;
    cfg.clock = Some(Box::new(HeldClock(Arc::clone(&clock))));
    let tick_us = u64::try_from(cfg.tick.as_micros()).unwrap();
    let store = sim::log::Mem::default();
    let world = answers::start(fixture.replica, toggles::rules(), store.clone(), cfg).unwrap();
    let intent = Intent {
        actor: Actor::Soul(body),
        verb: Name::new("r2:switch_on").unwrap(),
        target: Some(Target::Node(thing)),
        parameters: BTreeMap::new(),
        sequence: 1,
        basis: Version {
            lineage,
            zone,
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 60_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let (tx, rx) = channel();
    assert!(world.door().arrive(encode(&intent.to_value()).unwrap(), tx));
    let (done, consumed) = channel();
    world
        .events
        .send(answers::Event::RunTo { tick: 0, done })
        .unwrap();
    // In a free-running world RunTo acknowledges earlier FIFO events; it does not advance time.
    consumed.recv_timeout(Duration::from_secs(10)).unwrap();
    assert!(matches!(
        rx.try_recv(),
        Err(std::sync::mpsc::TryRecvError::Empty)
    ));
    clock.store(origin + 200_000, Ordering::SeqCst);
    let (done, _woken) = channel();
    world
        .events
        .send(answers::Event::RunTo { tick: 0, done })
        .unwrap();
    let frame = rx.recv_timeout(Duration::from_secs(10)).unwrap();
    let got = read_answer(&decode(&frame).unwrap().value);
    assert_eq!(got.kind, 2);
    assert_eq!(got.reason, answers::TIMED_OUT);
    world.stop();

    let disk = store.0.lock().unwrap();
    let records = sim::log::recover(&disk.bytes[..disk.durable])
        .unwrap()
        .records;
    let admitted: Vec<_> = sim::recorder::inputs(&records)
        .unwrap()
        .into_iter()
        .flat_map(|(tick, inputs)| inputs.into_iter().map(move |input| (tick, input)))
        .filter_map(|(tick, input)| match input {
            sim::recorder::Input::Intent { id, soul, verb, .. }
                if soul == body && verb == intent.verb =>
            {
                Some((tick, id))
            }
            _ => None,
        })
        .collect();
    assert_eq!(admitted.len(), 1, "one actual ordinary intent admission");
    let (admitted_tick, id) = admitted[0];
    let parts: Vec<_> = records
        .iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| Part::read(record).unwrap())
        .collect();
    let receipts = terminal_parts(&parts, id);
    assert_eq!(receipts.len(), 1, "one durable terminal timeout receipt");
    assert_eq!(receipts[0].kind, 2);
    assert_eq!(receipts[0].reason, answers::TIMED_OUT);
    let ended: Vec<_> = parts
        .iter()
        .filter(|part| !terminal_parts(std::slice::from_ref(part), id).is_empty())
        .map(|part| match part.rest.get(&answers::TICK) {
            Some(Value::Uint(tick)) => *tick,
            _ => panic!("terminal receipt has its native tick"),
        })
        .collect();
    assert_eq!(ended.len(), 1);
    let elapsed = ended[0].checked_sub(admitted_tick).unwrap() * tick_us;
    assert_eq!(
        elapsed, 100_000,
        "ordinary deadline uses native elapsed time"
    );
}
