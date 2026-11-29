//! #5547, the strangers' `off-surface` at a frame's put (#5377): a crew carries frame A to upright_a with its back
//! standing between where the frame's posts go. Before #5528 (PR #5529) nothing walked the back out, the site check let
//! it stand there, the seating's own check left the crew out, and the walkers' ground cut round the seated frame left
//! the back on none: the put was refused at its commit `off-surface (59806662, -25450263) µm` (this test, the back
//! 0.19 m from the slot's middle, on the engine before #5529), the strangers' sighting (`off-surface (5050648,
//! 18553285) µm`, each the back's own point). Now the back is walked to its place beside the frame and the put is done.
use super::*;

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

/// The crew walks frame A to upright_a, its front `past` east of its place there, so its back stands that far inside
/// the site; then the front puts it: done, the frame in the bay, the back clear of the west post.
fn back_inside_then_put(tag: &str, past: i64) {
    let mut c = stand_crew_in(tag, 2, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let ua = slot_at(&c, "upright_a");
    let x = ua.x + FRAME_FROM + past;
    for to in [
        v3(f0.x, 0, f0.z - FRAME_OUT),
        v3(x, 0, ua.z - FRAME_OUT),
        v3(x, 0, ua.z),
    ] {
        let (end, _) = c.led(to, span);
        println!("the front's crew walk to {to:?}: {end:?}");
        assert_eq!(end.kind, 1, "{end:?}");
    }
    still(&c.w, c.w.souls[1]);
    let b = body_at(&c.w, c.bb);
    println!(
        "the back at {b:?}, {} mm from the slot's middle",
        (b.x - ua.x) / 1000
    );
    let p = BTreeMap::from([
        (1, c.bay.unwrap().to_value()),
        (2, Value::Uint(c.slots["upright_a"])),
    ]);
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, p);
    println!("the front puts frame A in upright_a: {got:?}");
    assert_eq!(got.kind, 1, "seated, not refused off-surface: {got:?}");
    assert_eq!(where_is(&c.w, c.fa).0, c.bay, "frame A in the bay");
    {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        for s in sim::ground::scene::solids_under(t, t.handle(c.fa).unwrap(), t.handle(c.g).unwrap()).unwrap() {
            let xs: Vec<i64> = s.ring.iter().map(|p| (p[0] - ua.x) / 1000).collect();
            let zs: Vec<i64> = s.ring.iter().map(|p| (p[1] - ua.z) / 1000).collect();
            println!("DIAG solid x {xs:?} z {zs:?} y {}..{} mm", s.y0 / 1000, s.y1 / 1000);
        }
    }
    still(&c.w, c.w.souls[1]);
    let b = body_at(&c.w, c.bb);
    let column = v3(ua.x - 572_000, 0, ua.z);
    println!("the back holding at {b:?}");
    assert!(
        apart_mm(b, column) * 1000 >= 340_000,
        "the back stands clear of the frame's west post: {b:?}"
    );
}

/// The strangers' case: the back 0.19 m from the slot's middle (refused `off-surface` before #5529).
#[test]
fn put_off_surface_a_back_between_the_posts_is_walked_out_and_the_frame_is_seated() {
    back_inside_then_put("p5547a", 800_000);
}

/// The back 0.39 m from the slot's middle, nearer the west post.
#[test]
fn put_off_surface_a_back_by_the_west_post_is_walked_out_and_the_frame_is_seated() {
    back_inside_then_put("p5547b", 600_000);
}
