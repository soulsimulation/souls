//! #7943: a member of a role near its thing (the hall lecture's `listener`, `in: "here"` within 12 m) who stands up
//! off its seat to use something there keeps its place while it stays near, and is let go as any member is: by its
//! own leave, by its Soul being away too long, by a restart and a walk beyond its reach (told why), and it may sit back
//! down. The lecture is not a party or a rack: the rule is the role's place, read from its entry.
//!
//! `cargo test -p worldd --test acts near_member -- --nocapture`.
use super::*;

/// Every event `event` written at `node` in the log: its field 2 (why).
fn told_at(store: &Mem, node: Id, event: &str) -> Vec<Option<Value>> {
    recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .flat_map(|rec| Part::read(&rec).unwrap().effects)
        .filter(|e| e.envelope.node == node)
        .flat_map(|e| e.events.into_iter().flatten())
        .filter(|ev| ev.name.as_str() == event)
        .map(|ev| ev.fields.get(&2).cloned())
        .collect()
}

/// The changes of each `souls:effect` key (an effect's own record) written at `node` for effect number `n`, in order.
fn effect_keys(store: &Mem, node: Id, n: u64) -> Vec<Vec<u64>> {
    recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .flat_map(|rec| Part::read(&rec).unwrap().effects)
        .filter(|e| e.envelope.node == node)
        .flat_map(|e| e.events.into_iter().flatten())
        .filter(|ev| {
            ev.name.as_str() == "souls:effect" && ev.fields.get(&1) == Some(&Value::Uint(n))
        })
        .map(|ev| ev.changes)
        .collect()
}

/// How many effects the log holds.
fn logged_len(store: &Mem) -> usize {
    recover(&store.0.lock().unwrap().bytes)
        .unwrap()
        .records
        .into_iter()
        .filter(|rec| !sim::recorder::is_input(rec))
        .map(|rec| Part::read(&rec).unwrap().effects.len())
        .sum()
}

/// `w1` attends the hall's lecture on the east bench, then rises beside it (`intent` 2): seated, then standing near
/// the lecture with its listener link kept. The tick it stood by.
fn attend_and_rise(world: &answers::World, store: &Mem, initial: &Replica, from: i64) -> i64 {
    let attend = intent_bytes(
        w1(),
        1,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (done, t, seated) = run_to(world, from + 300, Some((from + 1, attend)));
    assert!(matches!(done, Some(Ok(_))), "attended: {done:?}");
    assert_eq!(seated, vec![(w1(), east_bench())]);
    let rise = intent_bytes(w1(), 2, "eden:rise", None, BTreeMap::new());
    let (risen, t, seated) = run_to(world, t + 300, Some((t + 5, rise)));
    let r = replay(initial, store);
    println!(
        "#7943 risen: {risen:?}, seated {seated:?}, listeners {}",
        listeners(&r, hall_lecture())
    );
    assert!(matches!(risen, Some(Ok(_))), "risen: {risen:?}");
    assert!(seated.is_empty(), "off its seat");
    assert_eq!(parent(&r, w1()).0, Some(ground()), "standing");
    assert_eq!(listeners(&r, hall_lecture()), 1, "near: still listening");
    t
}

/// Risen before a restart, the listener is still one after it (its tie read back from the tree, its seat unknown), and
/// walking 14 m off, beyond its role's 12 m, ends its link: told at the lecture why, `souls:out-of-reach`.
#[test]
fn i7943_a_listener_risen_before_a_restart_is_kept_near_and_let_go_beyond_its_reach() {
    let (world, store, initial, _) = hall("near-restart", true);
    let t = attend_and_rise(&world, &store, &initial, 0);
    let (_, _, _) = run_to(&world, t + 20, None);
    world.stop();

    let (world, store, _, _) = hall_on("near-restart", true, store);
    let (_, now, seated) = run_to(&world, 0, None);
    let (_, now, _) = run_to(&world, now + 20, None);
    let r = replay(&initial, &store);
    println!(
        "#7943 after the restart: tick {now}, seated {seated:?}, listeners {}",
        listeners(&r, hall_lecture())
    );
    assert!(seated.is_empty());
    assert_eq!(
        listeners(&r, hall_lecture()),
        1,
        "near after the restart: kept"
    );
    let walk = intent_bytes(
        w1(),
        3,
        "eden:walk",
        Some(ground()),
        point(south(14_000_000)),
    );
    let (walked, _, _) = run_to(&world, now + 2_000, Some((now + 5, walk)));
    let r = replay(&initial, &store);
    let why = told_at(&store, hall_lecture(), "souls:activity-ended");
    println!(
        "#7943 walked off after the restart: {walked:?}, listeners {}, told {why:?}",
        listeners(&r, hall_lecture())
    );
    assert!(matches!(walked, Some(Ok(_))), "walked off: {walked:?}");
    assert_eq!(listeners(&r, hall_lecture()), 0, "beyond its reach: let go");
    assert_eq!(
        why,
        vec![Some(Value::Text(name("souls:out-of-reach")))],
        "told why, once, at the lecture"
    );
    world.stop();
}

/// Standing near after rising, a listener whose Soul's client is away is let go at the away delay (#5759, here 1 s),
/// as a seated one is stood up then: no place is held by one who has gone. Back within the time, it keeps it.
#[test]
fn i7943_a_listener_standing_near_is_let_go_when_its_soul_is_away_too_long() {
    const GONE: replica::time::Micros = 1_000_000;
    const TICKS: i64 = 20; // GONE at 50 ms a tick
    let (world, store, initial, _) = hall_gone("near-away", true, Mem::default(), GONE, None);
    tell(&world, vec![(w1(), true), (w2(), true)], true);
    let t = attend_and_rise(&world, &store, &initial, 0);

    tell(&world, vec![(w1(), false)], false);
    run_to(&world, t + TICKS / 2, None);
    tell(&world, vec![(w1(), true)], false);
    let (_, t, _) = run_to(&world, t + 4 * TICKS, None);
    let r = replay(&initial, &store);
    assert_eq!(listeners(&r, hall_lecture()), 1, "came back: kept its link");

    tell(&world, vec![(w1(), false)], false);
    let (_, _, _) = run_to(&world, t + TICKS - 2, None);
    let r = replay(&initial, &store);
    assert_eq!(listeners(&r, hall_lecture()), 1, "within the time: kept");
    let (_, after, _) = run_to(&world, t + TICKS + 20, None);
    let r = replay(&initial, &store);
    println!(
        "#7943 away while standing: tick {after}, listeners {}, w1 in {:?}",
        listeners(&r, hall_lecture()),
        parent(&r, w1())
    );
    assert_eq!(listeners(&r, hall_lecture()), 0, "away too long: let go");
    assert_eq!(
        parent(&r, w1()).0,
        Some(ground()),
        "not moved: still standing"
    );
    world.stop();
}

/// Standing near, the listener's own `leave` is accepted and ends its link; risen again, it may sit back down
/// through `attend`, one listener link and its seat again.
#[test]
fn i7943_a_listener_standing_near_may_leave_or_sit_back_down() {
    let (world, store, initial, _) = hall("near-leave", true);
    let t = attend_and_rise(&world, &store, &initial, 0);
    // Sits back down: the same form again, from where it stands.
    let attend = intent_bytes(
        w1(),
        3,
        "eden:attend",
        Some(hall_lecture()),
        seat(east_bench(), 1),
    );
    let (sat, t, seated) = run_to(&world, t + 300, Some((t + 5, attend.clone())));
    let r = replay(&initial, &store);
    println!(
        "#7943 sat back down: {sat:?}, seated {seated:?}, listeners {}",
        listeners(&r, hall_lecture())
    );
    assert!(matches!(sat, Some(Ok(_))), "sat back down: {sat:?}");
    assert_eq!(seated, vec![(w1(), east_bench())], "in its seat again");
    assert_eq!(listeners(&r, hall_lecture()), 1, "one listener link");
    // The kept link's effect is in the log with its event (no change), so the run is complete: the same intent sent
    // again is answered from the log, the same entries, and nothing sits a third time.
    // `attend`'s link is its effect 0: keyed at the lecture each time, the second with no change.
    let keyed = effect_keys(&store, hall_lecture(), 0);
    assert_eq!(
        keyed,
        vec![vec![0], vec![]],
        "its effect logged each time it attended"
    );
    let logged = logged_len(&store);
    let (again, t, seated) = run_to(&world, t + 100, Some((t + 5, attend)));
    println!("#7943 the same sit sent again: {again:?}");
    assert_eq!(again, sat, "answered from the log");
    assert_eq!(logged_len(&store), logged, "nothing written again");
    assert_eq!(seated, vec![(w1(), east_bench())]);
    assert_eq!(listeners(&replay(&initial, &store), hall_lecture()), 1);
    // Up again, then its own leave while it stands near.
    let rise = intent_bytes(w1(), 4, "eden:rise", None, BTreeMap::new());
    let (risen, t, seated) = run_to(&world, t + 300, Some((t + 5, rise)));
    assert!(matches!(risen, Some(Ok(_))), "risen: {risen:?}");
    assert!(seated.is_empty());
    assert_eq!(listeners(&replay(&initial, &store), hall_lecture()), 1);
    let leave = intent_bytes(w1(), 5, "eden:leave", Some(hall_lecture()), BTreeMap::new());
    let (left, _, _) = run_to(&world, t + 300, Some((t + 5, leave)));
    let r = replay(&initial, &store);
    println!(
        "#7943 left while standing: {left:?}, listeners {}, told {:?}",
        listeners(&r, hall_lecture()),
        told_at(&store, hall_lecture(), "souls:activity-ended")
    );
    assert!(
        matches!(left, Some(Ok(_))),
        "its leave is accepted: {left:?}"
    );
    assert_eq!(listeners(&r, hall_lecture()), 0, "its leave unlinks it");
    assert!(
        told_at(&store, hall_lecture(), "souls:activity-ended").is_empty(),
        "its own leave, not the world's"
    );
    world.stop();
}
