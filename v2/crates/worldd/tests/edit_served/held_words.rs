//! #7581, #7607: a creator edits a thing a Soul holds. A Soul born after the world started (its first act births it, C3)
//! takes a beam in its hand on a hall's floor. The walkers' map never held that body, so an edit on the beam copies the
//! body in under the floor it stands on.
//! - #7581: an edit that sets only the beam's words (the fields a naming pass sets, `replica::fields::WORDS`) commits.
//!   On main it was refused `child-not-admitted`: a floor's kind does not admit a body.
//! - #7607: a tint of the held beam commits too: how a thing looks is not what a body uses, and the map copies the
//!   body as the world admitted it, without judging that again. A move of it is still refused `edit.in-use`, and the
//!   Soul then sets it down.
use super::*;

/// The served world, its creator's socket, and a Soul born on the hall's floor holding a beam the creator laid there.
struct Held {
    w: Seeded,
    _s: Served,
    world: UnixStream,
    actor: Actor,
    sequence: u64,
    planned: u64,
    floor: Id,
    beam: Id,
    body: Id,
    hand: Hand,
}

/// The creator's batch `ops`, sent again on `edit.stale`.
fn edit_held(
    w: &Seeded,
    world: &mut UnixStream,
    actor: Actor,
    sequence: &mut u64,
    planned: &mut u64,
    ops: Vec<Op>,
) -> Got {
    loop {
        *sequence += 1;
        let bytes = edit_batch_intent(w, actor, *sequence, *planned, ops.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(world);
        *planned = (*planned).max(got.version);
        if got.reason != "edit.stale" {
            return got;
        }
    }
}

impl Held {
    fn edit(&mut self, ops: Vec<Op>) -> Got {
        edit_held(
            &self.w,
            &mut self.world,
            self.actor,
            &mut self.sequence,
            &mut self.planned,
            ops,
        )
    }

    fn new(tag: &str) -> Held {
        let d = scratch(tag);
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
        // The creator lays a beam on the hall's floor.
        let got = edit_held(
            &w,
            &mut world,
            actor,
            &mut sequence,
            &mut planned,
            vec![Op::Place {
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
            }],
        );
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
        Held {
            w,
            _s: s,
            world,
            actor,
            sequence,
            planned,
            floor,
            beam,
            body,
            hand,
        }
    }
}

#[test]
fn i7581_a_creator_names_a_thing_a_soul_holds() {
    let mut h = Held::new("i7581");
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
        node: Ref::Node(h.beam),
        field,
        to: words(t),
    })
    .collect();
    let got = h.edit(ops);
    println!("the creator names the held beam: {got:?}");
    assert_eq!(got.kind, 1, "the words are set: {got:?}");
    assert_eq!(
        where_is(&h.w, h.beam).0,
        Some(h.body),
        "still in the Soul's hand"
    );
}

/// The node's place as an edit's spot, in its parent.
fn spot_of(w: &Seeded, id: Id) -> Spot {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let n = t.node(t.handle(id).unwrap()).unwrap();
    let place = n.place().expect("a place");
    Spot {
        slot: n.slot(),
        position: place.position,
        orientation: place.orientation,
        support: place.support,
    }
}

#[test]
fn i7607_a_creator_tints_a_thing_a_soul_holds_a_move_is_refused_then_it_is_set_down() {
    let mut h = Held::new("i7607");
    let (held_by, slot) = {
        let (parent, slot, _) = where_is(&h.w, h.beam);
        (parent, slot)
    };
    let held_at = spot_of(&h.w, h.beam);
    // A tint, as `souls-god recolor` sends it: rows [part, rgb]. How a thing looks is not what a body uses (#7607), and
    // the walkers' map copies the body it lacks as the world admitted it: applied.
    let red = Value::Array(vec![Value::Array(vec![
        Value::Text(Name::new(replica::tint::WHOLE).unwrap()),
        Value::Uint(0xff0000),
    ])]);
    let got = h.edit(vec![Op::Set {
        node: Ref::Node(h.beam),
        field: replica::tint::F_TINT,
        to: red.clone(),
    }]);
    println!("the creator tints the held beam: {got:?}");
    assert_eq!(got.kind, 1, "the tint is set: {got:?}");
    let (copy, _) = served_copy(&h.w);
    let t = copy.tree();
    assert_eq!(
        t.node(t.handle(h.beam).unwrap())
            .unwrap()
            .fields()
            .get(&replica::tint::F_TINT),
        Some(&red),
        "the beam is red"
    );
    let (parent, now_slot, _) = where_is(&h.w, h.beam);
    assert_eq!(
        (parent, now_slot, spot_of(&h.w, h.beam)),
        (held_by, slot, held_at),
        "in the same hand, at the same point of it"
    );
    // A move in the hand changes what the Soul holds: refused by the safety rule, by name.
    let mut at = held_at;
    at.position.x += 10_000;
    let got = h.edit(vec![Op::Move {
        node: Ref::Node(h.beam),
        at,
    }]);
    println!("the creator moves the held beam: {got:?}");
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, replica::edit::IN_USE),
        "a held thing's move is refused: {got:?}"
    );
    assert_eq!(spot_of(&h.w, h.beam), held_at, "where the hand holds it");
    // The Soul sets it down where it stands.
    let here = BTreeMap::from([(1, Value::Text(Name::new("place:here").unwrap()))]);
    let got = h.hand.act("hands:set-down", h.beam, here);
    println!("the Soul sets the beam down: {got:?}");
    assert_eq!(got.kind, 1, "set down: {got:?}");
    assert_eq!(
        where_is(&h.w, h.beam).0,
        Some(h.floor),
        "the beam is on the floor the Soul stands on"
    );
}
