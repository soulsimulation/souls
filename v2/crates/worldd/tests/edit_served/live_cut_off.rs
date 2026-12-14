//! #6035's BUILDSAFE check (#5595): a low beam a creator seats by a live place now has its bounds box, so it can close
//! a way out. The edit checker gives it the box before the safety rule judges the edit (`buildsafe::stand_as_kinds`,
//! then `edit::check`), so a live place that would shut a Soul in is refused `edit.would-cut-off`, naming the Soul, as
//! for any other god edit, and the Soul walks out by the way it kept.
use super::live_ground::place;
use super::*;
use replica::world_model::show;
use sim::ground::scene::xform_to;

/// A bay placed empty 6 m east of the Soul's start, its two ends walled off by the creator, and the Soul in its middle,
/// come in by an open side. The creator's one batch of the bay's two frames and two low beams, seated live with no
/// geometry fields, would shut it in: the frames are only posts at the corners, and the low beams (254–356 mm up)
/// close the sides. It is refused `edit.would-cut-off` naming the Soul's body, and nothing is seated. The Soul walks
/// out 3 m east of the bay; the same batch then commits.
#[test]
fn a_live_low_beam_that_would_shut_a_soul_in_is_refused() {
    shut_in("g6035c", true);
}

/// The control, in a second world set up the same way: the same batch with the two low beams given an explicit empty
/// solids list (kept as given) is accepted with the Soul still inside, so the low beams' bounds boxes are what close
/// the way in [`a_live_low_beam_that_would_shut_a_soul_in_is_refused`].
#[test]
fn the_same_batch_with_boxless_beams_is_accepted_with_the_soul_inside() {
    shut_in("g6035n", false);
}

/// The bay, its walled ends and the Soul in its middle, then the creator's batch of the frames and low beams: the low
/// beams with their bounds boxes (`boxes`, no geometry fields sent) or with an explicit empty solids list.
fn shut_in(tag: &str, boxes: bool) {
    let d = scratch(tag);
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 1, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa9);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    // The creator's batch, sent again while it is stale: its answer.
    let mut batch = |ops: Vec<Op>| loop {
        edits += 1;
        let bytes = edit_batch_intent(&w, creator_actor, edits, planned, ops.clone());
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
    let g = w.ground;
    let bay_kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with("mars:rack_bay@"))
        .unwrap();
    let got = batch(vec![Op::Place {
        name: 1,
        kind: Name::new(bay_kind).unwrap(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: Vec3::new(58 * M, 0, -20 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }]);
    assert_eq!(got.kind, 1, "the bay placed: {got:?}");
    let bay = got.names[&1];
    let y = Yard {
        rules: &rules,
        w: &w,
        bay: Some(bay),
        slots: &slots,
    };
    // The bay's frames and low beams, in one batch: a frame stands only braced by a level of beams (`support.none`
    // otherwise), so the two low beams go in with them.
    let seat = |name: u64, kind: &str, slot: &str, fields: BTreeMap<u64, Value>| {
        place(name, &y, kind, Ok((bay, y.slots[slot])), fields)
    };
    let beam = || match boxes {
        true => BTreeMap::new(),
        false => BTreeMap::from([(sim::ground::scene::F_SOLIDS, Value::Array(Vec::new()))]),
    };
    let frames_and_low_beams = || {
        vec![
            seat(1, "mars:rack_upright", "upright_a", BTreeMap::new()),
            seat(2, "mars:rack_upright", "upright_b", BTreeMap::new()),
            seat(3, "mars:rack_beam", "beam_low_l", beam()),
            seat(4, "mars:rack_beam", "beam_low_r", beam()),
        ]
    };
    let seated = || {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let h = t.handle(bay).unwrap();
        t.children(h).unwrap_or_default().len()
    };

    let inside = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let x = xform_to(t, t.handle(bay).unwrap(), t.handle(g).unwrap()).unwrap();
        x.point(Vec3::ZERO).unwrap()
    };
    // A frame is two posts, so a bay is open at its ends: the creator walls both ends off (1.65 m from the middle,
    // beyond the frames' posts at 1.448 m), two 1 m walls each, leaving the bay's sides the only ways in. The two walls
    // of an end meet edge to edge: one through the other is refused (#8001).
    for (x, z) in [(-500, -1_650), (500, -1_650), (-500, 1_650), (500, 1_650)] {
        let got = batch(vec![wall(&w, inside.x + x * 1_000, inside.z + z * 1_000)]);
        assert_eq!(got.kind, 1, "an end wall: {got:?}");
    }

    // The Soul into the bay's middle.
    let mut hand = Hand::new(&socket, &w, w.souls[0]);
    let near = |a: Vec3, b: Vec3| (a.x - b.x).abs() < 200_000 && (a.z - b.z).abs() < 200_000;
    hand.walk_to(g, v3(inside.x, 0, inside.z));
    let got = socket_end(&mut hand.s);
    // The body its first intent gave it.
    let body = body_of(&w, w.souls[0]);
    let at = body_at(&w, body);
    println!("the Soul walks into the bay's middle {inside:?}: {got:?}, at {at:?}");
    assert_eq!(got.kind, 1, "into the bay: {got:?}");
    assert!(near(at, inside), "in the bay's middle: {at:?}");

    // The frames and low beams would shut it in: refused, naming the Soul, and nothing seated.
    let got = batch(frames_and_low_beams());
    println!("the creator seats the frames and low beams (boxes {boxes}): {got:?}");
    if !boxes {
        // The control: no boxes on the beams, so the sides stay open and nothing shuts the Soul in.
        assert_eq!(got.kind, 1, "accepted with the Soul inside: {got:?}");
        assert_eq!(seated(), 4, "both frames and both low beams seated");
        let at = body_at(&w, body);
        assert!(
            near(at, inside),
            "the Soul still in the bay's middle: {at:?}"
        );
        return;
    }
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "edit.would-cut-off"),
        "the live low beams would shut the Soul in: {got:?}"
    );
    assert!(
        got.detail.contains(&format!("Soul {}", show(body))),
        "the refusal names the Soul: {}",
        got.detail
    );
    assert_eq!(seated(), 0, "nothing seated in the bay");

    // The Soul walks out of the empty bay; then the same batch commits.
    let out = v3(inside.x + 3 * M, 0, inside.z);
    hand.walk_to(g, out);
    let got = socket_end(&mut hand.s);
    let at = body_at(&w, body);
    println!("the Soul walks out to {out:?}: {got:?}, at {at:?}");
    assert_eq!(got.kind, 1, "out of the bay: {got:?}");
    assert!(near(at, out), "3 m east of the bay: {at:?}");
    let got = batch(frames_and_low_beams());
    println!("the creator seats the frames and low beams again: {got:?}");
    assert_eq!(got.kind, 1, "seated once the Soul is out: {got:?}");
    assert_eq!(seated(), 4, "both frames and both low beams seated");
}
