//! #5275: a Soul never takes a thing out of another Soul's hand. Soul a holds the vessel; Soul b, beside a, asks to
//! take it and is refused `held-by-another`, naming a's body, with nothing changed; a gives it (an offer that names
//! the vessel, E24's give) and b accepts: the vessel is in b's hand.
use super::*;

/// The offer a give made, by the `souls:offer` event its receipt names (field 1, the offer; field 6, the thing).
fn offered(run: &Run, entries: &[u64], thing: Id) -> Id {
    let log = run.store.0.lock().unwrap().bytes.clone();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            if !entries.contains(&e.envelope.sequence) {
                continue;
            }
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:offer"
                    && ev.fields.get(&6) == Some(&thing.to_value())
                    && let Some(v) = ev.fields.get(&1)
                {
                    return replica::effects::read_id(v).expect("the offer's id");
                }
            }
        }
    }
    panic!("no give of {thing:?} in {entries:?}")
}

#[test]
fn i5275_a_take_of_a_thing_in_another_souls_hand_is_refused_by_name_until_it_is_given() {
    let (run, mut a, mut b) = serve("i5275");
    a.act("test:take", Some(vessel()), BTreeMap::new())
        .expect("a takes the vessel");
    assert_eq!(parent(&run.replay(), vessel()).0, Some(w1()), "in a's hand");
    // b asks from where it stands, 2.7 m away, out of reach: refused at once, so it neither walks nor reaches.
    let before = run.replay();
    let at_b = |r: &Replica| {
        r.tree()
            .node(r.tree().handle(w2()).unwrap())
            .and_then(|n| n.place())
            .map(|p| p.position)
    };
    let ended = endings(&run).len();
    let took = b.act("test:take", Some(vessel()), BTreeMap::new());
    let detail = b.detail();
    println!("#5275 b's take: {took:?} {detail:?}");
    assert_eq!(took, Err("held-by-another".to_owned()), "refused by name");
    assert!(
        detail
            .as_deref()
            .is_some_and(|d| d.contains(&replica::world_model::show(w1()))),
        "the refusal names the holder: {detail:?}"
    );
    let after = run.replay();
    assert_eq!(
        parent(&after, vessel()),
        parent(&before, vessel()),
        "still in a's hand"
    );
    assert_eq!(at_b(&after), at_b(&before), "b did not walk for it");
    assert_eq!(
        endings(&run).len(),
        ended,
        "a take refused at its start writes no run's end: it never ran"
    );
    // #8188: an act of b's that needs the vessel in its hand names who holds it, and no pick up, refused in turn; #8721:
    // and the way out a take of it is refused with, the holder's give.
    let item = p(&[(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"item".to_vec()),
            vessel().to_value(),
        ])]),
    )]);
    let stowed = b.act("test:stow", Some(rack()), item);
    assert_eq!(stowed, Err("not_held".to_owned()));
    let show = replica::world_model::show;
    assert_eq!(
        b.detail(),
        Some(format!(
            "{} is not in your hand: {} holds it; next: ask {} to give it, or wait until it is free",
            show(vessel()),
            show(w1()),
            show(w1())
        ))
    );
    // b comes beside a, within a give's reach.
    b.act(
        "test:walk",
        Some(ground()),
        point(Vec3::new(-40_500_000, 0, 30_000_000)),
    )
    .expect("b walks beside a");
    // a gives it; b accepts, and holds it.
    let give = a
        .act(
            "activity:offer",
            Some(ground()),
            p(&[
                (1, Value::Text(name(&fullname(PAIR)))),
                (2, Value::Text(name("test:first"))),
                (3, Value::Array(vec![w2().to_value()])),
                (4, vessel().to_value()),
            ]),
        )
        .expect("a offers the vessel");
    let offer = offered(&run, &give, vessel());
    let accepted = b.act("activity:accept", Some(offer), BTreeMap::new());
    println!("#5275 give: {give:?}, b accepts: {accepted:?}");
    accepted.expect("b's accept of the give lands");
    let held = parent(&run.replay(), vessel());
    assert_eq!(held.0, Some(w2()), "in b's hand");
    assert!(matches!(held.1, Some(1 | 2)), "in a hand's slot");
    run.stop();
}
