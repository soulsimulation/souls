//! #5583: no body goes through a part in place, on a served world by Souls' intents. Nothing in the engine is changed
//! here, so a test that fails shows a fault on main. Each part is taken as it is drawn (its entry's bounds, or its
//! drawn boxes), never from the boxes its node carries, since a part with no box is what is tested.
//!
//! A body is exact: a circle of [`HUMAN_RADIUS`] about its feet, from [`BODY_LOW`] to [`BODY_HIGH`] above them. Every
//! logged sample is checked, and the straight line between each two, so a body can't pass through a part between ticks.
//! The check itself is tested ([`the_check_sees_a_body_that_passes_a_part_between_two_samples`]).
//!
//! The test yard's own facts give its loose beams boxes and its frames their braces. The exporter gives loose rack
//! parts none (the Mars camp's), so [`came_with_it`] takes them off: the parts here are shaped as that world's are.
use super::*;
use replica::world_model::show;
use sim::ground::scene::{Xz, slot_points, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS};

/// The bay's middle in [`yard_world`], µm.
const BAY: (i64, i64) = (65 * M, -24 * M);
const BEAM: [i64; 3] = [51, 102, 2743];
const BEAMS: [&str; 4] = ["beam_low_l", "beam_low_r", "beam_high_l", "beam_high_r"];
const FRAMES: [&str; 2] = ["upright_a", "upright_b"];

/// A box of a part where it stands: what it is, its corners on the ground's plan and its heights (µm).
type Part = (String, [Xz; 4], [i64; 2]);

/// The box of part `id` with the middle `at` (its foot at that height) and the size `size`, mm in its own frame.
fn box_of(w: &Seeded, id: Id, what: String, at: [i64; 3], size: [i64; 3]) -> Part {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(id).unwrap(), t.handle(w.ground).unwrap()).unwrap();
    let c = |u: i64, v: i64| {
        let p = Vec3::new(
            at[0] * 1000 + u * size[0] * 500,
            0,
            at[2] * 1000 + v * size[2] * 500,
        );
        let p = x.point(p).unwrap();
        [p.x, p.z]
    };
    let y = x.pos.y + at[1] * 1000;
    (
        what,
        [c(-1, -1), c(1, -1), c(1, 1), c(-1, 1)],
        [y, y + size[1] * 1000],
    )
}

/// The drawn boxes of a frame: its posts and its braces, as its entry's shape lists them.
fn frame_boxes(w: &Seeded, id: Id, what: &str) -> Vec<Part> {
    let file = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/construction/rack_upright.json");
    let entry = json::parse(&std::fs::read_to_string(file).unwrap()).unwrap();
    let shapes = (entry.get("looks"))
        .and_then(|l| l.get("shape"))
        .and_then(|s| s.get("shapes"))
        .and_then(json::Value::arr)
        .expect("the frame's drawn boxes");
    let mm = |s: &json::Value, key: &str| -> [i64; 3] {
        let a = s.get(key).and_then(json::Value::arr).unwrap();
        [0, 1, 2].map(|k| match &a[k] {
            json::Value::Int(n) => *n as i64,
            v => panic!("{key}: {v:?}"),
        })
    };
    (shapes.iter())
        .map(|s| {
            let (at, size) = (mm(s, "at"), mm(s, "size"));
            // A drawn box is about its middle: its foot is half its height under it.
            let part = if size[0] > 500 { "brace" } else { "post" };
            let foot = [at[0], at[1] - size[1] / 2, at[2]];
            box_of(
                w,
                id,
                format!("{what}'s {part}, {} mm up", foot[1]),
                foot,
                size,
            )
        })
        .collect()
}

/// Whether the segment from `a` to `b` comes within `r` (µm) of the segment from `c` to `d`, less than `r`, exactly.
fn near(a: Xz, b: Xz, c: Xz, d: Xz, r: i64) -> bool {
    let cross = |o: Xz, p: Xz, q: Xz| {
        i128::from(p[0] - o[0]) * i128::from(q[1] - o[1])
            - i128::from(p[1] - o[1]) * i128::from(q[0] - o[0])
    };
    let (s1, s2) = (cross(a, b, c).signum(), cross(a, b, d).signum());
    let (s3, s4) = (cross(c, d, a).signum(), cross(c, d, b).signum());
    if s1 * s2 < 0 && s3 * s4 < 0 {
        return true;
    }
    let r2 = i128::from(r).pow(2);
    let point = |p: Xz, u: Xz, v: Xz| {
        let e = [i128::from(v[0] - u[0]), i128::from(v[1] - u[1])];
        let f = [i128::from(p[0] - u[0]), i128::from(p[1] - u[1])];
        let (len2, dot) = (e[0] * e[0] + e[1] * e[1], f[0] * e[0] + f[1] * e[1]);
        if dot <= 0 || len2 == 0 {
            f[0] * f[0] + f[1] * f[1] < r2
        } else if dot >= len2 {
            let g = [f[0] - e[0], f[1] - e[1]];
            g[0] * g[0] + g[1] * g[1] < r2
        } else {
            (f[0] * e[1] - f[1] * e[0]).pow(2) < r2 * len2
        }
    };
    point(a, c, d) || point(b, c, d) || point(c, a, b) || point(d, a, b)
}

/// The parts a body meets on the straight line from its feet at `p` to `q`, itself included.
fn met<'a>(parts: &'a [Part], p: Vec3, q: Vec3) -> impl Iterator<Item = &'a Part> {
    let r = HUMAN_RADIUS * 1000;
    let (lo, hi) = (p.y.min(q.y), p.y.max(q.y));
    let (a, b) = ([p.x, p.z], [q.x, q.z]);
    parts.iter().filter(move |(_, ring, [y0, y1])| {
        *y1 > lo + BODY_LOW * 1000
            && *y0 < hi + BODY_HIGH * 1000
            && (within(ring, a, 0)
                || within(ring, b, 0)
                || (0..4).any(|k| near(a, b, ring[k], ring[(k + 1) % 4], r)))
    })
}

/// Where `body` was on the open ground in each logged part from `from` on, in order.
fn way(w: &Seeded, body: Id, from: usize) -> Vec<Vec3> {
    let all = logged(w);
    (all[from.min(all.len())..].iter())
        .filter_map(|p| match p.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(worldd::bodies::read_row)
        .filter(|(b, pose, _)| *b == body && pose.frame.node == w.ground)
        .map(|(_, pose, _)| pose.position)
        .collect()
}

/// `worldd serve` on `w`, a checkpoint every 2048 bytes when `checkpoints`, and how it says it started.
fn start(w: &Seeded, socket: &Path, checkpoints: bool) -> (Served, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_worldd"));
    c.args(["serve", "--dir"])
        .arg(&w.dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"]);
    if checkpoints {
        c.args(["--checkpoint-every", "2048"]);
    }
    let mut child = c
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let out = child.stdout.take().expect("stdout");
    let err = child.stderr.take().expect("stderr");
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    let s = Served { child, lines };
    let end = Instant::now() + Duration::from_secs(120);
    let mut how = String::new();
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let l = s.lines.recv_timeout(left).expect("listening");
        if l.starts_with("restart: ") {
            how = l;
        } else if l.starts_with("listening ") {
            return (s, how);
        }
    }
}

/// How the world was started before a walk.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Start {
    Live,
    Log,
    Checkpoint,
}

/// Soul `soul` walks to `from`, then to `to`, and the parts of `parts` its body met on the second walk: each once, with
/// where it first met it. The answer to the second walk too. `sequence` is past every one the Soul has used.
fn walked_into(
    (w, socket): (&Seeded, &Path),
    (soul, sequence): (Id, u64),
    (from, to): (Vec3, Vec3),
    parts: &[Part],
) -> (Got, Vec<String>) {
    let mut hand = Hand::new(socket, w, soul);
    hand.sequence = sequence;
    hand.walk_to(w.ground, from);
    let got = socket_end(&mut hand.s);
    assert_eq!(got.kind, 1, "to where the walk starts: {got:?}");
    let body = body_of(w, soul);
    let mark = logged(w).len();
    hand.walk_to(w.ground, to);
    let got = socket_end(&mut hand.s);
    let rows = way(w, body, mark);
    assert!(rows.len() > 1, "the walk was logged: {got:?}");
    let mut out: Vec<String> = Vec::new();
    for pair in rows.windows(2) {
        for (what, ..) in met(parts, pair[0], pair[1]) {
            if !out.iter().any(|o| o.starts_with(what.as_str())) {
                out.push(format!("{what}, at {:?}", pair[1]));
            }
        }
    }
    (got, out)
}

/// Walks across the bay through its beams, and along it between its frames' posts: live, then after a restart from the
/// log alone, then after one from a checkpoint. Every part met, by walk and start. Each restart is the kind it says.
fn walks_through(
    w: &Seeded,
    d: &Path,
    live: Served,
    beams: &[Part],
    frames: &[Part],
) -> Vec<String> {
    let (x, z) = BAY;
    let across = (v3(x - 3 * M, 0, z), v3(x + 3 * M, 0, z));
    let along = (v3(x, 0, z - 5 * M), v3(x, 0, z + 5 * M));
    let mut out = Vec::new();
    let mut served = live;
    for (k, how) in [Start::Live, Start::Log, Start::Checkpoint]
        .into_iter()
        .enumerate()
    {
        let socket = match how {
            Start::Live => d.join("s"),
            _ => d.join(format!("s{k}")),
        };
        if how != Start::Live {
            drop(served);
            let (s, said) = start(w, &socket, true);
            println!("{how:?}: {said}");
            let from = match how {
                Start::Checkpoint => "restart: checkpoint Some(",
                _ => "restart: checkpoint None",
            };
            assert!(said.starts_with(from), "{how:?}: {said}");
            served = s;
        }
        for (n, (name, ends, parts)) in [
            ("across its beams", across, beams),
            ("between its frames' posts", along, frames),
        ]
        .into_iter()
        .enumerate()
        {
            let sequence = 1_000 * (2 * k + n + 1) as u64;
            let (got, hits) = walked_into((w, &socket), (w.souls[0], sequence), ends, parts);
            println!(
                "{how:?}, {name}: {} {} {}; met {hits:?}",
                got.kind, got.reason, got.detail
            );
            out.extend(hits.iter().map(|h| format!("{how:?}, {name}: {h}")));
        }
        if how == Start::Log {
            // The next start is from a checkpoint: one was taken while this one served.
            let end = Instant::now() + Duration::from_secs(30);
            let taken = || {
                std::fs::read_dir(w.dir.join("checkpoints"))
                    .is_ok_and(|mut files| files.next().is_some())
            };
            while !taken() {
                assert!(Instant::now() < end, "a checkpoint is taken");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    drop(served);
    out
}

/// What [`walks_through`] met, as the test's failure. `boxed` says which parts' nodes carry boxes, for reading.
fn none_met(hits: &[String], boxed: &str) {
    assert!(
        hits.is_empty(),
        "{} times a body met a part in place ({boxed}):\n{}",
        hits.len(),
        hits.join("\n")
    );
}

/// How many boxes a node carries (field 12), none when it has no such field.
fn boxes_on(w: &Seeded, id: Id) -> Option<usize> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    match t.node(t.handle(id).unwrap()).unwrap().fields().get(&12) {
        Some(Value::Array(r)) => Some(r.len()),
        _ => None,
    }
}

/// [`yard_world`]'s facts with its rack bay built, its parts shaped as the exporter gives the Mars camp's: its beams
/// with no boxes, its frames with their two posts alone.
fn came_with_it(facts: &str, slots: &BTreeMap<String, u64>) -> String {
    let mut f = json::parse(facts).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let built = [
        ("yard-frame-1", "upright_a", [0, 0, -1_448]),
        ("yard-frame-2", "upright_b", [0, 0, 1_448]),
        ("yard-beam-1", "beam_low_l", [-572, 254, 0]),
        ("yard-beam-2", "beam_low_r", [572, 254, 0]),
        ("yard-beam-3", "beam_high_l", [-572, 863, 0]),
        ("yard-beam-4", "beam_high_r", [572, 863, 0]),
    ];
    for (k, v) in top.iter_mut() {
        let ("things", json::Value::Arr(a)) = (k.as_str(), v) else {
            continue;
        };
        for t in a.iter_mut() {
            let json::Value::Obj(o) = t else { continue };
            let Some((id, slot, p)) = o.iter().find_map(|(k, v)| match (k.as_str(), v) {
                ("id", json::Value::Str(id)) => built.iter().find(|b| b.0 == id.as_str()),
                _ => None,
            }) else {
                continue;
            };
            let frame = id.contains("frame");
            o.retain(|(k, _)| {
                !["parent", "pose", "slot"].contains(&k.as_str()) && (frame || k != "solids")
            });
            for (k, v) in o.iter_mut() {
                if let ("solids", json::Value::Arr(rows)) = (k.as_str(), v) {
                    rows.truncate(2);
                }
            }
            o.push(("parent".into(), json::Value::s("site-bay")));
            o.push((
                "pose".into(),
                json::Value::Arr([p[0], p[1], p[2], 0].map(num).to_vec()),
            ));
            o.push((
                "slot".into(),
                json::Value::Obj(vec![("n".into(), num(slots[*slot] as i64))]),
            ));
        }
    }
    f.to_json()
}

/// The check itself: two samples either side of a beam, far enough apart that neither meets it, are still seen to pass
/// through it, and a body that passes 1 µm beyond its radius, or under it with 1.8 m left, is not.
#[test]
fn the_check_sees_a_body_that_passes_a_part_between_two_samples() {
    let ring = [[-25_000, -M], [25_000, -M], [25_000, M], [-25_000, M]];
    let beam = |y: i64| vec![("beam".to_owned(), ring, [y, y + 102_000])];
    let r = HUMAN_RADIUS * 1000;
    let hits = |parts: &[Part], p: Vec3, q: Vec3| met(parts, p, q).count();
    let (p, q) = (v3(-400_000, 0, 0), v3(400_000, 0, 0));
    let low = beam(863_000);
    assert_eq!(
        (hits(&low, p, p), hits(&low, q, q)),
        (0, 0),
        "neither sample meets it"
    );
    assert_eq!(hits(&low, p, q), 1, "the line between them does");
    let beside = |gap: i64| (v3(25_000 + gap, 0, -2 * M), v3(25_000 + gap, 0, 2 * M));
    let (a, b) = beside(r);
    assert_eq!(hits(&low, a, b), 0, "touching it along its side");
    let (a, b) = beside(r - 1);
    assert_eq!(hits(&low, a, b), 1, "1 µm nearer");
    assert_eq!(hits(&beam(1_800_000), p, q), 0, "under it, 1.8 m left");
    assert_eq!(hits(&beam(1_799_999), p, q), 1, "under it, 1 µm less");
    assert_eq!(hits(&beam(0), p, q), 0, "over it, lying down");
}

/// A built rack bay the world came with: a Soul's walk across it goes round its beams, and one along it goes round its
/// frames, whose braces close the way between their posts. Live, and after each kind of restart.
#[test]
fn no_walk_goes_through_the_parts_a_world_came_with() {
    let d = scratch("pipcame");
    let (facts, slots) = yard_world(&d);
    let facts = came_with_it(&facts, &slots);
    let im = import_eden::load(&facts).unwrap();
    let w = seed_entries(&d, &facts, 1, (58, -20), Some(&d.join("entries")));
    let (s, _) = start(&w, &d.join("s"), false);
    let beams: Vec<Part> = (1..=4)
        .map(|k| {
            let id = im.nodes[&format!("yard-beam-{k}")];
            assert_eq!(boxes_on(&w, id), None, "a beam as the exporter gives it");
            box_of(&w, id, BEAMS[k - 1].to_owned(), [0; 3], BEAM)
        })
        .collect();
    let frames: Vec<Part> = (1..=2)
        .flat_map(|k| {
            let id = im.nodes[&format!("yard-frame-{k}")];
            assert_eq!(boxes_on(&w, id), Some(2), "a frame's two posts");
            frame_boxes(&w, id, FRAMES[k - 1])
        })
        .collect();
    let hits = walks_through(&w, &d, s, &beams, &frames);
    none_met(&hits, "its beams carry no box, its frames two each");
}

/// The same for a bay whose parts a creator placed.
#[test]
fn no_walk_goes_through_the_parts_a_creator_placed() {
    let d = scratch("pipplaced");
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 1, (58, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa7);
    static_creator(&w, creator_id);
    let bay = import_eden::load(&facts).unwrap().nodes["site-bay"];
    let (s, _) = start(&w, &d.join("s"), false);
    let names = placed(&w, &d.join("s"), actor, |rules| {
        (FRAMES.iter().map(|s| ("mars:rack_upright", s)))
            .chain(BEAMS.iter().map(|s| ("mars:rack_beam", s)))
            .enumerate()
            .map(|(k, (kind, slot))| into(k as u64 + 1, rules, kind, bay, slots[*slot]))
            .collect()
    });
    let frames: Vec<Part> = (1..=2)
        .flat_map(|k| frame_boxes(&w, names[&k], FRAMES[k as usize - 1]))
        .collect();
    let beams: Vec<Part> = (3..=6)
        .map(|k| {
            box_of(
                &w,
                names[&k],
                BEAMS[k as usize - 3].to_owned(),
                [0; 3],
                BEAM,
            )
        })
        .collect();
    let boxed = format!(
        "boxes on the frames and beams: {:?}",
        (1..=6).map(|k| boxes_on(&w, names[&k])).collect::<Vec<_>>()
    );
    let hits = walks_through(&w, &d, s, &beams, &frames);
    none_met(&hits, &boxed);
}

/// A creator's batch on the world at `socket`, asked again while it is stale: the names it gave.
fn placed(
    w: &Seeded,
    socket: &Path,
    actor: Actor,
    ops: impl Fn(&replica::tree::Rules) -> Vec<Op>,
) -> BTreeMap<u64, Id> {
    let (_, rules) = served_copy(w);
    let ops = ops(&rules);
    let mut s = connect_socket(socket);
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut planned = 0;
    for sequence in 1.. {
        let bytes = edit_batch_intent(w, actor, sequence, planned, ops.clone());
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        let got = socket_answer(&mut s);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "placed: {got:?}");
            return got.names;
        }
    }
    unreachable!()
}

/// The full name of the served kind `plain`.
fn full_kind(rules: &replica::tree::Rules, plain: &str) -> Name {
    let kind = (rules.kinds.keys())
        .find(|k| k.starts_with(&format!("{plain}@")))
        .unwrap_or_else(|| panic!("the kind {plain}"));
    Name::new(kind).unwrap()
}

fn into(name: u64, rules: &replica::tree::Rules, kind: &str, holder: Id, slot: u64) -> Op {
    Op::Place {
        name,
        kind: full_kind(rules, kind),
        parent: Ref::Node(holder),
        at: Spot {
            slot: Some(slot),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

fn on_ground(name: u64, w: &Seeded, kind: Name, at: Vec3) -> Op {
    Op::Place {
        name,
        kind,
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// A beam a crew takes and puts in its bay: a third Soul's walk across the bay goes round it, live and after a restart
/// from the log.
#[test]
fn no_walk_goes_through_a_beam_a_crew_took_and_put() {
    const REACH: i64 = 1_097_000 + 350_000;
    // Beside the bay's east mouth, where a crew puts a beam in from (as `carry_round` carries one to).
    let (bx, bz) = (54 * M, -25 * M);
    let x = bx + 572_000 + 450_000;
    let mut c = stand_crew_by("piptook", 3, Some((54, -25)), &|_| {}, &mut |edit, y| {
        let bay = y.bay.unwrap();
        let ops = (FRAMES.iter().map(|s| ("mars:rack_upright", s)))
            .chain(BEAMS[..3].iter().map(|s| ("mars:rack_beam", s)))
            .enumerate()
            .map(|(k, (kind, slot))| into(k as u64 + 1, y.rules, kind, bay, y.slots[*slot]))
            .collect();
        edit(ops);
        let kind = full_kind(y.rules, "mars:rack_beam");
        let beam = edit(vec![on_ground(1, y.w, kind, v3(x, 0, bz))])[&1];
        Some((beam, v3(x, 0, bz - REACH), v3(x, 0, bz + REACH)))
    });
    let (bay, beam, crew) = (c.bay.unwrap(), c.fa, c.crew);
    let slot = c.slots["beam_high_r"];
    let put = BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slot))]);
    let got = c.hands[0].act("part:put", crew, put);
    assert_eq!(got.kind, 1, "the beam is put in: {got:?}");
    assert_eq!(where_is(&c.w, beam).0, Some(bay), "in the bay");
    let at = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        let (b, g) = (t.handle(bay).unwrap(), t.handle(c.g).unwrap());
        (slot_points(t, b, g).unwrap().into_iter())
            .find(|(n, _)| *n == slot)
            .unwrap()
            .1
    };
    println!(
        "{} put at {at:?}; boxes on it: {:?}",
        show(beam),
        boxes_on(&c.w, beam)
    );
    for k in [0, 1] {
        let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
    }
    let parts = [box_of(&c.w, beam, "the beam put in".into(), [0; 3], BEAM)];
    let d = c.w.dir.parent().unwrap().to_owned();
    let ends = (v3(bx - 3 * M, 0, bz), v3(bx + 3 * M, 0, bz));
    let StandCrew { w, _s, hands, .. } = c;
    let mut hits = Vec::new();
    let soul = w.souls[2];
    let (got, met) = walked_into((&w, &d.join("s")), (soul, 1_000), ends, &parts);
    println!(
        "live: {} {} {}; met {met:?}",
        got.kind, got.reason, got.detail
    );
    hits.extend(met.into_iter().map(|h| format!("live: {h}")));
    drop((hands, _s));
    let socket = d.join("s1");
    let (s, said) = start(&w, &socket, false);
    println!("restarted: {said}");
    assert!(said.starts_with("restart: checkpoint None"), "{said}");
    let (got, met) = walked_into((&w, &socket), (soul, 2_000), ends, &parts);
    println!(
        "restarted: {} {} {}; met {met:?}",
        got.kind, got.reason, got.detail
    );
    hits.extend(met.into_iter().map(|h| format!("restarted: {h}")));
    drop(s);
    none_met(&hits, "the beam was placed by a creator, taken and put");
}

/// A crate a creator places, which a Soul's form takes (the audit's point 3, with a thing that has a box on main).
const CRATE: &str = r#"{"format": "souls-entry/1", "kind": "yard:crate", "owner": "thing",
  "geometry": {"bounds_mm": [600, 800, 600]},
  "forms": {"take": {"who": "anyone", "starts": "act", "needs": [{"need": "hand", "free": true}],
    "steps": [{"step": "take"}],
    "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}},
  "motion": {"how": "one_hand"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// Once a Soul's form has taken a boxed thing away, the ground where it stood is open to every walk, the same live as
/// after a restart from the log and from a checkpoint. Only the place it was taken from is tested. Its put isn't: a
/// form's put of a boxed thing at body height, where a body stands, is for the redesign.
#[test]
fn the_ground_a_form_takes_a_thing_from_is_open_live_as_after_a_restart() {
    let d = scratch("pipform");
    let (facts, _) = yard_world(&d);
    std::fs::write(d.join("entries/crate.json"), CRATE).unwrap();
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa6);
    static_creator(&w, creator_id);
    let (mut served, _) = start(&w, &d.join("s"), false);
    let at = v3(54 * M, 0, -28 * M);
    let crate_ = placed(&w, &d.join("s"), actor, |rules| {
        vec![on_ground(1, &w, full_kind(rules, "yard:crate"), at)]
    })[&1];
    assert_eq!(boxes_on(&w, crate_), Some(1), "the crate's box");
    let mut taker = Hand::new(&d.join("s"), &w, w.souls[0]);
    taker.walk_to(w.ground, v3(at.x - 800_000, 0, at.z));
    let got = socket_end(&mut taker.s);
    assert_eq!(got.kind, 1, "beside the crate: {got:?}");
    let got = taker.act("yard:take", crate_, BTreeMap::new());
    assert_eq!(got.kind, 1, "the crate taken: {got:?}");
    let body = body_of(&w, w.souls[0]);
    assert_eq!(where_is(&w, crate_).0, Some(body), "in the Soul's hand");
    // The taker out of the way, then the other Soul to where the crate stood, from 3 m east of it each time.
    taker.walk_to(w.ground, v3(at.x - 4 * M, 0, at.z));
    let got = socket_end(&mut taker.s);
    assert_eq!(got.kind, 1, "out of the way: {got:?}");
    drop(taker);
    let mut ends = Vec::new();
    for (k, how) in [Start::Live, Start::Log, Start::Checkpoint]
        .into_iter()
        .enumerate()
    {
        let socket = match how {
            Start::Live => d.join("s"),
            _ => d.join(format!("s{k}")),
        };
        if how != Start::Live {
            drop(served);
            let (s, said) = start(&w, &socket, true);
            println!("{how:?}: {said}");
            assert_eq!(
                said.starts_with("restart: checkpoint Some("),
                how == Start::Checkpoint,
                "{how:?}: {said}"
            );
            served = s;
        }
        let from = v3(at.x + 3 * M, 0, at.z);
        let (got, _) = walked_into(
            (&w, &socket),
            (w.souls[1], 1_000 * (k as u64 + 1)),
            (from, at),
            &[],
        );
        let p = body_at(&w, body_of(&w, w.souls[1]));
        let off = apart_mm(p, at);
        println!(
            "{how:?}: {} {} {}; {off} mm from where the crate stood",
            got.kind, got.reason, got.detail
        );
        ends.push((how, got.kind, got.reason, off));
        if how == Start::Log {
            let end = Instant::now() + Duration::from_secs(30);
            while !std::fs::read_dir(w.dir.join("checkpoints"))
                .is_ok_and(|mut files| files.next().is_some())
            {
                assert!(Instant::now() < end, "a checkpoint is taken");
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    }
    drop(served);
    assert!(
        ends.iter()
            .all(|(_, kind, _, off)| *kind == 1 && *off <= 50),
        "each walk ends where the crate stood: {ends:?}"
    );
}

/// Every entry of the library, one folder deep, as [`served_copy`] reads the entries a world was seeded with.
fn library(from: &Path, to: &Path) {
    for e in std::fs::read_dir(from).unwrap().flatten() {
        let p = e.path();
        if p.is_dir() {
            library(&p, to);
        } else if p.extension().is_some_and(|x| x == "json") {
            let folder = from.file_name().unwrap().to_string_lossy().into_owned();
            let name = p.file_name().unwrap().to_string_lossy().into_owned();
            std::fs::copy(&p, to.join(format!("{folder}-{name}"))).unwrap();
        }
    }
}

/// The Mars camp itself, from its exported facts (`MARS_CAMP_FACTS`): its two frames stand in its frame stand, and a
/// Soul's walk between their posts, whose braces are drawn, goes round them. Live, and after a restart from the log.
#[test]
#[ignore = "needs the Mars camp's facts file (MARS_CAMP_FACTS; sim's tests/loading_yard.rs)"]
fn no_walk_goes_through_the_frames_the_mars_camp_came_with() {
    let facts = std::env::var("MARS_CAMP_FACTS").expect("MARS_CAMP_FACTS");
    let facts = std::fs::read_to_string(facts).expect("the Mars camp's facts");
    let d = scratch("pipcamp");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    library(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"),
        &entries,
    );
    let w = seed_entries(&d, &facts, 1, (-6, 14), Some(&entries));
    let (mut served, _) = start(&w, &d.join("s"), false);
    let ids: Vec<Id> = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let mut all = vec![t.root()];
        let mut k = 0;
        while k < all.len() {
            all.extend(t.children(all[k]).unwrap_or(&[]).iter().copied());
            k += 1;
        }
        (all.into_iter().filter_map(|h| t.node(h)))
            .filter(|n| {
                import_eden::entry_name(n.kind().as_str(), n.fields()) == "mars:rack_upright"
            })
            .map(|n| n.id())
            .collect()
    };
    assert_eq!(ids.len(), 2, "the camp's two frames");
    let parts: Vec<Part> = (ids.iter().enumerate())
        .flat_map(|(k, id)| {
            println!("frame {}: boxes on it {:?}", k + 1, boxes_on(&w, *id));
            frame_boxes(&w, *id, &format!("frame {}", k + 1))
        })
        .collect();
    let at = where_is(&w, ids[0]).2;
    let ends = (v3(at.x, 0, at.z - 3 * M), v3(at.x, 0, at.z + 3 * M));
    let mut hits = Vec::new();
    for (k, socket) in [d.join("s"), d.join("s1")].into_iter().enumerate() {
        if k == 1 {
            drop(served);
            let (s, said) = start(&w, &socket, false);
            assert!(said.starts_with("restart: checkpoint None"), "{said}");
            served = s;
        }
        let sequence = 1_000 * (k as u64 + 1);
        let (got, met) = walked_into((&w, &socket), (w.souls[0], sequence), ends, &parts);
        let when = ["live", "restarted"][k];
        println!(
            "{when}: {} {} {}; met {met:?}",
            got.kind, got.reason, got.detail
        );
        hits.extend(met.into_iter().map(|h| format!("{when}: {h}")));
    }
    drop(served);
    none_met(&hits, "the Mars camp's own frames");
}
