//! #5583: no body goes through a part in place, on a served world by Souls' intents. Nothing in the engine is changed
//! here, so a test that fails shows a fault on main. Each part is taken as it is drawn (its entry's bounds, or its
//! drawn boxes), never from the boxes its node carries, since a part with no box is what is tested.
//!
//! A body is exact: a circle of [`HUMAN_RADIUS`] about its feet, from [`BODY_LOW`] to [`BODY_HIGH`] above them. The
//! log's rows of a walking body are read from every part of it, those with no effects too ([`all_parts`]); results from
//! before that (up to 14bc7b364) read only some of them, and don't count. Every body it holds is checked, and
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
//! | beams a world came with | the yard's, changed to look like the Mars camp's | fails |
//! | beams a creator placed | the yard's; a creator places the parts | fails |
//! | braces, of both of these | the same | passes: a record of what main does, not a rule |
//! | a 2x4 or a rail a world came with | the yard's, with this test's own trestles | fails at 0.7 m |
//! | a rail 2 m up | the same | passes (a guard) |
//! | a beam a crew took and put | the yard's; a creator places the beam | fails |
//! | the same for a beam the world came with | the yard's, that beam given no box | fails |
//! | the ground a form takes a thing from | the yard's; a creator places the crate | fails live, not after a restart |
//! | a Soul where a form's put stands a thing | the yard's; a creator places the crate and peg | not known |
//! | the beams in the Mars camp's old pallet racks | the real Mars camp's, exported | passes: a record of main |
//! | a Mars camp beam a crew seats in its bay | the same; a creator places the rest of the bay | fails |
//! | the Mars camp's own frames | the same | passes if a walk meets a brace: a record, not a rule |
//!
//! Whether braces block is not settled, so no test here expects it either way: the records keep what main does.
use super::*;
use replica::world_model::show;
use sim::ground::scene::{Xz, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS};

#[path = "parts_ground.rs"]
mod parts_ground;
#[path = "parts_unreadable.rs"]
mod parts_unreadable;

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

/// Every part in the served world's log, those with no effects too. Not [`logged`]: that leaves them out, and a tick
/// whose only news is where a body is has none, so a walk read from it misses rows, its last ones included (#5612's
/// finding: `last_row` and `live` below are copied from its `step_out.rs` at 73498e721, `live` given the socket).
fn all_parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// Every row of `body` in the log, in order: its tick, whether its part has effects, and where it was.
fn rows_of(w: &Seeded, body: Id) -> Vec<(Option<Value>, bool, Vec3)> {
    let mut out = Vec::new();
    for p in all_parts(w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    let tick = p.rest.get(&answers::TICK).cloned();
                    out.push((tick, !p.effects.is_empty(), pose.position));
                }
            }
        }
    }
    out
}

/// Where `body` last was by every body row in the log.
fn last_row(w: &Seeded, body: Id) -> Vec3 {
    rows_of(w, body).last().expect("a body row").2
}

/// Each of `bodies` as the running world holds it now, by a whole sync over its socket (its live copy of the tree, as
/// #5592 read it), never from the log: where it is, and whether it moves. A body it does not give is left out.
fn live(socket: &Path, bodies: &[Id]) -> BTreeMap<Id, (Vec3, bool)> {
    use replica::sync::{self, Copy, wire};
    let mut s = connect_socket(socket);
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut ask = |m: BTreeMap<u64, Value>| -> BTreeMap<u64, Value> {
        let bytes = encode(&Value::Map(m)).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        loop {
            let mut len = [0u8; 4];
            s.read_exact(&mut len).unwrap();
            let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut out).unwrap();
            if let Value::Map(m) = decode(&out).unwrap().value
                && m.contains_key(&wire::ASK)
            {
                return m;
            }
        }
    };
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]));
    let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut copy = Copy::default();
    let mut d = copy.compare(&ids, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            copy.finish(d).expect("the sync finishes");
            break;
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]));
        copy.take(&mut d, &asked, sync::read_records(&a).expect("records"))
            .expect("taken");
    }
    let mut out = BTreeMap::new();
    for h in copy.reach().expect("reached") {
        let Some(Value::Map(m)) = copy
            .record(&h)
            .and_then(|b| decode(b).ok())
            .map(|d| d.value)
        else {
            continue;
        };
        let Some(id) = m
            .get(&1)
            .and_then(|v| replica::effects::read_id(v).ok())
            .filter(|i| bodies.contains(i))
        else {
            continue;
        };
        // A node's own place, and, once it has moved, its last motion sample, which is where it is now.
        if let Some(p) = m
            .get(&7)
            .and_then(|v| replica::pose::Pose::from_value(v).ok())
        {
            out.insert(id, (p.position, false));
        }
        if let Some(h) = m
            .get(&8)
            .and_then(|v| replica::pose::HandOff::from_value(v).ok())
        {
            out.insert(id, (h.pose.position, h.linear != Vec3::ZERO));
        }
    }
    out
}

/// Where each of `bodies` is at rest: the running world's live sync and each one's last row in the log say the same to
/// the µm, twice 0.6 s apart, and none moves. When they don't within 30 s, the test says nothing and stops.
fn at_rest(w: &Seeded, socket: &Path, bodies: &[Id]) -> Vec<Vec3> {
    let t0 = Instant::now();
    let mut last: Option<Vec<Vec3>> = None;
    loop {
        let seen = live(socket, bodies);
        let now: Option<Vec<Vec3>> = (bodies.iter())
            .map(|b| seen.get(b).filter(|(_, moves)| !moves).map(|(p, _)| *p))
            .collect();
        let rows: Vec<Vec3> = bodies.iter().map(|b| last_row(w, *b)).collect();
        let good = now.as_ref() == Some(&rows);
        if good && last == now {
            return rows;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(30),
            "NO RESULT: not at rest, or the readers differ, after 30 s: live {seen:?}, last rows {rows:?}"
        );
        last = if good { now } else { None };
        std::thread::sleep(Duration::from_millis(600));
    }
}

/// What the three readers say of `body` now, the machine's clock (µs) as each is read, and how far each is from `to`:
/// the live sync, every row in the log, and the shared `body_at`, which leaves rows out.
fn readers(w: &Seeded, socket: &Path, body: Id, to: Vec3, when: &str) {
    let off = |p: Vec3| apart_mm(p, to);
    let (t, seen) = (answers::now(), live(socket, &[body]));
    println!(
        "    {when}: live sync at {t} µs: {:?}",
        seen.get(&body).map(|(p, moves)| (*p, *moves, off(*p)))
    );
    let (t, rows) = (answers::now(), rows_of(w, body));
    println!(
        "    {when}: the log's last 4 rows (tick, its part has effects, where, mm off) at {t} µs: {:?}",
        rows[rows.len().saturating_sub(4)..]
            .iter()
            .map(|(tick, effects, p)| (tick, effects, p, off(*p)))
            .collect::<Vec<_>>()
    );
    let (t, p) = (answers::now(), body_at(w, body));
    println!("    {when}: body_at at {t} µs: {p:?}, {} mm off", off(p));
    println!(
        "    {when}: the last ends logged (µs, how, field 7): {:?}",
        ended(w, body)
    );
}

/// Where `body` was on the open ground in each logged part from `from` on ([`all_parts`]), in order.
fn way(w: &Seeded, body: Id, from: usize) -> Vec<Vec3> {
    let all = all_parts(w);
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

/// Soul `soul` walks to `from`, then to `to`: the second walk's answer and every place it was logged at. `sequence` is
/// past every one the Soul has used. A walk that logged fewer than two places is no walk.
fn walk_way(
    (w, socket): (&Seeded, &Path),
    (soul, sequence): (Id, u64),
    (from, to): (Vec3, Vec3),
) -> (Got, Vec<Vec3>) {
    let mut hand = Hand::new(socket, w, soul);
    hand.sequence = sequence;
    hand.walk_to(w.ground, from);
    let got = socket_end(&mut hand.s);
    assert_eq!(got.kind, 1, "to where the walk starts: {got:?}");
    let body = body_of(w, soul);
    let mark = all_parts(w).len();
    hand.walk_to(w.ground, to);
    let got = socket_end(&mut hand.s);
    if got.kind == 1 {
        at_rest(w, socket, &[body]);
    }
    let rows = way(w, body, mark);
    // What its rows can't show: where it was inside a gap. A row holds no velocity, so a straight line across one is
    // the check's assumption, not a reading. The gaps are printed so each result says how long they were, in ticks.
    let ticks: Vec<u64> = (all_parts(w)[mark..].iter())
        .filter(|p| match p.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => (rows.iter().filter_map(worldd::bodies::read_row))
                .any(|(b, pose, _)| b == body && pose.frame.node == w.ground),
            _ => false,
        })
        .filter_map(|p| match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => Some(*t),
            _ => None,
        })
        .collect();
    let gaps: Vec<u64> = ticks
        .windows(2)
        .map(|t| t[1].saturating_sub(t[0]))
        .collect();
    println!(
        "  its way: {} rows, {} with a tick; most ticks from one to the next: {:?}; {} gaps longer than one tick",
        rows.len(),
        ticks.len(),
        gaps.iter().max(),
        gaps.iter().filter(|g| **g > 1).count()
    );
    assert!(rows.len() > 1, "the walk was logged: {got:?}");
    if got.kind == 1 {
        sees_a_crossing(&rows, from, to);
    }
    (got, rows)
}

/// The control for a walk that ended done: the same rows, read from the same log, must show the middle of the body
/// crossing a made-up bar (no thing of the world's) 4 m wide across its way, 0.6 m short of its goal, and not one 3 m
/// past it. If they don't, this reader can't see a body cross a part, and the test says nothing.
fn sees_a_crossing(rows: &[Vec3], from: Vec3, to: Vec3) {
    let (dx, dz) = ((to.x - from.x) as f64, (to.z - from.z) as f64);
    let far = dx.hypot(dz);
    assert!(
        far > 2_000_000.0,
        "NO RESULT: too short a walk for the control"
    );
    let (ux, uz) = (dx / far, dz / far);
    let bar = |along: f64| -> [Xz; 4] {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)].map(|(a, w): (f64, f64)| {
            let (a, w) = (along + a * 10_000.0, w * 2_000_000.0);
            [
                to.x + (ux * a - uz * w) as i64,
                to.z + (uz * a + ux * w) as i64,
            ]
        })
    };
    let crossed = |ring: [Xz; 4]| {
        rows.windows(2).any(|p| {
            let (a, b) = ([p[0].x, p[0].z], [p[1].x, p[1].z]);
            (0..4).any(|k| near(a, b, ring[k], ring[(k + 1) % 4], 1))
        })
    };
    let (seen, past) = (crossed(bar(-600_000.0)), crossed(bar(3_000_000.0)));
    println!("  control: a bar across its way is seen crossed: {seen}; one past its goal: {past}");
    assert!(
        seen && !past,
        "NO RESULT: the log's rows show the bar across its way crossed: {seen}, the one past its goal: {past}"
    );
}

/// The parts of `parts` a body met along `rows`: each once, with where it first met it.
fn met_along(rows: &[Vec3], parts: &[Part]) -> Vec<String> {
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
    out
}

/// [`walk_way`], and what it met of `parts` ([`met_along`]).
fn walked_into(
    world: (&Seeded, &Path),
    soul: (Id, u64),
    ends: (Vec3, Vec3),
    parts: &[Part],
) -> (Got, Vec<String>) {
    let (got, rows) = walk_way(world, soul, ends);
    let met = met_along(&rows, parts);
    (got, met)
}

/// How far from its target the world itself says body `body`'s last walk ended, mm (`souls:move-ended`'s field 7).
fn walk_ended_off(w: &Seeded, body: Id) -> Option<u64> {
    let ended = all_parts(w)
        .iter()
        .flat_map(|p| p.effects.clone())
        .collect::<Vec<_>>();
    (ended.iter().rev())
        .flat_map(|e| e.events.iter().flatten().rev())
        .find(|ev| {
            ev.name.as_str() == answers::MOVE_ENDED && ev.fields.get(&1) == Some(&body.to_value())
        })
        .and_then(|ev| match ev.fields.get(&7) {
            Some(Value::Uint(mm)) => Some(*mm),
            _ => None,
        })
}

/// Body `body`'s last two walks' ends as logged: the world time (µs), how each ended, and field 7 (mm).
fn ended(w: &Seeded, body: Id) -> Vec<(i64, String, Option<Value>)> {
    let all: Vec<_> = (all_parts(w).iter())
        .flat_map(|p| p.effects.clone())
        .flat_map(|e| {
            let at = e.envelope.at;
            e.events.into_iter().flatten().map(move |ev| (at, ev))
        })
        .filter(|(_, ev)| {
            ev.name.as_str() == answers::MOVE_ENDED && ev.fields.get(&1) == Some(&body.to_value())
        })
        .map(|(at, ev)| {
            let how = match ev.fields.get(&2) {
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                other => format!("{other:?}"),
            };
            (at, how, ev.fields.get(&7).cloned())
        })
        .collect();
    all[all.len().saturating_sub(2)..].to_vec()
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

/// The walk across the bay, through its beams, and the one along it, between its frames' posts.
fn across_bay() -> (Vec3, Vec3) {
    let (x, z) = BAY;
    (v3(x - 3 * M, 0, z), v3(x + 3 * M, 0, z))
}

fn along_bay() -> (Vec3, Vec3) {
    let (x, z) = BAY;
    (v3(x, 0, z - 5 * M), v3(x, 0, z + 5 * M))
}

/// The walk `ends` in each start ([`in_each_start`]), and every part of `parts` met, by start.
fn walks_through(bay: BuiltBay, ends: (Vec3, Vec3), parts: &[Part]) -> Vec<String> {
    let BuiltBay { w, live, d, .. } = bay;
    let mut out = Vec::new();
    in_each_start(&w, &d, live, |how, k, socket| {
        let soul = (w.souls[0], 1_000 * (k + 1));
        let (got, hits) = walked_into((&w, socket), soul, ends, parts);
        println!(
            "{how:?}: {} {} {}; met {hits:?}",
            got.kind, got.reason, got.detail
        );
        assert_eq!(got.kind, 1, "{how:?}: the walk ends done: {got:?}");
        out.extend(hits.iter().map(|h| format!("{how:?}: {h}")));
    });
    out
}

/// A record of what main does, not a rule: in each start, a walk between a built bay's frames' posts ends done, goes
/// through both frames' two lower braces (the third is over a body's head) and meets no post. Whether braces should
/// block is not settled, so this may be changed or left out on its own.
fn braces_as_main_has_them(mut bay: BuiltBay) {
    let frames = std::mem::take(&mut bay.frames);
    let hits = walks_through(bay, along_bay(), &frames);
    assert!(hits.iter().all(|h| !h.contains("post")), "{hits:#?}");
    assert_eq!(
        hits.len(),
        3 * 4,
        "four braces met in each start: {hits:#?}"
    );
}

/// A built rack bay in a served world: what serves it, its scratch folder, its beams, its frames' drawn boxes and which
/// parts carry boxes, for reading.
struct BuiltBay {
    w: Seeded,
    live: Served,
    d: PathBuf,
    beams: Vec<Part>,
    frames: Vec<Part>,
    boxed: String,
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

/// A bay the world came with, its facts the yard's, changed by [`came_with_it`]: its beams carry no boxes and its
/// frames their two posts alone, as the Mars camp's loose rack parts and stand frames do.
fn came_bay(tag: &str) -> BuiltBay {
    let d = scratch(tag);
    let (facts, slots) = yard_world(&d);
    let facts = came_with_it(&facts, &slots);
    let im = import_eden::load(&facts).unwrap();
    let w = seed_entries(&d, &facts, 1, (58, -20), Some(&d.join("entries")));
    let (live, _) = start(&w, &d.join("s"), false);
    let beams = (1..=4)
        .map(|k| {
            let id = im.nodes[&format!("yard-beam-{k}")];
            assert_eq!(boxes_on(&w, id), None, "a beam as the exporter gives it");
            box_of(&w, id, BEAMS[k - 1].to_owned(), [0; 3], BEAM)
        })
        .collect();
    let frames = (1..=2)
        .flat_map(|k| {
            let id = im.nodes[&format!("yard-frame-{k}")];
            assert_eq!(boxes_on(&w, id), Some(2), "a frame's two posts");
            frame_boxes(&w, id, FRAMES[k - 1])
        })
        .collect();
    BuiltBay {
        w,
        live,
        d,
        beams,
        frames,
        boxed: "its beams carry no box, its frames two each".into(),
    }
}

/// The yard's bay, its parts placed by a creator.
fn placed_bay(tag: &str) -> BuiltBay {
    let d = scratch(tag);
    let (facts, slots) = yard_world(&d);
    let w = seed_entries(&d, &facts, 1, (58, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa7);
    static_creator(&w, creator_id);
    let bay = import_eden::load(&facts).unwrap().nodes["site-bay"];
    let (live, _) = start(&w, &d.join("s"), false);
    let names = placed(&w, &d.join("s"), actor, |rules| {
        (FRAMES.iter().map(|s| ("mars:rack_upright", s)))
            .chain(BEAMS.iter().map(|s| ("mars:rack_beam", s)))
            .enumerate()
            .map(|(k, (kind, slot))| into(k as u64 + 1, rules, kind, bay, slots[*slot]))
            .collect()
    });
    let frames = (1..=2)
        .flat_map(|k| frame_boxes(&w, names[&k], FRAMES[k as usize - 1]))
        .collect();
    let beams = (3..=6)
        .map(|k| {
            let name = BEAMS[k as usize - 3].to_owned();
            box_of(&w, names[&k], name, [0; 3], BEAM)
        })
        .collect();
    let boxed: Vec<_> = (1..=6).map(|k| boxes_on(&w, names[&k])).collect();
    BuiltBay {
        w,
        live,
        d,
        beams,
        frames,
        boxed: format!("boxes on its frames, then its beams: {boxed:?}"),
    }
}

/// No walk across a built bay meets a beam, in any start.
fn beams_are_walked_round(mut bay: BuiltBay) {
    let (beams, boxed) = (std::mem::take(&mut bay.beams), bay.boxed.clone());
    none_met(&walks_through(bay, across_bay(), &beams), &boxed);
}

/// Shows: the beams a world came with are in no walk. Expected on main: fails, live and after both restarts.
#[test]
fn no_walk_goes_through_the_beams_a_world_came_with() {
    beams_are_walked_round(came_bay("pipcameb"));
}

/// Shows: a beam a creator placed has no box, so it is in no walk. Expected on main: fails, live and after both
/// restarts.
#[test]
fn no_walk_goes_through_the_beams_a_creator_placed() {
    beams_are_walked_round(placed_bay("pipplacedb"));
}

/// A record of main ([`braces_as_main_has_them`]), for frames the world came with. Expected on main: passes.
#[test]
fn main_walks_through_the_braces_a_world_came_with() {
    braces_as_main_has_them(came_bay("pipcamef"));
}

/// The same for frames a creator placed. Expected on main: passes.
#[test]
fn main_walks_through_the_braces_a_creator_placed() {
    braces_as_main_has_them(placed_bay("pipplacedf"));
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
        // The same walk by three readers, straight after its answer and once at rest ([`readers`]). Only the place the
        // live sync and the log's every row agree on is checked; the limit is as it was.
        let body = body_of(&w, w.souls[1]);
        println!("{how:?}: {} {} {}", got.kind, got.reason, got.detail);
        readers(&w, socket, body, at, "straight after the answer");
        let p = at_rest(&w, socket, &[body])[0];
        let off = apart_mm(p, at);
        readers(&w, socket, body, at, "at rest");
        println!("{how:?}: its feet at rest {p:?}, {off} mm from where the crate stood, {at:?}");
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

/// The Mars camp itself, from its exported facts (`MARS_CAMP_FACTS`), whose hash it prints, with its Soul beginning at
/// `at` (x and z, m): the world, what serves it, its scratch folder and the facts.
fn mars_camp(tag: &str, at: (i64, i64)) -> (Seeded, Served, PathBuf, String) {
    mars_camp_of(tag, 1, at, None)
}

/// [`mars_camp`] with `souls` Souls, and `creator` as its creator.
fn mars_camp_of(
    tag: &str,
    souls: u64,
    at: (i64, i64),
    creator: Option<Id>,
) -> (Seeded, Served, PathBuf, String) {
    let facts = std::env::var("MARS_CAMP_FACTS").expect("MARS_CAMP_FACTS");
    let facts = std::fs::read_to_string(facts).expect("the Mars camp's facts");
    println!(
        "the Mars camp's facts: sha256 {}",
        replica::encode::to_hex(&replica::ids::sha256(facts.as_bytes()))
    );
    let d = scratch(tag);
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    library(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"),
        &entries,
    );
    let w = seed_entries(&d, &facts, souls, at, Some(&entries));
    if let Some(creator) = creator {
        static_creator(&w, creator);
    }
    let (served, _) = start(&w, &d.join("s"), false);
    (w, served, d, facts)
}

/// The walk `ends` in the Mars camp, live and after a restart from the log alone: every part met, by start. Each walk
/// ends done.
fn camp_walks(
    (w, d): (&Seeded, &Path),
    mut served: Served,
    ends: (Vec3, Vec3),
    parts: &[Part],
) -> Vec<String> {
    let mut hits = Vec::new();
    for (k, when) in (0..).zip(["live", "restarted"]) {
        let mut socket = d.join("s");
        if k == 1 {
            drop(served);
            log_only(w);
            socket = d.join("s1");
            let (s, said) = start(w, &socket, false);
            println!("{when}: {said}");
            assert!(said.starts_with("restart: checkpoint None"), "{said}");
            served = s;
        }
        let soul = (w.souls[0], 1_000 * (k + 1));
        let (got, rows) = walk_way((w, &socket), soul, ends);
        let met = met_along(&rows, parts);
        println!(
            "{when}: {} {} {}; its way {rows:?}; met {met:?}",
            got.kind, got.reason, got.detail
        );
        assert_eq!(got.kind, 1, "{when}: the walk ends done: {got:?}");
        for (what, ring, _) in parts {
            let over = |a: Xz, b: Xz| (0..4).any(|k| near(a, b, ring[k], ring[(k + 1) % 4], 1));
            let crossed = (rows.windows(2)).any(|p| over([p[0].x, p[0].z], [p[1].x, p[1].z]));
            println!("{when}: the middle of its body crossed {what}: {crossed}");
            if crossed {
                hits.push(format!("{when}: crossed {what}"));
            }
        }
        hits.extend(met.into_iter().map(|h| format!("{when}: {h}")));
    }
    drop(served);
    hits
}

/// A record of what main does, not an acceptance test: Souls walk through the beams seated in the Mars camp's two old
/// pallet racks. **Those need a content change before any rule that reads entries can give them a box**: the facts call
/// them `core:rack_beam` and `core:pallet_rack`, the import names them `eden:rack_beam` and `eden:pallet_rack`
/// (checked here), and the library has no entry for either kind (checked here too). It would take entries for those
/// kinds, or a template that uses the library's. The camp's library beams (`mars:rack_beam`) lie loose, so a library
/// beam seated in the real camp needs a crew to seat it: no test here does that.
///
/// Facts: the real Mars camp's. Its first pallet rack holds two of `core-rack-beam@1` in its slots, 152 and 305 mm up,
/// each centred on a post, so half of it is out over open ground. Each is taken here as drawn: its body, 2676 by 26 mm
/// and 12 to 108 mm above its origin (`packages/world-compiler/src/core-kit/work.json`, version 1), so its top is at
/// 260 or 413 mm; its end clips are left out. The redesign's numbers differ, and neither is chosen here. The walk
/// crosses that half, 700 mm from the post. It counts only if it ends done and the middle of its body crosses that half
/// of each beam, so it was not turned aside; its way is printed. Expected on main: passes, live and after the restart.
#[test]
#[ignore = "needs the Mars camp's facts file (MARS_CAMP_FACTS; sim's tests/loading_yard.rs)"]
fn main_walks_through_the_mars_camps_old_pallet_rack_beams_that_need_entries() {
    let (w, served, d, facts) = mars_camp("pipcampb", (-24, -2));
    let im = import_eden::load(&facts).unwrap();
    let f = json::parse(&facts).unwrap();
    let text =
        |t: &json::Value, key: &str| t.get(key).and_then(json::Value::str).map(str::to_owned);
    let things = f.get("things").and_then(json::Value::arr).unwrap();
    let rack = (things.iter())
        .find(|t| text(t, "ref").as_deref() == Some("core-pallet-rack@1"))
        .and_then(|t| text(t, "id"))
        .expect("a pallet rack");
    let beams: Vec<Id> = (things.iter())
        .filter(|t| text(t, "ref").as_deref() == Some("core-rack-beam@1"))
        .filter(|t| text(t, "parent").as_deref() == Some(rack.as_str()))
        .map(|t| im.nodes[&text(t, "id").unwrap()])
        .collect();
    let library = seeded_entries(&w);
    assert!(library.len() > 400, "the whole library: {}", library.len());
    let named = |id: Id| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let n = t.node(t.handle(id).unwrap()).unwrap();
        import_eden::entry_name(n.kind().as_str(), n.fields()).to_owned()
    };
    for (id, kind) in (beams.iter().map(|b| (*b, "eden:rack_beam")))
        .chain([(im.nodes[&rack], "eden:pallet_rack")])
    {
        assert_eq!(named(id), kind, "its kind after the import");
        assert!(
            !library.iter().any(|(k, _)| k == kind),
            "the library has an entry for {kind} now: this is no longer what the test records"
        );
    }
    let mut up: Vec<i64> = beams.iter().map(|b| where_is(&w, *b).2.y / 1000).collect();
    up.sort_unstable();
    assert_eq!(
        up,
        [152, 305],
        "its two beams and how far up their origins are"
    );
    let parts: Vec<Part> = (beams.iter())
        .map(|b| {
            let (parent, slot, at) = where_is(&w, *b);
            assert_eq!(parent, Some(im.nodes[&rack]), "in the rack");
            assert!(slot.is_some(), "in a slot of it");
            assert_eq!(boxes_on(&w, *b), None, "as the exporter gives it");
            // The half that sticks out past its post, toward -x.
            let name = format!("the old beam seated {} mm up, its outer half", at.y / 1000);
            box_of(&w, *b, name, [-669, 12, 0], [1338, 96, 26])
        })
        .collect();
    println!("the seated beams' outer halves, as drawn: {parts:?}");
    let at = where_is(&w, beams[0]).2;
    let x = at.x - 700_000;
    let ends = (v3(x, 0, at.z - 1_400_000), v3(x, 0, at.z + 1_400_000));
    let hits = camp_walks((&w, &d), served, ends, &parts);
    for when in ["live", "restarted"] {
        for (what, ..) in &parts {
            assert!(
                hits.contains(&format!("{when}: crossed {what}")),
                "{when}: the walk crossed {what}: {hits:#?}"
            );
        }
    }
}

/// Shows: one of the Mars camp's own loose library beams (`mars:rack_beam`), seated by a crew in the camp's own rack
/// bay, is in no walk. Facts: the real Mars camp's, unchanged. A creator places the bay's two library frames and three
/// of its beams, as a part seated in a bay needs them; the fourth beam is the camp's, taken from its pile and carried 8 m
/// by two Souls. Only that beam is looked at. Expected on main: fails, live and after both restarts (it has no box).
#[test]
#[ignore = "needs the Mars camp's facts file (MARS_CAMP_FACTS; sim's tests/loading_yard.rs)"]
fn no_walk_goes_through_a_mars_camp_beam_a_crew_seats_in_its_rack_bay() {
    const REACH: i64 = 1_097_000 + 350_000;
    let (creator_id, actor) = creator(0xa2);
    let (w, served, d, _) = mars_camp_of("pipcamps", 3, (-4, 14), Some(creator_id));
    let (copy, rules) = served_copy(&w);
    let of_kind = |kind: &str| -> Vec<Id> {
        let t = copy.tree();
        let mut all = vec![t.root()];
        let mut k = 0;
        while k < all.len() {
            all.extend(t.children(all[k]).unwrap_or(&[]).iter().copied());
            k += 1;
        }
        (all.into_iter().filter_map(|h| t.node(h)))
            .filter(|n| import_eden::entry_name(n.kind().as_str(), n.fields()) == kind)
            .map(|n| n.id())
            .collect()
    };
    let (bays, beams) = (of_kind("mars:rack_bay"), of_kind("mars:rack_beam"));
    assert_eq!((bays.len(), beams.len()), (1, 4), "the camp's rack yard");
    let bay = bays[0];
    let at = where_is(&w, bay).2;
    // The camp's beam nearest the bay, and its slot on the side it comes from (west): 863 mm up, 572 mm off the middle.
    let beam = *(beams.iter())
        .max_by_key(|b| where_is(&w, **b).2.x)
        .unwrap();
    let from = where_is(&w, beam).2;
    assert!(
        from.x < at.x,
        "the pile is west of the bay: {from:?} {at:?}"
    );
    assert_eq!(boxes_on(&w, beam), None, "as the exporter gives it");
    let points = {
        let t = copy.tree();
        let h = t.handle(bay).unwrap();
        sim::ground::scene::slot_points(t, h, t.handle(w.ground).unwrap()).unwrap()
    };
    let slot = |x: i64, y: i64, z: i64| -> u64 {
        let want = v3(at.x + x * 1000, at.y + y * 1000, at.z + z * 1000);
        (points.iter().find(|(_, p)| *p == want))
            .unwrap_or_else(|| panic!("a slot at {want:?} in {points:?}"))
            .0
    };
    let (seat, others) = (slot(-572, 863, 0), [(572, 863), (-572, 254), (572, 254)]);
    placed(&w, &d.join("s"), actor, |rules| {
        ([-1_448, 1_448].iter())
            .map(|z| ("mars:rack_upright", slot(0, 0, *z)))
            .chain(
                others
                    .iter()
                    .map(|(x, y)| ("mars:rack_beam", slot(*x, *y, 0))),
            )
            .enumerate()
            .map(|(k, (kind, n))| into(k as u64 + 1, rules, kind, bay, n))
            .collect()
    });
    drop((copy, rules));
    let mut hands: Vec<Hand> = (w.souls[..2].iter())
        .map(|s| Hand::new(&d.join("s"), &w, *s))
        .collect();
    let ends = |x: i64, z: i64| [v3(x, 0, z - REACH), v3(x, 0, z + REACH)];
    let g = w.ground;
    for (hand, p) in hands.iter_mut().zip(ends(from.x, from.z)) {
        hand.walk_to(g, p);
    }
    for (k, hand) in hands.iter_mut().enumerate() {
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "Soul {} to the beam's end: {got:?}", k + 1);
    }
    let back = body_of(&w, w.souls[1]).to_value();
    let offer = BTreeMap::from([
        (1, pinned_activity(&w, "mars:carry_activity")),
        (2, Value::Text(Name::new("mars:front").unwrap())),
        (3, Value::Array(vec![back])),
    ]);
    let got = hands[0].act("activity:offer", g, offer);
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act("part:take", crew, BTreeMap::from([(1, beam.to_value())]));
    assert_eq!(got.kind, 1, "the camp's beam taken: {got:?}");
    still(&w, w.souls[1]);
    let [f, b] = ends(at.x - 572_000 - 450_000, at.z);
    hands[0].send("eden:walk", g, heading_walk(f, b));
    let got = socket_end(&mut hands[0].s);
    assert_eq!(got.kind, 1, "carried to the bay's west mouth: {got:?}");
    println!("the crew's node: {:?}", crew_settled(&w, crew));
    let put = BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(seat))]);
    let got = hands[0].act("part:put", crew, put);
    assert_eq!(got.kind, 1, "the camp's beam seated: {got:?}");
    let (parent, in_slot, is) = where_is(&w, beam);
    assert_eq!((parent, in_slot), (Some(bay), Some(seat)), "in its slot");
    let boxed = boxes_on(&w, beam);
    println!(
        "the camp's beam {} seated at {is:?}; boxes: {boxed:?}",
        show(beam)
    );
    for (k, hand) in hands.iter_mut().enumerate() {
        let got = hand.act("activity:leave", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} leaves: {got:?}", k + 1);
    }
    drop(hands);
    let part = [box_of(&w, beam, "the camp's beam".into(), [0; 3], BEAM)];
    let ends = (v3(at.x - 3 * M, 0, at.z), v3(at.x + 3 * M, 0, at.z));
    let mut hits = Vec::new();
    in_each_start(&w, &d, served, |how, k, socket| {
        let soul = (w.souls[2], 1_000 * (k + 1));
        let (got, met) = walked_into((&w, socket), soul, ends, &part);
        println!(
            "{how:?}: {} {} {}; met {met:?}",
            got.kind, got.reason, got.detail
        );
        assert_eq!(got.kind, 1, "{how:?}: the walk ends done: {got:?}");
        hits.extend(met.into_iter().map(|h| format!("{how:?}: {h}")));
    });
    none_met(&hits, &format!("boxes on the camp's beam: {boxed:?}"));
}

/// A record of what main does, not a rule: in the real Mars camp, a walk between the posts of the two frames in its
/// stand ends done, meets a brace and meets no post, live and after a restart from the log. Whether braces should block
/// is not settled, so this may be changed or left out on its own. Expected on main: passes.
#[test]
#[ignore = "needs the Mars camp's facts file (MARS_CAMP_FACTS; sim's tests/loading_yard.rs)"]
fn main_walks_through_the_braces_of_the_frames_the_mars_camp_came_with() {
    let (w, served, d, _) = mars_camp("pipcampf", (-6, 14));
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
    assert_eq!(ids.len(), 2, "the camp's two stand frames");
    let parts: Vec<Part> = (ids.iter().enumerate())
        .flat_map(|(k, id)| {
            println!("frame {}: boxes on it {:?}", k + 1, boxes_on(&w, *id));
            frame_boxes(&w, *id, &format!("frame {}", k + 1))
        })
        .collect();
    let at = where_is(&w, ids[0]).2;
    let ends = (v3(at.x, 0, at.z - 3 * M), v3(at.x, 0, at.z + 3 * M));
    let hits = camp_walks((&w, &d), served, ends, &parts);
    assert!(hits.iter().all(|h| !h.contains("post")), "{hits:#?}");
    for when in ["live", "restarted"] {
        assert!(
            hits.iter()
                .any(|h| h.starts_with(when) && h.contains("brace")),
            "{when}: a brace met: {hits:#?}"
        );
    }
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
    let stood = at_rest(&w, &d.join("s"), &[body])[0];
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
        let from = at_rest(&w, socket, &[body])[0];
        let mut hand = Hand::new(socket, &w, w.souls[1]);
        hand.sequence = 1_000 * (k + 1);
        hand.walk_to(w.ground, away);
        let got = socket_end(&mut hand.s);
        let to = at_rest(&w, socket, &[body])[0];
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
