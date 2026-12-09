//! #5528, a put by the crew that holds its part, on a served world by Souls' intents: the strangers' two cases
//! (#5377). A frame carried to its slot with its back where the frame goes (its crew walk ended a little off its goal)
//! is seated, the back walked to its place first; a back held up by the stand is back on its place at its next crew
//! walk's end, and the frame is seated; a Soul not in the crew standing where the frame goes is still refused
//! `site.occupied`, with a next step the putter can run.
use super::*;
use replica::world_model::show;

/// The bay's slot `name`'s point on the ground.
fn slot_at(c: &StandCrew, name: &str) -> Vec3 {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let bay = t.handle(c.bay.unwrap()).unwrap();
    sim::ground::scene::slot_points(t, bay, t.handle(c.g).unwrap())
        .unwrap()
        .into_iter()
        .find(|(n, _)| *n == c.slots[name])
        .unwrap()
        .1
}

/// `part:put` of the crew's frame into the bay's slot `name`, by the crew's Soul `k`.
fn put(c: &mut StandCrew, k: usize, name: &str) -> Got {
    let p = BTreeMap::from([
        (1, c.bay.unwrap().to_value()),
        (2, Value::Uint(c.slots[name])),
    ]);
    let crew = c.crew;
    c.hands[k].act("part:put", crew, p)
}

/// A frame's half width along its line and a body's radius, µm: a carrier nearer a frame slot's middle than this, along
/// the frame, stands where the frame goes.
const INSIDE: i64 = 610_000 + 340_000;

/// How far the back is off its place behind the front: the front's span behind it, along the load's line (east), µm.
fn off_place(c: &StandCrew, span: i64) -> i64 {
    let (f, b) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    apart_mm(v3(f.x - span, 0, f.z), b) * 1000
}

/// [`off_place`] once the back has settled: the same, to the millimetre, over a whole second (or after 20 s). Not
/// [`still`]: the back closes its last 0.1 m at about 40 mm/s of world time, slower on a loaded machine, so two samples
/// 0.3 s apart could be within 10 mm while it was still closing (#5533: the full suite failed here twice, the back
/// 70 mm off and closing).
fn settled_off(c: &StandCrew, span: i64) -> i64 {
    let t0 = Instant::now();
    let mut seen: Vec<i64> = Vec::new();
    loop {
        let off = off_place(c, span);
        seen.push(off);
        let last = &seen[seen.len().saturating_sub(5)..];
        let settled = last.len() == 5 && last.iter().max() == last.iter().min();
        if settled || t0.elapsed() > Duration::from_secs(20) {
            return off;
        }
        pass(&c.w, Duration::from_millis(250));
    }
}

/// Case 2 (no hold-up): the crew steps out of the stand and its front walks it to upright_a, its walk ending 0.2 m
/// east of the front's place (a crew walk ends within 0.3 m of its goal), so the back stands where the frame goes.
/// The put is not refused `site.occupied` for the crew's own back: the back is walked to its place and the frame is
/// seated.
#[test]
fn put_holders_a_back_where_the_frame_goes_is_walked_to_its_place_and_the_frame_is_seated() {
    let mut c = stand_crew_in("p5528a", 2, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let ua = slot_at(&c, "upright_a");
    let past = ua.x + FRAME_FROM + 200_000;
    for to in [
        v3(f0.x, 0, f0.z - FRAME_OUT),
        v3(past, 0, ua.z - FRAME_OUT),
        v3(past, 0, ua.z),
    ] {
        let (end, _) = c.led(to, span);
        println!("the front's crew walk to {to:?}: {end:?}");
        assert_eq!(end.kind, 1, "{end:?}");
    }
    still(&c.w, c.w.souls[1]);
    let b = body_at(&c.w, c.bb);
    println!(
        "the back at {b:?}, {} mm from the slot's middle along the frame",
        (b.x - ua.x) / 1000
    );
    assert!(
        (b.x - ua.x).abs() < INSIDE,
        "the back stands where the frame goes: {b:?}"
    );
    let got = put(&mut c, 0, "upright_a");
    println!("the front puts frame A in upright_a: {got:?}");
    assert_eq!(got.kind, 1, "seated: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, c.bay, "frame A in the bay");
    // Seated, the crew stays to hold it (B18): the back takes its hold beside the west column, clear of it.
    still(&c.w, c.w.souls[1]);
    let b = body_at(&c.w, c.bb);
    let column = v3(ua.x - 572_000, 0, ua.z);
    println!("the back holding at {b:?}");
    assert!(
        apart_mm(b, column) * 1000 >= 340_000,
        "the back stands clear of the frame's column: {b:?}"
    );
}

/// Case 1 (after a hold-up): the front's crew walk east is held up by the stand, the back half a metre off its place.
/// The next crew walk (a metre square to the frame, its way clear) ends with the back on its place, and so does the
/// walk to upright_a; the frame is seated.
#[test]
fn put_holders_a_held_up_back_is_on_its_place_at_the_next_crew_walks_end() {
    // #7128: held up by a post in the back's way ([`super::stand_crew_held`]), not by frame A's old place in the stand,
    // which a take now clears from the walkers' map.
    let (mut c, _) = stand_crew_held("p5528b", 2, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let (end, _) = c.led(v3(f0.x + 3 * M, 0, f0.z), span);
    println!("the front's crew walk east: {end:?}");
    assert_eq!((end.kind, end.reason.as_str()), (2, "souls:crew-held-up"));
    let held = off_place(&c, span);
    println!("held up: the back {held} µm off its place");
    let f1 = body_at(&c.w, c.fb);
    let (end, _) = c.led(v3(f1.x, 0, f1.z - M), span);
    assert_eq!(end.kind, 1, "the step aside: {end:?}");
    println!(
        "the step aside's end: the back {} µm off its place",
        off_place(&c, span)
    );
    let off = settled_off(&c, span);
    println!("after the step aside: the back {off} µm off its place");
    assert!(off <= 50_000, "back on its place: {off} µm");
    let ua = slot_at(&c, "upright_a");
    for to in [
        v3(ua.x + FRAME_FROM, 0, ua.z - FRAME_OUT),
        v3(ua.x + FRAME_FROM, 0, ua.z),
    ] {
        let (end, _) = c.led(to, span);
        println!("the front's crew walk to {to:?}: {end:?}");
        assert_eq!(end.kind, 1, "{end:?}");
        println!("its end: the back {} µm off its place", off_place(&c, span));
    }
    let off = settled_off(&c, span);
    println!("at upright_a: the back {off} µm off its place");
    assert!(off <= 50_000, "back on its place: {off} µm");
    let got = put(&mut c, 0, "upright_a");
    println!("the front puts frame A in upright_a: {got:?}");
    assert_eq!(got.kind, 1, "seated: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, c.bay, "frame A in the bay");
}

/// The crew carries frame A to 0.5 m short of upright_a, and a Soul not in the crew stands beside where its west column
/// goes. Its put is refused `site.occupied`, naming that Soul, with a next step the putter can run (`part put`
/// again); the Soul walks away and that next step seats the frame.
#[test]
fn put_holders_another_body_on_the_site_is_still_refused_with_a_next_step() {
    let mut c = stand_crew_in("p5528c", 3, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let ua = slot_at(&c, "upright_a");
    let g = c.g;
    for to in [
        v3(f0.x, 0, f0.z - FRAME_OUT),
        v3(ua.x + FRAME_FROM, 0, ua.z - FRAME_OUT),
        v3(ua.x + FRAME_FROM, 0, ua.z - 500_000),
    ] {
        let (end, _) = c.led(to, span);
        println!("the front's crew walk to {to:?}: {end:?}");
        assert_eq!(end.kind, 1, "{end:?}");
    }
    still(&c.w, c.w.souls[1]);
    // Soul 3 walks in from the bay's middle to 0.16 m inside where the frame's west column goes, 0.5 m from the frame.
    c.hands[2].walk_to(g, v3(ua.x - 450_000, 0, ua.z + 2 * M));
    assert_eq!(socket_end(&mut c.hands[2].s).kind, 1, "Soul 3 in the bay");
    c.hands[2].walk_to(g, v3(ua.x - 450_000, 0, ua.z));
    let got = socket_end(&mut c.hands[2].s);
    let third_at = body_at(&c.w, body_of(&c.w, c.w.souls[2]));
    println!("Soul 3 beside where the west column goes: {got:?}, at {third_at:?}");
    assert_eq!(got.kind, 1, "{got:?}");
    let got = put(&mut c, 0, "upright_a");
    println!("the front puts frame A in upright_a: {got:?}");
    let third = body_of(&c.w, c.w.souls[2]);
    assert_eq!((got.kind, got.reason.as_str()), (2, "site.occupied"));
    let next = format!(
        "next: part put {} {} {}",
        show(c.crew),
        show(c.bay.unwrap()),
        c.slots["upright_a"]
    );
    assert!(
        got.detail.starts_with(&show(third)) && got.detail.contains(&next),
        "names Soul 3 and the next step ({next}): {}",
        got.detail
    );
    c.hands[2].walk_to(g, v3(ua.x, 0, ua.z + 3 * M));
    let got = socket_end(&mut c.hands[2].s);
    assert_eq!(got.kind, 1, "Soul 3 walks away: {got:?}");
    let got = put(&mut c, 0, "upright_a");
    println!("the next step: {got:?}");
    assert_eq!(got.kind, 1, "seated: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, c.bay, "frame A in the bay");
}

/// The strangers' reach refusals (T7: "would stand 707 mm from its grip; at most 700"): the front's crew walk east is
/// sent into the stand again until the back is held up more than 0.72 m off its span, each end then 0.36 m beyond its
/// place and out of reach of its grip. A put that lays the frame 0.8 m to its outer side and 0.55 m west (so the back
/// walks clear of the stand) is not refused `part.grip-out-of-reach`: each end is judged at its place, walked there as
/// the frame is set down, and the frame lies there.
#[test]
fn put_holders_carriers_off_their_places_out_of_reach_are_walked_to_them() {
    // #7128: held up by a post in the back's way ([`super::stand_crew_held`]), not by frame A's old place in the stand,
    // which a take now clears from the walkers' map.
    let (mut c, _) = stand_crew_held("p5528d", 2, None);
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let stretch = |c: &StandCrew| apart_mm(body_at(&c.w, c.fb), body_at(&c.w, c.bb)) * 1000 - span;
    for _ in 0..5 {
        if stretch(&c) >= 720_000 {
            break;
        }
        let f = body_at(&c.w, c.fb);
        let (end, _) = c.led(v3(f.x + 3 * M, 0, f.z), span);
        println!("the front's crew walk east again: {end:?}");
        assert_eq!(end.reason, "souls:crew-held-up", "{end:?}");
    }
    let s = stretch(&c);
    println!("held up {s} µm over its span");
    assert!(s >= 720_000, "out of reach: {s} µm");
    let node = where_is(&c.w, c.crew).2;
    println!(
        "front {:?} back {:?} node {node:?}",
        body_at(&c.w, c.fb),
        body_at(&c.w, c.bb)
    );
    let to = v3(node.x - 550_000, 0, node.z - 800_000);
    let (g, crew) = (c.g, c.crew);
    let got = c.hands[0].act(
        "part:put",
        crew,
        BTreeMap::from([
            (1, g.to_value()),
            (3, Value::Array(vec![int(to.x), int(0), int(to.z)])),
        ]),
    );
    println!("the front lays frame A out: {got:?}");
    assert_eq!(got.kind, 1, "laid: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, Some(g), "frame A on the ground");
    still(&c.w, c.w.souls[0]);
    still(&c.w, c.w.souls[1]);
    let s = stretch(&c);
    println!("after: {s} µm over its span");
    assert!(s.abs() <= 50_000, "each end on its place: {s} µm");
}
