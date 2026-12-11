//! #5735: kill ordinary `worldd serve` after native landing map preparation, before its commit.
//! The debug-only rendezvous is absent from release builds; reopen has no rendezvous configured.
#![cfg(debug_assertions)]
#![allow(clippy::disallowed_methods, dead_code)]

include!("walk_map/support.rs");
include!("walk_map/positions.rs");
include!("pending_lift_callback/daemon_fixture.rs");

use replica::effects::Part;
use replica::pose::Support;

fn distance(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn wait_for<T>(what: &str, mut read: impl FnMut() -> Option<T>) -> T {
    let until = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(value) = read() {
            return value;
        }
        assert!(Instant::now() < until, "{what}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn records(w: &Seeded) -> Vec<Vec<u8>> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
}

fn all_bodies(w: &Seeded) -> worldd::bodies::Placed {
    let mut bodies = BTreeMap::new();
    for part in logged(w) {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (id, pose, stance) in rows.iter().filter_map(worldd::bodies::read_row) {
                assert!(
                    !rows.iter().any(worldd::bodies::on_link),
                    "flat supported fixture"
                );
                bodies.insert(id, (pose, stance));
            }
        }
    }
    bodies
}

fn final_answers(w: &Seeded, intent: Id) -> Vec<Vec<u8>> {
    logged(w)
        .iter()
        .flat_map(|part| match part.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => rows.clone(),
            _ => Vec::new(),
        })
        .filter_map(|row| {
            let Value::Map(row) = row else { return None };
            if row.get(&3) != Some(&intent.to_value()) {
                return None;
            }
            match row.get(&4) {
                Some(Value::Bytes(frame)) if !answers::is_progress(frame) => Some(frame.clone()),
                _ => None,
            }
        })
        .collect()
}

fn interrupted_pending_landing() -> (Case, Id, Vec<u8>) {
    let mut c = Case::new("pending");
    let load = c.nodes["crate"];
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(3 * M, 0, 0));
    let barrier = c.w.dir.parent().unwrap().join("barrier");
    let actor_body = body_of(&c.w, c.w.souls[1]);
    let before_input = records(&c.w).len();
    c.hands[1].sequence += 1;
    let sequence = c.hands[1].sequence;
    let exact_request = encode(
        &Intent {
            actor: Actor::Soul(c.w.souls[1]),
            verb: Name::new("carry:set-down").unwrap(),
            target: Some(Target::Node(crew)),
            parameters: BTreeMap::new(),
            sequence,
            basis: basis(c.w.root.scope(), 0),
            expiry: answers::now() + 120_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        }
        .to_value(),
    )
    .unwrap();
    send_exact(&mut c.hands[1].s, &exact_request);
    let requested = wait_for("the exact set-down is durable", || {
        records(&c.w)
            .into_iter()
            .skip(before_input)
            .find_map(|record| {
                sim::recorder::read(&record)
                    .ok()?
                    .1
                    .into_iter()
                    .find_map(|input| match input {
                        sim::recorder::Input::Intent { id, soul, verb, .. }
                            if soul == actor_body && verb.as_str() == "carry:set-down" =>
                        {
                            Some(id)
                        }
                        _ => None,
                    })
            })
    });
    let request = Value::Array(vec![
        crew.to_value(),
        requested.to_value(),
        c.w.souls[1].to_value(),
    ]);
    let request_bytes = encode(&request).unwrap();
    std::fs::write(barrier.join("request.tmp"), &request_bytes).unwrap();
    std::fs::rename(barrier.join("request.tmp"), barrier.join("request")).unwrap();
    let ack = wait_for(
        "successful exact GenericLanding preparation is held",
        || std::fs::read(barrier.join("prepared")).ok(),
    );
    assert_eq!(
        decode(&ack).unwrap().value,
        Value::Map(BTreeMap::from([
            (1, Value::Text(Name::new("GenericLanding").unwrap())),
            (2, request),
            (3, Value::Uint(1)),
        ])),
        "acknowledges exact operation with actual prepared maps, not the off-surface fallback"
    );
    assert!(
        c.process
            .as_mut()
            .unwrap()
            .child
            .try_wait()
            .unwrap()
            .is_none()
    );
    assert!(
        final_answers(&c.w, requested).is_empty(),
        "no final answer before interruption"
    );
    let held = served_copy(&c.w).0;
    let node = held.tree().node(held.tree().handle(load).unwrap()).unwrap();
    assert_eq!(
        (node.parent(), node.slot()),
        (Some(crew), Some(1)),
        "prepared transfer is uncommitted"
    );
    let held_place = node.place();
    // A generic carry's slot is its frame origin (Carry::lift / Load::held), not a declared
    // furniture slot. Compose its actual durable frame with the actual load-local pose.
    let crew_pose = held
        .tree()
        .node(held.tree().handle(crew).unwrap())
        .unwrap()
        .place()
        .unwrap();
    assert_eq!(
        held.tree()
            .node(held.tree().handle(crew).unwrap())
            .unwrap()
            .parent(),
        Some(c.w.ground)
    );
    let held_orientation = crew_pose
        .orientation
        .then(held_place.unwrap().orientation)
        .unwrap();
    let grips = held
        .tree()
        .node(held.tree().handle(crew).unwrap())
        .unwrap()
        .fields()
        .get(&sim::activity::carry::grips::F_GRIPS)
        .cloned();
    assert!(grips.is_some(), "real canonical holders remain");
    let bodies = all_bodies(&c.w);
    assert_eq!(
        bodies.len(),
        c.w.souls.len(),
        "every admitted body is durable"
    );
    let ids: Vec<_> = bodies.keys().copied().collect();
    for (&id, (pose, _)) in &bodies {
        assert!(matches!(pose.support, Support::Surface { surface, .. } if surface == c.w.ground));
        assert_eq!(
            live(&c.socket, &ids)[&id].0,
            pose.position,
            "live body matches its durable row"
        );
    }
    // The callback never releases: dropping Served sends SIGKILL, with no graceful flush.
    let sequences: Vec<_> = c.hands.iter().map(|h| h.sequence).collect();
    c.hands.clear();
    c.process.take();
    let cut = records(&c.w).len();
    let stopped = served_copy(&c.w).0;
    assert_eq!(
        stopped
            .tree()
            .node(stopped.tree().handle(load).unwrap())
            .unwrap()
            .place(),
        held_place
    );
    assert_eq!(all_bodies(&c.w), bodies);
    assert!(final_answers(&c.w, requested).is_empty());
    assert!(!barrier.join("release").exists());
    // No env bridge on restart: this is serve's normal durable-town/body reconstruction and recovery.
    let process = serve_with(&c.w, &c.socket, None);
    process.line("listening ", 120);
    c.process = Some(process);
    let ended = wait_for(
        "the interrupted held load safely completes or names its pause",
        || {
            let (replica, _) = served_copy(&c.w);
            let n = replica.tree().node(replica.tree().handle(load)?)?;
            (n.parent() == Some(c.w.ground)).then_some(replica)
        },
    );
    assert_eq!(
        all_bodies(&c.w),
        bodies,
        "normal restart moves no logged body"
    );
    for (&id, (pose, _)) in &bodies {
        assert_eq!(
            live(&c.socket, &ids)[&id].0,
            pose.position,
            "actual restored body position"
        );
    }
    let t = ended.tree();
    let n = t.node(t.handle(load).unwrap()).unwrap();
    assert_eq!(n.slot(), None);
    assert!(
        matches!(n.place().unwrap().support, Support::Surface { surface, .. } if surface == c.w.ground)
    );
    let mut history = stopped;
    let mut transitions = 0;
    for record in records(&c.w).into_iter().skip(cut) {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let before = history
            .tree()
            .node(history.tree().handle(load).unwrap())
            .unwrap()
            .parent();
        history.apply(&Part::read(&record).unwrap()).unwrap();
        let after = history
            .tree()
            .node(history.tree().handle(load).unwrap())
            .unwrap()
            .parent();
        if before != after {
            transitions += 1;
        }
    }
    assert_eq!(transitions, 1, "one recovery transfer, no duplicated part");
    let released = t
        .node(t.handle(crew).unwrap())
        .unwrap()
        .fields()
        .get(&sim::activity::carry::grips::F_GRIPS)
        .and_then(sim::activity::carry::grips::Holds::read)
        .unwrap();
    assert_eq!(released.load, load);
    assert_eq!(released.phase, sim::activity::carry::grips::RELEASED);
    assert_eq!(
        released.holds,
        sim::activity::carry::grips::Holds::read(grips.as_ref().unwrap())
            .unwrap()
            .holds
    );
    assert_eq!(
        n.place().unwrap().orientation,
        held_orientation,
        "the load keeps its physical orientation across frames"
    );
    // The restored walk map excludes the actual resting crate; no restart is used to repair it.
    c.hands =
        c.w.souls
            .iter()
            .zip(sequences)
            .map(|(s, sequence)| {
                let mut hand = Hand::new(&c.socket, &c.w, *s);
                hand.sequence = sequence;
                hand
            })
            .collect();
    let center = where_is(&c.w, load).2;
    c.aim(2, center);
    assert!(
        distance(c.at(2), center) >= 580_000,
        "recovered resting geometry cuts the live map"
    );
    (c, requested, exact_request)
}

#[test]
fn pending_landing_kill_reopens_the_actual_durable_world() {
    interrupted_pending_landing();
}

#[test]
fn pending_landing_exact_request_is_not_readmitted_after_restart() {
    let (mut c, requested, exact_request) = interrupted_pending_landing();
    let mut retry = connect_socket(&c.socket);
    retry
        .set_read_timeout(Some(Duration::from_secs(20)))
        .unwrap();
    send_exact(&mut retry, &exact_request);
    let saved = terminal_bytes(&mut retry);
    let got = read_answer(&decode(&saved).unwrap().value);
    assert_eq!(
        got.kind, 2,
        "the accepted command was interrupted, not rolled back or completed: {got:?}"
    );
    assert!(
        got.why.starts_with("act.interrupted "),
        "named truthful interruption: {got:?}"
    );
    let Value::Map(request) = decode(&exact_request).unwrap().value else {
        panic!("the original request");
    };
    let continued: Vec<_> = final_answers(&c.w, requested)
        .into_iter()
        .filter(|frame| {
            let Value::Map(frame) = decode(frame).unwrap().value else {
                return false;
            };
            let Some(Value::Map(answer)) = frame.get(&2) else {
                return false;
            };
            answer.get(&1) == request.get(&1) && answer.get(&2) == request.get(&5)
        })
        .collect();
    assert_eq!(
        continued.len(),
        1,
        "the original actor, user sequence and internal intent need one stored terminal answer together; exact retry returned {got:?}"
    );
    assert_eq!(
        continued[0], saved,
        "the delivered terminal is the exact saved durable answer"
    );
    let accepted = records(&c.w)
        .into_iter()
        .filter_map(|r| sim::recorder::read(&r).ok())
        .flat_map(|(_, inputs)| inputs)
        .filter(
            |input| matches!(input, sim::recorder::Input::Intent { id, .. } if *id == requested),
        )
        .count();
    assert_eq!(
        accepted, 1,
        "no post-restart command may reuse the interrupted intent id"
    );
    send_exact(&mut retry, &exact_request);
    assert_eq!(
        terminal_bytes(&mut retry),
        saved,
        "same terminal bytes on an exact retry"
    );
    let cut = records(&c.w).len();
    drop(retry);
    c.hands.clear();
    c.process.take();
    let process = serve_with(&c.w, &c.socket, None);
    process.line("listening ", 120);
    c.process = Some(process);
    let mut retry = connect_socket(&c.socket);
    send_exact(&mut retry, &exact_request);
    assert_eq!(
        terminal_bytes(&mut retry),
        saved,
        "same terminal after another ordinary restart"
    );
    assert!(
        records(&c.w)
            .into_iter()
            .skip(cut)
            .filter_map(|r| sim::recorder::read(&r).ok())
            .flat_map(|(_, inputs)| inputs)
            .all(|i| !matches!(i, sim::recorder::Input::Intent { id, .. } if id==requested)),
        "no readmission across another restart"
    );
    assert_eq!(
        final_answers(&c.w, requested).len(),
        1,
        "one durable terminal outcome"
    );
}

fn send_exact(socket: &mut UnixStream, bytes: &[u8]) {
    socket
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    socket.write_all(bytes).unwrap();
}

fn terminal_bytes(socket: &mut UnixStream) -> Vec<u8> {
    loop {
        let mut len = [0; 4];
        socket.read_exact(&mut len).unwrap();
        let mut frame = vec![0; u32::from_be_bytes(len) as usize];
        socket.read_exact(&mut frame).unwrap();
        if !answers::is_progress(&frame) {
            // O4 adds per-delivery timing at key 3 after sync (measures::with_block).
            // Compare the exact durable answer, including its original version and identity.
            let Value::Map(mut durable) = decode(&frame).unwrap().value else {
                panic!("answer frame")
            };
            durable.remove(&3);
            return encode(&Value::Map(durable)).unwrap();
        }
    }
}
