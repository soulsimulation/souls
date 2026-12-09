//! #6719: the bodies being carried across a link are out of the near index while they cross, and a walker still
//! sees them, through the frame each crosses in. On N2's test world a walker crosses the doorway into the building's
//! ground floor while a body stands on that floor past the doorway's far end, then another crosses out while a body
//! stands on the open ground past its near end. While each crosses: it is one of the controller's crossers and out of
//! the index, and the body standing on the other node sees it in its own frame, within a level of it. Once it lands
//! it is back in the index and no crosser. A crosser taken out of the world is no crosser.
mod common;

use common::{humanoid, id, stand, walk};
use replica::ids::Id;
use replica::pose::Vec3;
use sim::host::Runner;
use sim::walk::World;
use sim::walk::town::Town;

const SPEED: i64 = 1_400_000;
const TICK: i64 = 50_000;

/// `p` moved `by` µm toward `to`, on the plan.
fn toward(p: Vec3, to: Vec3, by: i64) -> Vec3 {
    let (dx, dz) = (to.x - p.x, to.z - p.z);
    let len = (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64;
    Vec3::new(p.x + dx * by / len, p.y, p.z + dz * by / len)
}

fn crossing(c: &Runner, who: Id) -> bool {
    c.controller.crossers().any(|b| b.id == who)
}

/// Ticks until `who` is carried across a link: then it is a crosser out of the index, and `sees` (standing on the
/// link's other side) has it near, in its own frame, within a level. Ticks on until it lands: back in the index, no
/// crosser.
fn crossed_and_seen(c: &mut Runner, t: &mut Town, who: Id, sees: Id) {
    let mut seen = 0;
    for tick in 0..600 {
        c.tick(t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        if c.controller.carrying(who).is_some() {
            assert!(crossing(c, who), "tick {tick}: a crosser while it crosses");
            assert!(
                c.controller.near().body(who).is_none(),
                "tick {tick}: out of the index while it crosses"
            );
            let me = c
                .controller
                .body(sees)
                .expect("the one standing")
                .pose
                .position;
            let near = c.near(sees, skills::route::RANGE, t);
            let it = near.iter().find(|n| n.id == who).unwrap_or_else(|| {
                panic!("tick {tick}: the crosser is seen from the other side: {near:?}")
            });
            assert!(
                (it.position.y - me.y).abs() < skills::route::LEVEL,
                "tick {tick}: seen in the standing body's frame, a level of it: {:?} from {me:?}",
                it.position
            );
            seen += 1;
        } else if seen > 0 {
            assert!(!crossing(c, who), "landed: no crosser");
            assert!(
                c.controller.near().body(who).is_some(),
                "landed: back in the index"
            );
            println!("#6719 {who:?} seen across the link for {seen} ticks, then landed");
            return;
        }
    }
    panic!("{who:?} crossed and landed within 30 s (seen {seen} ticks)");
}

#[test]
fn i6719_a_body_crossing_a_link_is_seen_from_either_side_in_the_seers_frame() {
    let (mut t, nodes) = common::town(b"souls/crossers-test/1");
    let (ground, floor) = (nodes["ground"], nodes["building/floor-0"]);
    let inside = Vec3::new(0, 0, -3_000_000);
    let west_at = Vec3::new(-40_000_000, 0, 30_000_000);
    // The doorway on the way in from the west: its end on the ground, and its end on the floor (the floor's frame).
    let west = stand(&t, id(99), ground, west_at);
    let legs = t.plan(&west, floor, inside).expect("a way in");
    let k = legs
        .iter()
        .position(|l| l.link.is_some())
        .expect("a doorway");
    let (link, outer) = (legs[k].link, legs[k].to);
    let back = stand(&t, id(99), floor, inside);
    let legs = t.plan(&back, ground, west_at).expect("a way out");
    let k = legs
        .iter()
        .position(|l| l.link == link)
        .expect("the same doorway out");
    let (inner, beyond) = (legs[k].to, legs[k + 1].to);
    let mut c = Runner::new(TICK);
    // In: a walker 1.5 m out from the doorway's near end walks in, a body stands 0.7 m in from its far end.
    c.add_body(
        humanoid(),
        stand(&t, id(2), floor, toward(inner, inside, 700_000)),
    )
    .expect("the one standing inside");
    let first = stand(&t, id(1), ground, toward(outer, beyond, 1_500_000));
    walk(&mut c, &mut t, first, SPEED, floor, inside).expect("the walk in");
    crossed_and_seen(&mut c, &mut t, id(1), id(2));
    // Out: the body standing inside walks out, a body stands 0.7 m out from the near end.
    c.add_body(
        humanoid(),
        stand(&t, id(3), ground, toward(outer, beyond, 700_000)),
    )
    .expect("the one standing outside");
    let b = *c.controller.body(id(2)).expect("the body inside");
    walk(
        &mut c,
        &mut t,
        b,
        SPEED,
        ground,
        toward(outer, beyond, 3_000_000),
    )
    .expect("the walk out");
    crossed_and_seen(&mut c, &mut t, id(2), id(3));
    // A crosser taken out of the world is no crosser: the first walks out again and is removed on the link.
    let b = *c.controller.body(id(1)).expect("the first walker");
    walk(&mut c, &mut t, b, SPEED, ground, west_at).expect("the first walks out");
    for _ in 0..600 {
        c.tick(&mut t)
            .unwrap_or_else(|e| panic!("refused: {}: {}", e.name, e.detail));
        if c.controller.carrying(id(1)).is_some() {
            break;
        }
    }
    assert!(crossing(&c, id(1)), "carried out across the link");
    assert!(c.controller.remove(id(1)), "removed");
    assert!(!crossing(&c, id(1)), "a body removed is no crosser");
}
