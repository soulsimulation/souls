//! #5642, NEVER MERGE: whether the pass rule's conditions (a) and (c) held where a late hold-up's crew stood, for its
//! goal as its own node says it, and whether both and the check for seated parts can hold at once on a side-on way into
//! the bay from the west. It opens only the log files it is named and the rack beam's entry, and writes and starts
//! nothing. [`swing`] is `worldd::engine`'s private `swing_clear`, step for step, on the engine's own `way`. The boxes
//! are ARITHMETIC from the template and the kinds. Its known answers come first.
use super::*;
use sim::activity::carry::way;

/// Half the span between a rack beam's two end carriers: half its length and `END_CLEAR` (0.34 m), µm.
const HALF: i64 = 1_371_500 + 340_000;
type Ends = ([i64; 2], [i64; 2]);

fn load() -> Load {
    let beam = "../../../content/kinds/construction/rack_beam.json";
    let entry = std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(beam)).unwrap();
    Load::of(&json::parse(&entry).unwrap()).unwrap()
}

/// The bay's posts, and the beam seated in slot 3 at `up`, µm.
fn bay_boxes(with_posts: bool, up: [i64; 2]) -> Fixed {
    let mut quads = if with_posts { posts() } else { Vec::new() };
    let mut heights = vec![[0, 2_438_000]; quads.len()];
    quads.push(beam_box(Some(3)).unwrap());
    heights.push(up);
    Fixed::with_heights(quads, heights)
}

const SEATED: [i64; 2] = [863_000, 965_000];

fn len(v: [i64; 2]) -> i64 {
    plan_um(Vec3::new(v[0], 0, v[1]), Vec3::ZERO)
}

/// `swing_clear`, with nothing its carry began in.
fn swing(fixed: &Fixed, load: &Load, from: Ends, to: Ends, front: bool) -> bool {
    let (p0, p1) = if front { (from.0, to.0) } else { (from.1, to.1) };
    let h = |e: Ends| [e.0[0] - e.1[0], e.0[1] - e.1[1]];
    let (h0, h1) = (h(from), h(to));
    if i128::from(h0[0]) * i128::from(h1[0]) + i128::from(h0[1]) * i128::from(h1[1]) <= 0 {
        return false;
    }
    let span = len(h0).max(1);
    let far = len([p1[0] - p0[0], p1[1] - p0[1]]) + len([h1[0] - h0[0], h1[1] - h0[1]]);
    let n = (far / 250_000).clamp(1, 80);
    let lerp = |a: i64, b: i64, k: i64| a + (i128::from(b - a) * i128::from(k) / i128::from(n)) as i64;
    let at = |k: i64| {
        let p = [lerp(p0[0], p1[0], k), lerp(p0[1], p1[1], k)];
        let v = [lerp(h0[0], h1[0], k), lerp(h0[1], h1[1], k)];
        let m = len(v).max(1);
        let v = v.map(|c| (i128::from(c) * i128::from(span) / i128::from(m)) as i64);
        match front {
            true => (p, [p[0] - v[0], p[1] - v[1]]),
            false => ([p[0] + v[0], p[1] + v[1]], p),
        }
    };
    (0..n).all(|k| way(fixed, load, at(k), at(k + 1), &[]).is_ok())
}

/// The ends of a carry whose middle is at `c` along `d`, `HALF` either way.
fn ends_at(c: [i64; 2], d: [i64; 2]) -> Ends {
    let n = len(d).max(1);
    let h = d.map(|v| (i128::from(v) * i128::from(HALF) / i128::from(n)) as i64);
    ([c[0] + h[0], c[1] + h[1]], [c[0] - h[0], c[1] - h[1]])
}

/// Whether a body at `p`, going 140 mm on `to` a point (no further), would be stopped for the beam seated in slot 3, by
/// the rule of `walking_into_seated`.
fn stopped(p: [i64; 2], to: [i64; 2]) -> bool {
    let (d, q) = ([to[0] - p[0], to[1] - p[1]], beam_box(Some(3)).unwrap());
    let (n, on) = (len(d).max(1), len(d).min(140_000));
    let next = [0, 1].map(|k| p[k] + (i128::from(d[k]) * i128::from(on) / i128::from(n)) as i64);
    let (dp, dq) = (gap(&q, v3(p[0], 0, p[1])), gap(&q, v3(next[0], 0, next[1])));
    next != p && dq < R && (dp >= R || dq < dp)
}

const NORTH: [i64; 2] = [0, 1_000_000];
/// A slot's place on the plan on the bay's east side (`beam_high_r`, and `beam_low_r` under it).
const EAST: [i64; 2] = [6_572_000, 20_000_000];

/// KNOWN ANSWERS for [`swing`], [`stopped`] and the load's height, set before any of it was used: no world or log.
/// Side-on along the bay's middle, a beam goes in between the posts with 38.5 mm to spare at each end. 38 mm off all
/// the way it is clear, and 40 mm off it isn't. From 60 or 300 mm off at x 5.1 m to the slot it isn't. Over the seated
/// beam with no posts it is clear, and with that beam at the load's height it isn't. A turn of a quarter or more is
/// never clear. With both carriers on their places, neither is stopped for the beam 55 mm off, and one is 65 mm off.
#[test]
fn way_0_known() {
    let load = load();
    let (_, band) = load.as_held().unwrap();
    println!("the load is held at {band:?} µm");
    assert!(band[0] >= 999_000, "{band:?}");
    let all = bay_boxes(true, SEATED);
    let go = |fixed: &Fixed, x: i64, off: [i64; 2]| {
        let from = ends_at([x, 20_000_000 + off[0]], NORTH);
        let to = ends_at([EAST[0], EAST[1] + off[1]], NORTH);
        [true, false].map(|front| swing(fixed, &load, from, to, front))
    };
    assert_eq!(go(&all, 4_000_000, [0, 0]), [true; 2]);
    assert_eq!(go(&all, 4_000_000, [38_000; 2]), [true; 2]);
    assert_eq!(go(&all, 4_000_000, [40_000; 2]), [false; 2]);
    assert_eq!(go(&all, 5_100_000, [60_000, 0]), [false; 2]);
    assert_eq!(go(&all, 5_100_000, [300_000, 0]), [false; 2]);
    assert_eq!(go(&bay_boxes(false, SEATED), 5_100_000, [300_000, 0]), [true; 2]);
    let met = bay_boxes(false, [1_000_000, 1_102_000]);
    assert_eq!(go(&met, 5_100_000, [0, 0]), [false; 2]);
    let east = ends_at([4_000_000, 20_000_000], [1_000_000, 0]);
    assert!(!swing(&bay_boxes(false, SEATED), &load, east, ends_at(EAST, NORTH), true));
    let any = |off: i64| {
        let (a, b) = (ends_at([5_000_000, 20_000_000 + off], NORTH), ends_at([EAST[0], 20_000_000 + off], NORTH));
        (0..40).any(|k| {
            let x = k * 20_000;
            stopped([a.0[0] + x, a.0[1]], b.0) || stopped([a.1[0] + x, a.1[1]], b.1)
        })
    };
    assert_eq!([any(55_000), any(65_000), any(-55_000), any(-65_000)], [false, true, false, true]);
}

/// Every place on a grid of a side-on crew west of the seated beam, going to the slot east of it, where the check for
/// seated parts would stop a carrier for it and the load meets nothing yet: how many also keep (a) and (c). The model:
/// straight ways, the load made from its carriers' places as the engine makes it. First both carriers on their places,
/// the load turned up to 20 degrees; then the follower up to 0.5 m (`HELD_UP`) off its place, its load square. Each also
/// with only the leaders that stand at least 340 mm from every post (what the ground keeps a walker's middle from a box).
/// A model, not a world: it says nothing of which places a crew comes to.
#[test]
fn way_1_model() {
    let (load, fixed, beam) = (load(), bay_boxes(true, SEATED), beam_box(Some(3)).unwrap());
    let (_, band) = load.as_held().unwrap();
    let plan = load.as_held().unwrap().0;
    let goal = ends_at(EAST, NORTH);
    for p in [goal.0, goal.1] {
        assert!(gap(&beam, v3(p[0], 0, p[1])) > R, "(a) holds at this slot");
    }
    let post = |p: [i64; 2]| posts().iter().map(|q| gap(q, v3(p[0], 0, p[1]))).min().unwrap();
    // The state: the leader's and the follower's bodies, and which leads (the north one, or the south one).
    let mut count = |name: &str, states: &mut dyn Iterator<Item = ([i64; 2], [i64; 2])>| {
        let (mut tried, mut hits, mut both, mut legal, mut legal_both) = (0, 0, 0, 0, 0);
        let mut least: Option<String> = None;
        for (north, south) in states {
            tried += 1;
            let c = [(north[0] + south[0]) / 2, (north[1] + south[1]) / 2];
            let now = ends_at(c, [north[0] - south[0], north[1] - south[1]]);
            let here = sim::activity::carry::outline(now.0, now.1, &plan);
            if fixed.hit_but(&here, band, &[]).is_some() {
                continue;
            }
            let east = |p: [i64; 2]| [p[0] + 1_000_000, p[1]];
            let stop = stopped(north, goal.0) || stopped(south, goal.1) || stopped(north, east(north)) || stopped(south, east(south));
            if !stop {
                continue;
            }
            for (leader, front) in [(north, true), (south, false)] {
                let ok = post(leader) >= 340_000;
                let clear = swing(&fixed, &load, now, goal, front);
                hits += 1;
                both += usize::from(clear);
                legal += usize::from(ok);
                legal_both += usize::from(ok && clear);
                if ok && clear && least.is_none() {
                    least = Some(format!("north ({}, {}), south ({}, {}), front leads {front}", north[0], north[1], south[0], south[1]));
                }
            }
        }
        println!("MODEL {name}: {tried} states; stopped for the beam (each way of leading) {hits}, of them (c) clear {both}; with the leader 340 mm from each post {legal}, of them (c) clear {legal_both}; the first of those: {least:?}");
    };
    let xs = || (0..=90).map(|k| 4_500_000 + k * 10_000);
    let mut square = xs().flat_map(|x| (-120..=120).map(move |k| ends_at([x, 20_000_000 + k * 5_000], NORTH)));
    count("on their places, square", &mut square);
    let mut turned = xs().step_by(2).flat_map(|x| {
        (-24..=24).flat_map(move |k| {
            (-10..=10).map(move |a: i64| {
                let t = (a as f64 * 2.0).to_radians();
                let d = [(t.sin() * 1e6) as i64, (t.cos() * 1e6) as i64];
                ends_at([x, 20_000_000 + k * 25_000], d)
            })
        })
    });
    count("on their places, turned up to 20 degrees", &mut turned);
    let mut off = xs().step_by(5).flat_map(|x| {
        (-24..=24).flat_map(move |k| {
            (-5..=5).flat_map(move |dx: i64| {
                (-5..=5).flat_map(move |dz: i64| {
                    let (n, s) = ends_at([x, 20_000_000 + k * 25_000], NORTH);
                    let d = [dx * 100_000, dz * 100_000];
                    let by = |p: [i64; 2]| [p[0] + d[0], p[1] + d[1]];
                    let within = d[0] * d[0] + d[1] * d[1] <= 500_000 * 500_000;
                    [(n, by(s)), (by(n), s)].into_iter().filter(move |_| within)
                })
            })
        })
    });
    count("one up to 0.5 m off its place, its load from where both stand", &mut off);
}

/// A crew's goal slot (its node's `F_GOAL`), and each crew's samples: the tick, its middle and its heading.
fn goals(records: &[Vec<u8>]) -> (Vec<(u64, Id, Option<(Id, u64)>)>, Vec<(u64, Id, [i64; 2], [i64; 2])>) {
    let (mut out, mut samples, mut tick) = (Vec::new(), Vec::new(), 0);
    let read = |v: &Value| match v {
        Value::Array(a) if a.len() == 2 => match (read_id(&a[0]).ok(), &a[1]) {
            (Some(bay), Value::Uint(slot)) => Some((bay, *slot)),
            _ => None,
        },
        _ => None,
    };
    const GOAL: u64 = sim::activity::carry::F_GOAL;
    for record in records {
        if sim::recorder::is_input(record) {
            continue;
        }
        let Ok(p) = replica::effects::Part::read(record) else {
            panic!("NO RESULT: a part")
        };
        if let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) {
            tick = *t;
        }
        for e in &p.effects {
            let Body::Changes(cs) = &e.body else { continue };
            for c in cs {
                match &c.change {
                    Change::Set { node, field, to, .. } if *field == GOAL => out.push((tick, *node, read(to))),
                    Change::Create { node, fields, .. } if fields.contains_key(&GOAL) => {
                        out.push((tick, *node, read(&fields[&GOAL])));
                    }
                    Change::Motion(h) => {
                        if let Ok(d) = h.pose.orientation.rotate(Vec3::new(1 << 20, 0, 0)) {
                            let at = h.pose.position;
                            samples.push((tick, h.node, [at.x, at.z], [d.x, d.z]));
                        }
                    }
                    _ => {}
                }
            }
        }
    }
    (out, samples)
}

fn kept_records(log: &Path) -> Vec<Vec<u8>> {
    let Ok(bytes) = std::fs::read(log) else {
        panic!("NO RESULT: the log")
    };
    let Ok(found) = sim::log::recover(&bytes) else {
        panic!("NO RESULT: the log reads")
    };
    found.records.iter().map(|r| r.to_vec()).collect()
}

/// For each hold-up with a beam seated: the slot its crew's goal says, and, from the crew's last sample before it, its
/// ends, how far the load's middle is off the bay's, whether (a) and (c) hold for each way to lead it, to its goal slot
/// with the leader as far from the load's middle as its body is. The load's crew is the one whose last sample is
/// nearest the middle of its two carriers' last places.
fn at_hold_ups(log: &Path) -> (Bay, Vec<(u64, Option<(Id, u64)>, i64, String)>) {
    let (bay, records) = (follow(log), kept_records(log));
    let (said, samples) = goals(&records);
    let (load, fixed, beam) = (load(), bay_boxes(true, SEATED), beam_box(Some(3)).unwrap());
    let mut out = Vec::new();
    for u in bay.ups.iter().filter(|u| !u.beams.is_empty()) {
        let last = |b: &Id| bay.rows[b].iter().rev().find(|r| r.0 < u.tick).expect("NO RESULT: a row").1;
        let [(other, _)] = u.with[..] else {
            panic!("NO RESULT: {} others", u.with.len())
        };
        let (l, f) = (last(&u.leader), last(&other));
        let mid = v3((l.x + f.x) / 2, 0, (l.z + f.z) / 2);
        let mut newest: BTreeMap<Id, (u64, [i64; 2], [i64; 2])> = BTreeMap::new();
        // A crew on the move writes a sample each tick.
        for (t, node, c, d) in samples.iter().filter(|s| s.0 < u.tick && s.0 + 3 >= u.tick) {
            newest.insert(*node, (*t, *c, *d));
        }
        let near = |x: &(&Id, &(u64, [i64; 2], [i64; 2]))| plan_um(v3(x.1.1[0], 0, x.1.1[1]), mid);
        let (crew, (_, c, d)) = newest.iter().min_by_key(near).expect("NO RESULT: a sample");
        let apart = plan_um(v3(c[0], 0, c[1]), mid);
        // The last goal it named: a set-down clears it (`[]`), and its Soul's client keeps it.
        let mut its = said.iter().rev().filter(|g| g.1 == *crew && g.0 <= u.tick).map(|g| g.2);
        let cleared = its.clone().next() == Some(None);
        let goal = its.find(|g| g.is_some()).flatten();
        let now = ends_at(*c, *d);
        let front = len([l.x - now.0[0], l.z - now.0[1]]) < len([l.x - now.1[0], l.z - now.1[1]]);
        let slot = match goal.map(|g| g.1) {
            Some(4 | 6) => Some(EAST),
            Some(3 | 5) => Some([5_428_000, 20_000_000]),
            _ => None,
        };
        let z = if d[1] >= 0 { NORTH } else { [0, -NORTH[1]] };
        let said = slot.map(|s| {
            let along = plan_um(l, v3(c[0], 0, c[1]));
            let to = [along, HALF].map(|far| {
                let side = if front { z[1] } else { -z[1] }.signum();
                let lead = [s[0], s[1] + side * far];
                let v = [0, z[1].signum() * 2 * HALF];
                let to = match front {
                    true => (lead, [lead[0] - v[0], lead[1] - v[1]]),
                    false => ([lead[0] + v[0], lead[1] + v[1]], lead),
                };
                let a = [to.0, to.1].iter().all(|p| gap(&beam, v3(p[0], 0, p[1])) > R);
                let no_posts = swing(&bay_boxes(false, SEATED), &load, now, to, front);
                (far, ("a", a), ("c", swing(&fixed, &load, now, to, front)), ("c with no posts", no_posts))
            });
            format!("{to:?}")
        });
        out.push((
            u.tick,
            goal,
            apart,
            format!(
                "crew {} (its goal since cleared: {cleared}), its middle ({}, {}), {} µm off the bay's middle along z, its heading {d:?}; the leader at its {} end; for the goal slot, with the leader's distance from the load's middle: {said:?}",
                show(*crew),
                c[0],
                c[1],
                c[1] - 20_000_000,
                if front { "front" } else { "back" },
            ),
        ));
    }
    (bay, out)
}

/// KNOWN ANSWERS on #5377's two kept logs (only each seed's `world/world/log` is opened), set before they were read with
/// this: at all 22 hold-ups with a beam seated in seed 1 and both in seed 2, the crew's last named goal is slot 4
/// (`beam_high_r`, as #5377 published) of the bay that holds slot 3's part, and its last sample is within 100 mm of the middle of its
/// carriers' last places.
#[test]
#[ignore = "BAY_KEPT names #5377's kept folder"]
fn way_0_kept() {
    let kept = std::env::var("BAY_KEPT").expect("NO RESULT: BAY_KEPT");
    for (seed, ups) in [("s1", 22), ("s2", 2)] {
        let (_, all) = at_hold_ups(&Path::new(&kept).join(seed).join("world/world/log"));
        assert_eq!(all.len(), ups, "{seed}: hold-ups");
        for (k, (_, goal, apart, _)) in all.iter().enumerate() {
            assert_eq!(goal.map(|g| g.1), Some(4), "{seed}: {k}: the slot");
            assert!(*apart <= 100_000, "{seed}: {k}: {apart} µm");
        }
        println!("KNOWN {seed}: all hold");
    }
}

#[test]
#[ignore = "BAY_RUNS names the four one-bay runs' folder; its known answers must have passed"]
fn way_2_read() {
    let runs = std::env::var("BAY_RUNS").expect("NO RESULT: BAY_RUNS");
    for name in ["f1", "f2", "n1", "n2"] {
        let (bay, all) = at_hold_ups(&Path::new(&runs).join(name).join("world/world/log"));
        println!("{name}: {} hold-ups with a beam seated", all.len());
        for (tick, goal, apart, said) in all {
            let goal = goal.map(|(b, s)| (show(b), s));
            println!("{name}: WAY at {}: goal {goal:?}; its sample is {apart} µm from its carriers' middle; {said}", bay.s(tick));
        }
    }
}
