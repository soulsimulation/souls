//! #5571, a crew's carry walk never passes a body or its load through a seated part, on a served world by Souls'
//! intents. A part lower than a step where it lies (a rack beam, 102 mm; a rail) has no walk outline, so seated at knee
//! or chest height it was in neither the walkers' ground nor the carry's geometry, and `carry to` walked a crew through
//! a bay's beams (#5386's page look, run 3). Now the crew's walk is held up before a carrier walks into one, refused
//! `souls:crew-held-up` naming the part and the thing that holds it, the load still held, with a next whose point the
//! crew carries to. Checked on a rack bay and on an assembly that is not a rack (a rail seated in a trestle). Since
//! #6022 a part a creator seats live keeps its bounds box, so a walk across such an assembly goes round the part and
//! the load is set down before the tall box beside it ([`set_down_before`]).
use super::*;
use replica::world_model::show;
use sim::activity::carry::{Fixed, Load, outline_at};
use sim::ground::scene::{Xz, slot_points, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS};

/// The trestle and its rail, kinds of this test's own (not a rack's): two legs 2.5 m apart and a rail slot 0.7 m up
/// between them; the rail 2.4 m long and 60 mm square, lower than a step, held by two at its grips.
const TRESTLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:trestle", "owner": "thing",
  "slots": {"rail": {"admits": "thing", "kinds": ["yard:rail"], "most": 1, "at_mm": [0, 700, 0]}},
  "geometry": {"under": "open", "bounds_mm": [120, 900, 2620],
               "solids_mm": [[0, -1250, 60, 60, 0, 0, 900], [0, 1250, 60, 60, 0, 0, 900]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;
const RAIL: &str = r#"{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing",
  "state": {"hold_crew": {"n": 28, "type": "int", "unit": "count", "default": 2, "audience": {"rule": "everyone"}}},
  "points": {"grip_l": {"role": "grip", "at_mm": [0, 30, -1000]}, "grip_r": {"role": "grip", "at_mm": [0, 30, 1000]}},
  "geometry": {"bounds_mm": [60, 60, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A creator's place of a thing of the kind named `kind` (its full name begins so) into slot `slot` of `holder`, or
/// on the ground at (x, z) µm when `holder` is none, the batch's name `name`.
pub(super) fn place(
    name: u64,
    w: &Seeded,
    rules: &replica::tree::Rules,
    kind: &str,
    at: Result<(Id, u64), (i64, i64)>,
) -> Op {
    let kind = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"))
        .clone();
    let (parent, at) = match at {
        Ok((holder, slot)) => (
            holder,
            Spot {
                slot: Some(slot),
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
        ),
        Err((x, z)) => (
            w.ground,
            Spot {
                slot: None,
                position: Vec3::new(x, 0, z),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: w.ground,
                    height: 0,
                },
            },
        ),
    };
    Op::Place {
        name,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(parent),
        at,
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// The box of seated part `part` on the ground's plan and its heights (µm): its kind's bounds `[w, h, d]` mm, standing
/// on its origin, as the served copy places it.
fn part_box(w: &Seeded, part: Id, [bw, bh, bd]: [i64; 3]) -> ([Xz; 4], [i64; 2]) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(part).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let (hx, hz) = (bw * 500, bd * 500);
    let c = |u: i64, v: i64| {
        let p = x.point(Vec3::new(u, 0, v)).unwrap();
        [p.x, p.z]
    };
    let y = x.pos.y;
    (
        [c(-hx, -hz), c(hx, -hz), c(hx, hz), c(-hx, hz)],
        [y, y + bh * 1000],
    )
}

/// The points a refusal's next names after `carry to <crew> ` (µm on the ground's plan), as `carry_blocked` reads them.
fn next_points(detail: &str, crew: Id) -> Vec<Vec3> {
    let key = format!("carry to {} ", show(crew));
    let (_, rest) = detail
        .split_once(&key)
        .unwrap_or_else(|| panic!("a point to carry to: {detail}"));
    let rest = rest.split(", then on").next().unwrap();
    let m = |t: &str| (t.trim().parse::<f64>().unwrap() * 1e6).round() as i64;
    rest.split(" or ")
        .map(|p| {
            let (x, z) = p.split_once(',').unwrap();
            v3(m(x), 0, m(z))
        })
        .collect()
}

/// No sample since `mark` of the crew's carriers (a body of [`HUMAN_RADIUS`]) or of its load (frame A as it is held,
/// from its crew node's samples) meets one of `parts` (boxes and heights above the flat ground) within its height.
fn none_through_of(
    load_entry: &str,
    c: &StandCrew,
    mark: (usize, Vec3, Vec3),
    parts: &[([Xz; 4], [i64; 2])],
    what: &str,
) {
    // The load: frame A held as its entry says.
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let entry = json::parse(&std::fs::read_to_string(kinds.join(load_entry)).unwrap()).unwrap();
    none_through_load(&Load::of(&entry).unwrap(), None, c, mark, parts, what)
}

/// The load held turned as the world holds it: its kind's entry `load_entry` at frame A's place in its crew's node now,
/// as the engine reads a carry's load at its take (`Load::held_at`). A frame is carried standing on its edge, so its
/// outline on the plan is its width by its thickness, not its entry's own turn (the frame laid flat).
fn held_load(load_entry: &str, c: &StandCrew) -> (Load, (Vec3, Quat)) {
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let entry = json::parse(&std::fs::read_to_string(kinds.join(load_entry)).unwrap()).unwrap();
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let n = t.node(t.handle(c.fa).unwrap()).unwrap();
    assert_eq!(n.parent(), Some(c.crew), "frame A held by its crew");
    let p = n.place().unwrap();
    let load = Load::of(&entry)
        .unwrap()
        .held_at(p.position, p.orientation)
        .unwrap();
    (load, (p.position, p.orientation))
}

/// Frame A's bounds, `rack_upright.json`'s `[w, h, d]` mm.
const FRAME_MM: [i64; 3] = [1219, 2438, 76];

/// How deep convex rings `a` and `b` overlap on the plan, µm: the least overlap of their shadows on any edge's normal
/// (separating axes), 0 when apart or touching.
fn depth(a: &[Xz], b: &[Xz]) -> f64 {
    let mut least = f64::MAX;
    for ring in [a, b] {
        for i in 0..ring.len() {
            let (p, q) = (ring[i], ring[(i + 1) % ring.len()]);
            let n = [(p[1] - q[1]) as f64, (q[0] - p[0]) as f64];
            let l = n[0].hypot(n[1]);
            if l == 0.0 {
                continue;
            }
            let shadow = |r: &[Xz]| {
                r.iter().fold((f64::MAX, f64::MIN), |(lo, hi), v| {
                    let d = (n[0] * v[0] as f64 + n[1] * v[1] as f64) / l;
                    (lo.min(d), hi.max(d))
                })
            };
            let ((a0, a1), (b0, b1)) = (shadow(a), shadow(b));
            least = least.min(a1.min(b1) - a0.max(b0));
        }
    }
    least.max(0.0)
}

/// The convex hull of `points` on the plan (monotone chain), counter-clockwise.
fn hull(mut points: Vec<Xz>) -> Vec<Xz> {
    points.sort_unstable();
    points.dedup();
    let cross = |o: Xz, a: Xz, b: Xz| {
        i128::from(a[0] - o[0]) * i128::from(b[1] - o[1])
            - i128::from(a[1] - o[1]) * i128::from(b[0] - o[0])
    };
    let mut h: Vec<Xz> = Vec::new();
    for pass in 0..2 {
        let start = h.len();
        let it: Vec<Xz> = if pass == 0 {
            points.clone()
        } else {
            points.iter().rev().copied().collect()
        };
        for p in it {
            while h.len() >= start + 2 && cross(h[h.len() - 2], h[h.len() - 1], p) <= 0 {
                h.pop();
            }
            h.push(p);
        }
        h.pop();
    }
    h
}

/// The distance from `p` to convex ring `ring` on the plan, µm: 0 inside it.
fn ring_distance(ring: &[Xz], p: Xz) -> f64 {
    if within(ring, p, 0) {
        return 0.0;
    }
    (0..ring.len())
        .map(|i| {
            let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
            let (ab, ap) = (
                [(b[0] - a[0]) as f64, (b[1] - a[1]) as f64],
                [(p[0] - a[0]) as f64, (p[1] - a[1]) as f64],
            );
            let t = ((ab[0] * ap[0] + ab[1] * ap[1]) / (ab[0] * ab[0] + ab[1] * ab[1]).max(1.0))
                .clamp(0.0, 1.0);
            (ap[0] - t * ab[0]).hypot(ap[1] - t * ab[1])
        })
        .fold(f64::MAX, f64::min)
}

/// [`none_through_of`] with the load `load` as it is held, and, when `frame` gives frame A's place in its crew's node
/// and its bounds `[w, h, d]` mm (standing on its origin), two checks more (#6022, the coordinator's ruling):
///
/// - The held outline is treated as the engine treats it under `began_in` (`sim::activity::carry::step_way`): a box
///   the outline already overlaps at its first sample in its carriers' hands may be left, slid along or gone deeper
///   into until it is left; any other box is never overlapped. The held outline is the box of the frame turned in its
///   carry, larger than the frame. A retake's first 12 samples are the take's track from where the frame lay into its
///   carriers' hands (#5067), where the carry begins: on the trestle the outline rises up to about 10 mm into the
///   south leg's box on it before the walk turns it away, while the frame at rest clears the leg by about 38 mm. So
///   the outline is checked from the first sample in their hands (#6164). The `began_in` looseness is raised with the
///   engine's owners separately.
/// - The true frame, the strict proof that nothing passes through: its own box at each sampled pose of its crew's node,
///   the take's track included, never overlaps a box within its heights, nor comes within a body's radius of a carrier
///   within the carrier's height. On the bay it is clear at all 124 samples (104 on the walk and the lowering, 20 from
///   the retake).
fn none_through_load(
    load: &Load,
    frame: Option<(&(Vec3, Quat), [i64; 3])>,
    c: &StandCrew,
    mark: (usize, Vec3, Vec3),
    parts: &[([Xz; 4], [i64; 2])],
    what: &str,
) {
    let r = HUMAN_RADIUS * 1000;
    let rows = c.rows(mark);
    assert!(!rows.is_empty(), "{what}: the carriers' samples");
    for (k, (f, b)) in rows.iter().enumerate() {
        for p in [f, b] {
            for (q, [y0, y1]) in parts {
                let meets = *y1 > p.y + BODY_LOW * 1000 && *y0 < p.y + BODY_HIGH * 1000;
                assert!(
                    !(meets && within(q, [p.x, p.z], r - 1)),
                    "{what}: sample {k}, a carrier at {p:?} is in the part at {q:?}"
                );
            }
        }
    }
    // The load: the crew node's samples.
    let fixed = Fixed::with_heights(
        parts.iter().map(|(q, _)| *q).collect(),
        parts.iter().map(|(_, h)| *h).collect(),
    );
    use replica::effects::{Body, Change};
    let samples: Vec<_> = logged_all(&c.w)[mark.0..]
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter_map(|e| match &e.body {
            Body::Changes(cs) => cs.iter().find_map(|c2| match &c2.change {
                Change::Motion(h) if h.node == c.crew => {
                    Some((h.pose.position, h.pose.orientation))
                }
                _ => None,
            }),
            _ => None,
        })
        .collect();
    assert!(!samples.is_empty(), "{what}: the load's samples");
    let Some((place, [bw, bh, bd])) = frame else {
        for (k, s) in samples.iter().enumerate() {
            let (q, band) = outline_at(load, *s, 0).unwrap();
            let hit = fixed.hit_but(&q, band, &[]);
            assert!(
                hit.is_none(),
                "{what}: load sample {k} at {:?} ({q:?}, {band:?}) meets a part or post at {hit:?}",
                s.0
            );
        }
        return;
    };
    // The held outline: what it began in until it has left it (`began_in`); nothing else. It is read from its first
    // sample at carrying height (on flat ground): before that the load is on a take's track (#5067) into its carriers'
    // hands, where its carry begins (`Carry::began_in` is read at their ends), and only the true frame is checked
    // there. A first sample taken wherever the test's mark fell on that track hung on its timing (#6164).
    let meets = |band: [i64; 2], [lo, hi]: [i64; 2]| lo < band[1] && hi > band[0];
    let first = samples
        .iter()
        .position(|s| s.0.y >= load.carried)
        .unwrap_or_else(|| panic!("{what}: the load in its carriers' hands"));
    let (q0, band0) = outline_at(load, samples[first], 0).unwrap();
    let mut began: Vec<(usize, f64)> = parts
        .iter()
        .enumerate()
        .filter(|(_, (q, h))| meets(band0, *h) && depth(&q0, q) > 0.0)
        .map(|(n, (q, _))| (n, depth(&q0, q)))
        .collect();
    println!("{what}: the held outline begins in {began:?} (part, µm) at sample {first}");
    for (k, s) in samples.iter().enumerate().skip(first) {
        let (q, band) = outline_at(load, *s, 0).unwrap();
        for (n, (f, h)) in parts.iter().enumerate() {
            let d = if meets(band, *h) { depth(&q, f) } else { 0.0 };
            match began.iter_mut().find(|(m, _)| *m == n) {
                Some((_, was)) => {
                    if d != *was {
                        println!(
                            "{what}: load sample {k}: {was:.0} then {d:.0} µm into {f:?}, began in"
                        );
                    }
                    *was = d;
                }
                None => assert!(
                    d == 0.0,
                    "{what}: load sample {k} at {:?} ({q:?}, {band:?}) meets the box at {f:?}",
                    s.0
                ),
            }
        }
        began.retain(|(_, d)| *d > 0.0);
    }
    // The true frame, with the carriers as they stood at each sample.
    use replica::effects::Body as B;
    let (mut fb, mut bb) = (mark.1, mark.2);
    let mut seen = 0;
    for p in &logged_all(&c.w)[mark.0..] {
        if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
            for (id, pose, _) in r.iter().filter_map(worldd::bodies::read_row) {
                if id == c.fb {
                    fb = pose.position;
                } else if id == c.bb {
                    bb = pose.position;
                }
            }
        }
        for e in &p.effects {
            let B::Changes(cs) = &e.body else { continue };
            let Some((at, turn)) = cs.iter().find_map(|c2| match &c2.change {
                Change::Motion(h) if h.node == c.crew => {
                    Some((h.pose.position, h.pose.orientation))
                }
                _ => None,
            }) else {
                continue;
            };
            seen += 1;
            let on = |v: Vec3| {
                let r = place.1.rotate(v).unwrap();
                let l = Vec3::new(place.0.x + r.x, place.0.y + r.y, place.0.z + r.z);
                let w = turn.rotate(l).unwrap();
                Vec3::new(at.x + w.x, at.y + w.y, at.z + w.z)
            };
            let (hx, hz) = (bw * 500, bd * 500);
            let corners: Vec<Vec3> = [-hx, hx]
                .into_iter()
                .flat_map(|u| [0, bh * 1000].map(|v| (u, v)))
                .flat_map(|(u, v)| [-hz, hz].map(|s| on(Vec3::new(u, v, s))))
                .collect();
            let ring = hull(corners.iter().map(|v| [v.x, v.z]).collect());
            let band = [
                corners.iter().map(|v| v.y).min().unwrap(),
                corners.iter().map(|v| v.y).max().unwrap(),
            ];
            for (f, h) in parts {
                assert!(
                    !(meets(band, *h) && depth(&ring, f) > 0.0),
                    "{what}: frame A at {at:?} ({ring:?}, {band:?}) is in the box at {f:?}"
                );
            }
            for b in [fb, bb] {
                let body = [b.y + BODY_LOW * 1000, b.y + BODY_HIGH * 1000];
                assert!(
                    !(meets(band, body)
                        && ring_distance(&ring, [b.x, b.z]) < (HUMAN_RADIUS * 1000) as f64),
                    "{what}: frame A at {at:?} ({ring:?}) is in the carrier at {b:?}"
                );
            }
        }
    }
    assert!(seen > 0, "{what}: the true frame's samples");
    println!("{what}: the true frame is clear at all {seen} samples");
}

/// Contacts through the release (Codex's acceptance 3 on #5733): at every sample of its crew's node from `mark` to the
/// release, each carrier is within the carry's touch reach ([`GRIP_REACH`], 0.7 m) of frame A's own outline on the
/// plan, and the frame's heights meet the band between the carrier's feet and its standing reach. (A frame carried
/// standing has both its grips, `grip_low` and `grip_high`, at its middle on the plan, a metre from either end carrier,
/// so the reach is measured to the frame.) That reach check is a sanity check, worked out from the crew's samples.
///
/// The proof is frame A's own records. Its release is its own transfer record: it leaves the crew's node for the
/// ground. That record comes after the crew's last lowering sample (the last sample lower than the one before it). The
/// pose it records puts its lowest face on the ground, within 1 mm, with the ground as its support. At rest (`rest`,
/// its corners) it lies where that record put it, within 1 mm. A frame let go in the air, dropping while the crew
/// still lowers, fails here.
fn held_through_release(
    c: &StandCrew,
    mark: (usize, Vec3, Vec3),
    place: &(Vec3, Quat),
    rest: &[Vec3],
    what: &str,
) {
    use replica::effects::{Body, Change, TransferRec};
    use sim::activity::carry::GRIP_REACH;
    let mut held: Vec<(Vec<Vec3>, [Vec3; 2])> = Vec::new();
    let (mut fb, mut bb) = (mark.1, mark.2);
    // The crew node's heights, sample by sample; frame A's own leave (its pose, and how many crew samples came first).
    let mut heights: Vec<i64> = Vec::new();
    let mut release: Option<(replica::pose::Pose, usize)> = None;
    for p in &logged_all(&c.w)[mark.0..] {
        if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
            for (id, pose, _) in r.iter().filter_map(worldd::bodies::read_row) {
                if id == c.fb {
                    fb = pose.position;
                } else if id == c.bb {
                    bb = pose.position;
                }
            }
        }
        for e in &p.effects {
            if let Body::Transfer(TransferRec::Leave { node, pose, .. }) = &e.body
                && *node == c.fa
                && release.is_none()
            {
                release = Some((*pose, heights.len()));
            }
            let Body::Changes(cs) = &e.body else { continue };
            let Some((at, turn)) = cs.iter().find_map(|c2| match &c2.change {
                Change::Motion(h) if h.node == c.crew => {
                    Some((h.pose.position, h.pose.orientation))
                }
                _ => None,
            }) else {
                continue;
            };
            let on = |v: Vec3| {
                let r = place.1.rotate(v).unwrap();
                let l = Vec3::new(place.0.x + r.x, place.0.y + r.y, place.0.z + r.z);
                let w = turn.rotate(l).unwrap();
                Vec3::new(at.x + w.x, at.y + w.y, at.z + w.z)
            };
            let [w, h, d] = [1_219_000 / 2, 2_438_000, 76_000 / 2];
            let mut corners: Vec<Vec3> = [-w, w]
                .into_iter()
                .flat_map(|u| [0, h].map(|v| (u, v)))
                .flat_map(|(u, v)| [-d, d].map(|s| on(Vec3::new(u, v, s))))
                .collect();
            corners.sort_by_key(|p| p.y);
            held.push((corners, [bb, fb]));
            heights.push(at.y);
        }
    }
    // Frame A's own release record: after the crew's last lowering sample, on the ground.
    let (pose, before) = release.unwrap_or_else(|| panic!("{what}: frame A's own release record"));
    let lowered = (1..heights.len())
        .filter(|&k| heights[k] < heights[k - 1])
        .max();
    println!(
        "{what}: frame A leaves its crew after {before} of {} crew samples; the last lowering sample is {lowered:?}",
        heights.len()
    );
    assert!(
        lowered.is_some_and(|k| k < before),
        "{what}: released after the crew's last lowering sample: {lowered:?}, released after {before}"
    );
    assert_eq!(pose.frame.node, c.g, "{what}: released onto the ground");
    assert!(
        matches!(pose.support, Support::Surface { surface, height: 0 } if surface == c.g),
        "{what}: its recorded support is the ground: {:?}",
        pose.support
    );
    let own: Vec<Vec3> = {
        let [w, h, d] = [1_219_000 / 2, 2_438_000, 76_000 / 2];
        let mut v: Vec<Vec3> = [-w, w]
            .into_iter()
            .flat_map(|u| [0, h].map(|y| (u, y)))
            .flat_map(|(u, y)| {
                [-d, d].map(|s| {
                    let r = pose.orientation.rotate(Vec3::new(u, y, s)).unwrap();
                    Vec3::new(
                        pose.position.x + r.x,
                        pose.position.y + r.y,
                        pose.position.z + r.z,
                    )
                })
            })
            .collect();
        v.sort_by_key(|p| p.y);
        v
    };
    println!(
        "{what}: frame A's recorded release pose: lowest face {} µm up",
        own[0].y
    );
    assert!(
        own[0].y.abs() <= 1_000,
        "{what}: released on the ground: its recorded lowest face is {} µm up",
        own[0].y
    );
    for a in &own {
        assert!(
            rest.iter().any(|b| (a.x - b.x).abs() <= 1_000
                && (a.y - b.y).abs() <= 1_000
                && (a.z - b.z).abs() <= 1_000),
            "{what}: at rest where its release record put it: {own:?} then {rest:?}"
        );
    }
    // The sanity check: within reach at every crew sample to the release.
    held.truncate(before);
    assert!(!held.is_empty(), "{what}: frame A's held samples");
    for (k, (corners, bodies)) in held.iter().enumerate() {
        let ring = hull(corners.iter().map(|v| [v.x, v.z]).collect());
        let band = [corners[0].y, corners[7].y];
        for body in bodies {
            let reach = [body.y, body.y + sim::slots::STANDARD_REACH];
            assert!(
                ring_distance(&ring, [body.x, body.z]) <= GRIP_REACH as f64
                    && band[0] < reach[1]
                    && band[1] > reach[0],
                "{what}: held sample {k}: frame A ({ring:?}, {band:?}) is out of reach of its carrier at {body:?}"
            );
        }
    }
    let (last, _) = held.last().unwrap();
    assert!(
        last[0].y.abs() <= 1_000,
        "{what}: held to the ground: its lowest face at the last held sample is {} µm up",
        last[0].y
    );
    for a in last {
        assert!(
            rest.iter().any(|b| (a.x - b.x).abs() <= 1_000
                && (a.y - b.y).abs() <= 1_000
                && (a.z - b.z).abs() <= 1_000),
            "{what}: at rest where it was last held: {last:?} then {rest:?}"
        );
    }
    println!(
        "{what}: frame A held within reach at all {} samples to the release, let go on the ground",
        held.len()
    );
}

/// The boxes `rows` (`[cx, cz, hx, hz, h]` mm, standing on its origin) of thing `node`, on the ground's plan and their
/// heights (µm), as the served copy places it: a frame's posts, a trestle's legs.
fn boxes_of(w: &Seeded, node: Id, rows: &[[i64; 5]]) -> Vec<([Xz; 4], [i64; 2])> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(node).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    rows.iter()
        .map(|[cx, cz, hx, hz, h]| {
            let q = |u: i64, v: i64| {
                let p = x
                    .point(Vec3::new((cx + u) * 1000, 0, (cz + v) * 1000))
                    .unwrap();
                [p.x, p.z]
            };
            (
                [q(-hx, -hz), q(*hx, -hz), q(*hx, *hz), q(-hx, *hz)],
                [x.pos.y, x.pos.y + h * 1000],
            )
        })
        .collect()
}

/// Crew walk east from where frame A was taken toward `far`, across an assembly. #5571's evidence (#5386's page look,
/// run 3): a part seated live had no box in the walkers' ground, so the crew's line ran straight at it, and the walk was
/// held up `souls:crew-held-up` with the front stopped west of it. Since #6022 a part placed live keeps its bounds box,
/// so the true walk map sends the crew round the part's end, and the load's swing there meets the tall box beside it (a
/// frame's post, a trestle's leg): refused `souls:carry-blocked`, naming what it met, the load set down where it
/// stopped, with a next to take it again and carry it on. Through the approach and the lowering no carrier or load
/// sample meets `parts` (the seated parts and the tall boxes); frame A, the same thing, comes to rest lying on the
/// ground, clear of `parts` and of every body; the back's Soul takes it again for the crew, and the crew carries it to
/// the first point named, clear the same way.
fn set_down_before(c: &mut StandCrew, far: i64, parts: &[([Xz; 4], [i64; 2])], what: &str) {
    let fa = c.fa;
    let frame = |w: &Seeded| {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let n = t.node(t.handle(fa).unwrap()).unwrap();
        (n.parent(), n.kind().clone())
    };
    let (_, kind) = frame(&c.w);
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    // Out of the stand's line first, a metre square to the frame on its outer side (#5441).
    let (end, _) = c.led(v3(f0.x, 0, f0.z - M), span);
    assert_eq!(end.kind, 1, "{what}: a metre out of the stand: {end:?}");
    let f1 = body_at(&c.w, c.fb);
    let (held, place) = held_load("rack_upright.json", c);
    let sets = c.set_downs().len();
    let (end, mark) = c.led(v3(far, 0, f1.z), span);
    println!("{what}: the crew walk across: {end:?}");
    assert_eq!(
        (end.kind, end.reason.as_str()),
        (2, "souls:carry-blocked"),
        "{what}: set down before what it would meet: {end:?}"
    );
    let take = format!(
        "; next: part take {} {}, then carry to {} ",
        show(c.crew),
        show(c.fa),
        show(c.crew)
    );
    assert!(
        end.detail.starts_with("the load met ")
            && end.detail.contains("; set down at ")
            && end.detail.contains(&take),
        "{what}: names what it met, where it was set down and a next: {}",
        end.detail
    );
    none_through_load(
        &held,
        Some((&place, FRAME_MM)),
        c,
        mark,
        parts,
        &format!("{what}, the walk and the set-down"),
    );
    assert_eq!(c.set_downs().len(), sets + 1, "{what}: one set-down said");

    // At rest: frame A itself, a face level on the ground (set down the way it was held), clear of the parts and the
    // bodies.
    still(&c.w, c.w.souls[0]);
    // Its box's corners on the ground: its place in its parent (the crew's node while it is lowered, a slot with no
    // point; the ground once it lies), then its parent on the ground.
    let corners_now = || {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let n = t.node(t.handle(c.fa).unwrap()).unwrap();
        let up = t.handle(n.parent().unwrap()).unwrap();
        let x = xform_to(t, up, t.handle(c.g).unwrap()).unwrap();
        let p = n.place().unwrap();
        let on = |v: Vec3| {
            let r = p.orientation.rotate(v).unwrap();
            x.point(Vec3::new(
                p.position.x + r.x,
                p.position.y + r.y,
                p.position.z + r.z,
            ))
            .unwrap()
        };
        let [w, h, d] = [1_219_000 / 2, 2_438_000, 76_000 / 2];
        let mut corners: Vec<Vec3> = [-w, w]
            .into_iter()
            .flat_map(|u| [0, h].map(|v| (u, v)))
            .flat_map(|(u, v)| [-d, d].map(|s| on(Vec3::new(u, v, s))))
            .collect();
        corners.sort_by_key(|p| p.y);
        corners
    };
    // Its lowering ends a tick or two after the refusal: read it once it has stopped (two reads alike).
    let t0 = Instant::now();
    let mut corners = corners_now();
    loop {
        pass(&c.w, Duration::from_millis(300));
        let again = corners_now();
        if again == corners || t0.elapsed() > Duration::from_secs(10) {
            break;
        }
        corners = again;
    }
    let (y0, y1) = (corners[0].y, corners[7].y);
    held_through_release(c, mark, &place, &corners, what);
    // Lowered, it is released from its crew onto the ground: the same frame.
    let (parent, now) = frame(&c.w);
    assert_eq!(parent, Some(c.g), "{what}: frame A rests on the ground");
    assert_eq!(now, kind, "{what}: the same frame");
    // Its lowest face: four corners level on the ground, its footprint on the plan (a ring about its middle).
    let mut face: Vec<Vec3> = corners[..4].to_vec();
    assert!(
        y0.abs() <= 1_000 && face[3].y - y0 <= 1_000,
        "{what}: a face level on the ground: {corners:?}"
    );
    let m = face
        .iter()
        .fold([0, 0], |a, p| [a[0] + p.x / 4, a[1] + p.z / 4]);
    face.sort_by(|a, b| {
        let t = |p: &Vec3| ((p.z - m[1]) as f64).atan2((p.x - m[0]) as f64);
        t(a).total_cmp(&t(b))
    });
    let lies = [face[0], face[1], face[2], face[3]].map(|p| [p.x, p.z]);
    println!("{what}: frame A at rest over {lies:?}, {y0}..{y1} µm");
    let fixed = Fixed::with_heights(
        parts.iter().map(|(q, _)| *q).collect(),
        parts.iter().map(|(_, h)| *h).collect(),
    );
    assert!(
        fixed.hit_but(&lies, [y0, y1], &[]).is_none(),
        "{what}: frame A at rest meets no part or post"
    );
    for s in [&c.fb, &c.bb] {
        let p = body_at(&c.w, *s);
        assert!(
            !within(&lies, [p.x, p.z], HUMAN_RADIUS * 1000 - 1),
            "{what}: frame A at rest is clear of {} at {p:?}",
            show(*s)
        );
    }

    // The back's Soul takes it again for the crew; the crew carries it to the first point named. The take's track
    // lifts frame A straight up from where it lay into its carriers' hands, a sample a tick (#5067, #6152), so the
    // walk is sent 5 s after the take is answered, as an agent at the edge answers: before #6152 it rose toward the
    // south leg and the world cut it off `souls:carry-blocked` unless the walk came within about 450 ms.
    let to = next_points(&end.detail, c.crew)[0];
    let (f, b) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let from = logged_all(&c.w).len();
    let got = c.hands[1].act("part:take", c.crew, BTreeMap::from([(1, c.fa.to_value())]));
    assert_eq!(got.kind, 1, "{what}: taken again: {got:?}");
    pass(&c.w, Duration::from_secs(5));
    let back = v3(to.x - (f.x - b.x), 0, to.z - (f.z - b.z));
    c.hands[0].send("eden:walk", c.g, heading_walk(to, back));
    let end = socket_end(&mut c.hands[0].s);
    println!("{what}: taken again: {got:?}");
    println!("{what}: the next, carry to {to:?}: {end:?}");
    assert_eq!(end.kind, 1, "{what}: the next point is carried to: {end:?}");
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(c.crew),
        "{what}: frame A held again, and still held"
    );
    let (held, place) = held_load("rack_upright.json", c);
    none_through_load(
        &held,
        Some((&place, FRAME_MM)),
        c,
        (from, f, b),
        parts,
        &format!("{what}, the next"),
    );
}

/// A rack bay 6 m east of the stand, its two frames and four beams seated (the low ones 254 mm up, the high ones
/// 863 mm: lower than a step where they lie, so no walk outline of their own). Before #6022 the crew's walk east across
/// it was held up before the front walked into the near beams. Placed live, the beams now keep their bounds boxes, so
/// the walk goes round their south end and frame A's swing meets a post there: set down clear of every post and beam,
/// taken again and carried to the point named ([`set_down_before`]).
#[test]
fn a_crew_walk_across_a_bay_goes_round_its_beams_and_sets_down_before_a_post() {
    let mut beams: Vec<Id> = Vec::new();
    let mut frames: Vec<Id> = Vec::new();
    let mut c = stand_crew_by("c5571r", 2, Some((54, -25)), &|_| {}, &mut |edit, y| {
        // One batch, frames first: a frame alone stands held by nobody.
        let bay = y.bay.unwrap();
        let ops = [
            ("mars:rack_upright", "upright_a"),
            ("mars:rack_upright", "upright_b"),
            ("mars:rack_beam", "beam_low_l"),
            ("mars:rack_beam", "beam_low_r"),
            ("mars:rack_beam", "beam_high_l"),
            ("mars:rack_beam", "beam_high_r"),
        ]
        .iter()
        .enumerate()
        .map(|(k, (kind, s))| place(k as u64 + 1, y.w, y.rules, kind, Ok((bay, y.slots[*s]))))
        .collect();
        let names = edit(ops);
        beams.extend((3..=6).map(|k| names[&k]));
        frames.extend((1..=2).map(|k| names[&k]));
        None
    });
    let bay = c.bay.unwrap();
    let mut parts: Vec<_> = beams
        .iter()
        .map(|b| part_box(&c.w, *b, [51, 102, 2743]))
        .collect();
    for (b, p) in beams.iter().zip(&parts) {
        println!("seated {}: {p:?}", show(*b));
        assert_eq!(
            where_is(&c.w, *b).0,
            Some(bay),
            "{} seated in the bay",
            show(*b)
        );
    }
    // Each frame's two posts (`rack_upright.json`'s solids), seated in the bay with its beams.
    for f in &frames {
        assert_eq!(where_is(&c.w, *f).0, Some(bay), "{} seated", show(*f));
        parts.extend(boxes_of(
            &c.w,
            *f,
            &[[-572, 0, 38, 38, 2438], [572, 0, 38, 38, 2438]],
        ));
    }
    set_down_before(&mut c, 57 * M, &parts, "the bay");
}

/// The standing rule on an assembly that is not a rack: a trestle (two legs 2.5 m apart) 6 m east of the stand, a rail
/// seated in it 0.7 m up (60 mm square: no walk outline of its own). Before #6022 the crew's walk east across it was
/// held up before the front walked into the rail. Placed live, the rail now keeps its bounds box, so the walk goes round
/// its south end and frame A's swing meets the south leg: set down clear of the legs and the rail, taken again and
/// carried to the point named ([`set_down_before`]).
#[test]
fn a_crew_walk_across_a_trestle_goes_round_its_rail_and_sets_down_before_a_leg() {
    let mut made: Vec<Id> = Vec::new();
    let entries = |d: &Path| {
        std::fs::write(d.join("yard_trestle.json"), TRESTLE).unwrap();
        std::fs::write(d.join("yard_rail.json"), RAIL).unwrap();
    };
    let mut c = stand_crew_by("c5571t", 2, None, &entries, &mut |edit, y| {
        let trestle = edit(vec![place(
            1,
            y.w,
            y.rules,
            "yard:trestle",
            Err((54 * M, -25 * M)),
        )])[&1];
        let (copy, _) = served_copy(y.w);
        let t = copy.tree();
        let slot =
            slot_points(t, t.handle(trestle).unwrap(), t.handle(y.w.ground).unwrap()).unwrap()[0].0;
        made.push(trestle);
        made.push(
            edit(vec![place(
                1,
                y.w,
                y.rules,
                "yard:rail",
                Ok((trestle, slot)),
            )])[&1],
        );
        None
    });
    let (trestle, rail) = (made[0], made[1]);
    assert_eq!(
        where_is(&c.w, rail).0,
        Some(trestle),
        "the rail seated in the trestle"
    );
    let mut parts = vec![part_box(&c.w, rail, [60, 60, 2400])];
    println!("seated {}: {:?}", show(rail), parts[0]);
    // The trestle's two legs (`TRESTLE`'s solids).
    parts.extend(boxes_of(
        &c.w,
        trestle,
        &[[0, -1250, 60, 60, 900], [0, 1250, 60, 60, 900]],
    ));
    set_down_before(&mut c, 57 * M, &parts, "the trestle");
}

/// The crew's walk led by its front to `to`, the load's heading there `h` (from its back to its front, any length), as
/// the client's `carry to <crew> <bay> <slot>` sends it: its end and its mark ([`StandCrew::rows`]).
fn led_heading(c: &mut StandCrew, to: Vec3, h: [i64; 2]) -> (Got, (usize, Vec3, Vec3)) {
    let mark = (
        logged_all(&c.w).len(),
        body_at(&c.w, c.fb),
        body_at(&c.w, c.bb),
    );
    c.hands[0].send(
        "eden:walk",
        c.g,
        heading_walk(to, v3(to.x - h[0], 0, to.z - h[1])),
    );
    (socket_end(&mut c.hands[0].s), mark)
}

/// The coordinator's case from the strangers' runs (#5576): a beam carried into a bay whose frames stand, its other
/// three beams seated (a creator's batch: frames with one beam alone would hang). The beam lies north of the bay, along it, a little west of its east posts' line;
/// its crew is walked to `beam_high_r`'s mouth (450 mm east of the slot's line, the beam along it), as the client sends
/// it, so its straight way passes the bay's north-east post. Whatever the world refuses on the way (held up, or the load
/// set down `souls:carry-blocked` before the post), the crew takes the first point it names (taking the beam again
/// when it was set down), then walks to the mouth again: the point leaves the way on clear, so the second walk gets
/// there (before, the points were clear only for the step aside, and the walk on met the same post: 14 times in a
/// run). At the mouth the beam is put in and seated; no body or load sample went through a post or the seated beam.
#[test]
fn a_second_beam_carried_into_a_bay_whose_frames_stand_gets_to_its_mouth() {
    const REACH: i64 = 1_097_000 + 350_000;
    let mut seated: Vec<Id> = Vec::new();
    let mut c = stand_crew_by("c5571b", 2, Some((54, -25)), &|_| {}, &mut |edit, y| {
        let bay = y.bay.unwrap();
        let ops = [
            ("mars:rack_upright", "upright_a"),
            ("mars:rack_upright", "upright_b"),
            ("mars:rack_beam", "beam_low_l"),
            ("mars:rack_beam", "beam_low_r"),
            ("mars:rack_beam", "beam_high_l"),
        ]
        .iter()
        .enumerate()
        .map(|(k, (kind, s))| place(k as u64 + 1, y.w, y.rules, kind, Ok((bay, y.slots[*s]))))
        .collect();
        let names = edit(ops);
        seated.extend((1..=5).map(|k| names[&k]));
        // The loose beam, along z, north of the bay.
        let (x, z) = (53_600_000, -19_500_000);
        let beam = edit(vec![place(1, y.w, y.rules, "mars:rack_beam", Err((x, z)))])[&1];
        Some((beam, v3(x, 0, z - REACH), v3(x, 0, z + REACH)))
    });
    let (bay, beam) = (c.bay.unwrap(), c.fa);
    let slot = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        slot_points(t, t.handle(bay).unwrap(), t.handle(c.g).unwrap())
            .unwrap()
            .into_iter()
            .find(|(n, _)| *n == c.slots["beam_high_r"])
            .unwrap()
            .1
    };
    // The parts in the way: the frames' posts (their solids) and the seated beam.
    let mut parts: Vec<([Xz; 4], [i64; 2])> = Vec::new();
    for f in &seated[..2] {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let x = xform_to(t, t.handle(*f).unwrap(), t.handle(c.g).unwrap()).unwrap();
        for px in [-572_000, 572_000] {
            let q = |u: i64, v: i64| {
                let p = x.point(Vec3::new(px + u, 0, v)).unwrap();
                [p.x, p.z]
            };
            parts.push((
                [
                    q(-38_000, -38_000),
                    q(38_000, -38_000),
                    q(38_000, 38_000),
                    q(-38_000, 38_000),
                ],
                [x.pos.y, x.pos.y + 2_438_000],
            ));
        }
    }
    for b in &seated[2..] {
        parts.push(part_box(&c.w, *b, [51, 102, 2743]));
    }
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    // The mouth: on the slot's axis 450 mm east of its line, the beam along z, its front south.
    let goal = v3(slot.x + 450_000, 0, slot.z - span / 2);
    let heading = [0, -span];
    let mut refused: Vec<String> = Vec::new();
    loop {
        let (end, mark) = led_heading(&mut c, goal, heading);
        println!("to the mouth: {end:?}");
        none_through_of("rack_beam.json", &c, mark, &parts, "to the mouth");
        if end.kind == 1 {
            break;
        }
        assert!(
            refused.len() < 2,
            "refused again after following the world's point: {refused:?}, then {end:?}"
        );
        refused.push(format!("{}: {}", end.reason, end.detail));
        let to = next_points(&end.detail, c.crew)[0];
        match end.reason.as_str() {
            "souls:crew-held-up" => {}
            "souls:carry-blocked" => {
                still(&c.w, c.w.souls[0]);
                let crew = c.crew;
                let got = c.hands[0].act("part:take", crew, BTreeMap::from([(1, beam.to_value())]));
                println!("taken again: {got:?}");
                assert_eq!(got.kind, 1, "taken again: {got:?}");
            }
            other => panic!("refused {other}: {end:?}"),
        }
        let (f, b) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
        let (end, mark) = led_heading(&mut c, to, [f.x - b.x, f.z - b.z]);
        println!("the point named, {to:?}: {end:?}");
        assert_eq!(end.kind, 1, "the point named is carried to: {end:?}");
        none_through_of("rack_beam.json", &c, mark, &parts, "the point named");
    }
    println!("refused on the way: {refused:?}");
    let crew = c.crew;
    let got = c.hands[0].act(
        "part:put",
        crew,
        BTreeMap::from([
            (1, bay.to_value()),
            (2, Value::Uint(c.slots["beam_high_r"])),
        ]),
    );
    println!("put: {got:?}");
    assert_eq!(got.kind, 1, "seated: {got:?}");
    assert_eq!(
        where_is(&c.w, beam).0,
        Some(bay),
        "the second beam in the bay"
    );
}

/// The closest horizontal gap along one recorded mover segment, with the third body still.
fn worker_gap(a: Vec3, b: Vec3, worker: Vec3) -> i64 {
    let (x, z) = ((a.x - worker.x) as f64, (a.z - worker.z) as f64);
    let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
    let span = dx * dx + dz * dz;
    let u = if span == 0.0 {
        0.0
    } else {
        (-(x * dx + z * dz) / span).clamp(0.0, 1.0)
    };
    (x + u * dx).hypot(z + u * dz).floor() as i64
}

/// Three standard bodies on the flat yard. The two carriers are already holding the beam when the
/// third body takes its place. The stand is not used as a source, and there is no build parent.
fn loaded_pair_beside_worker(tag: &str, offset: Option<i64>) {
    const REACH: i64 = 1_447_000;
    const WIDTH: i64 = 2 * HUMAN_RADIUS * 1000;
    let mut c = stand_crew_by(tag, 3, None, &|_| {}, &mut |edit, y| {
        let (x, z) = (53_600_000, -19_500_000);
        let beam = edit(vec![place(1, y.w, y.rules, "mars:rack_beam", Err((x, z)))])[&1];
        Some((beam, v3(x, 0, z - REACH), v3(x, 0, z + REACH)))
    });
    let crew = c.crew;
    let worker_soul = c.w.souls[2];
    // The group will move east with the original north/south heading. The worker stands only 0.40 m
    // out from the follower's line, 1.10 m in the control, or across the load alone.
    let (f, b) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let goal = v3(f.x + 4 * M, 0, f.z);
    // Reach the test lane from outside the stationary pair. The
    // direct approach from spawn would cut across the parked load.
    for x in [b.x - 2 * M, b.x + 2 * M] {
        c.hands[2].walk_to(c.g, v3(x, 0, b.z + 1_100_000));
        let stage = socket_end(&mut c.hands[2].s);
        assert_eq!(stage.kind, 1, "walk round the crew at {x}: {stage:?}");
    }
    let wanted = v3(
        b.x + 2 * M,
        0,
        offset.map_or((f.z + b.z) / 2, |dz| b.z + dz),
    );
    c.hands[2].walk_to(c.g, wanted);
    let arrived = socket_end(&mut c.hands[2].s);
    assert_eq!(
        arrived.kind, 1,
        "the unrelated worker reaches its place: {arrived:?}"
    );
    let worker = body_of(&c.w, worker_soul);
    let at = bodies_settled(&c.w, &[c.fb, c.bb, worker], "before carrier clearance");
    let (f, b, worker_at) = (at[0], at[1], at[2]);
    assert!(worker_gap(worker_at, worker_at, wanted) <= 50_000);
    assert!(worker_gap(f, f, worker_at) >= WIDTH && worker_gap(b, b, worker_at) >= WIDTH);
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(crew),
        "the beam is held at the start"
    );
    let (load, _) = held_load("rack_beam.json", &c);
    let (end, mark) = led_heading(&mut c, goal, [f.x - b.x, f.z - b.z]);
    let reached = bodies_settled(&c.w, &[c.fb, c.bb, worker], "after carrier clearance");
    assert_eq!(
        reached[2], worker_at,
        "a stationary worker never gets moved"
    );
    let mut feet = vec![(f, b)];
    feet.extend(c.rows(mark));
    let min = feet.windows(2).fold([i64::MAX; 2], |[min_f, min_b], w| {
        [
            min_f.min(worker_gap(w[0].0, w[1].0, worker_at)),
            min_b.min(worker_gap(w[0].1, w[1].1, worker_at)),
        ]
    });

    use replica::effects::{Body, Change};
    let parts = logged_all(&c.w);
    let mut poses = Vec::new();
    for p in &parts[mark.0..] {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            assert!(
                rows.iter()
                    .filter_map(worldd::bodies::read_row)
                    .all(|(id, pose, _)| id != worker || pose.position == worker_at),
                "the stationary worker kept the same feet for every recorded sample"
            );
        }
        for e in &p.effects {
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Motion(h) = &c.change
                        && h.node == crew
                    {
                        poses.push((h.pose.position, h.pose.orientation));
                    }
                }
            }
        }
    }
    let hit = poses.iter().any(|p| {
        let (q, band) = outline_at(&load, *p, 0).unwrap();
        band[1] > worker_at.y + BODY_LOW * 1000
            && band[0] < worker_at.y + BODY_HIGH * 1000
            && within(&q, [worker_at.x, worker_at.z], HUMAN_RADIUS * 1000 - 1)
    });
    println!(
        "PAIR {tag} end={end:?} front/back minimum µm={min:?} carrier samples={} load samples={} load hit={hit} progress µm=({}, {}) positions start=({f:?}, {b:?}) end={reached:?}",
        feet.len(),
        poses.len(),
        reached[0].x - f.x,
        reached[1].x - b.x
    );
    assert!(
        feet.len() > 10 && !poses.is_empty(),
        "the test observed active loaded motion"
    );
    assert!(
        reached[0].x - f.x > M && reached[1].x - b.x > M,
        "both carriers moved toward the crossing"
    );
    assert!(
        !hit,
        "the beam's recorded outline keeps clear of the worker"
    );
    assert!(
        min.into_iter().all(|gap| gap >= WIDTH),
        "swept carrier gap {min:?} µm falls below {WIDTH}"
    );
    assert_eq!(where_is(&c.w, c.fa).0, Some(crew), "retains the load");
    if offset.is_some() {
        assert_eq!(end.kind, 1, "a clear or avoidable walk completes: {end:?}");
        assert!(worker_gap(reached[0], reached[0], goal) < 100_000);
    } else {
        assert_eq!(
            end.kind, 2,
            "the load itself cannot pass through the worker: {end:?}"
        );
        assert!(reached[0].x < worker_at.x && reached[1].x < worker_at.x);
    }
}

#[test]
fn a_laterally_carried_beam_clears_an_unrelated_worker() {
    loaded_pair_beside_worker("fitworker-clear", Some(1_100_000));
    loaded_pair_beside_worker("fitworker-near", Some(400_000));
    loaded_pair_beside_worker("fitworker-load", None);
}

/// Seat only the final sheet by an explicit put. Every support is in place in the creator's setup, and
/// the carriers take the loose sheet at the mouth. No joined scheduling can move the third worker.
fn fit_sheet_past_worker(close: bool) {
    const WIDTH: i64 = 2 * HUMAN_RADIUS * 1000;
    const X: i64 = 67_669_000;
    const Z: i64 = -23_393_000;
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/construction/deck_single.json");
    let plan = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let slots = plan.get("slots").unwrap().obj().unwrap();
    let mut site = None;
    let mut c = stand_crew_by(
        if close {
            "fit-sheet-near"
        } else {
            "fit-sheet-clear"
        },
        3,
        None,
        &|_| {},
        &mut |edit, y| {
            let bay = edit(vec![place(
                1,
                y.w,
                y.rules,
                "mars:deck_single",
                Err((65 * M, -24 * M)),
            )])[&1];
            site = Some(bay);
            let supports = slots
                .iter()
                .take(11)
                .enumerate()
                .map(|(i, (_, row))| {
                    let kind = row.get("kinds").unwrap().arr().unwrap()[0].str().unwrap();
                    place(i as u64 + 1, y.w, y.rules, kind, Ok((bay, i as u64 + 1)))
                })
                .collect();
            edit(supports);
            let sheet = edit(vec![place(
                1,
                y.w,
                y.rules,
                "mars:plywood_sheet",
                Err((X, Z)),
            )])[&1];
            Some((sheet, v3(X + 1_264_000, 0, Z), v3(X - 1_264_000, 0, Z)))
        },
    );
    let bay = site.unwrap();
    let slot = slots
        .iter()
        .position(|(name, _)| name == "sheet_1_2")
        .unwrap() as u64
        + 1;
    let worker = if close {
        v3(65_980_000, 0, -22_993_000)
    } else {
        v3(66 * M, 0, -21 * M)
    };
    c.hands[2].walk_to(c.g, worker);
    assert_eq!(socket_end(&mut c.hands[2].s).kind, 1);
    let worker_body = body_of(&c.w, c.w.souls[2]);
    let ids = [c.fb, c.bb, worker_body];
    let start = bodies_settled(&c.w, &ids, "before the explicit fit");
    let (f, b, worker) = (start[0], start[1], start[2]);
    assert!(
        worker_gap(f, f, worker) >= WIDTH && worker_gap(b, b, worker) >= WIDTH,
        "a fit must begin with clear carrier feet: {start:?}"
    );
    assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew));
    let (load, _) = held_load("plywood_sheet.json", &c);
    let initial = where_is(&c.w, c.crew).2;
    let mark = logged_all(&c.w).len();
    let got = c.hands[0].act(
        "part:put",
        c.crew,
        BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slot))]),
    );
    let after = bodies_settled(&c.w, &ids, "after the explicit fit");
    assert_eq!(after[2], worker, "the third worker remains stationary");
    let mut feet = vec![(f, b)];
    feet.extend(c.rows((mark, f, b)));
    let mut min = [worker_gap(f, f, worker), worker_gap(b, b, worker)];
    for w in feet.windows(2) {
        min[0] = min[0].min(worker_gap(w[0].0, w[1].0, worker));
        min[1] = min[1].min(worker_gap(w[0].1, w[1].1, worker));
    }
    use replica::effects::{Body, Change};
    let parts = logged_all(&c.w);
    for worker in [c.fb, c.bb] {
        let pose = parts
            .iter()
            .rev()
            .find_map(|p| {
                let Value::Array(rows) = p.rest.get(&answers::BODIES)? else {
                    return None;
                };
                rows.iter()
                    .rev()
                    .filter_map(worldd::bodies::read_row)
                    .find_map(|(id, pose, _)| (id == worker).then_some(pose))
            })
            .expect("worker pose after the fit");
        assert!(
            matches!(pose.support,Support::Surface{surface,height:0} if surface==c.g),
            "{pose:?}"
        );
    }
    let mut phases = Vec::new();
    let mut load_samples = 0;
    let mut hit = false;
    for p in &parts[mark..] {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            assert!(
                rows.iter()
                    .filter_map(worldd::bodies::read_row)
                    .all(|(id, pose, _)| id != worker_body || pose.position == worker)
            );
        }
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:carry-track"
                    && ev.fields.get(&1) == Some(&c.crew.to_value())
                    && let Some(Value::Text(phase)) = ev.fields.get(&3)
                {
                    phases.push(phase.as_str());
                }
            }
            if let Body::Changes(cs) = &e.body {
                for item in cs {
                    if let Change::Motion(h) = &item.change
                        && h.node == c.crew
                    {
                        load_samples += 1;
                        let (q, band) =
                            outline_at(&load, (h.pose.position, h.pose.orientation), 0).unwrap();
                        hit |= band[1] > worker.y + BODY_LOW * 1000
                            && band[0] < worker.y + BODY_HIGH * 1000
                            && within(&q, [worker.x, worker.z], HUMAN_RADIUS * 1000 - 1);
                    }
                }
            }
        }
    }
    println!(
        "FIT near={close} end={got:?} phases={phases:?} front/back min µm={min:?} load samples={load_samples} collision={hit} load-start={initial:?} before={start:?} after={after:?}"
    );
    assert!(
        min.into_iter().all(|gap| gap >= WIDTH),
        "fit carrier clearance: {min:?}"
    );
    assert!(
        !hit,
        "the fitting load stays clear of the stationary worker"
    );
    if close {
        assert_eq!(got.reason, "part.way-blocked", "{got:?}");
        assert!(phases.is_empty());
        assert_eq!(after, start);
        assert_eq!(where_is(&c.w, c.fa).0, Some(c.crew));
    } else {
        assert_eq!(got.kind, 1, "clear fit succeeds: {got:?}");
        assert!(phases.contains(&"souls:fit") && phases.contains(&"souls:fitted"));
        assert!(load_samples > 10);
        assert_eq!(where_is(&c.w, c.fa).0, Some(bay));
    }
}

#[test]
fn an_explicit_sheet_fit_keeps_its_carriers_clear_of_an_unrelated_worker() {
    fit_sheet_past_worker(false);
    fit_sheet_past_worker(true);
}
