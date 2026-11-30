//! #5571, a crew's carry walk never passes a body or its load through a seated part, on a served world by Souls'
//! intents. A part lower than a step where it lies (a rack beam, 102 mm; a rail) has no walk outline, so seated at knee
//! or chest height it was in neither the walkers' ground nor the carry's geometry, and `carry to` walked a crew through
//! a bay's beams (#5386's page look, run 3). Now the crew's walk is held up before a carrier walks into one, refused
//! `souls:crew-held-up` naming the part and the thing that holds it, the load still held, with a next whose point the
//! crew carries to. Checked on a rack bay and on an assembly that is not a rack (a rail seated in a trestle).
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
fn place(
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

/// [`none_through_of`] frame A.
fn none_through(
    c: &StandCrew,
    mark: (usize, Vec3, Vec3),
    parts: &[([Xz; 4], [i64; 2])],
    what: &str,
) {
    none_through_of("rack_upright.json", c, mark, parts, what)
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
    // The load: the crew node's samples, frame A held as its entry says.
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let entry = json::parse(&std::fs::read_to_string(kinds.join(load_entry)).unwrap()).unwrap();
    let load = Load::of(&entry).unwrap();
    let fixed = Fixed::with_heights(
        parts.iter().map(|(q, _)| *q).collect(),
        parts.iter().map(|(_, h)| *h).collect(),
    );
    use replica::effects::{Body, Change};
    let samples: Vec<_> = logged(&c.w)[mark.0..]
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
    for (k, s) in samples.iter().enumerate() {
        let (q, band) = outline_at(&load, *s, 0).unwrap();
        assert!(
            fixed.hit_but(&q, band, &[]).is_none(),
            "{what}: load sample {k} at {:?} meets a seated part",
            s.0
        );
    }
}

/// Crew walk east from where frame A was taken toward `far` (on the far side of an assembly whose near face is at x
/// `near`), then the next its refusal names: held up before the assembly, naming one of `named` and `holder`, still
/// held; the next point is carried to, the frame held; no body or load sample went through `parts`.
fn held_up_before(
    c: &mut StandCrew,
    (near, far): (i64, i64),
    (named, holder): (&[Id], Id),
    parts: &[([Xz; 4], [i64; 2])],
    what: &str,
) {
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    // Out of the stand's line first, a metre square to the frame on its outer side (#5441).
    let (end, _) = c.led(v3(f0.x, 0, f0.z - M), span);
    assert_eq!(end.kind, 1, "{what}: a metre out of the stand: {end:?}");
    let f1 = body_at(&c.w, c.fb);
    let (end, mark) = c.led(v3(far, 0, f1.z), span);
    println!("{what}: the crew walk across: {end:?}");
    assert_eq!(
        (end.kind, end.reason.as_str()),
        (2, "souls:crew-held-up"),
        "{what}: held up: {end:?}"
    );
    assert!(
        named.iter().any(|p| end.detail.contains(&format!(
            "would walk into {}, seated in {}",
            show(*p),
            show(holder)
        ))) && end.detail.contains("still held; next: carry to "),
        "{what}: names the part, its holder and a next: {}",
        end.detail
    );
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(c.crew),
        "{what}: frame A still held"
    );
    let front = body_at(&c.w, c.fb);
    println!("{what}: the front stopped at {front:?}");
    assert!(
        front.x + HUMAN_RADIUS * 1000 <= near,
        "{what}: stopped short of the assembly: {front:?}"
    );
    none_through(c, mark, parts, &format!("{what}, the walk across"));

    // The next named, at once: carried to, the frame still held.
    let to = next_points(&end.detail, c.crew)[0];
    let (end, mark) = c.led(to, span);
    println!("{what}: the next, carry to {to:?}: {end:?}");
    assert_eq!(end.kind, 1, "{what}: the next point is carried to: {end:?}");
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(c.crew),
        "{what}: frame A still held"
    );
    none_through(c, mark, parts, &format!("{what}, the next"));
}

/// A rack bay 6 m east of the stand, its two frames and four beams seated (the low ones 254 mm up, the high ones
/// 863 mm: lower than a step where they lie, so no walk outline of their own). The crew's walk east across it is held
/// up before the front walks into the near beams, naming one and the bay; the next point is carried to.
#[test]
fn a_crew_walk_across_a_bay_is_held_up_before_its_seated_beams() {
    let mut beams: Vec<Id> = Vec::new();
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
        None
    });
    let bay = c.bay.unwrap();
    let parts: Vec<_> = beams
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
    // The near (west) beams' face.
    let near = parts[0].0.iter().map(|p| p[0]).min().unwrap();
    held_up_before(
        &mut c,
        (near, 57 * M),
        (&[beams[0], beams[2]], bay),
        &parts,
        "the bay",
    );
}

/// The standing rule on an assembly that is not a rack: a trestle (two legs 2.5 m apart) 6 m east of the stand, a rail
/// seated in it 0.7 m up (60 mm square: no walk outline of its own). The crew's walk east across it is held up before
/// the front walks into the rail, naming the rail and the trestle; the next point is carried to.
#[test]
fn a_crew_walk_across_a_trestle_is_held_up_before_its_seated_rail() {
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
    let parts = vec![part_box(&c.w, rail, [60, 60, 2400])];
    println!("seated {}: {:?}", show(rail), parts[0]);
    let near = parts[0].0.iter().map(|p| p[0]).min().unwrap();
    held_up_before(
        &mut c,
        (near, 57 * M),
        (&[rail], trestle),
        &parts,
        "the trestle",
    );
}

/// The crew's walk led by its front to `to`, the load's heading there `h` (from its back to its front, any length), as
/// the client's `carry to <crew> <bay> <slot>` sends it: its end and its mark ([`StandCrew::rows`]).
fn led_heading(c: &mut StandCrew, to: Vec3, h: [i64; 2]) -> (Got, (usize, Vec3, Vec3)) {
    let mark = (logged(&c.w).len(), body_at(&c.w, c.fb), body_at(&c.w, c.bb));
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
