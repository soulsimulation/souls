use super::*;
fn prepare_put(tag: &str, stranger: bool) -> (Yard, Id, Id, Id, u64) {
    let (mut y, site, stock, slot) = supported(tag, false);
    assert_eq!(
        where_is(&y.w, stock),
        (Some(y.w.ground), None, y.at(-4000, 0))
    );
    if stranger {
        y.walk(&[(6, (-100, 0))], "beside the empty seat");
    }
    y.walk(
        &[(0, (-4450, 850)), (5, (-3550, -850))],
        "ordinary pickup stations",
    );
    let crew = y.crew(0, &[5]);
    y.ok(0, "part:take", crew, Yard::part(stock), "stock taken");
    pass(&y.w, Duration::from_secs(2));
    assert_eq!(where_is(&y.w, stock).0, Some(crew));
    (y, crew, site, stock, slot)
}

fn begin_put(tag: &str, stranger: bool) -> (Yard, Id, Id, Id, u64) {
    let (mut y, crew, site, stock, slot) = prepare_put(tag, stranger);
    let put = BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slot))]);
    y.hands[0].send("part:put", crew, put);
    pass(&y.w, Duration::from_secs(1));
    assert!(phase(&y.w, stock, "souls:fit"));
    (y, crew, site, stock, slot)
}

fn put_answer(y: &Yard, crew: Id, stock: Id) -> (Id, Got) {
    let log = logged_all(&y.w);
    let fit = log
        .iter()
        .flat_map(|p| &p.effects)
        .find(|e| {
            e.events.iter().flatten().any(|ev| {
                ev.name.as_str() == "souls:carry-track"
                    && ev.fields.get(&1) == Some(&crew.to_value())
                    && ev.fields.get(&2) == Some(&stock.to_value())
                    && matches!(ev.fields.get(&3),Some(Value::Text(s)) if s.as_str()=="souls:fit")
            })
        })
        .expect("explicit fit");
    assert_eq!(fit.envelope.actor, Actor::Soul(y.hands[0].soul));
    let replica::effects::Cause::Intent(id) = fit.envelope.cause else {
        panic!("fit cause")
    };
    let mut replies = vec![];
    let actor = Actor::Soul(y.hands[0].soul);
    let seq = y.hands[0].sequence;
    let Value::Map(expected) = (replica::intents::Answer::Accepted {
        actor,
        sequence: seq,
        intent: id,
    })
    .to_value() else {
        unreachable!()
    };
    let key = Value::Bytes(encode(&expected[&1]).unwrap());
    for p in &log {
        let Some(Value::Array(rows)) = p.rest.get(&answers::ANSWERED) else {
            continue;
        };
        for r in rows {
            let Value::Map(fields) = r else {
                panic!("answer row")
            };
            let Value::Bytes(bytes) = &fields[&4] else {
                panic!("answer bytes")
            };
            if answers::is_progress(bytes) {
                continue;
            }
            let same_actor =
                fields.get(&1) == Some(&key) && fields.get(&2) == Some(&Value::Uint(seq));
            let same_intent = fields.get(&3) == Some(&id.to_value());
            assert_eq!(same_actor, same_intent);
            if same_intent {
                replies.push(read_answer(&decode(bytes).unwrap().value));
            }
        }
    }
    assert_eq!(replies.len(), 1, "one terminal for the fit {replies:?}");
    (id, replies.pop().unwrap())
}

fn unseated(y: &Yard, site: Id, stock: Id, slot: u64) {
    let (copy, _) = served_copy(&y.w);
    assert_eq!(worldd::assembly::in_slot(copy.tree(), site, slot), None);
    assert!(y.joined(stock).is_empty());
    assert!(!phase(&y.w, stock, "souls:fitted"));
}

#[test]
fn explicit_put_refused_after_a_stranger_steps_in() {
    let (mut y, crew, site, stock, slot) = begin_put("put-refused", true);
    y.walk(&[(6, (-500, 0))], "step into the seat during the fit");
    let reply = socket_end(&mut y.hands[0].s);
    assert_eq!(reply.reason, "site.occupied", "{reply:?}");
    pass(&y.w, Duration::from_secs(25));
    unseated(&y, site, stock, slot);
    assert_eq!(put_answer(&y, crew, stock).1.reason, reply.reason);
}

#[test]
fn explicit_put_cancelled_mid_fit_never_seats() {
    let (y, crew, site, stock, slot) = begin_put("put-cancel", false);
    let hand = &y.hands[0];
    let mut cancel = Hand::new(&y.w.dir.with_file_name("s"), &y.w, hand.soul);
    let i = Intent {
        actor: Actor::Soul(hand.soul),
        verb: Name::new("souls:cancel").unwrap(),
        target: None,
        parameters: BTreeMap::new(),
        sequence: hand.sequence + 1,
        basis: basis(hand.lineage, 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: Some(hand.sequence),
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    cancel
        .s
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    cancel.s.write_all(&bytes).unwrap();
    clock_sent(&cancel.s, cancel.clock.as_ref(), hand.soul, i.sequence);
    let stopped = socket_end(&mut cancel.s);
    assert_eq!(stopped.kind, 1, "{stopped:?}");
    pass(&y.w, Duration::from_secs(25));
    assert_eq!(put_answer(&y, crew, stock).1.reason, answers::STOPPED);
    unseated(&y, site, stock, slot);
}

#[test]
fn interrupted_explicit_put_gets_one_restart_answer() {
    let (mut y, crew, site, stock, slot) = begin_put("put-restart", false);
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    // The first tick queues the interruption. Listening can precede its log write.
    // Wait for both in either order, without sending the placement again.
    let hand = &y.hands[0];
    let actor = Value::Map(BTreeMap::from([
        (1, Value::Uint(1)),
        (2, hand.soul.to_value()),
    ]));
    let hash = replica::encode::to_hex(&replica::ids::sha256(&encode(&actor).unwrap()));
    let marker = format!(
        "worldd: join-delivery stage=log-durable actor-hash={hash} sequence={} kind=2 ",
        hand.sequence
    );
    y._s = serve_env(
        &y.w,
        &y.w.dir.with_file_name("r"),
        None,
        &[("SOULS_JOIN_DELIVERY_TRACE", "1")],
    );
    let end = Instant::now() + Duration::from_secs(120);
    let (mut listening, mut durable) = (false, false);
    while !(listening && durable) {
        let left = end
            .checked_duration_since(Instant::now())
            .expect("restart deadline");
        let line = y._s.lines.recv_timeout(left).unwrap_or_else(|_| {
            panic!("restart ended without both signals: listening={listening} durable={durable}")
        });
        listening |= line.starts_with("listening ");
        durable |= line.starts_with(&marker);
    }
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    assert_eq!(put_answer(&y, crew, stock).1.reason, "act.interrupted");
    unseated(&y, site, stock, slot);
}

#[test]
fn explicit_beam_put_answers_once_after_the_original_part_is_seated() {
    use replica::effects::{Cause, Part};
    use worldd::assembly::in_slot;
    let (mut y, crew, site, stock, slot) = begin_put("put-receipt", false);
    let (mut at_receipt, _) = served_copy(&y.w);
    assert_eq!(in_slot(at_receipt.tree(), site, slot), None);
    let begin = at_receipt.version();
    let actor = Actor::Soul(y.hands[0].soul);
    let reply = socket_end(&mut y.hands[0].s);
    assert_eq!(reply.kind, 1, "{reply:?}");
    pass(&y.w, Duration::from_secs(25));
    let (intent, recorded) = put_answer(&y, crew, stock);
    assert_eq!(
        (recorded.kind, recorded.version, &recorded.entries),
        (1, reply.version, &reply.entries)
    );
    let log = logged_all(&y.w);
    let (mut seats, mut fitted) = (Vec::new(), Vec::new());
    for part in &log {
        for effect in part
            .effects
            .iter()
            .filter(|e| e.envelope.cause == Cause::Intent(intent))
        {
            for event in effect.events.iter().flatten() {
                if event.name.as_str() == "souls:carry-track"
                    && matches!(event.fields.get(&3), Some(Value::Text(phase)) if phase.as_str() == "souls:fitted")
                {
                    assert_eq!(effect.envelope.actor, actor);
                    assert_eq!(event.fields[&1], crew.to_value());
                    assert_eq!(event.fields[&2], stock.to_value());
                    fitted.push(effect.envelope.at);
                }
            }
        }
        let effects: Vec<_> = part
            .effects
            .iter()
            .filter(|e| (begin..reply.version).contains(&e.envelope.sequence))
            .cloned()
            .collect();
        if effects.is_empty() {
            continue;
        }
        let before = in_slot(at_receipt.tree(), site, slot);
        let owned = effects
            .iter()
            .filter(|e| e.envelope.cause == Cause::Intent(intent));
        at_receipt
            .apply(&Part::of_effects(part.header.clone(), effects.clone()).unwrap())
            .unwrap();
        if before != Some(stock) && in_slot(at_receipt.tree(), site, slot) == Some(stock) {
            assert_eq!(before, None);
            seats.push(
                owned
                    .map(|e| {
                        assert_eq!(e.envelope.actor, actor);
                        assert!(reply.entries.contains(&e.envelope.sequence));
                        e.envelope.at
                    })
                    .max()
                    .expect("the Put owns the seating record"),
            );
        }
    }
    assert_eq!(at_receipt.version(), reply.version);
    let [seated] = seats.as_slice() else {
        panic!("expected one seating in the receipt")
    };
    let [said] = fitted.as_slice() else {
        panic!("expected one fitted announcement")
    };
    assert!(said >= seated);
    let tree = at_receipt.tree();
    assert_eq!(in_slot(tree, site, slot), Some(stock));
    let node = tree.node(tree.handle(stock).unwrap()).unwrap();
    assert_eq!(node.place().unwrap().support, Support::Slot);
    let mut ends: Vec<_> = tree
        .links_at(stock)
        .iter()
        .filter(|e| tree.ty(e).as_str() == "mars:joint")
        .filter_map(|e| tree.link(e.link))
        .flat_map(|(_, ends, ..)| ends)
        .filter(|&end| end != stock)
        .collect();
    ends.sort();
    assert_eq!(ends, frames(&y));
}

#[test]
fn explicit_put_operator_expiry_during_fit_times_out_once_and_never_seats() {
    use replica::effects::{Body, TransferRec};
    let (mut y, crew, site, stock, slot) = prepare_put("put-hard-expiry", false);
    let now = world_tick(&y.w);
    assert!(now > 0 && clock_of(&y.w.dir).is_some());
    // Lockstep world micros, not epoch wall time. The original motion fits in about ten seconds.
    let expiry_tick = now + 3_000_000 / TICK_US;
    let expiry = expiry_tick * TICK_US;
    let hand = &mut y.hands[0];
    hand.sequence += 1;
    let intent = Intent {
        actor: Actor::Soul(hand.soul),
        verb: Name::new("part:put").unwrap(),
        target: Some(Target::Node(crew)),
        parameters: BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slot))]),
        sequence: hand.sequence,
        basis: basis(hand.lineage, 0),
        expiry,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&intent.to_value()).unwrap();
    hand.s
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    hand.s.write_all(&bytes).unwrap();
    clock_sent(&hand.s, hand.clock.as_ref(), hand.soul, intent.sequence);

    pass(&y.w, Duration::from_secs(1));
    let tracks: Vec<_> = logged_all(&y.w)
        .into_iter()
        .flat_map(|p| p.effects)
        .flat_map(|e| e.events.into_iter().flatten())
        .filter(|e| {
            e.name.as_str() == "souls:carry-track"
                && e.fields[&1] == crew.to_value()
                && e.fields[&2] == stock.to_value()
                && matches!(&e.fields[&3], Value::Text(phase) if phase.as_str() == "souls:fit")
        })
        .collect();
    let [fit] = tracks.as_slice() else {
        panic!("expected one in-flight fit before expiry")
    };
    let (Value::Uint(start), Value::Uint(end)) = (&fit.fields[&4], &fit.fields[&5]) else {
        panic!("fit times")
    };
    let expiry_us = u64::try_from(expiry).unwrap();
    assert!(*start < expiry_us && expiry_us < *end);
    unseated(&y, site, stock, slot);
    let reply = socket_end(&mut y.hands[0].s);
    assert_eq!(
        (reply.kind, reply.reason.as_str()),
        (2, "act.timed-out"),
        "{reply:?}"
    );
    assert!((expiry_tick..=expiry_tick + 1).contains(&world_tick(&y.w)));
    pass(&y.w, Duration::from_secs(25));
    unseated(&y, site, stock, slot);
    assert_eq!(
        where_is(&y.w, stock).0,
        Some(crew),
        "the crew recovered its held stock"
    );
    y.ok(
        5,
        "carry:set-down",
        crew,
        BTreeMap::new(),
        "ordinary safe set-down after expiry",
    );
    pass(&y.w, Duration::from_secs(10));
    unseated(&y, site, stock, slot);
    assert_eq!(where_is(&y.w, stock).0, Some(y.w.ground));
    assert!(
        !logged_all(&y.w).iter().flat_map(|p| &p.effects).any(|e| {
            matches!(&e.body,
            Body::Transfer(TransferRec::Leave { node, pose, .. })
                if *node == stock && pose.frame.node == site)
        }),
        "the original part never transferred to the site"
    );
    let (_, terminal) = put_answer(&y, crew, stock);
    assert_eq!((terminal.kind, terminal.reason), (reply.kind, reply.reason));
}
