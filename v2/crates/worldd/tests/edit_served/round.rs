//! #5657: whether a crew that first walks, with its load, to the stopping point on its slot's own side gets round the
//! bay and puts its part in. Test only, never merged: it changes no product code, and nothing here is a fix. The plan,
//! the points and every rule are on the issue, posted before any world. #5644's setup, readers and known answers
//! (`seated_loop.rs`) are used as they are.
use super::*;
use replica::effects::{Body, Change};
use sim::activity::carry::{Fixed, Load, Quad, outline, outline_at, overlap};
use sim::ground::{OpenGround, SQUARE};

/// A try: its name, the point as the client's command names it, and the load's middle there, µm.
type Try = (&'static str, &'static str, (i64, i64));
const TRIES: [Try; 2] = [
    ("A", "58.848,-24", (58_848_000, -24_000_000)),
    ("B", "58.835,-24", (58_835_000, -24_000_000)),
];
const SLOT: &str = "beam_high_r";
/// Where that slot is, µm.
const SLOT_AT: Vec3 = Vec3 {
    x: BAY.0 + 572_000,
    y: 863_000,
    z: BAY.1,
};
/// How near its point a crew's walk must leave the load's middle, µm, and how far that is from the bay's middle.
const NEAR: i64 = 300_000;
const OUTSIDE: i64 = 609_500;
/// The heights a walking body meets a box at, µm.
const BAND: [i64; 2] = [BODY_LOW * 1000, BODY_HIGH * 1000];

/// How far `p` is from the convex outline `q`, µm: 0 in or on it.
fn off_quad(q: &Quad, p: [i64; 2]) -> i64 {
    if within(q, p, 0) {
        return 0;
    }
    (0..4)
        .map(|k| {
            let (a, b) = (q[k], q[(k + 1) % 4]);
            let d = [i128::from(b[0] - a[0]), i128::from(b[1] - a[1])];
            let w = [i128::from(p[0] - a[0]), i128::from(p[1] - a[1])];
            let dd = (d[0] * d[0] + d[1] * d[1]).max(1);
            let t = (w[0] * d[0] + w[1] * d[1]).clamp(0, dd);
            let e = [w[0] - d[0] * t / dd, w[1] - d[1] * t / dd];
            (e[0] * e[0] + e[1] * e[1]).isqrt() as i64
        })
        .min()
        .unwrap()
}

/// The gap between two convex outlines, µm: 0 when they overlap. Apart, it is from a corner of one to the other.
fn gap(a: &Quad, b: &Quad) -> i64 {
    if overlap(a, b) {
        return 0;
    }
    let from = |q: &Quad, to: &Quad| q.iter().map(|p| off_quad(to, *p)).min().unwrap();
    from(a, b).min(from(b, a))
}

/// Something the route is checked against: its outline and the heights it spans, µm. Every [`Thing::of_engine`] one is
/// a box the engine reads, and only the nearest of those is given.
#[derive(Clone, Debug)]
struct Thing {
    name: String,
    quad: Quad,
    high: [i64; 2],
    of_engine: bool,
}

/// What a log says, in its order: the load's carrier node's pose, or a Soul's place, each with whether it is on the
/// crew's own ground.
#[derive(Clone, Copy, Debug)]
enum Seen {
    Load(bool, Vec3, Quat),
    Soul(usize, bool, Vec3),
}

/// One logged row of the route: the part it is in, when the load's last sample was (µm), the load's outline and the
/// heights it spans, and each Soul's place.
#[derive(Clone, Debug)]
struct Row {
    part: usize,
    at: i64,
    load: (Quad, [i64; 2]),
    souls: Vec<[i64; 2]>,
}

/// The route's rows from part `mark` on, the first as everything was just before it: one for each thing seen. It fails,
/// so the route is "not shown", when the load or a Soul has no place by then, or any of their poses from then on is in
/// another frame.
fn rows_from(
    seen: &[(usize, i64, Seen)],
    mark: usize,
    souls: usize,
    load: &Load,
) -> Result<Vec<Row>, String> {
    let mut node: Option<(Vec3, Quat)> = None;
    let mut at: Vec<Option<[i64; 2]>> = vec![None; souls];
    let mut time = 0;
    let mut out: Vec<Row> = Vec::new();
    let row = |part, time, node: Option<(Vec3, Quat)>, at: &[Option<[i64; 2]>]| {
        let node = node.ok_or(format!("part {part}: the load has no pose on the ground"))?;
        let load = outline_at(load, node, 0).map_err(|e| format!("part {part}: {e}"))?;
        let souls = (at.iter().copied().collect::<Option<Vec<_>>>())
            .ok_or(format!("part {part}: a Soul has no place"))?;
        Ok::<Row, String>(Row {
            part,
            at: time,
            load,
            souls,
        })
    };
    for &(part, when, what) in seen {
        if part >= mark && out.is_empty() {
            out.push(row(mark, time, node, &at)?);
        }
        match what {
            Seen::Load(true, p, q) => (node, time) = (Some((p, q)), when),
            Seen::Soul(k, true, p) => at[k] = Some([p.x, p.z]),
            _ if part >= mark => return Err(format!("part {part}: in another frame: {what:?}")),
            Seen::Load(..) => node = None,
            Seen::Soul(k, ..) => at[k] = None,
        }
        if part >= mark {
            out.push(row(part, time, node, &at)?);
        }
    }
    if out.is_empty() {
        out.push(row(mark, time, node, &at)?);
    }
    Ok(out)
}

/// Every clearance at `r`, after `was`: its name, the gap (µm, none where they're never at the same height), and the
/// same less half of how far each of the two moved since `was`. Souls 0 and 1 carry. It's clear above 0 only.
fn gaps(was: &Row, r: &Row, things: &[Thing], edge: [i64; 4]) -> Vec<(String, Option<(i64, i64)>)> {
    let len = |a: [i64; 2], b: [i64; 2]| plan(v3(a[0], 0, a[1]), v3(b[0], 0, b[1]));
    let (quad, high) = r.load;
    let load = (0..4).map(|k| len(was.load.0[k], quad[k])).max().unwrap()
        + (high[0] - was.load.1[0]).abs();
    let soul: Vec<i64> = (was.souls.iter().zip(&r.souls))
        .map(|(a, b)| len(*a, *b))
        .collect();
    let less = |raw: i64, moved: i64| Some((raw, raw - (moved + 1) / 2));
    let in_edge = |p: [i64; 2]| {
        (p[0] - edge[0])
            .min(edge[2] - p[0])
            .min(p[1] - edge[1])
            .min(edge[3] - p[1])
    };
    let mut out: Vec<(String, Option<(i64, i64)>)> = Vec::new();
    let mut near = |name: String, of_engine: bool, g: Option<(i64, i64)>| match out
        .iter_mut()
        .find(|o| of_engine && o.0 == name)
    {
        Some(o) => {
            if g.is_some_and(|g| o.1.is_none_or(|was| g.1 < was.1)) {
                o.1 = g;
            }
        }
        None => out.push((name, g)),
    };
    for t in things {
        let over = (t.high[0] - high[1]).max(high[0] - t.high[1]);
        let flat = gap(&quad, &t.quad);
        let raw = if over > 0 { over.max(flat) } else { flat };
        near(format!("load / {}", t.name), t.of_engine, less(raw, load));
        for k in 0..2 {
            let meets = t.high[0] < BAND[1] && t.high[1] > BAND[0];
            let raw = off_quad(&t.quad, r.souls[k]) - RADIUS;
            near(
                format!("Soul {k} / {}", t.name),
                t.of_engine,
                less(raw, soul[k]).filter(|_| meets),
            );
        }
    }
    let corners = quad.iter().map(|p| in_edge(*p)).min().unwrap();
    near(
        "load / the ground's edge".into(),
        false,
        less(corners, load),
    );
    for k in 0..2 {
        let raw = in_edge(r.souls[k]) - RADIUS;
        near(
            format!("Soul {k} / the ground's edge"),
            false,
            less(raw, soul[k]),
        );
    }
    for j in 1..r.souls.len() {
        for k in 0..j.min(2) {
            let raw = len(r.souls[k], r.souls[j]) - 2 * RADIUS;
            near(
                format!("Soul {k} / Soul {j}"),
                false,
                less(raw, soul[k] + soul[j]),
            );
        }
        if j >= 2 {
            let raw = off_quad(&quad, r.souls[j]) - RADIUS;
            let meets = high[0] < BAND[1] && high[1] > 0;
            near(
                format!("load / Soul {j}"),
                false,
                less(raw, load + soul[j]).filter(|_| meets),
            );
        }
    }
    out
}

/// Whether each clearance is more than 0 at every row (the second, reduced one).
fn clear(rows: &[Row], things: &[Thing], edge: [i64; 4]) -> bool {
    (0..rows.len()).all(|n| {
        gaps(&rows[n.saturating_sub(1)], &rows[n], things, edge)
            .iter()
            .all(|g| g.1.is_none_or(|g| g.1 > 0))
    })
}

fn beam_load() -> Load {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/construction/rack_beam.json");
    let entry = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    Load::of(&entry).expect("a load")
}

/// A box's outline, µm: its middle and half sides.
fn boxed((cx, cz): (i64, i64), (hx, hz): (i64, i64)) -> Quad {
    [
        [cx + hx, cz + hz],
        [cx + hx, cz - hz],
        [cx - hx, cz - hz],
        [cx - hx, cz + hz],
    ]
}

/// KNOWN ANSWERS for the outlines: no world.
#[test]
fn round_0_shapes() {
    let a = boxed((0, 0), (1_000, 2_000));
    for (p, want) in [
        ([0, 0], 0),
        ([1_000, 0], 0),
        ([1_500, 0], 500),
        ([4_000, 6_000], 5_000),
    ] {
        assert_eq!(off_quad(&a, p), want, "{p:?}");
    }
    assert_eq!(gap(&a, &boxed((3_000, 0), (500, 500))), 1_500);
    assert_eq!(gap(&a, &boxed((5_000, 7_000), (1_000, 1_000))), 5_000);
    assert_eq!(gap(&a, &boxed((1_500, 0), (1_000, 1_000))), 0);
    // One wholly inside the other, and two crossed with no corner inside either.
    assert_eq!(gap(&a, &boxed((0, 0), (100, 100))), 0);
    assert_eq!(gap(&a, &boxed((0, 0), (5_000, 100))), 0);
    // The beam held square is 51 mm by 2,743 mm, its long side along the line between its carriers; held, it is clear
    // over the seated beam's top (965 mm) by 34 mm.
    let load = beam_load();
    let (plan_load, high) = load.as_held().unwrap();
    // Its turn's rounding may be a few µm.
    for (got, want) in [
        (plan_load.half_length, 1_371_500),
        (plan_load.half_width, 25_500),
        (high[0], 999_000),
        (high[1], 1_101_000),
    ] {
        assert!((got - want).abs() <= 1_000, "{got}, not {want}");
    }
}

/// KNOWN ANSWERS for what is clear, on made-up rows, some of which must not be: no world.
#[test]
fn round_0_clear() {
    let edge = [-100 * M, -100 * M, 100 * M, 100 * M];
    let things = [Thing {
        name: "a post".into(),
        quad: boxed((0, 0), (38_000, 38_000)),
        high: [0, 2_438_000],
        of_engine: false,
    }];
    let low = [Thing {
        high: [863_000, 965_000],
        name: "a seated beam".into(),
        ..things[0].clone()
    }];
    let row = |x: i64, soul: i64| Row {
        part: 0,
        at: 0,
        load: (boxed((x, 0), (25_500, 100_000)), [999_000, 1_101_000]),
        souls: vec![[x, 1_700_000], [x, -1_700_000], [soul, 1_700_000]],
    };
    let far = 10 * M;
    let at = |r: &[Row], t: &[Thing]| clear(r, t, edge);
    // Well off it, slow: clear. Touching, and through it: not.
    assert!(at(&[row(500_000, far), row(570_000, far)], &things));
    assert!(!at(&[row(63_500, far)], &things));
    assert!(!at(&[row(500_000, far), row(0, far)], &things));
    // From one side to the other between rows: each row alone is 36.5 mm clear, so only the reduced gap shows it.
    let across = [row(-100_000, far), row(100_000, far)];
    assert!(at(&across[..1], &things) && at(&across[1..], &things));
    assert!(!at(&across, &things));
    // Over a seated beam, 34 mm up: clear when slow, and not when it moves 70 mm between rows.
    assert!(at(&[row(0, far), row(10_000, far)], &low));
    assert!(!at(&[row(0, far), row(70_000, far)], &low));
    // A carrier within 560 mm of a holder is not clear, even at the start; at 561 mm it is.
    assert!(!at(&[row(-2 * M, -2 * M + 559_000)], &things));
    assert!(at(&[row(-2 * M, -2 * M + 561_000)], &things));
    // A carrier within its radius of a box at its height is not, and one only over its head is not met.
    let by = |high| Thing {
        quad: boxed((2 * M + 250_000, 1_700_000), (10_000, 10_000)),
        high,
        ..things[0].clone()
    };
    assert!(!at(&[row(2 * M, far)], &[by([0, 2_438_000])]));
    assert!(at(&[row(2 * M, far)], &[by([1_900_000, 2_000_000])]));
    // Past the ground's edge is not.
    assert!(!clear(
        &[row(3 * M, far)],
        &things,
        [-M, -100 * M, 3 * M, 100 * M]
    ));
    // Only the nearest of the engine's boxes is given.
    let boxes = [300_000, 900_000].map(|x| Thing {
        name: "the engine's boxes".into(),
        quad: boxed((x, 0), (38_000, 38_000)),
        of_engine: true,
        ..things[0].clone()
    });
    let r = row(0, far);
    let got = gaps(&r, &r, &boxes, edge);
    let of: Vec<_> = (got.iter())
        .filter(|g| g.0 == "load / the engine's boxes")
        .collect();
    assert_eq!(of.len(), 1);
    assert_eq!(of[0].1, Some((236_500, 236_500)));
}

/// KNOWN ANSWERS for the route's rows, on made-up poses, some of which must not be read: no world.
#[test]
fn round_0_rows() {
    let load = beam_load();
    let up = |x: i64| Seen::Load(true, v3(x, load.carried, 0), Quat::IDENTITY);
    let soul = |k, x: i64| Seen::Soul(k, true, v3(x, 0, 0));
    let before = vec![(0, 10, up(0)), (1, 10, soul(0, 1)), (2, 10, soul(1, 2))];
    let with = |more: &[(usize, i64, Seen)]| [before.clone(), more.to_vec()].concat();
    let rows = rows_from(
        &with(&[(3, 60, up(70_000)), (4, 60, soul(1, 5))]),
        3,
        2,
        &load,
    )
    .unwrap();
    assert_eq!(rows.len(), 3);
    assert_eq!((rows[0].at, rows[1].at, rows[2].at), (10, 60, 60));
    assert_eq!(rows[0].souls, [[1, 0], [2, 0]]);
    assert_eq!(rows[1].souls, [[1, 0], [2, 0]]);
    assert_eq!(rows[2].souls, [[1, 0], [5, 0]]);
    let x = |r: &Row| r.load.0.iter().map(|p| p[0]).sum::<i64>() / 4;
    assert_eq!((x(&rows[0]), x(&rows[1])), (0, 70_000));
    // Nothing after the mark still gives where everything was.
    assert_eq!(rows_from(&before, 3, 2, &load).unwrap().len(), 1);
    // No pose of the load, no place of a Soul, or either in another frame: not read.
    assert!(rows_from(&before[1..], 3, 2, &load).is_err());
    assert!(rows_from(&before, 3, 3, &load).is_err());
    let other = Seen::Load(false, Vec3::ZERO, Quat::IDENTITY);
    assert!(rows_from(&with(&[(3, 60, other)]), 3, 2, &load).is_err());
    let other = Seen::Soul(0, false, Vec3::ZERO);
    assert!(rows_from(&with(&[(3, 60, other)]), 3, 2, &load).is_err());
}

/// Everything the route reads in `parts`: each motion of the crew's node and each body's row, in the log's order.
fn seen_in(
    parts: &[replica::effects::Part],
    ground: Id,
    crew: Id,
    bodies: &[Id],
) -> Vec<(usize, i64, Seen)> {
    let mut out = Vec::new();
    for (n, p) in parts.iter().enumerate() {
        for e in &p.effects {
            let Body::Changes(changes) = &e.body else {
                continue;
            };
            for c in changes {
                if let Change::Motion(h) = &c.change
                    && h.node == crew
                {
                    let on = h.pose.frame.node == ground;
                    out.push((
                        n,
                        h.at as i64,
                        Seen::Load(on, h.pose.position, h.pose.orientation),
                    ));
                }
            }
        }
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if let Some(k) = bodies.iter().position(|x| *x == b) {
                    out.push((
                        n,
                        0,
                        Seen::Soul(k, pose.frame.node == ground, pose.position),
                    ));
                }
            }
        }
    }
    out
}

/// One try as it goes: the part its route begins at, each leg and the part it begins at, what came of each, what could
/// not be read, and what is to be reported first.
#[derive(Default)]
struct Trip {
    mark: usize,
    legs: Vec<(String, usize)>,
    said: Vec<String>,
    unread: Vec<String>,
    first: Vec<String>,
}

/// Where the crew carries its load: a point by the client's words, turned as the slot's walk is, or the slot.
#[derive(Clone, Copy)]
enum To {
    Point(&'static str),
    Slot,
}

fn request(l: &Loop, to: To, via: Option<&str>) -> String {
    match to {
        To::Slot => l.request(SLOT, via),
        To::Point(p) => {
            let via = via.map_or(String::new(), |v| format!(",\"via\":\"{v}\""));
            format!(
                "{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{p}\",\"slot\":\"-90\"{via}}}",
                whole_id(l.crew)
            )
        }
    }
}

/// The load's outline where the tree has it, either way round, as a crew's load is drawn.
fn in_tree((p, q): (Vec3, Quat), load: &Load) -> Result<[Quad; 2], String> {
    let d = q
        .rotate(Vec3::new(0, 0, 1 << 20))
        .map_err(|e| format!("{e:?}"))?;
    let (held, _) = load.as_held().map_err(|e| format!("{e}"))?;
    let (a, b) = ([p.x + d.x, p.z + d.z], [p.x - d.x, p.z - d.z]);
    Ok([outline(a, b, &held), outline(b, a, &held)])
}

/// The furthest any corner of one outline is from the same corner of the other, µm.
fn off_corners(a: &Quad, b: &Quad) -> i64 {
    (0..4)
        .map(|k| plan(v3(a[k][0], 0, a[k][1]), v3(b[k][0], 0, b[k][1])))
        .max()
        .unwrap()
}

/// The rows so far, checked against the tree: a held load's last outline must be within 2 mm of it, and its node within
/// 1 mm. A load in the slot is added as one more row, from the tree.
fn rows_now(l: &Loop, t: &Trip) -> Result<Vec<Row>, String> {
    let parts = all_parts(&l.w.dir);
    let load = beam_load();
    let seen = seen_in(&parts, l.w.ground, l.crew, &l.bodies);
    let mut rows = rows_from(&seen, t.mark, l.bodies.len(), &load)?;
    let last = rows.last().expect("a row").clone();
    let (parent, slot, at) = where_is(&l.w, l.part);
    if parent == Some(l.crew) {
        let (_, pose) = frame_pose(&l.w, (l.part, l.crew))?;
        let off = (in_tree(pose, &load)?.iter())
            .map(|q| off_corners(q, &last.load.0))
            .min()
            .unwrap();
        let node = (seen.iter().rev())
            .find_map(|s| match s.2 {
                Seen::Load(_, p, _) => Some(p),
                Seen::Soul(..) => None,
            })
            .ok_or("no pose of the load")?;
        let far = plan(node, pose.0);
        if off > 2_000 || far > 1_000 || (node.y - pose.0.y).abs() > 1_000 {
            return Err(format!(
                "the held load's last pose is {off} µm off the tree's outline and {far} µm off its node"
            ));
        }
    } else if (parent, slot) == (Some(l.bay), Some(l.slots[SLOT])) {
        let (copy, _) = served_copy(&l.w);
        let tree = copy.tree();
        let x = (tree.handle(l.part).zip(tree.handle(l.w.ground)))
            .and_then(|(p, g)| xform_to(tree, p, g).ok())
            .ok_or("the seated load has no place")?;
        let quad = (in_tree((x.pos, x.rot), &load)?.into_iter())
            .min_by_key(|q| off_corners(q, &last.load.0))
            .unwrap();
        rows.push(Row {
            part: parts.len(),
            load: (quad, [at.y, at.y + 102_000]),
            ..last
        });
    }
    Ok(rows)
}

/// After a leg: everything said, and the load's last pose checked. A load that is set down is to be reported first, and
/// it's a stop if it landed on anyone. A move by the world, or a lost holder or support, ends the try or the job as
/// #5644's checks have it ([`Loop::unmoved`], [`Loop::kept_up`]).
fn after(l: &mut Loop, t: &mut Trip, leg: &str) -> Result<(), Failed> {
    l.record(leg)?;
    if let Err(e) = rows_now(l, t) {
        t.unread.push(format!("{leg}: {e}"));
    }
    let parent = where_is(&l.w, l.part).0;
    if parent != Some(l.crew) && parent != Some(l.bay) {
        // Who is under it decides a stop, so it's read before a move by the world can end only this try.
        let landed = l.landed(leg);
        let at = l.rest()?;
        let (_, pose) = frame_pose(&l.w, (l.part, l.crew))
            .map_err(|e| Failed::Stop(format!("{leg}: the landing can't be read: {e}")))?;
        let under: Vec<(usize, Option<i64>)> = (at.iter().enumerate())
            .map(|(k, p)| (k, off_boxes(pose, BEAM_BOX, *p)))
            .filter(|u| u.1.is_none_or(|off| off < RADIUS))
            .collect();
        t.first.push(format!(
            "SET DOWN: {leg}: at {pose:?}; under it, or not read (Soul, µm) {under:?}; places {at:?}"
        ));
        if !under.is_empty() {
            return Err(Failed::Stop(format!(
                "REPORT FIRST: {leg}: the load landed on {under:?}"
            )));
        }
        landed?;
    }
    l.unmoved(leg)?;
    l.kept_up(&l.base, leg)
}

/// The client's walks for `req`, sent as it sends them, and the last answer; none when the client refuses to send one.
fn send(l: &mut Loop, t: &mut Trip, req: &str, leg: &str) -> Result<Option<Got>, Failed> {
    t.legs.push((leg.to_owned(), all_parts(&l.w.dir).len()));
    let got = match l.carry(req) {
        Ok((n, got)) => {
            t.said
                .push(format!("{leg}: walk {n} gave the last answer: {got:?}"));
            Some(got)
        }
        Err(Failed::NotReached(why)) => {
            t.said.push(format!("{leg}: the client: {why}"));
            None
        }
        Err(e) => return Err(e),
    };
    after(l, t, leg)?;
    Ok(got)
}

/// The client's exact next for the refused `got` of `to`, once: a held-up crew's step aside, then on; a blocked load
/// (set down, and on nobody) taken again, then on by the first point the world names. None when there's none, or the
/// take is refused.
fn follow(l: &mut Loop, t: &mut Trip, to: To, got: &Got, leg: &str) -> Result<Option<Got>, Failed> {
    let via = match got.reason.as_str() {
        answers::CREW_HELD_UP => {
            let req = request(l, to, None);
            let text = l.client(&req, true, Some(got))?;
            let j = json::parse(&text).unwrap();
            let next = j.get("next").and_then(json::Value::str).unwrap_or("");
            (next.split_once(" --via ")).map(|(_, v)| v.trim_end_matches('`').to_owned())
        }
        "souls:carry-blocked" => {
            let key = format!(", then carry to {} ", show(l.crew));
            let via = (got.detail.split_once(&key))
                .and_then(|(_, rest)| rest.split([' ', ';']).next())
                .map(|p| p.trim_end_matches(',').to_owned());
            if via.is_some() {
                let name = format!("{leg}: the take again");
                t.legs.push((name.clone(), all_parts(&l.w.dir).len()));
                let taken = l.take("the beam again, its named next");
                t.said.push(format!("{name}: {taken:?}"));
                after(l, t, &name)?;
                if taken.is_err() {
                    return Ok(None);
                }
            }
            via
        }
        _ => None,
    };
    let Some(via) = via else {
        t.said.push(format!("{leg}: no next to follow"));
        return Ok(None);
    };
    let req = request(l, to, Some(&via));
    send(l, t, &req, &format!("{leg}, by --via {via}"))
}

/// Whether the crew is there, at rest, still holding its load: its middle near `point`, and outside the bay on the
/// slot's side. An answer is never enough.
fn there(l: &Loop, t: &mut Trip, point: (i64, i64)) -> Result<bool, Failed> {
    l.rest()?;
    let held = where_is(&l.w, l.part).0 == Some(l.crew);
    let (off, side) = match frame_pose(&l.w, (l.part, l.crew)) {
        Ok((_, (p, _))) => (plan(p, v3(point.0, 0, point.1)), p.x - BAY.0),
        Err(e) => {
            t.unread.push(format!("where the load ended: {e}"));
            (i64::MAX, i64::MIN)
        }
    };
    let there = held && off <= NEAR && side > OUTSIDE;
    t.said.push(format!(
        "AT REST: held {held}; the load's middle is {off} µm from the point, and {side} µm east of the bay's middle: THERE {there}"
    ));
    Ok(there)
}

/// `part put` into the slot. One out of reach goes to where the world says it would be admitted, and is put once more,
/// as the client does it (`putFromAdmitted`).
fn put(l: &mut Loop, t: &mut Trip) -> Result<(Got, bool), Failed> {
    fn one(l: &mut Loop, t: &mut Trip, leg: &str) -> Result<Got, Failed> {
        t.legs.push((leg.to_owned(), all_parts(&l.w.dir).len()));
        let p = BTreeMap::from([(1, l.bay.to_value()), (2, Value::Uint(l.slots[SLOT]))]);
        let got = l.hands[0].act("part:put", l.crew, p);
        t.said.push(format!("{leg}: {got:?}"));
        after(l, t, leg)?;
        Ok(got)
    }
    let got = one(l, t, "THE PUT")?;
    let at = (got.detail.split_once("admitted with the crew's node at x="))
        .and_then(|(_, rest)| rest.split_once(" mm"))
        .and_then(|(v, _)| v.split_once(" z="))
        .and_then(|(x, z)| Some((x.parse::<i64>().ok()?, z.parse::<i64>().ok()?)));
    let (true, Some((x, z))) = (got.reason == "part.grip-out-of-reach", at) else {
        return Ok((got, false));
    };
    let req = format!(
        "{{\"kind\":\"carry\",\"do\":\"to\",\"crew\":\"{}\",\"where\":\"{},{}\",\"clear\":false}}",
        whole_id(l.crew),
        x as f64 / 1000.0,
        z as f64 / 1000.0
    );
    match send(l, t, &req, "THE PUT'S NEXT: to where it would be admitted")? {
        Some(walked) if walked.kind == 1 => Ok((one(l, t, "THE PUT, again")?, true)),
        _ => Ok((got, true)),
    }
}

/// Whether the beam is in, by the posted rule: in its slot, in its place and joined to both uprights.
fn is_in(l: &Loop, t: &mut Trip) -> bool {
    let (parent, slot, at) = where_is(&l.w, l.part);
    let (copy, _) = served_copy(&l.w);
    let tree = copy.tree();
    let mut joined: Vec<Id> = (tree.links_at(l.part).iter())
        .filter(|e| tree.ty(e).as_str() == "mars:joint")
        .filter_map(|e| tree.link(e.link))
        .flat_map(|k| k.1)
        .filter(|end| *end != l.part)
        .collect();
    joined.sort();
    let mut both = l.frames.to_vec();
    both.sort();
    let off = plan(at, SLOT_AT).max((at.y - SLOT_AT.y).abs());
    let slot_ok = (parent, slot) == (Some(l.bay), Some(l.slots[SLOT]));
    t.said.push(format!(
        "SEATED? in its slot {slot_ok} (parent {parent:?}, slot {slot:?}); {off} µm from the slot's place, at {at:?}; joined to both uprights {} ({joined:?}); every crew {:?}",
        joined == both,
        crews_in(tree, &l.bodies)
    ));
    slot_ok && off <= 1_000 && joined == both
}

/// The walk to the point, then the ordinary walk to the slot, then the put, each refusal's next followed once. What
/// works only because of a next says so.
fn go(l: &mut Loop, t: &mut Trip, (_, words, point): Try) -> Result<String, Failed> {
    let mut by_next = Vec::new();
    let to = To::Point(words);
    let req = request(l, to, None);
    let got = send(l, t, &req, "THE WALK TO THE POINT")?;
    if !there(l, t, point)? {
        t.said
            .push("THE WALK TO THE POINT DIDN'T GET THERE".to_owned());
        let Some(got) = got.filter(|g| g.kind != 1) else {
            return Ok("DIDN'T GET TO THE POINT: no refusal to follow".to_owned());
        };
        let next = follow(l, t, to, &got, "THE POINT'S NEXT")?;
        if next.is_none() || !there(l, t, point)? {
            return Ok("DIDN'T GET TO THE POINT, NOR BY ITS ONE NEXT".to_owned());
        }
        by_next.push("the point");
    }
    let req = request(l, To::Slot, None);
    let got = send(l, t, &req, "THE WALK TO THE SLOT")?;
    let Some(got) = got else {
        return Ok(format!(
            "AT THE POINT (by a next: {by_next:?}); the client sent no walk to the slot"
        ));
    };
    if got.kind != 1 {
        let next = follow(l, t, To::Slot, &got, "THE SLOT'S NEXT")?;
        if next.is_none_or(|g| g.kind != 1) {
            return Ok(format!(
                "AT THE POINT (by a next: {by_next:?}); the walk to the slot and its one next didn't end done"
            ));
        }
        by_next.push("the walk to the slot");
    }
    let (got, next) = put(l, t)?;
    if next {
        by_next.push("the put");
    }
    let seated = got.kind == 1 && is_in(l, t);
    Ok(format!(
        "AT THE POINT; SEATED: {seated}; by a next: {by_next:?}; the put: {} {:?}",
        got.kind, got.reason
    ))
}

/// Everything the route is checked against, as the tree has it, and the ground's edge (x and z from, then to), µm.
fn things(l: &Loop) -> Result<(Vec<Thing>, [i64; 4]), String> {
    let (copy, _) = served_copy(&l.w);
    let t = copy.tree();
    let g = t.handle(l.w.ground).ok_or("no ground")?;
    let mut out = Vec::new();
    let mut add = |name: String, part: Id, (cx, hx, hz): (i64, i64, i64), tall: i64| {
        let x = xform_to(t, t.handle(part).ok_or("no such part")?, g)?;
        let mut quad = [[0; 2]; 4];
        for (k, p) in boxed((cx, 0), (hx, hz)).iter().enumerate() {
            let p = x.point(v3(p[0], 0, p[1]))?;
            quad[k] = [p.x, p.z];
        }
        out.push(Thing {
            name,
            quad,
            high: [x.pos.y, x.pos.y + tall],
            of_engine: false,
        });
        Ok::<(), String>(())
    };
    for (k, side) in [(0, "a"), (1, "b")] {
        for (n, post) in FRAME_POSTS.iter().enumerate() {
            let name = format!("upright_{side}'s {} post", ["west", "east"][n]);
            add(name, l.frames[k], *post, 2_438_000)?;
        }
        add(
            format!("upright_{side}, whole"),
            l.frames[k],
            (0, 610_000, 38_000),
            2_438_000,
        )?;
    }
    add("the seated beam".into(), l.beam, BEAM_BOX[0], 102_000)?;
    let fixed = Fixed::of(t, l.w.ground)?;
    for (quad, high) in fixed.quads.iter().zip(&fixed.heights) {
        out.push(Thing {
            name: "the engine's boxes".into(),
            quad: *quad,
            high: *high,
            of_engine: true,
        });
    }
    let squares = OpenGround::of(t, l.w.ground, HUMAN_RADIUS)?.squares();
    let side = |k: i32| i64::from(k) * SQUARE * 1000;
    let least = |f: fn(&(i32, i32)) -> i32| squares.iter().map(f).min();
    let most = |f: fn(&(i32, i32)) -> i32| squares.iter().map(f).max();
    let edge = (least(|s| s.0).zip(least(|s| s.1)))
        .zip(most(|s| s.0).zip(most(|s| s.1)))
        .map(|((i0, j0), (i1, j1))| [side(i0), side(j0), side(i1 + 1), side(j1 + 1)])
        .ok_or("the ground has no squares")?;
    Ok((out, edge))
}

/// Says the route: each leg's least clearances, with where and when, and its places every ten rows. Every row's, and
/// every clearance in it, go to a new file. Whether it's shown clear.
fn route(l: &Loop, t: &Trip, name: &str) -> Result<bool, String> {
    let rows = rows_now(l, t)?;
    let (things, edge) = things(l)?;
    let path = std::env::temp_dir().join(format!("route-{name}.csv"));
    let mut file = std::fs::File::create_new(&path).map_err(|e| format!("{e}"))?;
    let all: Vec<_> = (0..rows.len())
        .map(|n| gaps(&rows[n.saturating_sub(1)], &rows[n], &things, edge))
        .collect();
    let names: Vec<&str> = all[0].iter().map(|g| g.0.as_str()).collect();
    let mut text = format!(
        "row,part,load time (us),load corners (um),load heights (um),Souls 0 to 5 (um),{}\n",
        names.join(" (um; less half a step),")
    );
    for (n, (r, g)) in rows.iter().zip(&all).enumerate() {
        let g: Vec<String> = (g.iter())
            .map(|g| g.1.map_or("-".into(), |(a, b)| format!("{a};{b}")))
            .collect();
        text += &format!(
            "{n},{},{},\"{:?}\",\"{:?}\",\"{:?}\",{}\n",
            r.part,
            r.at,
            r.load.0,
            r.load.1,
            r.souls,
            g.join(",")
        );
    }
    file.write_all(text.as_bytes())
        .map_err(|e| format!("{e}"))?;
    let times: Vec<i64> = {
        let mut v: Vec<i64> = rows.iter().skip(1).map(|r| r.at).collect();
        v.dedup();
        v
    };
    let every = (times.windows(2)).fold(BTreeMap::new(), |mut m, w| {
        *m.entry(w[1] - w[0]).or_insert(0) += 1;
        m
    });
    say!(
        "{}: ROUTE: {} rows; the load's samples are this far apart (µm of time: how many) {every:?}; the ground's edge {edge:?}; {} things",
        l.what,
        rows.len(),
        things.len()
    );
    for (k, (leg, from)) in t.legs.iter().enumerate() {
        let to = t.legs.get(k + 1).map_or(usize::MAX, |n| n.1);
        let first = if k == 0 { 0 } else { *from };
        let mine: Vec<usize> = (0..rows.len())
            .filter(|n| (first..to).contains(&rows[*n].part))
            .collect();
        say!(
            "{}: LEG {leg}: parts {from} to {to}, {} rows",
            l.what,
            mine.len()
        );
        for n in mine.iter().step_by(10).chain(mine.last()) {
            let r = &rows[*n];
            let mid = |c: usize| r.load.0.iter().map(|p| p[c]).sum::<i64>() / 4;
            say!(
                "{}: AT row {n}, part {}, {} µs: the load's middle ({}, {}), heights {:?}; Soul 0 {:?}, Soul 1 {:?}",
                l.what,
                r.part,
                r.at,
                mid(0),
                mid(1),
                r.load.1,
                r.souls[0],
                r.souls[1]
            );
        }
        for (g, pair) in names.iter().enumerate() {
            let of = |n: usize| all[n][g].1.map(|v| (v.0, v.1, n));
            let raw = mine.iter().filter_map(|n| of(*n)).min_by_key(|v| v.0);
            let low = mine.iter().filter_map(|n| of(*n)).min_by_key(|v| v.1);
            if let (Some(raw), Some(low)) = (raw, low) {
                let r = &rows[raw.2];
                say!(
                    "{}: LEAST {leg}: {pair}: {} µm at row {} (part {}, {} µs; Soul 0 {:?}, Soul 1 {:?}); less half a step {} µm at row {}: {}",
                    l.what,
                    raw.0,
                    raw.2,
                    r.part,
                    r.at,
                    r.souls[0],
                    r.souls[1],
                    low.1,
                    low.2,
                    if low.1 > 0 {
                        "clear"
                    } else {
                        "NOT SHOWN CLEAR"
                    }
                );
            }
        }
    }
    Ok(t.unread.is_empty() && clear(&rows, &things, edge))
}

/// A try's start: #5644's K2 setup, and for A its ordinary carry to the slot until the first refusal for the seated
/// beam. Everything the state must be is checked; how it differs from the kept run's is only said.
fn start(tag: &str, name: &str) -> Result<Loop, Failed> {
    let what = format!("TRY {name}, K2");
    let mut l = Loop::make(tag, &K2, &what)?;
    let taken = l.mark;
    l.base = l.structure();
    l.watch = true;
    l.record("after the take")?;
    let mut named = false;
    if name == "A" {
        let req = l.request(SLOT, None);
        let (mut n, mut got) = l.carry(&req)?;
        if got.reason == "souls:carry-blocked" {
            (_, n, got) = l.blocked(SLOT, n, &got)?;
        }
        say!("{what}: THE FIRST REFUSAL: walk {n}: {got:?}");
        l.record("after the first refusal")?;
        if !l.would_walk_in(&got) {
            return Err(Failed::NotReached(format!(
                "no refusal for the seated beam: walk {n}: {got:?}"
            )));
        }
        named = got
            .detail
            .starts_with(&format!("{} would walk into ", show(l.bodies[1])));
    }
    let (one, two) = (l.rest()?, l.rest()?);
    let moves = moves_in(effects_of(&all_parts(&l.w.dir), 0))
        .map_err(|e| Failed::Stop(format!("the world's moves can't be read: {e}")))?;
    let must = l.must();
    let held = where_is(&l.w, l.part).0 == Some(l.crew);
    say!(
        "{what}: STATE CHECK: what it must be and isn't {must:?}; held {held}; same places {}; every move by the world since it began {moves:?}; by #5644's limits it differs from the kept run's hold-ups by {:?} (the follower named by a refusal {named}); places {two:?}",
        one == two,
        differences(&l.rows, &two, named)
    );
    if let Some(m) = moves.iter().find(|(part, body, _)| {
        l.bodies[2..].contains(body) || (*part >= taken && l.bodies[..2].contains(body))
    }) {
        return Err(Failed::Stop(format!(
            "REPORT FIRST: a holder may have been moved in the start: {m:?}"
        )));
    }
    l.kept_up(&l.base, "at the state check")?;
    if !must.is_empty() || !held || one != two || !moves.is_empty() {
        return Err(Failed::NotReached("the state check".to_owned()));
    }
    l.mark = all_parts(&l.w.dir).len();
    Ok(l)
}

/// The tries `ROUND_TRIES` names, in order, each in one world and once. A stop ends the job, after its route is said.
#[test]
#[ignore = "the worlds: ROUND_TRIES names the tries, and the known answers must have passed"]
fn round_1_tries() {
    let tries = std::env::var("ROUND_TRIES").expect("NO RESULT: ROUND_TRIES");
    let mut results: Vec<String> = Vec::new();
    for name in tries.split(',') {
        let of = *(TRIES.iter().find(|t| t.0 == name)).expect("NO RESULT: no such try");
        let mut l = match start(&format!("r{name}"), name) {
            Ok(l) => l,
            Err(Failed::NotReached(why)) => {
                say!("RESULT: TRY {name}: NOT REACHED: {why}");
                results.push(format!("TRY {name}: NOT REACHED: {why}"));
                continue;
            }
            Err(why) => panic!("STOP: TRY {name}: in the start: {why:?}; before it {results:?}"),
        };
        let mut t = Trip {
            mark: l.mark,
            ..Trip::default()
        };
        let end = go(&mut l, &mut t, of);
        for s in &t.first {
            say!("{}: REPORT FIRST: {s}", l.what);
        }
        for s in &t.said {
            say!("{}: STEP: {s}", l.what);
        }
        let shown = route(&l, &t, name);
        let shown = match (&shown, t.unread.is_empty()) {
            (Ok(true), true) => "SHOWN CLEAR".to_owned(),
            (Ok(_), true) => "NOT SHOWN CLEAR (see LEAST)".to_owned(),
            _ => format!("NOT SHOWN: not read: {:?}, {shown:?}", t.unread),
        };
        let result = format!("TRY {name}: {end:?}; the route: {shown}; way out not tested");
        say!("RESULT: {result}");
        match end {
            Ok(_) | Err(Failed::World(_)) => results.push(result),
            Err(_) => panic!("STOP: {result}; before it {results:?}"),
        }
    }
    say!("ALL: {results:?}");
}
