//! #5583: no body goes through a part in place, on a served world by Souls' intents. Nothing in the engine is changed
//! here, so a test that fails shows a fault on main. Each part is taken as it is drawn (its entry's bounds, or its
//! drawn boxes), never from the boxes its node carries, since a part with no box is what is tested.
//!
//! A body is exact: a circle of [`HUMAN_RADIUS`] about its feet, from [`BODY_LOW`] to [`BODY_HIGH`] above them. The
//! log holds a walking body about every 0.2 s (every fourth tick), not every tick. Every body it holds is checked, and
//! the straight line between each two, so a body can't pass through a part between them. Where a body was on a tick
//! the log leaves out is taken to be on that line; that isn't checked here.
//! The check itself is tested ([`the_check_sees_a_body_that_passes_a_part_between_two_samples`]).
//!
//! The test yard's own facts give its loose beams boxes and its frames their braces. The exporter gives loose rack
//! parts none (the Mars camp's), so [`came_with_it`] takes them off: the parts here are shaped as that world's are.
//!
//! **Facts** each test uses, and what it is expected to do on main. A test meant to fail has shown nothing until it
//! fails for the reason it names.
//!
//! | Test | Facts | On main |
//! |---|---|---|
//! | the check itself | none | passes (a guard) |
//! | parts a world came with | the yard's, changed to look like the Mars camp's | fails: beams, then braces |
//! | parts a creator placed | the yard's; a creator places the parts | fails: beams, then braces |
//! | a 2x4 or a rail a world came with | the yard's, with this test's own trestles | fails at 0.7 m |
//! | a rail 2 m up | the same | passes (a guard) |
//! | a beam a crew took and put | the yard's; a creator places the beam | fails |
//! | the same for a beam the world came with | the yard's, that beam given no box | fails |
//! | the ground a form takes a thing from | the yard's; a creator places the crate | fails live, not after a restart |
//! | a Soul where a form's put stands a thing | the yard's; a creator places the crate and peg | not known |
//! | the Mars camp's own frames | the real Mars camp's, exported | fails: braces |
use super::*;
use replica::world_model::show;
use sim::ground::scene::{Xz, within, xform_to};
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
        for (what, ring, [y0, y1]) in met(parts, pair[0], pair[1]) {
            if !out.iter().any(|o| o.starts_with(what.as_str())) {
                out.push(format!(
                    "{what}: the body's feet from {:?} to {:?} µm; the part at {ring:?}, {y0} to {y1} µm up",
                    pair[0], pair[1]
                ));
            }
        }
    }
    (got, out)
}

/// The stopped world with no checkpoint left, so that its next start is from its log alone. Its seed leaves one
/// (checkpoint 1), as a full replay in `serve.rs` takes its own away.
fn log_only(w: &Seeded) {
    let checkpoints = w.dir.join("checkpoints");
    if checkpoints.exists() {
        std::fs::remove_dir_all(checkpoints).unwrap();
    }
}

/// Runs `each` on the world live (served by `live` on `<d>/s`), after a restart from the log alone, then after one from
/// a checkpoint (taken while the second serves), and asserts which kind each restart was. `each` is given the start,
/// its number (0, 1, 2) and the socket.
fn in_each_start(w: &Seeded, d: &Path, live: Served, mut each: impl FnMut(Start, u64, &Path)) {
    let mut served = Some(live);
    for (k, how) in (0..).zip([Start::Live, Start::Log, Start::Checkpoint]) {
        let mut socket = d.join("s");
        if how != Start::Live {
            drop(served.take());
            if how == Start::Log {
                log_only(w);
            }
            socket = d.join(format!("s{k}"));
            let (s, said) = start(w, &socket, true);
            println!("{how:?}: {said}");
            let from = match how {
                Start::Checkpoint => "restart: checkpoint Some(",
                _ => "restart: checkpoint None",
            };
            assert!(said.starts_with(from), "{how:?}: {said}");
            served = Some(s);
        }
        each(how, k, &socket);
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
}

/// Walks across the bay through its beams, and along it between its frames' posts, in each start
/// ([`in_each_start`]): every part met, by walk and start.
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
    in_each_start(w, d, live, |how, k, socket| {
        for (n, name, ends, parts) in [
            (1, "across its beams", across, beams),
            (2, "between its frames' posts", along, frames),
        ] {
            let soul = (w.souls[0], 1_000 * (2 * k + n));
            let (got, hits) = walked_into((w, socket), soul, ends, parts);
            println!(
                "{how:?}, {name}: {} {} {}; met {hits:?}",
                got.kind, got.reason, got.detail
            );
            out.extend(hits.iter().map(|h| format!("{how:?}, {name}: {h}")));
        }
    });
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

/// Shows: the parts a world came with are in no walk, nor are a frame's braces. Facts: the yard's, changed by
/// [`came_with_it`]. Expected on main: fails, live and after both restarts.
///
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

/// Shows: a low part a creator places has no box, and a frame has none for its braces. Facts: the yard's; the creator
/// places the parts. Expected on main: fails, live and after both restarts.
///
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

/// Shows: a part a crew takes and puts still has no box. Facts: the yard's; a creator places the beam. Expected on
/// main: fails, live and after both restarts.
#[test]
fn no_walk_goes_through_a_beam_a_crew_took_and_put() {
    took_and_put("piptook", false);
}

/// Shows: the same for a part the world came with. Facts: the yard's, one loose beam moved and given no box, as the
/// exporter gives the Mars camp's. Expected on main: fails, live and after both restarts.
#[test]
fn no_walk_goes_through_a_beam_the_world_came_with_that_a_crew_took_and_put() {
    took_and_put("piptookc", true);
}

/// The yard's facts with its loose beam `id` at (x, z) mm and no box.
fn unboxed_at(text: &str, id: &str, [x, z]: [i64; 2]) -> String {
    let mut f = json::parse(text).unwrap();
    let json::Value::Arr(things) = field(&mut f, "things") else {
        panic!("things")
    };
    let beam = (things.iter_mut())
        .find(|t| t.get("id").and_then(json::Value::str) == Some(id))
        .expect("the loose beam");
    let pose = [x, 0, z, 0].map(|v| json::Value::Int(i128::from(v)));
    *field(beam, "pose") = json::Value::Arr(pose.to_vec());
    if let json::Value::Obj(o) = beam {
        o.retain(|(k, _)| k != "solids");
    }
    f.to_json()
}

/// A beam a crew takes and puts in its bay, one the world came with (`came`) or one a creator placed: a third Soul's
/// walk across the bay goes round it, live and after a restart from the log alone and one from a checkpoint.
fn took_and_put(tag: &str, came: bool) {
    const REACH: i64 = 1_097_000 + 350_000;
    const LOOSE: &str = "yard-beam-4";
    // Beside the bay's east mouth, where a crew puts a beam in from (as `carry_round` carries one to).
    let (bx, bz) = (54 * M, -25 * M);
    let x = bx + 572_000 + 450_000;
    let facts = |text: String| match came {
        true => unboxed_at(&text, LOOSE, [x / 1000, bz / 1000]),
        false => text,
    };
    let mut build = |edit: &mut PlaceEdit<'_>, y: Yard<'_>| {
        let bay = y.bay.unwrap();
        let ops = (FRAMES.iter().map(|s| ("mars:rack_upright", s)))
            .chain(BEAMS[..3].iter().map(|s| ("mars:rack_beam", s)))
            .enumerate()
            .map(|(k, (kind, slot))| into(k as u64 + 1, y.rules, kind, bay, y.slots[*slot]))
            .collect();
        edit(ops);
        let beam = if came {
            let text = std::fs::read_to_string(y.w.dir.parent().unwrap().join("facts.json"));
            import_eden::load(&text.unwrap()).unwrap().nodes[LOOSE]
        } else {
            let kind = full_kind(y.rules, "mars:rack_beam");
            edit(vec![on_ground(1, y.w, kind, v3(x, 0, bz))])[&1]
        };
        Some((beam, v3(x, 0, bz - REACH), v3(x, 0, bz + REACH)))
    };
    let mut c = stand_crew_on(tag, 3, Some((54, -25)), &facts, &|_| {}, &mut build);
    let (bay, beam, crew) = (c.bay.unwrap(), c.fa, c.crew);
    let before = boxes_on(&c.w, beam);
    let slot = c.slots["beam_high_r"];
    let put = BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slot))]);
    let got = c.hands[0].act("part:put", crew, put);
    assert_eq!(got.kind, 1, "the beam is put in: {got:?}");
    let (parent, in_slot, at) = where_is(&c.w, beam);
    assert_eq!((parent, in_slot), (Some(bay), Some(slot)), "in its slot");
    let boxed = boxes_on(&c.w, beam);
    println!(
        "{} put at {at:?}; boxes: {before:?}, then {boxed:?}",
        show(beam)
    );
    for k in [0, 1] {
        let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
    }
    let parts = [box_of(&c.w, beam, "the beam put in".into(), [0; 3], BEAM)];
    let d = c.w.dir.parent().unwrap().to_owned();
    let ends = (v3(bx - 3 * M, 0, bz), v3(bx + 3 * M, 0, bz));
    let StandCrew { w, _s, hands, .. } = c;
    drop(hands);
    let mut hits = Vec::new();
    in_each_start(&w, &d, _s, |how, k, socket| {
        let soul = (w.souls[2], 1_000 * (k + 1));
        let (got, met) = walked_into((&w, socket), soul, ends, &parts);
        println!(
            "{how:?}: {} {} {}; met {met:?}",
            got.kind, got.reason, got.detail
        );
        hits.extend(met.into_iter().map(|h| format!("{how:?}: {h}")));
    });
    none_met(&hits, &format!("boxes on the beam put in: {boxed:?}"));
}

/// A crate a creator places, which a Soul's form takes (the audit's point 3, with a thing that has a box on main).
const CRATE: &str = r#"{"format": "souls-entry/1", "kind": "yard:crate", "owner": "thing",
  "geometry": {"bounds_mm": [600, 800, 600]},
  "forms": {"take": {"who": "anyone", "starts": "act", "needs": [{"need": "hand", "free": true}],
    "steps": [{"step": "take"}],
    "effects": [{"change": "reparent", "what": "this", "into": "actor_hand", "event": "taken"}]}},
  "motion": {"how": "one_hand"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// Shows: a form's take cuts no ground again, with a thing that has a box on main. Facts: the yard's; the creator
/// places the crate. Expected on main: fails live (its old cut stays) and not after a restart.
///
/// Once a Soul's form has taken a boxed thing away, the ground where it stood is open to every walk, the same live as
/// after a restart from the log and from a checkpoint. The form's put has its own test.
#[test]
fn the_ground_a_form_takes_a_thing_from_is_open_live_as_after_a_restart() {
    let d = scratch("pipform");
    let (facts, _) = yard_world(&d);
    std::fs::write(d.join("entries/crate.json"), CRATE).unwrap();
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa6);
    static_creator(&w, creator_id);
    let (served, _) = start(&w, &d.join("s"), false);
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
    in_each_start(&w, &d, served, |how, k, socket| {
        let from = v3(at.x + 3 * M, 0, at.z);
        // Its own walks: one to where the crate stood may be refused before anyone moves, which is an answer here
        // ([`walked_into`] takes only walks that were walked).
        let mut hand = Hand::new(socket, &w, w.souls[1]);
        hand.sequence = 1_000 * (k + 1);
        hand.walk_to(w.ground, from);
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "to 3 m east of it: {got:?}");
        hand.walk_to(w.ground, at);
        let got = socket_end(&mut hand.s);
        let p = body_at(&w, body_of(&w, w.souls[1]));
        let off = apart_mm(p, at);
        println!(
            "{how:?}: {} {} {}; its feet at {p:?}, {off} mm from where the crate stood, {at:?}",
            got.kind, got.reason, got.detail
        );
        ends.push((how, got.kind, got.reason, p, off));
    });
    assert!(
        ends.iter()
            .all(|(_, kind, _, _, off)| *kind == 1 && *off <= 50),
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

/// Shows: a frame's braces are in no walk, in a world people make today. Facts: the real Mars camp's, whose hash it
/// prints. Expected on main: fails, live and after the restart.
///
/// The Mars camp itself, from its exported facts (`MARS_CAMP_FACTS`): its two frames stand in its frame stand, and a
/// Soul's walk between their posts, whose braces are drawn, goes round them. Live, and after a restart from the log.
#[test]
#[ignore = "needs the Mars camp's facts file (MARS_CAMP_FACTS; sim's tests/loading_yard.rs)"]
fn no_walk_goes_through_the_frames_the_mars_camp_came_with() {
    let facts = std::env::var("MARS_CAMP_FACTS").expect("MARS_CAMP_FACTS");
    let facts = std::fs::read_to_string(facts).expect("the Mars camp's facts");
    println!(
        "the Mars camp's facts: sha256 {}",
        replica::encode::to_hex(&replica::ids::sha256(facts.as_bytes()))
    );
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
            log_only(&w);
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

/// Two legs 3.5 m apart and a place for a part `up` mm up between them, as `carry_round`'s trestle has. Its own kind.
fn trestle_entry(name: &str, up: i64, part: &str) -> String {
    format!(
        r#"{{"format": "souls-entry/1", "kind": "yard:{name}", "owner": "thing",
  "slots": {{"top": {{"admits": "thing", "kinds": ["{part}"], "most": 1, "at_mm": [0, {up}, 0]}}}},
  "geometry": {{"under": "open", "bounds_mm": [120, 900, 3620],
               "solids_mm": [[0, -1750, 60, 60, 0, 0, 900], [0, 1750, 60, 60, 0, 0, 900]]}},
  "motion": {{"how": "fixed"}}, "loose": {{"ever": true}}, "text": {{"card": "card"}}, "card": {{"text": "card"}}}}"#
    )
}

/// A trestle: its name, how far up its part is (mm), the part's kind, size (mm) and turn (millidegrees), and where the
/// trestle stands (x and z, mm). Each part lies along z, so a walk along x goes straight at its middle.
type Trestle = (&'static str, i64, &'static str, [i64; 3], i64, [i64; 2]);
const TRESTLES: [Trestle; 3] = [
    (
        "trestle_a",
        700,
        "mars:two_by_four",
        [1829, 89, 38],
        90_000,
        [54_000, -32_000],
    ),
    (
        "trestle_b",
        700,
        "mars:timber_rail",
        [100, 100, 3100],
        0,
        [54_000, -40_000],
    ),
    (
        "trestle_c",
        2_000,
        "mars:timber_rail",
        [100, 100, 3100],
        0,
        [54_000, -48_000],
    ),
];

/// A world that came with [`TRESTLES`], each holding its part, the parts with no boxes as the exporter gives them: the
/// world, what serves it, its scratch folder and each trestle's part.
fn trestles(tag: &str) -> (Seeded, Served, PathBuf, Vec<Part>) {
    let d = scratch(tag);
    let (facts, _) = yard_world(&d);
    let carpentry = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    std::fs::copy(
        carpentry.join("timber_rail.json"),
        d.join("entries/timber_rail.json"),
    )
    .unwrap();
    let mut f = json::parse(&facts).unwrap();
    let reference = |kind: &str| format!("pip-{}@1", kind.split(':').next_back().unwrap());
    let (mut kinds, mut things) = (Vec::new(), Vec::new());
    let mut add_kind = |kind: &str| {
        let r = reference(kind);
        let hash = replica::encode::to_hex(&replica::ids::sha256(r.as_bytes()));
        kinds.push(
            json::parse(&format!(
                r#"{{"ref": "{r}", "hash": "{hash}", "name": "{kind}", "form": "point"}}"#
            ))
            .unwrap(),
        );
    };
    add_kind("mars:two_by_four");
    add_kind("mars:timber_rail");
    for (name, up, part, _, turn, [x, z]) in TRESTLES {
        let entry = trestle_entry(name, up, part);
        std::fs::write(d.join(format!("entries/{name}.json")), entry).unwrap();
        let kind = format!("yard:{name}");
        add_kind(&kind);
        let (holder, held) = (reference(&kind), reference(part));
        for text in [
            format!(
                r#"{{"id": "{name}", "def": "{holder}", "ref": "{holder}", "parent": null,
  "pose": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{name}",
  "solids": [[0, -1750, 60, 60, 0, 0, 900, 0, 0], [0, 1750, 60, 60, 0, 0, 900, 0, 0]],
  "slots": [{{"n": 1, "id": "top", "kind": "bay", "at": [0, {up}, 0], "yaw": 0, "capacity": 1}}]}}"#
            ),
            format!(
                r#"{{"id": "{name}-part", "def": "{held}", "ref": "{held}", "parent": "{name}",
  "pose": [0, {up}, 0, {turn}], "scale_ppm": 1000000, "name": "{name}-part", "slot": {{"n": 1}}}}"#
            ),
        ] {
            things.push(json::parse(&text).unwrap());
        }
    }
    for (key, more) in [("kinds", kinds), ("things", things)] {
        let json::Value::Arr(rows) = field(&mut f, key) else {
            panic!("{key}")
        };
        rows.extend(more);
    }
    let facts = f.to_json();
    let im = import_eden::load(&facts).unwrap();
    let w = seed_entries(&d, &facts, 1, (50, -36), Some(&d.join("entries")));
    let (s, _) = start(&w, &d.join("s"), false);
    let parts = (TRESTLES.iter())
        .map(|(name, up, _, size, ..)| {
            let id = im.nodes[&format!("{name}-part")];
            assert_eq!(boxes_on(&w, id), None, "as the exporter gives it");
            assert_eq!(where_is(&w, id).2.y, up * 1000, "how far up it is");
            box_of(&w, id, format!("{name}'s part"), [0; 3], *size)
        })
        .collect();
    (w, s, d, parts)
}

/// The walk through the middle of trestle `k`'s part, 3 m either side.
fn across(k: usize) -> (Vec3, Vec3) {
    let [x, z] = TRESTLES[k].5.map(|v| v * 1000);
    (v3(x - 3 * M, 0, z), v3(x + 3 * M, 0, z))
}

/// Shows: a low part a world came with, in a holder that is no rack, is in no walk. Facts: the yard's, with
/// [`TRESTLES`] added; the 2x4 and the rail are library kinds. Expected on main: fails for both, in each start.
#[test]
fn no_walk_goes_through_a_2x4_or_a_rail_a_world_came_with() {
    let (w, s, d, parts) = trestles("pip2x4");
    let mut hits = Vec::new();
    in_each_start(&w, &d, s, |how, k, socket| {
        for n in 0..2 {
            let soul = (w.souls[0], 1_000 * (2 * k + n as u64 + 1));
            let (got, met) = walked_into((&w, socket), soul, across(n), &parts[n..=n]);
            println!(
                "{how:?}, {}: {} {} {}; met {met:?}",
                TRESTLES[n].0, got.kind, got.reason, got.detail
            );
            hits.extend(met.into_iter().map(|h| format!("{how:?}: {h}")));
        }
    });
    none_met(&hits, "the 2x4 and the rail carry no box");
}

/// Guard: a rail 2 m up is walked under, not round. Facts: as above. Expected on main: passes.
#[test]
fn a_rail_a_world_came_with_two_metres_up_is_walked_under() {
    let (w, s, d, parts) = trestles("piprail");
    let soul = (w.souls[0], 1_000);
    let (got, met) = walked_into((&w, &d.join("s")), soul, across(2), &parts[2..]);
    assert_eq!(got.kind, 1, "across it: {got:?}");
    assert!(met.is_empty(), "{met:?}");
    let ring = &parts[2].1;
    let under = |a: Xz, b: Xz| (0..4).any(|k| near(a, b, ring[k], ring[(k + 1) % 4], 1));
    assert!(
        way(&w, body_of(&w, w.souls[0]), 0)
            .windows(2)
            .any(|p| under([p[0].x, p[0].z], [p[1].x, p[1].z])),
        "its way goes under the rail, not round it"
    );
    drop(s);
}

/// The peg: too low to block, with a place for the crate 0.5 m up, and a form that puts a thing there.
const PEG: &str = r#"{"format": "souls-entry/1", "kind": "yard:peg", "owner": "thing",
  "slots": {"top": {"admits": "thing", "kinds": ["yard:crate"], "most": 1, "at_mm": [0, 500, 0]}},
  "geometry": {"bounds_mm": [100, 100, 100]},
  "forms": {"put": {"who": "anyone", "steps": [{"step": "put", "what": {"arg": "item"}, "slot": "top"}]}},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// Shows: a form's put of a boxed thing at body height isn't judged against a body there. Facts: the yard's; a creator
/// places the crate (it has a box on main) and the peg. Expected on main: not known. From the code, the put goes
/// through, and a restart then cuts the ground from under the second Soul.
///
/// Whether the world should refuse the put is for the redesign, so either answer to it is taken. What is asserted: if
/// it goes through, it leaves no body in the crate, and the second Soul can walk away after each restart. That Soul
/// does not walk before the first restart, and walks back toward the peg before the second.
#[test]
fn a_soul_where_a_forms_put_stands_a_thing_can_still_walk_away() {
    let d = scratch("pipput");
    let (facts, _) = yard_world(&d);
    std::fs::write(d.join("entries/crate.json"), CRATE).unwrap();
    std::fs::write(d.join("entries/peg.json"), PEG).unwrap();
    let w = seed_entries(&d, &facts, 2, (52, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa5);
    static_creator(&w, creator_id);
    let (served, _) = start(&w, &d.join("s"), false);
    let (peg_at, crate_at) = (v3(54 * M, 0, -28 * M), v3(51 * M, 0, -28 * M));
    let names = placed(&w, &d.join("s"), actor, |rules| {
        vec![
            on_ground(1, &w, full_kind(rules, "yard:crate"), crate_at),
            on_ground(2, &w, full_kind(rules, "yard:peg"), peg_at),
        ]
    });
    let (crate_, peg) = (names[&1], names[&2]);
    assert_eq!(boxes_on(&w, crate_), Some(1), "the crate's box");
    let mut hands: Vec<Hand> = (w.souls.iter())
        .map(|s| Hand::new(&d.join("s"), &w, *s))
        .collect();
    let mut walk = |k: usize, to: Vec3, what: &str| {
        hands[k].walk_to(w.ground, to);
        let got = socket_end(&mut hands[k].s);
        assert_eq!(got.kind, 1, "{what}: {got:?}");
    };
    // The second Soul 450 mm east of the peg: 150 mm from the crate's side once it is there, less than its radius.
    let beside = v3(peg_at.x + 450_000, 0, peg_at.z);
    walk(1, beside, "the second Soul beside the peg");
    walk(
        0,
        v3(crate_at.x - 800_000, 0, crate_at.z),
        "the first beside the crate",
    );
    let body = body_of(&w, w.souls[1]);
    let stood = body_at(&w, body);
    assert!(apart_mm(stood, beside) <= 50, "{stood:?}");
    let got = hands[0].act("yard:take", crate_, BTreeMap::new());
    assert_eq!(got.kind, 1, "the crate taken: {got:?}");
    hands[0].walk_to(w.ground, v3(peg_at.x - 800_000, 0, peg_at.z));
    let got = socket_end(&mut hands[0].s);
    assert_eq!(got.kind, 1, "the first Soul beside the peg: {got:?}");
    let got = hands[0].act("yard:put", peg, BTreeMap::from([(1, crate_.to_value())]));
    let (holder, _, crate_is) = where_is(&w, crate_);
    println!(
        "the put: {} {} {}; the crate in {holder:?} at {crate_is:?}; the second Soul's feet at {stood:?}",
        got.kind, got.reason, got.detail
    );
    let mut wrong = Vec::new();
    if holder == Some(peg) {
        let part = [box_of(
            &w,
            crate_,
            "the crate".into(),
            [0; 3],
            [600, 800, 600],
        )];
        wrong.extend(met(&part, stood, stood).map(|(what, ring, ys)| {
            format!("after the put, the body at {stood:?} is in {what} at {ring:?}, {ys:?} µm up")
        }));
    }
    drop(hands);
    let away = v3(peg_at.x + 4 * M, 0, peg_at.z);
    in_each_start(&w, &d, served, |how, k, socket| {
        if how == Start::Live {
            return;
        }
        let from = body_at(&w, body);
        let mut hand = Hand::new(socket, &w, w.souls[1]);
        hand.sequence = 1_000 * (k + 1);
        hand.walk_to(w.ground, away);
        let got = socket_end(&mut hand.s);
        let to = body_at(&w, body);
        println!(
            "{how:?}: away from {from:?}: {} {} {}; its feet at {to:?}",
            got.kind, got.reason, got.detail
        );
        if got.kind != 1 || apart_mm(to, away) > 50 {
            wrong.push(format!(
                "{how:?}: the Soul at {from:?} can't walk to {away:?}: {} {}; its feet at {to:?}",
                got.reason, got.detail
            ));
        }
        hand.walk_to(w.ground, beside);
        let back = socket_end(&mut hand.s);
        println!(
            "{how:?}: back toward the peg: {} {} {}",
            back.kind, back.reason, back.detail
        );
    });
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
