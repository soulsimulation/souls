//! #7373: a place reached by a line of holds. A stepladder's top and a bunk's upper berth are the same rule: the body
//! climbs through each hold in turn into its place and back down, never straight across, never faster than
//! [`HOLD_RATE`] along the line, and each climb's record publishes the line and which hold each hand and foot is on.

use super::*;
use crate::slots::holds::{HOLD_RATE, HandReach};
use replica::kinds::sizes::Build;

/// A standing place 1.55 m up (a stepladder's top step), its stand point 0.7 m out along +z, and three holds below it
/// at 350, 750 and 1150 mm, leaning back toward the place (offsets from its point, µm).
const TOP: i64 = 1_550_000;
const STEPS: [[i64; 3]; 3] = [
    [0, 350_000 - TOP, 290_000],
    [0, 750_000 - TOP, 215_000],
    [0, 1_150_000 - TOP, 145_000],
];

/// The chair's place `height` up with `holds`, its stand point 0.7 m out along +z; body 0 at that stand point (100 mm
/// west of it), body 1 well out of the way. The floor starts at z -0.1 m, so body 1 stands 1.2 m east.
fn line_world(height: i64, holds: &[[i64; 3]]) -> World {
    let mut w = world_with(
        Place {
            height,
            stand: [0, 700_000],
            ..chair()
        },
        Vec3::new(0, height, 0),
        -100,
        700_000,
    );
    let holds = holds.iter().map(|h| Vec3::new(h[0], h[1], h[2])).collect();
    w.slots.set_holds(w.chair, 1, holds);
    w
}

/// The holds' points on the floor's frame and the place's point.
fn line_of(w: &World) -> (Vec<Vec3>, Vec3) {
    let at = w.slots.place(w.chair).expect("the chair").clone();
    let pts = super::super::holds::points(&at, w.slots.holds_of(w.chair, 1)).expect("points");
    (pts, at.point)
}

/// How far `q` is from the nearest point of the line through `pts`, µm.
fn off_line(pts: &[Vec3], q: Vec3) -> i128 {
    pts.windows(2)
        .map(|s| {
            let (a, b) = (s[0], s[1]);
            let u = [b.x - a.x, b.y - a.y, b.z - a.z].map(i128::from);
            let v = [q.x - a.x, q.y - a.y, q.z - a.z].map(i128::from);
            let uu = u.iter().map(|x| x * x).sum::<i128>().max(1);
            let t = (u.iter().zip(&v).map(|(x, y)| x * y).sum::<i128>()).clamp(0, uu);
            let e: Vec<i128> = (0..3).map(|i| v[i] - u[i] * t / uu).collect();
            e.iter().map(|x| x * x).sum::<i128>().isqrt()
        })
        .min()
        .unwrap_or(i128::MAX)
}

/// No step of `path` moves farther than [`HOLD_RATE`] allows in a 50 ms tick (35 mm), and none climbs more.
fn within_holds_rate(what: &str, path: &[Vec3]) {
    let most = i128::from(HOLD_RATE) / 20 + 2;
    for (i, s) in path.windows(2).enumerate() {
        let d = |u: i64, v: i64| i128::from(u - v) * i128::from(u - v);
        let step = (d(s[0].x, s[1].x) + d(s[0].y, s[1].y) + d(s[0].z, s[1].z)).isqrt();
        assert!(step <= most, "{what}, tick {i}: {step} µm in a tick");
    }
}

/// The holds each limb takes, in order, from a record's contacts: `(limb, hold)` for each with a hold.
fn taken(line: &replica::moves::HoldLine, limb: &str) -> Vec<Option<u32>> {
    line.contacts
        .iter()
        .filter(|c| c.limb.as_str() == limb)
        .map(|c| c.hold)
        .collect()
}

#[test]
fn a_place_with_holds_is_climbed_through_each_hold_and_its_contacts_are_published() {
    let mut w = line_world(TOP, &STEPS);
    let b = w.bodies[0];
    let start = w.c.body(b).expect("a body").pose.position;
    let n = get_on(&mut w, "souls:rise");
    let rec = w.moves.record(n).expect("in progress").clone();
    let contact = rec.contact_at();
    let (pts, top) = line_of(&w);
    let mut way = vec![start];
    way.extend(pts.iter().copied());
    way.push(top);
    assert_eq!(
        contact,
        super::super::holds::up_time(&way),
        "the start-up is the climb's"
    );
    assert!(contact > 3_000_000, "{contact} µs: climbed, not lifted");
    // What the world publishes: the line (each hold, then the place) on the floor's frame, and the contacts.
    let line = rec
        .holds
        .clone()
        .expect("the record carries its line of holds");
    assert_eq!(line.on, fixture(1));
    assert_eq!(line.line[..3], pts[..]);
    assert_eq!(line.line[3], top);
    let v = rec.to_value();
    let Value::Map(m) = &v else { panic!("a map") };
    assert!(m.contains_key(&11), "field 11 is the line of holds");
    // Its legs take each hold in turn, then both stand on the place at contact; its hands hold in reach above its feet.
    assert_eq!(
        taken(&line, "souls:leg-left"),
        [Some(0), Some(2), Some(3)],
        "{:?}",
        line.contacts
    );
    assert_eq!(taken(&line, "souls:leg-right"), [Some(1), Some(3)]);
    assert!(line.contacts.windows(2).all(|c| c[0].at <= c[1].at));
    assert!(line.contacts.iter().all(|c| (0..=contact).contains(&c.at)));
    hands_in_reach(
        &line,
        start.y,
        HandReach::of(Build::STANDARD),
        "up a stepladder",
    );
    // The body passes along the line, never across it, and is in the place from contact.
    let mut path = vec![start];
    let mut t = 0;
    while t < contact + 500_000 {
        let (q, in_slot) = tick_on(&mut w, b, t);
        assert_eq!(in_slot, t >= contact, "at {t} µs: in the slot");
        if !in_slot {
            assert!(
                off_line(&way, q) <= 2,
                "at {t} µs, {q:?}: off the line of holds"
            );
        }
        path.push(q);
        t += 50_000;
    }
    within_holds_rate("up", &path);
    for h in &pts {
        assert!(
            path.iter()
                .any(|q| off_line(&[*h, *h], *q) <= i128::from(HOLD_RATE) / 20),
            "passes hold {h:?}"
        );
    }
    assert_eq!(w.c.input(b).expect("a body").stance, Stance::Stand);
    assert_eq!(w.slots.holder(w.chair), Some(b));
}

#[test]
fn a_body_climbs_down_its_places_holds_to_the_foot_and_lets_go_there() {
    let mut w = line_world(TOP, &STEPS);
    let b = w.bodies[0];
    let n = get_on(&mut w, "souls:rise");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    let mut t = 0;
    while t < contact + 500_000 {
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    let rise = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            b,
            &mv("souls:rise"),
            t,
        )
        .expect("rising");
    let down_at = w.moves.record(rise).expect("in progress").contact_at();
    while t < down_at {
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    run_near_until(&mut w, down_at + 1);
    let rec = w.moves.record(rise).cloned();
    let (pts, top) = line_of(&w);
    let stand = w
        .slots
        .place(w.chair)
        .expect("the chair")
        .stand()
        .expect("a stand point");
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.frame.node, p.position),
        (fixture(1), top),
        "handed out at its place, its height kept"
    );
    assert!(w.c.carried(b), "carried down by the world");
    let rec = rec.expect("the rise's record");
    let line = rec.holds.clone().expect("the climb down's line");
    let land = rec.land.expect("where and when it lands");
    assert_eq!(line.line[..3], pts[..]);
    assert_eq!(
        taken(&line, "souls:leg-left"),
        [Some(3), Some(2), Some(0), None]
    );
    assert_eq!(taken(&line, "souls:leg-right"), [Some(3), Some(1), None]);
    assert!(
        line.contacts
            .iter()
            .all(|c| (down_at..=land.at).contains(&c.at))
    );
    let mut way = vec![top];
    way.extend(pts.iter().rev().copied());
    way.push(land.position);
    assert_eq!(
        w.slots.climbing_on(&w.c, w.chair),
        Some(b),
        "on the thing while it climbs down"
    );
    let mut path = vec![top];
    while w.c.carried(b) {
        assert!(t < down_at + 10_000_000, "down within 10 s");
        let (q, _) = tick_on(&mut w, b, t);
        assert!(
            off_line(&way, q) <= 2,
            "at {t} µs, {q:?}: off the line of holds"
        );
        path.push(q);
        t += 50_000;
    }
    within_holds_rate("down", &path);
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.position.x, p.position.y, p.position.z),
        (stand.x, 0, stand.z)
    );
    assert_eq!(land.position, p.position);
    assert!(
        (land.at - t).abs() <= 100_000,
        "lands when its record says: {} vs {t}",
        land.at
    );
    assert!(matches!(p.support, Support::Surface { .. }));
    assert_eq!(w.slots.holder(w.chair), None, "the place is free");
    assert_eq!(
        w.slots.climbing_on(&w.c, w.chair),
        None,
        "off the thing at the foot"
    );
}

/// A place above the body's standing reach is refused without holds and climbed to with them: its lowest hold is what
/// the body reaches from the floor.
#[test]
fn a_place_above_reach_is_reached_by_its_holds() {
    let high = 2_300_000;
    let steps: Vec<[i64; 3]> = [350_000, 750_000, 1_150_000, 1_550_000, 1_950_000]
        .iter()
        .map(|y| [0, y - high, 200_000])
        .collect();
    let m = mv("souls:rise");
    for holds in [&[][..], &steps[..]] {
        let mut w = line_world(high, holds);
        let req = Request {
            body: w.bodies[0],
            thing: w.chair,
            slot: None,
            mv: &m,
            stance: Stance::Stand,
        };
        let r = w
            .slots
            .commit(
                &mut w.c,
                &mut w.due,
                &mut w.mint,
                &mut w.moves,
                &Near,
                &w.floors,
                &[req],
                0,
            )
            .remove(0)
            .1;
        let line: Vec<Vec3> = holds.iter().map(|p| Vec3::new(p[0], p[1], p[2])).collect();
        let audited = check_place_reach(w.chair, high, &line, STANDARD_REACH);
        assert_eq!(
            audited.is_ok(),
            r.is_ok(),
            "audit and actual climb admission agree"
        );
        match holds.len() {
            0 => assert_eq!(r.expect_err("above reach").name, "place-out-of-reach"),
            _ => assert!(r.is_ok(), "{r:?}"),
        }
    }
}

/// Not a stepladder: a berth 1.43 m up reached by a straight ladder at its side (a bunk's upper berth), lain in. The
/// same rule climbs it through each rung, and at the top the hands let go and the legs are on the place.
#[test]
fn a_berth_reached_by_a_ladder_is_climbed_the_same_way() {
    let berth = 1_430_000;
    let rungs: Vec<[i64; 3]> = [300_000, 700_000, 1_100_000]
        .iter()
        .map(|y| [0, y - berth, 400_000])
        .collect();
    let mut w = line_world(berth, &rungs);
    let b = w.bodies[0];
    let start = w.c.body(b).expect("a body").pose.position;
    let lie = mv("souls:lie");
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &lie,
        stance: Stance::Lie,
    };
    let n = w
        .slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[req],
            0,
        )
        .remove(0)
        .1
        .expect("into the berth");
    let rec = w.moves.record(n).expect("in progress").clone();
    let contact = rec.contact_at();
    let line = rec.holds.expect("its line of holds");
    assert_eq!(
        taken(&line, "souls:hand-left").last(),
        Some(&None),
        "hands let go to lie"
    );
    assert_eq!(taken(&line, "souls:leg-right").last(), Some(&Some(3)));
    let (pts, top) = line_of(&w);
    let mut way = vec![start];
    way.extend(pts.iter().copied());
    way.push(top);
    let mut path = vec![start];
    let mut t = 0;
    while t < contact {
        let (q, in_slot) = tick_on(&mut w, b, t);
        if !in_slot {
            assert!(off_line(&way, q) <= 2, "at {t} µs, {q:?}: off the ladder");
        }
        path.push(q);
        t += 50_000;
    }
    within_holds_rate("up the ladder", &path);
    run_near_until(&mut w, contact + 1);
    assert_eq!(w.slots.holder(w.chair), Some(b));
}

/// A climb cut part-way up comes back down through the holds below it, never straight across, and the place is free.
#[test]
fn a_climb_cut_part_way_up_comes_back_down_the_holds() {
    let mut w = line_world(TOP, &STEPS);
    let b = w.bodies[0];
    let start = w.c.body(b).expect("a body").pose.position;
    let n = get_on(&mut w, "souls:rise");
    let (pts, top) = line_of(&w);
    let mut path = vec![start];
    let mut t = 0;
    while t < 2_500_000 {
        path.push(tick_on(&mut w, b, t).0);
        t += 50_000;
    }
    let high = *path.last().expect("a tick");
    assert!(high.y > pts[1].y, "{high:?} past the second hold");
    let left = w.slots.cancel(
        &mut w.c,
        &mut w.due,
        &mut w.moves,
        &w.floors,
        b,
        n,
        t,
        Name::new("test:left").expect("a name"),
    );
    assert_eq!(left, Some(false), "the place is given back");
    let mut way = vec![start];
    way.extend(pts.iter().copied());
    way.push(top);
    while w.c.carried(b) {
        assert!(t < 15_000_000, "down within the climb's time");
        let q = tick_on(&mut w, b, t).0;
        assert!(
            off_line(&way, q) <= 2,
            "at {t} µs, {q:?}: off the line of holds"
        );
        path.push(q);
        t += 50_000;
    }
    within_holds_rate("cut", &path);
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(p.position, start, "back where it began");
    assert_eq!(w.slots.holder(w.chair), None);
}

/// A body at the top whose legs a later claim takes (a walk) is handed out of its place down the holds, never set at
/// its stand point at once; the cancelled move's record, which the world writes again, carries the line and the
/// landing, and the thing stays in use until it lands.
#[test]
fn a_body_whose_legs_a_walk_takes_at_the_top_climbs_down_and_says_so() {
    let mut w = line_world(TOP, &STEPS);
    let b = w.bodies[0];
    let n = get_on(&mut w, "souls:rise");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    let mut t = 0;
    while t <= contact {
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    assert_eq!(w.c.body(b).expect("a body").pose.support, Support::Slot);
    let _walk = w.c.claim(b, &walk_shape()).expect("a walk takes the legs");
    let mut cancelled = None;
    while let Some(timer) = w.due.fire(i64::MAX) {
        let w = &mut w;
        if let Some((crate::moves::Fired::Cancelled(r), _)) = w.slots.fire(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &timer,
        ) {
            cancelled = Some(r);
        }
    }
    let r = cancelled.expect("the move is cancelled by the walk's claim");
    let line = r
        .holds
        .expect("the cancelled record carries the climb down");
    let land = r.land.expect("and where it lands");
    assert_eq!(taken(&line, "souls:leg-left").last(), Some(&None));
    assert!(w.c.carried(b), "carried down the holds");
    assert_eq!(w.slots.climbing_on(&w.c, w.chair), Some(b));
    let (pts, top) = line_of(&w);
    let mut way = vec![top];
    way.extend(pts.iter().rev().copied());
    way.push(land.position);
    while w.c.carried(b) {
        assert!(t < 20_000_000, "down within the climb's time");
        assert!(w.c.step(&w.floors, 50_000, t + 50_000).refused.is_empty());
        let q = w.c.body(b).expect("a body").pose.position;
        assert!(
            off_line(&way, q) <= 2,
            "at {t} µs, {q:?}: off the line of holds"
        );
        t += 50_000;
    }
    assert_eq!(w.c.body(b).expect("a body").pose.position, land.position);
    assert_eq!(w.slots.climbing_on(&w.c, w.chair), None);
}

/// #7502: after all of `line`'s contacts at each time, each hand still holding a hold (taken then or kept from before)
/// is in `reach` of the feet (the hold the newest leg took, else `from`, where the body began), and is a hold, never
/// the place: no hand is kept on a hold at or below the feet as they rise.
fn hands_in_reach(line: &replica::moves::HoldLine, from: i64, reach: HandReach, what: &str) {
    let place = line.line.len() - 1;
    let mut feet = from;
    let mut held: BTreeMap<&str, usize> = BTreeMap::new();
    let mut ever = false;
    let mut k = 0;
    while k < line.contacts.len() {
        let at = line.contacts[k].at;
        while k < line.contacts.len() && line.contacts[k].at == at {
            let c = &line.contacts[k];
            let limb = c.limb.as_str();
            match (limb.starts_with("souls:leg"), c.hold) {
                (true, Some(h)) => feet = line.line[h as usize].y,
                (false, Some(h)) => {
                    held.insert(limb, h as usize);
                    ever = true;
                }
                (false, None) => {
                    held.remove(limb);
                }
                (true, None) => {}
            }
            k += 1;
        }
        for (limb, &h) in &held {
            let y = line.line[h].y;
            assert!(h < place, "{what}: {limb} holds the place at {at} µs");
            assert!(
                reach.reaches(feet, y),
                "{what}: {limb} kept on hold {h}, {} mm over the feet, at {at} µs (reach {reach:?})",
                (y - feet) / 1000
            );
        }
    }
    assert!(ever, "{what}: the hands hold on somewhere");
}

/// #7502: near the top of a line no hand is kept on a hold at or below the feet, for a small, a standard and a tall
/// body, up (standing or lying at the top), down, and brought part-way and held: each hand's point is at least its
/// build's [`HandReach::low`] over the feet at every contact. A ladder of rungs 300 mm apart to a place 2.4 m up.
#[test]
fn near_the_top_a_hand_holds_above_the_feet_for_each_body_class() {
    let n = 7;
    let ladder: Vec<Vec3> = (1..=n)
        .map(|k| Vec3::new(80_000 * k, 300_000 * k, 0))
        .collect();
    let ladder_top = Vec3::new(80_000 * n + 300_000, 300_000 * (n + 1), 0);
    // the stepladder fixture: three steps to a top 1.55 m up
    let steps: Vec<Vec3> = STEPS
        .iter()
        .map(|h| Vec3::new(h[0], TOP + h[1], h[2]))
        .collect();
    let step_top = Vec3::new(0, TOP, 0);
    let floor = Vec3::new(-100_000, 0, 0);
    let legs: Vec<Name> = ["souls:leg-left", "souls:leg-right"]
        .map(|n| Name::new(n).expect("a name"))
        .to_vec();
    let hands: Vec<Name> = ["souls:hand-left", "souls:hand-right"]
        .map(|n| Name::new(n).expect("a name"))
        .to_vec();
    let at = |d: i64| d;
    for (holds, place) in [(&ladder, ladder_top), (&steps, step_top)] {
        for (size, height_mm) in [
            (Size::Small, 1_000),
            (Size::Standard, 1_750),
            (Size::Medium, 1_950),
        ] {
            let build = Build {
                size,
                height_mm,
                hover_mm: 0,
                grip_mm: None,
            };
            let reach = HandReach::of(build);
            for (up, stands) in [(true, true), (true, false), (false, true)] {
                let (body, end) = if up { (floor, place) } else { (place, floor) };
                let line = crate::slots::holds::contacts(
                    fixture(1),
                    holds,
                    &[],
                    place,
                    body,
                    end,
                    up,
                    stands,
                    reach,
                    &legs,
                    &hands,
                    0,
                    &at,
                );
                hands_in_reach(
                    &line,
                    body.y,
                    reach,
                    &format!("{size:?} up {up} stands {stands}"),
                );
            }
            // a restart part-way down, and a body brought to a hold and held there (#7478)
            let mid = holds[holds.len() / 2];
            let line = crate::slots::holds::contacts(
                fixture(1),
                holds,
                &[],
                place,
                mid,
                floor,
                false,
                true,
                reach,
                &legs,
                &hands,
                0,
                &at,
            );
            hands_in_reach(&line, mid.y, reach, &format!("{size:?} down from mid-line"));
            for k in [Some(0), Some(holds.len() - 1), Some(holds.len())] {
                let line = crate::slots::holds::holding(
                    fixture(1),
                    holds,
                    &[],
                    place,
                    floor,
                    k,
                    reach,
                    &legs,
                    &hands,
                    0,
                    &at,
                );
                hands_in_reach(&line, floor.y, reach, &format!("{size:?} held at {k:?}"));
            }
        }
    }
    // the band, pinned: 600 to 1400 mm over the feet for the standard 1.75 m body, scaled by height (1.0 m: 342 to
    // 800 mm), and a hovering body's is the standard one whatever its height
    let band = |height_mm, hover_mm| {
        let r = HandReach::of(Build {
            size: Size::Standard,
            height_mm,
            hover_mm,
            grip_mm: None,
        });
        (r.low, r.high)
    };
    assert_eq!(band(1_750, 0), (600_000, 1_400_000));
    assert_eq!(band(1_000, 0), (342_857, 800_000));
    assert_eq!(band(1_000, 300), (600_000, 1_400_000));
    // the entry check's band for a grip's reach is the standard body's (#7525)
    assert_eq!(
        replica::kinds::defined::GRIP_BAND_MM,
        (
            crate::slots::holds::HAND_OVER_FEET / 1000,
            crate::slots::holds::ARM_OVER_FEET / 1000
        )
    );
}

/// Each hand's hold at times before `before` µs, from `line`'s contacts: what each hand holds then, in order.
fn hand_holds_before(
    line: &replica::moves::HoldLine,
    before: replica::time::Micros,
) -> Vec<(&str, Option<u32>)> {
    line.contacts
        .iter()
        .filter(|c| c.at < before && c.limb.as_str().starts_with("souls:hand"))
        .map(|c| (c.limb.as_str(), c.hold))
        .collect()
}

/// #7525: a line may name grips, points only the hands hold. With a grip above the place, both hands hold it at the
/// top of a standing climb, and coming down hold it until the feet leave the top; legs never take it. With none, the
/// contacts are #7510's, pinned as the page's rig test has them. A 7-rung ladder and the stepladder fixture.
#[test]
fn a_grip_above_the_place_takes_both_hands_at_the_top_and_until_the_feet_leave_it() {
    let n = 7;
    let ladder: Vec<Vec3> = (1..=n)
        .map(|k| Vec3::new(80_000 * k, 300_000 * k, 0))
        .collect();
    let ladder_top = Vec3::new(80_000 * n + 300_000, 300_000 * (n + 1), 0);
    let steps: Vec<Vec3> = STEPS
        .iter()
        .map(|h| Vec3::new(h[0], TOP + h[1], h[2]))
        .collect();
    let step_top = Vec3::new(0, TOP, 0);
    let floor = Vec3::new(-100_000, 0, 0);
    let names = |a: [&str; 2]| -> Vec<Name> { a.map(|n| Name::new(n).expect("a name")).to_vec() };
    let legs = names(["souls:leg-left", "souls:leg-right"]);
    let hands = names(["souls:hand-left", "souls:hand-right"]);
    let at = |d: i64| d;
    let standard = HandReach::of(Build::STANDARD);
    // with none, #7510's contacts (mars/viewer/app/engine-view/humans-hold-line.test.ts prints the same)
    let plain = crate::slots::holds::contacts(
        fixture(1),
        &ladder,
        &[],
        ladder_top,
        floor,
        ladder_top,
        true,
        true,
        standard,
        &legs,
        &hands,
        0,
        &at,
    );
    let seq: Vec<(&str, Option<u32>)> = plain
        .contacts
        .iter()
        .map(|c| (c.limb.as_str(), c.hold))
        .collect();
    let (hl, hr, ll, lr) = (
        "souls:hand-left",
        "souls:hand-right",
        "souls:leg-left",
        "souls:leg-right",
    );
    assert_eq!(
        seq,
        vec![
            (hl, Some(3)),
            (hr, Some(2)),
            (ll, Some(0)),
            (hr, Some(4)),
            (lr, Some(1)),
            (hl, Some(5)),
            (ll, Some(2)),
            (hr, Some(6)),
            (lr, Some(3)),
            (ll, Some(4)),
            (hl, None),
            (lr, Some(5)),
            (hr, None),
            (ll, Some(6)),
            (ll, Some(7)),
            (lr, Some(7)),
        ],
        "no grips: as #7510 left it"
    );
    // a grip 0.9 m over each place, ahead of the body (the ladder's rails, the stepladder's top cap)
    for (holds, place, grip) in [
        (&ladder, ladder_top, Vec3::new(100_000, 900_000, 0)),
        (&steps, step_top, Vec3::new(0, 900_000, -250_000)),
    ] {
        let grips = [Vec3::new(
            place.x + grip.x,
            place.y + grip.y,
            place.z + grip.z,
        )];
        let g = u32::try_from(holds.len()).expect("small");
        for (size, height_mm) in [(Size::Standard, 1_750), (Size::Medium, 1_950)] {
            let reach = HandReach::of(Build {
                size,
                height_mm,
                hover_mm: 0,
                grip_mm: None,
            });
            let what = format!("{size:?} on {} holds", holds.len());
            let up = crate::slots::holds::contacts(
                fixture(1),
                holds,
                &grips,
                place,
                floor,
                place,
                true,
                true,
                reach,
                &legs,
                &hands,
                0,
                &at,
            );
            assert_eq!(up.line.len(), holds.len() + 2, "{what}: holds, grip, place");
            assert_eq!(
                up.line[g as usize], grips[0],
                "{what}: the grip after the holds"
            );
            assert_eq!(
                *up.line.last().expect("a place"),
                place,
                "{what}: the place last"
            );
            hands_in_reach(&up, floor.y, reach, &format!("{what} up"));
            for h in [hl, hr] {
                assert_eq!(
                    taken(&up, h).last(),
                    Some(&Some(g)),
                    "{what}: {h} on the grip at the top"
                );
            }
            for l in [ll, lr] {
                assert!(
                    !taken(&up, l).contains(&Some(g)),
                    "{what}: {l} never takes the grip"
                );
                assert_eq!(
                    taken(&up, l).last(),
                    Some(&Some(g + 1)),
                    "{what}: {l} on the place"
                );
            }
            let down = crate::slots::holds::contacts(
                fixture(1),
                holds,
                &grips,
                place,
                place,
                floor,
                false,
                true,
                reach,
                &legs,
                &hands,
                0,
                &at,
            );
            hands_in_reach(&down, place.y, reach, &format!("{what} down"));
            // the feet leave the top at the first leg's contact after the start
            let leave = down
                .contacts
                .iter()
                .filter(|c| c.at > 0 && c.limb.as_str().starts_with("souls:leg"))
                .map(|c| c.at)
                .min()
                .expect("the feet go down");
            let before = hand_holds_before(&down, leave);
            assert_eq!(
                before,
                vec![(hl, Some(g)), (hr, Some(g))],
                "{what}: both hands on the grip until the feet leave the top"
            );
            for l in [ll, lr] {
                assert!(
                    !taken(&down, l).contains(&Some(g)),
                    "{what}: {l} never takes the grip"
                );
            }
        }
    }
}

/// #7525, an assembly that is not a ladder: a bunk's upper berth, climbed by its ladder, with a guard rail along the
/// berth's edge as its line's grip. Climbing in, a hand takes the guard as it comes in reach, the legs never do, and
/// both hands let go to lie; the record's line is the rungs, the guard, then the berth.
#[test]
fn a_berths_guard_rail_is_held_climbing_in_and_never_stood_on() {
    let berth = 1_430_000;
    let rungs: Vec<[i64; 3]> = [300_000, 700_000, 1_100_000]
        .iter()
        .map(|y| [0, y - berth, 400_000])
        .collect();
    let mut w = line_world(berth, &rungs);
    let guard = Vec3::new(0, 300_000, 150_000);
    w.slots.set_grips(w.chair, 1, vec![guard]);
    let b = w.bodies[0];
    let lie = mv("souls:lie");
    let req = Request {
        body: b,
        thing: w.chair,
        slot: None,
        mv: &lie,
        stance: Stance::Lie,
    };
    let n = w
        .slots
        .commit(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            &w.floors,
            &[req],
            0,
        )
        .remove(0)
        .1
        .expect("into the berth");
    let rec = w.moves.record(n).expect("in progress").clone();
    let contact = rec.contact_at();
    let line = rec.holds.expect("its line of holds");
    let at = w.slots.place(w.chair).expect("the bunk").clone();
    let (pts, top) = line_of(&w);
    let on_floor = super::super::holds::points(&at, &[guard]).expect("the guard's point")[0];
    let mut want = pts.clone();
    want.push(on_floor);
    want.push(top);
    assert_eq!(line.line, want, "the rungs, the guard, then the berth");
    for h in ["souls:hand-left", "souls:hand-right"] {
        assert_eq!(taken(&line, h).last(), Some(&None), "{h} lets go to lie");
    }
    assert!(
        taken(&line, "souls:hand-left")
            .iter()
            .chain(&taken(&line, "souls:hand-right"))
            .any(|h| *h == Some(3)),
        "a hand takes the guard on the way in: {:?}",
        line.contacts
    );
    for l in ["souls:leg-left", "souls:leg-right"] {
        assert!(
            !taken(&line, l).contains(&Some(3)),
            "{l} never stands on the guard"
        );
        assert_eq!(taken(&line, l).last(), Some(&Some(4)), "{l} on the berth");
    }
    hands_in_reach(&line, 0, HandReach::of(Build::STANDARD), "into the berth");
    run_near_until(&mut w, contact + 1);
    assert_eq!(w.slots.holder(w.chair), Some(b));
}

/// #7525, the review's loft line: a back rail 1 m over a loft's place and 500 mm behind it, which the entry accepts
/// because it is in reach from the place. From the top rung it is in the hand band by height but 1000 mm across, so no
/// hand takes it until the feet are on the place; there both do. A standard and a tall body.
#[test]
fn a_grip_far_across_from_the_feet_is_not_taken_until_it_is_in_reach() {
    let holds: Vec<Vec3> = [400_000, 800_000, 1_200_000]
        .iter()
        .map(|&y| Vec3::new(0, y, 600_000))
        .collect();
    let place = Vec3::new(0, 1_500_000, 100_000);
    let grips = [Vec3::new(0, 2_500_000, -400_000)];
    let floor = Vec3::new(0, 0, 900_000);
    let names = |a: [&str; 2]| -> Vec<Name> { a.map(|n| Name::new(n).expect("a name")).to_vec() };
    let legs = names(["souls:leg-left", "souls:leg-right"]);
    let hands = names(["souls:hand-left", "souls:hand-right"]);
    let g = 3u32;
    for (size, height_mm) in [(Size::Standard, 1_750), (Size::Medium, 1_950)] {
        let reach = HandReach::of(Build {
            size,
            height_mm,
            hover_mm: 0,
            grip_mm: None,
        });
        let up = crate::slots::holds::contacts(
            fixture(1),
            &holds,
            &grips,
            place,
            floor,
            place,
            true,
            true,
            reach,
            &legs,
            &hands,
            0,
            &|d| d,
        );
        let on_place = up
            .contacts
            .iter()
            .filter(|c| c.limb.as_str().starts_with("souls:leg") && c.hold == Some(g + 1))
            .map(|c| c.at)
            .min()
            .expect("the feet reach the place");
        assert!(
            up.contacts
                .iter()
                .all(|c| c.hold != Some(g) || c.at >= on_place),
            "{size:?}: a hand on the grip before the feet are on the place: {:?}",
            up.contacts
        );
        for h in ["souls:hand-left", "souls:hand-right"] {
            assert_eq!(
                taken(&up, h).last(),
                Some(&Some(g)),
                "{size:?}: {h} on the grip at the top"
            );
        }
    }
}

/// #7472: a form's leave first asks, without moving anything, whether a body standing in its place has a way out
/// ([`Slots::way_out`]). Asked of a body at the top of a line of holds, the dry run leaves its pose and its climb
/// records as they were, and the rise after it still climbs the body down the holds to the stand point.
#[test]
fn a_way_out_asked_at_the_top_of_a_line_of_holds_moves_nothing_and_the_body_still_climbs_down() {
    let mut w = line_world(TOP, &STEPS);
    let b = w.bodies[0];
    let n = get_on(&mut w, "souls:rise");
    let contact = w.moves.record(n).expect("in progress").contact_at();
    let mut t = 0;
    while t < contact + 500_000 {
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    let before = (
        w.c.body(b).expect("a body").pose,
        format!("{:?}", w.slots.on_line.get(&b)),
        format!("{:?}", w.slots.down.get(&b)),
    );
    w.slots
        .way_out(&mut w.c, &w.floors, b, t)
        .expect("a way out down the holds");
    let after = (
        w.c.body(b).expect("a body").pose,
        format!("{:?}", w.slots.on_line.get(&b)),
        format!("{:?}", w.slots.down.get(&b)),
    );
    assert_eq!(before, after, "asking moves and forgets nothing");
    assert_eq!(w.slots.holder(w.chair), Some(b), "still in its place");
    let rise = w
        .slots
        .rise(
            &mut w.c,
            &mut w.due,
            &mut w.mint,
            &mut w.moves,
            &Near,
            b,
            &mv("souls:rise"),
            t,
        )
        .expect("rising");
    let down_at = w.moves.record(rise).expect("in progress").contact_at();
    while t < down_at {
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    run_near_until(&mut w, down_at + 1);
    let rec = w.moves.record(rise).cloned().expect("the rise's record");
    assert!(rec.holds.is_some(), "climbed down its line of holds");
    assert_eq!(
        w.slots.climbing_on(&w.c, w.chair),
        Some(b),
        "on the thing while it climbs down"
    );
    while w.c.carried(b) {
        assert!(t < down_at + 10_000_000, "down within 10 s");
        tick_on(&mut w, b, t);
        t += 50_000;
    }
    let stand = w
        .slots
        .place(w.chair)
        .expect("the chair")
        .stand()
        .expect("a stand point");
    let p = w.c.body(b).expect("a body").pose;
    assert_eq!(
        (p.position.x, p.position.y, p.position.z),
        (stand.x, 0, stand.z),
        "at the foot, on the stand point"
    );
    assert_eq!(w.slots.holder(w.chair), None, "the place is free");
}
