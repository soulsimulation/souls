//! #5583: where a part in place must keep a body off the ground, and where it must not. Each part here has its box in
//! the facts, so these tests are about how a box's height, turn and ground are read, not about parts with no box
//! (`worldd`'s `parts_in_place`). No engine code changes: a test that fails shows a fault on main, and a test that
//! passes is a guard. Nothing here is proof that a Soul reaches the case in a world people use.
//!
//! `cargo test -p sim --test parts_in_place -- --nocapture` prints what was found.

mod common;

use common::id;
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
use replica::encode::{Value, encode};
use replica::ids::Id;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::parse;
use replica::world_model::Audience;
use sim::activity::carry::{Fixed, Load, node_way, outline_at};
use sim::ground::scene::within;
use sim::ground::{BODY_LOW, HUMAN_RADIUS};
use sim::walk::town::Town;

/// The part's box (a rack beam's): half its width and length, and its height, mm.
const BEAM: [i64; 3] = [25, 1_371, 102];

fn base64(b: &[u8]) -> String {
    const A: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for c in b.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            out.push(if k <= c.len() {
                A[(n >> (18 - 6 * k) & 63) as usize] as char
            } else {
                '='
            });
        }
    }
    out
}

/// A world of one 32 m terrain tile, from the origin along +x and +z, and the things `(id, pose mm, boxes)` on it.
/// `heights` are the tile's corners, mm: (0, 0), (32 m, 0), (0, 32 m), (32 m, 32 m).
fn world_of(
    heights: [i32; 4],
    things: &[(&str, [i64; 3], Option<&str>)],
) -> (Town, std::collections::BTreeMap<String, Id>) {
    let h: Vec<u8> = heights.iter().flat_map(|h| h.to_le_bytes()).collect();
    let things: Vec<String> = (things.iter())
        .map(|(id, [x, y, z], solids)| {
            let solids = solids.map_or(String::new(), |s| format!(r#", "solids": {s}"#));
            format!(
                r#"{{"id": "{id}", "def": "core-part@1", "ref": "core-part@1", "parent": null,
    "pose": [{x}, {y}, {z}, 0], "world": [{x}, {y}, {z}, 0], "scale_ppm": 1000000, "name": "{id}"{solids}}}"#
            )
        })
        .collect();
    let facts = format!(
        r#"{{"format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-part@1", "hash": "aa", "name": "core:part", "form": "point"}}],
  "things": [{}],
  "doors": [],
  "places": [{{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[0, 0], [32000, 0], [32000, 32000], [0, 32000]]}}],
  "ground": {{"tileM": 32, "tiles": [{{"tx": 0, "tz": 0, "heights": "{}", "classes": "{}"}}]}},
  "bake": {{}}, "byRef": {{}}}}"#,
        things.join(", "),
        base64(&h),
        base64(&[0])
    );
    let im = import_eden::load(&facts).expect("the facts load");
    common::town_of(im, b"5583-parts")
}

/// [`world_of`] one part at `pose` (mm) with the boxes `solids`.
fn world(heights: [i32; 4], pose: [i64; 3], solids: &str) -> (Town, Id) {
    let (t, nodes) = world_of(heights, &[("e_part", pose, Some(solids))]);
    (t, nodes["e_part"])
}

fn beam_box() -> String {
    let [hx, hz, h] = BEAM;
    format!("[[0, 0, {hx}, {hz}, 0, 0, {h}, 0, 0]]")
}

/// Whether the ground lets a body's centre stand at (x, z) mm.
fn stands(t: &Town, x: i64, z: i64) -> bool {
    let frame = Frame {
        node: t.ground,
        slot: None,
    };
    t.surfaces[&t.ground]
        .place(
            id(77),
            frame,
            Vec3::new(x * 1000, 0, z * 1000),
            Quat::IDENTITY,
        )
        .is_ok()
}

/// The world with `part` turned to `turn` at `at` (mm) on the ground, built again as a restart builds it.
fn turned(t: Town, part: Id, at: [i64; 3], turn: Quat) -> Town {
    let frame = Frame {
        node: t.ground,
        slot: None,
    };
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::Intent(id(9_000)),
            actor: Actor::Creator(id(9_001)),
            audience: Audience::Everyone,
            node: part,
        },
        body: Body::Changes(vec![ChangeRec {
            change: Change::Reparent {
                node: part,
                from: frame,
                pose: Pose {
                    frame,
                    position: Vec3::new(at[0] * 1000, at[1] * 1000, at[2] * 1000),
                    orientation: turn,
                    support: Support::Surface {
                        surface: t.ground,
                        height: 0,
                    },
                },
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let bytes = encode(&Value::Map(std::collections::BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    let mut tree = t.tree.frozen();
    tree.apply(&t.doors.header, &Part::read(&bytes).unwrap())
        .expect("the part turned");
    let next = tree.to_state().next;
    let doors = sim::links::Doors::new(t.doors.header.clone(), t.doors.rules.clone(), next);
    Town::new(tree, t.ground, doors).expect("the town again")
}

/// A quarter turn about x: the part's length (its z) stands up.
fn on_end() -> Quat {
    let half = 759_250_125;
    Quat::new(half, half, 0, 0).expect("a quarter turn")
}

/// Guard: on flat ground at 0, a beam's box blocks at 0.863 m, is walked over lying down, and is walked under when its
/// underside is at exactly 1.8 m.
#[test]
fn on_flat_ground_a_box_blocks_by_the_height_it_is_at() {
    for (y, walked) in [(0, true), (863, false), (1_799, false), (1_800, true)] {
        let (t, _) = world([0; 4], [16_000, y, 16_000], &beam_box());
        assert_eq!(stands(&t, 16_000, 16_000), walked, "underside at {y} mm");
    }
}

/// On ground 1 m below the world's zero level, a beam 0.863 m above the ground must block, as it does on ground at 0.
#[test]
fn a_seated_beam_blocks_over_ground_below_zero() {
    let (t, _) = world([-1_000; 4], [16_000, -1_000 + 863, 16_000], &beam_box());
    assert!(
        stands(&t, 10_000, 10_000),
        "the ground away from it is walked"
    );
    assert!(
        !stands(&t, 16_000, 16_000),
        "a body's centre may stand in the middle of a beam 0.863 m above its feet"
    );
}

/// A beam 1.8 m over the ground at its middle, along ground that rises 1 cm a metre: past its middle, uphill, less than
/// 1.8 m is left, so no body may stand under it there.
#[test]
fn under_a_beam_along_a_slope_no_body_stands_where_there_is_less_than_its_height() {
    let (t, _) = world([0, 0, 320, 320], [16_000, 160 + 1_800, 16_000], &beam_box());
    // The ground 1 m uphill of its middle is 170 mm up, so 1.79 m is left there.
    assert!(
        !stands(&t, 16_000, 17_000),
        "a body's centre may stand under the beam with 1.79 m left"
    );
}

/// **This changes an earlier expectation** (that a body stands there): the same beam 1 mm lower, and 1 m downhill of its
/// middle 1.809 m are left. What the ground does there is only recorded; it isn't a goal. The redesign of 30 Nov
/// (#5583, comment 7273597390) allows a walk round it, in section 2c: "A part exactly 1,800 mm over flat ground is
/// walked under, as today. Over ground that rises at all under it, it is walked round." Section 12 lists it among the
/// allowed limits. On flat ground both sides of 1.8 m stay exact ([`on_flat_ground_a_box_blocks_by_the_height_it_is_at`]).
///
/// What must hold: no body stands where clearly less than 1.8 m is left. A beam 1.8 m over the ground at its middle, on
/// ground that rises 10 cm a metre: 1 m uphill 1.7 m are left, and at most 1.728 m across the width a body takes up.
/// Expected on main: fails there, as main reads the height under the middle alone. Beside each beam a body must stand,
/// or the test says nothing.
#[test]
fn along_a_slope_near_1800_mm_is_recorded_and_no_body_stands_under_clearly_less() {
    let (near, _) = world([0, 0, 320, 320], [16_000, 160 + 1_799, 16_000], &beam_box());
    let (low, _) = world(
        [0, 0, 3_200, 3_200],
        [16_000, 1_600 + 1_800, 16_000],
        &beam_box(),
    );
    assert!(
        stands(&near, 17_000, 15_000) && stands(&low, 17_000, 17_000),
        "NO RESULT: no body stands beside a beam"
    );
    println!(
        "A RECORD, not a goal: with 1.809 m left under a beam along a slope, a body may stand: {}",
        stands(&near, 16_000, 15_000)
    );
    assert!(
        !stands(&low, 16_000, 17_000),
        "a body's centre may stand under the beam with 1.7 m left"
    );
}

/// A beam stood on end (2.742 m tall, its 102 mm side along z) keeps every round body off its real footprint.
/// Every millimetre out from it along z is tried, both ways, where the box as drawn is nearest the body.
#[test]
fn no_body_stands_in_a_beam_stood_on_end() {
    let (t, part) = world([0; 4], [16_000, 0, 16_000], &beam_box());
    let turn = on_end();
    let t = turned(t, part, [16_000, BEAM[1], 16_000], turn);
    // The real box, turned: its corners' extent on the plan, µm.
    let [hx, hz, h] = BEAM.map(|v| v * 1000);
    let mut bb = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for (u, v, w) in [
        (-hx, 0, -hz),
        (hx, 0, -hz),
        (-hx, h, hz),
        (hx, h, hz),
        (-hx, h, -hz),
        (hx, h, -hz),
        (-hx, 0, hz),
        (hx, 0, hz),
    ] {
        let p = turn.rotate(Vec3::new(u, v, w)).unwrap();
        bb = [
            bb[0].min(p.x),
            bb[1].min(p.z),
            bb[2].max(p.x),
            bb[3].max(p.z),
        ];
    }
    let at = 16_000_000;
    let real = [
        [bb[0] + at, bb[1] + at],
        [bb[2] + at, bb[1] + at],
        [bb[2] + at, bb[3] + at],
        [bb[0] + at, bb[3] + at],
    ];
    println!("a beam on end, its real footprint from its origin: {bb:?} µm");
    let inside: Vec<i64> = (-600..=600)
        .filter(|d| stands(&t, 16_000, 16_000 + d))
        .filter(|d| within(&real, [at, at + d * 1000], HUMAN_RADIUS * 1000 - 1))
        .collect();
    assert!(
        inside.is_empty(),
        "bodies may stand in it, their centres {:?} to {:?} mm along z from its origin",
        inside.first(),
        inside.last()
    );
}

/// A frame laid flat is 76 mm high all along, lower than a step, so no part of it keeps a body off. (#5521's decisions
/// leave a frame laid flat as it is on main, so whether this should change is for the redesign.)
#[test]
fn a_frame_laid_flat_is_walked_over_all_along() {
    let posts = "[[-572, 0, 38, 38, 0, 0, 2438, 0, 0], [572, 0, 38, 38, 0, 0, 2438, 0, 0]]";
    let (t, part) = world([0; 4], [16_000, 0, 16_000], posts);
    // Its height along +z, its thickness (76 mm) up: its origin, at its foot, is 38 mm up.
    let t = turned(t, part, [16_000, 38, 16_000], on_end());
    let off: Vec<(i64, i64)> = [-572, 572]
        .into_iter()
        .flat_map(|x| (0..=24).map(move |k| (x, k * 100)))
        .filter(|(x, z)| !stands(&t, 16_000 + x, 16_000 + z))
        .collect();
    assert!(
        off.is_empty(),
        "over its posts, 76 mm high, no body may stand at (mm from its foot): {off:?}"
    );
}

/// Two bearers on ground that slopes across them, their tops level: a 2x4 that slides along at exactly that height
/// touches both and meets neither. Read from the crew's feet (as `worldd`'s `bay_fixed` reads seated parts), that is so
/// (a guard). The ground's own fixed geometry must say the same of the bearer whose box it holds.
#[test]
fn a_load_sliding_on_a_bearers_top_meets_it_at_one_height() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!(
        "{root}/content/kinds/construction/two_by_four.json"
    ))
    .unwrap();
    let load = Load::of(&parse(&text).unwrap()).unwrap();
    // The ground rises 1 cm a metre along x: 160 mm where the crew stands, 154 mm under the bearer 572 mm west of it.
    let top = 160 + 1_800 + BEAM[2];
    let (t, _) = world([0, 320, 0, 320], [15_428, 160 + 1_800, 16_000], &beam_box());
    let floor = 160_000;
    let fixed = Fixed::of(&t.tree, t.ground).expect("the fixed geometry");
    assert_eq!(fixed.quads.len(), 1, "the bearer alone");
    assert!(fixed.heights[0][1] > BODY_LOW * 1000);
    // The load's node where its underside is at the bearer's top.
    let node = |x: i64, y: i64| (Vec3::new(x, y, 16_000_000), Quat::IDENTITY);
    let (_, [low, _]) = outline_at(&load, node(16_000_000, 0), floor).unwrap();
    let y = top * 1000 - floor - low;
    let (from, to) = (node(17_500_000, y), node(16_000_000, y));
    let from_feet = Fixed::with_heights(
        fixed.quads.clone(),
        vec![[1_800_000, (1_800 + BEAM[2]) * 1000]],
    );
    node_way(&from_feet, &load, floor, from, to)
        .expect("read from the crew's feet, it only touches");
    println!(
        "the bearer's heights: {:?} µm over the ground under it, its top {} µm over the crew's feet",
        fixed.heights[0],
        top * 1000 - floor
    );
    let way = node_way(&fixed, &load, floor, from, to);
    assert!(
        way.is_ok(),
        "read over the ground under it, the same bearer is met: {way:?}"
    );
}

/// A thing set down next to a small marker in the middle of a 40 m zone. As on main, where the zone has no box, it goes
/// through (a guard). With the box its kind's bounds would give (100 mm tall), the same set-down is refused
/// `setdown.no-room`: what the audit's point 4 says would change.
#[test]
fn a_set_down_in_the_middle_of_a_zone_goes_through_while_the_zone_has_no_box() {
    use replica::ids::{Minter, Scope};
    use replica::kinds::place::{Facing, Geometry, Word};
    use sim::setdown::{Ask, What, World, plan};
    let set_down = |zone: Option<&str>| {
        let (mut t, nodes) = world_of(
            [0; 4],
            &[
                ("e_zone", [16_000, 0, 16_000], zone),
                (
                    "e_marker",
                    [16_000, 0, 16_000],
                    Some("[[0, 0, 50, 50, 0, 0, 50, 0, 0]]"),
                ),
                ("e_me", [14_000, 0, 16_000], None),
            ],
        );
        let me = nodes["e_me"];
        let kind = (t.tree.handle(me).and_then(|h| t.tree.node(h)))
            .expect("me")
            .kind()
            .clone();
        let cup = Geometry {
            bounds_mm: [90, 90, 84],
            front: true,
        };
        let outlines = |_: &replica::encode::Name| Some(cup.outlines());
        let (rules, header) = (t.doors.rules.clone(), t.doors.header.clone());
        let mut mint = Minter::new(Scope([0x83; 16]));
        let ask = Ask {
            soul: me,
            body: me,
            what: What::Make(kind),
            word: Word::NextTo,
            anchor: Some(nodes["e_marker"]),
            facing: Facing::AsItWas,
            bodies: &[],
        };
        t.with_ground(|tree, ground| {
            let mut w = World {
                tree,
                rules: &rules,
                ground,
                outlines: &outlines,
                header: &header,
                mint: &mut mint,
            };
            plan(&mut w, &ask, 0).map(|s| s.chosen.pose.position)
        })
    };
    let now = set_down(None);
    println!("in the middle of a zone with no box: {now:?}");
    now.expect("set down");
    let boxed = set_down(Some("[[0, 0, 20000, 20000, 0, 0, 100, 0, 0]]"));
    println!("with the zone's box: {boxed:?}");
    assert_eq!(boxed.expect_err("refused").name, "setdown.no-room");
}
