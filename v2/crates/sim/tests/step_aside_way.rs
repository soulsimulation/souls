//! #6182: a body the world steps aside walks a straight line to a place checked only at its end, so the way there
//! can pass through another body. Found in #5605's `ring_face-n80` crowd, seed 1 (the same on main and on #6161's
//! head): at tick 182 walker 8's `make-way` stepped walker 67 aside; its straight step passed walker 68, standing
//! still, 115 mm off at tick 192. `aside` kept its end two standard radii from every body, but not its way; it now
//! keeps its way too (#6178).
use replica::ids::{Id, Scope};
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use sim::mover::Body;
use sim::unstick::{APART, Unstick, aside, way_aside};
use sim::walk::{Leg, World};

/// Open ground: every point legal, nothing to plan.
struct Open;
impl World for Open {
    fn plan(&mut self, _: &Body, _: Id, _: Vec3) -> Result<Vec<Leg>, replica::effects::Refusal> {
        Ok(Vec::new())
    }
}
impl Unstick for Open {
    fn moved(&self, _: Id) -> Option<replica::time::Micros> {
        None
    }
    fn far_end(&self, _: Id, _: Id, _: Vec3) -> Option<(Id, Vec3)> {
        None
    }
    fn nearest(&self, _: Id, at: Vec3) -> Option<Vec3> {
        Some(at)
    }
}

/// Places of standard bodies.
fn standard(at: &[Vec3]) -> Vec<(Vec3, Size)> {
    at.iter().map(|&p| (p, Size::Standard)).collect()
}

fn mm(x: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1000, 0, z * 1000)
}

fn len(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// How near the segment from `a` to `b` comes to `p`, µm.
fn to_segment(a: Vec3, b: Vec3, p: Vec3) -> i64 {
    let (dx, dz) = (i128::from(b.x - a.x), i128::from(b.z - a.z));
    let l2 = dx * dx + dz * dz;
    if l2 == 0 {
        return len(a, p);
    }
    let t = (i128::from(p.x - a.x) * dx + i128::from(p.z - a.z) * dz).clamp(0, l2);
    let q = Vec3::new(a.x + (dx * t / l2) as i64, 0, a.z + (dz * t / l2) as i64);
    len(q, p)
}

/// A walker's line runs east along z = 0. A still body stands on it, 100 mm north; the nearer spots across the line
/// (660 mm north and 660 mm south of it) are taken by bodies standing there, so `aside` gives the next spot north,
/// 1.32 m off the line. That spot is clear of both, but the straight way to it runs through the body standing 700 mm
/// north. No step of that way should come nearer another body than two bodies' room ([`APART`], #4215), or than it
/// began: every way across passes one of them, so the body is not moved. With only the body north, it steps south,
/// its way clear of that body.
#[test]
fn c6182_a_step_aside_never_walks_through_another_body() {
    let node = Id::new(Scope([7; 16]), 1).unwrap();
    let line = (mm(0, 0), mm(4_000, 0));
    let at = mm(2_000, 100);
    let both = [mm(2_000, 700), mm(2_000, -700)];
    assert_eq!(
        aside(
            &Open,
            node,
            (at, Size::Standard),
            line,
            &standard(&both),
            |_| true
        ),
        None,
        "every way aside passes a body"
    );
    let north = [mm(2_000, 700)];
    for (taken, want) in [(&north[..], mm(2_000, -660))] {
        let to = aside(
            &Open,
            node,
            (at, Size::Standard),
            line,
            &standard(taken),
            |_| true,
        )
        .expect("a way aside");
        assert_eq!(to, want, "with bodies at {taken:?}");
        for &t in taken {
            let near = to_segment(at, to, t);
            assert!(
                near >= len(at, t).min(APART),
                "the step aside from {at:?} to {to:?} passes {} mm from the body at {t:?} (two bodies' room: {} mm)",
                near / 1000,
                APART / 1000
            );
        }
    }
}

/// #6196: a still body in a ring's gap, as worldd's N1 (0.133) stands it. The walker is ringed 600 mm round, every way
/// but east, and walks east; the body stands in the gap, 459 mm from the ring's two bodies either side of it, and the
/// walker 318 mm behind it. No straight way aside keeps two bodies' room: a spot 660 mm across is 294 mm from a ring
/// body, and the way to one 1,320 mm across passes 176 mm from one. The way out is two legs, first on along the
/// walker's line out of the gap, then across it, and no step of either comes nearer a body than [`APART`] or than the
/// body stood.
#[test]
fn c6196_a_body_in_a_ring_gap_steps_out_in_two_legs() {
    let node = Id::new(Scope([7; 16]), 1).unwrap();
    let walker = mm(310, -129);
    let line = (walker, mm(5_000, 0));
    let at = mm(600, 0);
    let mut taken = vec![walker];
    for (x, z) in [
        (424, 424),
        (0, 600),
        (-424, 424),
        (-600, 0),
        (-424, -424),
        (0, -600),
        (424, -424),
    ] {
        taken.push(mm(x, z));
    }
    assert_eq!(
        aside(
            &Open,
            node,
            (at, Size::Standard),
            line,
            &standard(&taken),
            |_| true
        ),
        None,
        "no straight way aside"
    );
    let way = way_aside(
        &Open,
        node,
        (at, Size::Standard),
        line,
        &standard(&taken),
        |_, _| true,
    )
    .expect("a way out");
    println!("the way out of the gap: {way:?}");
    let [mid, to] = way[..] else {
        panic!("two legs: {way:?}")
    };
    assert!(mid.x > at.x, "on along the walker's line first: {mid:?}");
    for &t in &taken {
        assert!(len(to, t) >= 560_000, "its end has both radii from {t:?}");
        for (a, b) in [(at, mid), (mid, to)] {
            let near = to_segment(a, b, t);
            assert!(
                near >= len(at, t).min(APART),
                "the leg from {a:?} to {b:?} passes {} mm from the body at {t:?}",
                near / 1000
            );
        }
    }
}

/// Two treads of a flight of wide steps, as at #6179's hub (Eden's cd:8841): standable x 0 to 640 mm and 1,320 to
/// 1,960 mm, z within 1.1 m, with the riser between them no body stands on. With `link`, a step link 3.2 m wide joins
/// them, its ends along x = 640 and x = 1,320.
struct Steps {
    link: bool,
}
impl World for Steps {
    fn plan(&mut self, _: &Body, _: Id, _: Vec3) -> Result<Vec<Leg>, replica::effects::Refusal> {
        Ok(Vec::new())
    }
}
impl Unstick for Steps {
    fn moved(&self, _: Id) -> Option<replica::time::Micros> {
        None
    }
    fn far_end(&self, _: Id, _: Id, _: Vec3) -> Option<(Id, Vec3)> {
        None
    }
    fn nearest(&self, _: Id, at: Vec3) -> Option<Vec3> {
        let x = if at.x < 980_000 {
            at.x.clamp(0, 640_000)
        } else {
            at.x.clamp(1_320_000, 1_960_000)
        };
        Some(Vec3::new(x, at.y, at.z.clamp(-1_100_000, 1_100_000)))
    }
    fn steps(&self, _: Id, at: Vec3, within: i64) -> Vec<[(Vec3, Vec3); 2]> {
        let (a, b) = (
            (mm(640, -1_600), mm(640, 1_600)),
            (mm(1_320, -1_600), mm(1_320, 1_600)),
        );
        match (
            self.link,
            (at.x - 640_000).abs() <= within,
            (at.x - 1_320_000).abs() <= within,
        ) {
            (false, ..) | (true, false, false) => Vec::new(),
            (true, true, _) => vec![[a, b]],
            (true, false, true) => vec![[b, a]],
        }
    }
}

/// #6179: at the hub's jam a still body stands at a step link's end, its tread full along its length (bodies 400 mm
/// apart in both columns), and a walker waits on the next tread to come up by that end. No way aside stays on the
/// tread, and the straight way to the next tread crosses the riser. With the link, the body steps through it, at its
/// own place across the flight, then along the far tread out of the walker's way and the far end's room; every leg
/// keeps two bodies' room. Without the link, it is not moved: never across the riser.
#[test]
fn c6179_a_still_body_at_a_full_treads_step_steps_through_it() {
    let node = Id::new(Scope([7; 16]), 1).unwrap();
    let walker = mm(1_800, -500);
    let at = mm(640, 0);
    let line = (walker, at);
    let mut taken = vec![walker];
    for x in [0, 640] {
        for z in [-800, -400, 0, 400, 800] {
            if (x, z) != (640, 0) {
                taken.push(mm(x, z));
            }
        }
    }
    assert_eq!(
        way_aside(
            &Steps { link: false },
            node,
            (at, Size::Standard),
            line,
            &standard(&taken),
            |_, _| true
        ),
        None,
        "no way aside on the tread, and none across the riser without a link"
    );
    let way = way_aside(
        &Steps { link: true },
        node,
        (at, Size::Standard),
        line,
        &standard(&taken),
        |_, _| true,
    )
    .expect("a way through the step");
    println!("the way through the step: {way:?}");
    assert_eq!(
        way,
        vec![mm(1_600, 0), mm(1_600, 660)],
        "across at its own place and a radius onto the far tread, then along it"
    );
    let to = *way.last().unwrap();
    let mut from = at;
    for &b in &way {
        for &t in &taken {
            let near = to_segment(from, b, t);
            assert!(
                near >= len(at, t).min(APART),
                "the leg from {from:?} to {b:?} passes {} mm from the body at {t:?}",
                near / 1000
            );
        }
        from = b;
    }
    for &t in &taken {
        assert!(len(to, t) >= 560_000, "its end has both radii from {t:?}");
    }
    assert!(
        len(to, mm(1_320, 0)) >= 600_000,
        "it keeps the far end's room"
    );
}

/// #6376 A3: a step aside keeps both bodies' radii from each other body, each by its own class. A walker's line runs
/// east along z = 0; the still body stands on it, and another stands 600 mm east of the first spot across the line
/// (660 mm north). Two standard bodies keep 560 mm, so a standard body takes that spot, 600 mm from it. A medium body
/// beside a medium one keeps 780 mm, and a large one beside a medium one 890 mm: each steps to the far side instead.
#[test]
fn c6376_a_step_aside_keeps_both_bodies_radii_by_class() {
    let node = Id::new(Scope([7; 16]), 1).unwrap();
    let line = (mm(0, 0), mm(4_000, 0));
    let at = mm(2_000, 0);
    let other = mm(2_600, 660);
    let standard_to = aside(
        &Open,
        node,
        (at, Size::Standard),
        line,
        &[(other, Size::Standard)],
        |_| true,
    );
    assert_eq!(standard_to, Some(mm(2_000, 660)), "two standard bodies");
    for (mine, theirs, both) in [
        (Size::Medium, Size::Medium, 780),
        (Size::Large, Size::Medium, 890),
    ] {
        let taken = [(other, theirs)];
        let to = aside(&Open, node, (at, mine), line, &taken, |_| true).expect("a way aside");
        let way = way_aside(&Open, node, (at, mine), line, &taken, |_, _| true).expect("a way");
        println!("#6376 A3: a {mine:?} body beside a {theirs:?} one steps to {to:?}");
        assert_eq!(way, vec![to], "one straight step");
        assert!(
            len(to, other) >= both * 1000,
            "a {mine:?} body {} mm from a {theirs:?} one (both radii: {both} mm)",
            len(to, other) / 1000
        );
    }
}

/// #6376: a walker refused inside another body's room steps back to both bodies' radii by class. Refused 325 mm short
/// of a body, its goal beyond it: a standard walker by a standard body steps straight back to 575 mm from it, a medium
/// one by a medium body to 780 mm or more.
#[test]
fn c6376_a_step_back_keeps_both_bodies_radii_by_class() {
    let node = Id::new(Scope([7; 16]), 1).unwrap();
    let (at, goal, other) = (mm(0, 1_325), mm(0, 0), mm(0, 1_000));
    for (size, want) in [(Size::Standard, 575), (Size::Medium, 825)] {
        let to = sim::unstick::back_out(&Open, node, (at, size), goal, &[(other, size)], |_| true)
            .expect("a step back");
        println!("#6376: a {size:?} walker steps back to {to:?}");
        assert_eq!(
            to,
            mm(0, 1_000 + want),
            "{size:?}: straight back, the least step"
        );
        assert!(len(to, other) >= 1_000 * if size == Size::Medium { 780 } else { 560 });
    }
}
