//! #7581: a creator names a thing a Soul holds. A Soul born after the world started (its first act births it, C3) takes
//! a beam in its hand on a hall's floor; the creator's edit that sets only the beam's words (the fields a naming pass sets,
//! `replica::fields::WORDS`) commits. On main it was refused `child-not-admitted`: the walkers' map, which never held
//! the body, copied the body in to take the set, and a floor's kind does not admit a body.
use super::*;

#[test]
fn i7581_a_creator_names_a_thing_a_soul_holds() {
    let d = scratch("i7581");
    let (facts, _) = yard_world(&d);
    let im = import_eden::load(&facts).unwrap();
    let floor = im.nodes["hall/floor-0"];
    // Clear floor in the hall, in front of its seats (the hall's frame is its floor's): the Soul is born on that
    // floor, so its body's parent is a floor the open ground's walkers' map never held it on.
    let front = testworld::hall_aisles()[4].1;
    let spot = (0, (front.z1 + testworld::HALL_DEPTH / 2) / 2);
    let w = seed_entries(
        &d,
        &facts,
        1,
        (spot.0 / 1000, (testworld::HALL_Z + spot.1) / 1000 - 2),
        Some(&d.join("entries")),
    );
    let (id, actor) = creator(0xc7);
    static_creator(&w, id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let beam_kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with("mars:rack_beam@"))
        .expect("the beam's kind")
        .clone();
    let mut world = connect_socket(&socket);
    let (mut sequence, mut planned) = (0, 0);
    let mut edit = |ops: Vec<Op>| loop {
        sequence += 1;
        let bytes = edit_batch_intent(&w, actor, sequence, planned, ops.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    };
    // The creator lays a beam on the hall's floor.
    let got = edit(vec![Op::Place {
        name: 1,
        kind: Name::new(&beam_kind).unwrap(),
        parent: Ref::Node(floor),
        at: Spot {
            slot: None,
            position: v3(spot.0 * 1000, 0, spot.1 * 1000),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: floor,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }]);
    assert_eq!(got.kind, 1, "the beam is laid on the hall's floor: {got:?}");
    let beam = *got.names.get(&1).expect("the beam's id");
    let mut hand = Hand::new(&socket, &w, w.souls[0]);
    let at = where_is(&w, beam).2;
    hand.walk_to(w.ground, v3(at.x, 0, at.z - 800_000));
    let got = socket_end(&mut hand.s);
    assert_eq!(
        got.kind, 1,
        "the Soul is born and walks to the beam: {got:?}"
    );
    let body = body_of(&w, w.souls[0]);
    assert_eq!(
        where_is(&w, body).0,
        Some(floor),
        "the Soul stands on the hall's floor"
    );
    let got = hand.act("mars:take", beam, BTreeMap::new());
    assert_eq!(got.kind, 1, "the Soul takes the beam: {got:?}");
    assert_eq!(
        where_is(&w, beam).0,
        Some(body),
        "the beam is in the Soul's hand"
    );
    // The naming pass's words, each field as `souls-god about` sends it ({23: words}).
    let words = |t: &str| Value::Map(BTreeMap::from([(23, Value::Bytes(t.as_bytes().to_vec()))]));
    let ops: Vec<Op> = [
        (4, "held beam"),
        (101, "the beam\nheld beam"),
        (106, "a beam a Soul is holding"),
        (109, "carry"),
    ]
    .into_iter()
    .map(|(field, t)| Op::Set {
        node: Ref::Node(beam),
        field,
        to: words(t),
    })
    .collect();
    let got = edit(ops);
    println!("the creator names the held beam: {got:?}");
    assert_eq!(got.kind, 1, "the words are set: {got:?}");
    assert_eq!(where_is(&w, beam).0, Some(body), "still in the Soul's hand");
    drop(s);
}
