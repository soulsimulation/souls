//! #5635, stage 1: a third Soul walks past a two-Soul crew that holds a frame and never acts, on a served world by
//! Souls' intents: on open ground, along a narrow path, and out of a room whose one door the crew fills. The places,
//! walks, nexts, checks and stops are in the plan on the issue, from before any start that counts. It changes no
//! product code, and the idle clocks are the normal ones. It shows what main does, not what another rule would do.
//!
//! The readers, the exact walks, the "out" check ([`walked`] and [`live_out`]) and their known answers are #5623's
//! (`set_down_onto.rs` at 6f9936fe9), copied word for word between the two marks below. Its "out" is the fixed one: the
//! Soul's own walk was answered done, and it is at rest 900 mm or more from its place before it. [`Crew::taken`] is
//! #5623's with the changes it names. Nothing here reads a place by `body_at` or `logged()`. A held frame has no box in
//! the tree, so every distance to its posts is arithmetic. No test folder is ever deleted.
use super::*;
use replica::world_model::show;
use sim::ground::HUMAN_RADIUS;
use sim::ground::scene::{Scene, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW};

// ---- Copied word for word from set_down_onto.rs at 6f9936fe9: 62 items. ----

/// A body's radius, µm.
const RADIUS: i64 = HUMAN_RADIUS * 1000;

/// Where the part is set down to be taken again, and where it is set down for the test, µm.
const YARD: (i64, i64) = (56_000_000, -26_000_000);

const GOAL: (i64, i64) = (59_000_000, -26_000_000);

/// The frame's two posts in its own frame (middle x, half x, half z), µm: checked against the tree's own boxes.
const FRAME_POSTS: &[(i64, i64, i64)] = &[(-572_000, 38_000, 38_000), (572_000, 38_000, 38_000)];

/// East, as a direction (1 m long, µm).
const EAST: (i64, i64) = (M, 0);

/// The four directions, in the order they are tried, as (x, z) in µm of a metre: north is -z.
const WAYS: [(&str, i64, i64); 4] = [
    ("SW", -707_000, 707_000),
    ("SE", 707_000, 707_000),
    ("NW", -707_000, -707_000),
    ("NE", 707_000, -707_000),
];

/// How far across its bearing each point beside a refused one is, first to its left and then to its right, µm.
const ASIDE: i64 = 500_000;

/// The creator's crate for the live rebuild: its middle, µm, in the same 16 m square as the part, and its half size, mm.
const CRATE: (i64, i64) = (54_000_000, -21_000_000);

const CRATE_HALF: i64 = 150;

/// A line that names its test: tests run side by side and their lines are mixed together.
macro_rules! say {
    ($($t:tt)*) => {{
        let name = std::thread::current();
        let name = name.name().and_then(|n| n.rsplit("::").next()).unwrap_or("?").to_owned();
        println!("[{name}] {}", format!($($t)*));
    }};
}

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn whole(v: i64) -> i64 {
    (v + 500).div_euclid(1000) * 1000
}

/// The point `d` µm from `p` the way `dir` goes.
fn on(p: Vec3, dir: (i64, i64), d: i64) -> Vec3 {
    let k = |v: i64| (i128::from(v) * i128::from(d) / i128::from(M)) as i64;
    v3(p.x + k(dir.0), 0, p.z + k(dir.1))
}

fn conj(q: Quat) -> Quat {
    let [w, x, y, z] = q.parts();
    Quat::new(w, -x, -y, -z)
        .or_else(|_| Quat::new(-w, x, y, z))
        .expect("a turn")
}

/// Every part of `dir`'s log, the ones with no effects too (not [`logged`], which leaves those out and a body's last
/// rows with them).
fn all_parts(dir: &Path) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(r).unwrap())
        .collect()
}

fn rows_of(p: &replica::effects::Part) -> Vec<(Id, Vec3)> {
    match p.rest.get(&answers::BODIES) {
        Some(Value::Array(rows)) => rows
            .iter()
            .filter_map(worldd::bodies::read_row)
            .map(|(b, pose, _)| (b, pose.position))
            .collect(),
        _ => Vec::new(),
    }
}

/// Where each of `bodies` last stood by every body row in the log.
fn last_rows(dir: &Path, bodies: &[Id]) -> Vec<Vec3> {
    let mut at = BTreeMap::new();
    for p in all_parts(dir) {
        at.extend(rows_of(&p));
    }
    bodies
        .iter()
        .map(|b| *at.get(b).expect("a body row"))
        .collect()
}

/// Each of `bodies` as the running world on `socket` holds it now, by a whole sync (its live copy of the tree, as
/// #5592 read it), never from the log: where it is, its node, and whether it moves.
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

/// Where each of `bodies` stands at rest: two reads 0.6 s apart of the live sync ([`live`]) are the same to the
/// micrometre, no body moves in either, and the last rows of the log's every record ([`last_rows`]) say the same. The
/// last reads, when they have not agreed in `secs` seconds.
fn try_rest(dir: &Path, socket: &Path, bodies: &[Id], secs: u64) -> Result<Vec<Vec3>, String> {
    let t0 = Instant::now();
    let mut last: Option<Vec<Vec3>> = None;
    loop {
        let seen = live(socket, bodies);
        let still: Option<Vec<Vec3>> = bodies
            .iter()
            .map(|b| seen.get(b).filter(|(_, moves)| !moves).map(|(p, _)| *p))
            .collect();
        let rows = last_rows(dir, bodies);
        let good = still.as_ref() == Some(&rows);
        if good && last == still {
            return Ok(rows);
        }
        if t0.elapsed() >= Duration::from_secs(secs) {
            return Err(format!(
                "not at rest, or the sources differ, after {secs} s: live {seen:?}, last rows {rows:?}"
            ));
        }
        last = if good { still } else { None };
        std::thread::sleep(Duration::from_millis(600));
    }
}

/// [`try_rest`], which must agree within 30 s.
fn rest_on(dir: &Path, socket: &Path, bodies: &[Id]) -> Vec<Vec3> {
    try_rest(dir, socket, bodies, 30).unwrap_or_else(|e| panic!("NO RESULT: {e}"))
}

/// `worldd serve` of the world folder `dir` with `more` arguments: [`serve_env`] has none for a checkpoint's interval.
fn serve_dir(dir: &Path, socket: &Path, more: &[&str]) -> Served {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"])
        .args(more)
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let (out, err) = (child.stdout.take().unwrap(), child.stderr.take().unwrap());
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                if std::env::var_os("SERVED_ECHO").is_some() {
                    println!("{l}");
                }
                let _ = tx.send(l);
            }
        });
    }
    Served { child, lines }
}

fn full_kind(rules: &replica::tree::Rules, kind: &str) -> Name {
    let k = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"));
    Name::new(k).unwrap()
}

/// A carry crew the first of `hands` offers the others, who each accept (`bodies`: each Soul's).
fn crew_of(w: &Seeded, hands: &mut [Hand], bodies: &[Id]) -> Id {
    let others = bodies[1..hands.len()]
        .iter()
        .map(|b| b.to_value())
        .collect();
    let got = hands[0].act(
        "activity:offer",
        w.ground,
        BTreeMap::from([
            (1, pinned_activity(w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(others)),
        ]),
    );
    assert_eq!(got.kind, 1, "SETUP: offered: {got:?}");
    let crew = all_parts(&w.dir)
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter(|e| got.entries.contains(&e.envelope.sequence))
        .find_map(|e| match &e.body {
            replica::effects::Body::Changes(cs) => cs.iter().find_map(|c| match &c.change {
                replica::effects::Change::Create { node, kind, .. }
                    if kind.as_str().starts_with("mars:carry_activity@") =>
                {
                    Some(*node)
                }
                _ => None,
            }),
            _ => None,
        })
        .expect("SETUP: the crew's node");
    for h in &mut hands[1..] {
        let got = h.act("activity:accept", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "SETUP: accepted: {got:?}");
    }
    crew
}

/// Souls walk, each answered done.
fn go(hands: &mut [Hand], g: Id, to: &[(usize, Vec3)], what: &str) {
    for (k, p) in to {
        hands[*k].walk_to(g, *p);
    }
    for (k, p) in to {
        let got = socket_end(&mut hands[*k].s);
        assert_eq!(got.kind, 1, "SETUP: {what}: Soul {k} to {p:?}: {got:?}");
    }
}

/// How far `p` is from the nearest of `posts` of a thing at `place` turned `turn`, on the plan, µm: 0 inside or on one.
fn off_boxes((place, turn): (Vec3, Quat), posts: &[(i64, i64, i64)], p: Vec3) -> Option<i64> {
    let back = conj(turn)
        .rotate(Vec3::new(p.x - place.x, 0, p.z - place.z))
        .ok()?;
    posts
        .iter()
        .map(|(cx, hx, hz)| {
            let dx = ((back.x - cx).abs() - hx).max(0);
            let dz = (back.z.abs() - hz).max(0);
            (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64
        })
        .min()
}

/// Each of the world's own moves in `effects` (each with the part it is in): the body it moved and the event in full.
/// `souls:step-aside` moves its field 3 (its field 1 is the walker it was done for) and is written on that body;
/// `souls:walk-out`, `souls:walked-out` and `souls:restarted` are of their field 1. Fails, rather than leave one out,
/// when one names no body, or a step aside is written on another body. Not #5612's reader, which matched field 1 of all.
fn moves_in<'a>(
    effects: impl Iterator<Item = (usize, &'a replica::effects::Effect)>,
) -> Result<Vec<(usize, Id, String)>, String> {
    let mut out = Vec::new();
    for (part, e) in effects {
        for ev in e.events.iter().flatten() {
            let name = ev.name.as_str();
            let field = match name {
                "souls:step-aside" => 3,
                "souls:walk-out" | "souls:walked-out" | worldd::unstick::RESTARTED => 1,
                _ => continue,
            };
            let full = format!(
                "{name} {} (part {part}, written on {})",
                said(&ev.fields),
                show(e.envelope.node)
            );
            let body = ev
                .fields
                .get(&field)
                .and_then(|v| replica::effects::read_id(v).ok())
                .ok_or_else(|| format!("THE READER FAILS: no body in field {field}: {full}"))?;
            if name == "souls:step-aside" && body != e.envelope.node {
                return Err(format!(
                    "THE READER FAILS: field 3 ({}) is not the body it is written on: {full}",
                    show(body)
                ));
            }
            out.push((part, body, full));
        }
    }
    Ok(out)
}

/// Each `souls:make-way` and `souls:shoulder-turn` in `effects` that is on or names one of `bodies`, in full. Neither
/// is a move by the world: the first only asks a still body's agent, the second is the walker's own walk.
fn asked_in<'a>(
    effects: impl Iterator<Item = (usize, &'a replica::effects::Effect)>,
    bodies: &[Id],
) -> Vec<String> {
    let mut out = Vec::new();
    for (part, e) in effects {
        for ev in e.events.iter().flatten() {
            let names =
                |b: &Id| e.envelope.node == *b || ev.fields.values().any(|v| *v == b.to_value());
            if ["souls:make-way", "souls:shoulder-turn"].contains(&ev.name.as_str())
                && bodies.iter().any(names)
            {
                out.push(format!(
                    "{} {} (part {part}, written on {}): NOT A MOVE BY THE WORLD",
                    ev.name.as_str(),
                    said(&ev.fields),
                    show(e.envelope.node)
                ));
            }
        }
    }
    out
}

/// Each walk's end in `effects` (`souls:move-ended`): its body (field 1), whether it says it ended at its point (the word
/// `done` in field 2, and 0 mm in field 7), and all its fields: 7 is how far off its point it ended, mm, and 11 the
/// other body nearest that point. A walk refused before it started has none. No word here is an arrival.
fn ends_in<'a>(
    effects: impl Iterator<Item = (usize, &'a replica::effects::Effect)>,
) -> Result<Vec<(Id, bool, String)>, String> {
    let mut out = Vec::new();
    for (part, e) in effects {
        for ev in e.events.iter().flatten() {
            if ev.name.as_str() != answers::MOVE_ENDED {
                continue;
            }
            let full = format!("{} {} (part {part})", answers::MOVE_ENDED, said(&ev.fields));
            let body = (ev.fields.get(&1))
                .and_then(|v| replica::effects::read_id(v).ok())
                .ok_or_else(|| format!("THE READER FAILS: no body in field 1: {full}"))?;
            let there = ev.fields.get(&2) == Some(&Value::Bytes(b"done".to_vec()))
                && ev.fields.get(&7) == Some(&Value::Uint(0));
            out.push((body, there, full));
        }
    }
    Ok(out)
}

fn effects_of(
    parts: &[replica::effects::Part],
    from: usize,
) -> impl Iterator<Item = (usize, &replica::effects::Effect)> {
    (parts.iter().enumerate().skip(from)).flat_map(|(n, p)| p.effects.iter().map(move |e| (n, e)))
}

/// What a body's places before and after a window say, with the world's named moves in it ([`a_shift`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shift {
    /// Its place changed, with no named move of its own, and it isn't marked as still.
    NotJudged,
    NotMoved,
    ByWorld,
    ReasonNotKnown,
}

/// Whether `body` was moved: by the world when `moves` ([`moves_in`]) has a move of its own body, whatever its places
/// say (a move there and back leaves them the same); else by its places, to the µm on every axis. A change with no
/// named move is of no known reason when it is marked as `still` (no act or walk of its own), and not judged when not.
fn a_shift(body: Id, (was, is): (Vec3, Vec3), still: bool, moves: &[(usize, Id, String)]) -> Shift {
    if moves.iter().any(|m| m.1 == body) {
        Shift::ByWorld
    } else if was == is {
        Shift::NotMoved
    } else if still {
        Shift::ReasonNotKnown
    } else {
        Shift::NotJudged
    }
}

/// A body's result over all its tries.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Out,
    NoTryGotOut,
    Moved,
    Undecided,
}

/// A body's result, whether it was `moved` (by the world or with no known reason), whether a try got it `out` and
/// whether a reading was `undecided`; and whether that stops the job: no try got it out, and none was undecided. One
/// that was moved is never out.
fn verdict(moved: bool, out: bool, undecided: bool) -> (Verdict, bool) {
    let result = match (moved, out, undecided) {
        (true, ..) => Verdict::Moved,
        (_, true, _) => Verdict::Out,
        (_, _, true) => Verdict::Undecided,
        _ => Verdict::NoTryGotOut,
    };
    (result, !out && !undecided)
}

/// Each entry in `parts` from `from` on that an intent caused and that is on `body` or names it in an event's field 1:
/// an act or a walk of its own, or one that was asked of it. An intent that wrote no entry is not seen.
fn acts_of(parts: &[replica::effects::Part], from: usize, body: Id) -> Vec<String> {
    use replica::effects::Cause;
    let own = body.to_value();
    effects_of(parts, from)
        .filter(|(_, e)| matches!(e.envelope.cause, Cause::Intent(_)))
        .filter(|(_, e)| {
            e.envelope.node == body
                || (e.events.iter().flatten()).any(|ev| ev.fields.get(&1) == Some(&own))
        })
        .map(|(n, e)| {
            let names: Vec<&str> = (e.events.iter().flatten())
                .map(|ev| ev.name.as_str())
                .collect();
            format!("part {n}, by {:?}: {names:?}", e.envelope.actor)
        })
        .collect()
}

/// How far `p` is from the nearest box the world's tree has that a body meets, mm, 0 inside it; none within 2 m.
fn off_a_box(w: &Seeded, p: Vec3) -> Option<i64> {
    let (copy, _) = served_copy(w);
    let scene = Scene::of(copy.tree(), w.ground).expect("the open ground's scene");
    let boxes: Vec<_> = (scene.solids.iter())
        .filter(|s| s.y1 > BODY_LOW * 1000 && s.y0 < BODY_HIGH * 1000)
        .collect();
    (0..=2_000).find(|mm| boxes.iter().any(|s| within(&s.ring, [p.x, p.z], mm * 1000)))
}

/// The boxes of the open ground's scene within 0.5 m of `p`: their corners on the plan and their heights, µm.
fn solids_near(w: &Seeded, p: Vec3) -> Vec<String> {
    let (copy, _) = served_copy(w);
    let scene = Scene::of(copy.tree(), w.ground).expect("the open ground's scene");
    (scene.solids.iter())
        .filter(|s| within(&s.ring, [p.x, p.z], 500_000))
        .map(|s| format!("{:?} from {} to {}", s.ring, s.y0, s.y1))
        .collect()
}

/// An event's fields, the world's names in them as text.
fn said(fields: &BTreeMap<u64, Value>) -> String {
    let one = |v: &Value| match v {
        Value::Bytes(b) => match std::str::from_utf8(b) {
            Ok(s) if !s.is_empty() && s.chars().all(|c| c.is_ascii_graphic() || c == ' ') => {
                format!("{s:?}")
            }
            _ => format!("{v:?}"),
        },
        _ => format!("{v:?}"),
    };
    let all: Vec<String> = fields
        .iter()
        .map(|(k, v)| format!("{k}: {}", one(v)))
        .collect();
    format!("{{{}}}", all.join(", "))
}

/// Each link of `body` in the tree that joins it to `crew`, by its type.
fn linked(w: &Seeded, body: Id, crew: Id) -> Vec<String> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let mut out = Vec::new();
    for e in t.links_at(body) {
        if t.link(e.link).is_some_and(|l| l.1.contains(&crew)) {
            out.push(t.ty(e).as_str().to_owned());
        }
    }
    out
}

/// A served world, every line it printed kept.
struct Run {
    s: Served,
    said: Vec<String>,
}

impl Run {
    /// Starts the world in `dir`, checkpointing every 2,048 bytes of its log, and waits until it listens.
    fn start(dir: &Path, socket: &Path) -> Run {
        let s = serve_dir(dir, socket, &["--checkpoint-every", "2048"]);
        let mut r = Run {
            s,
            said: Vec::new(),
        };
        let t0 = Instant::now();
        while !r.said.iter().any(|l| l.starts_with("listening ")) {
            if let Ok(l) = r.s.lines.recv_timeout(Duration::from_secs(1)) {
                r.said.push(l);
            }
            assert!(
                t0.elapsed() < Duration::from_secs(120),
                "SETUP: it does not listen: {:?}",
                r.said
            );
        }
        r
    }

    /// What it has printed since the last call that says anything of a walk out, a restart or one of `bodies`.
    fn heard(&mut self, bodies: &[Id]) -> Vec<String> {
        self.said.extend(self.s.lines.try_iter());
        for l in self
            .said
            .iter()
            .filter(|l| l.contains("could not walk out"))
        {
            say!("STOP-CLASS: the world says {l:?}");
        }
        self.said
            .drain(..)
            .filter(|l| {
                l.contains("walk out")
                    || l.contains("restart")
                    || bodies.iter().any(|b| l.contains(&format!("{} ", show(*b))))
            })
            .collect()
    }
}

/// A creator's batches on a served world.
struct Edits {
    world: UnixStream,
    actor: Actor,
    n: u64,
    planned: u64,
}

impl Edits {
    fn on(socket: &Path, actor: Actor) -> Edits {
        let world = connect_socket(socket);
        world
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        Edits {
            world,
            actor,
            n: 0,
            planned: 0,
        }
    }

    /// The batch's answer, whatever it is; asked again only while it is stale.
    fn send(&mut self, w: &Seeded, ops: &[Op]) -> Got {
        loop {
            self.n += 1;
            let bytes = edit_batch_intent(w, self.actor, self.n, self.planned, ops.to_vec());
            self.world
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            self.world.write_all(&bytes).unwrap();
            let got = socket_answer(&mut self.world);
            self.planned = self.planned.max(got.version);
            if got.reason != "edit.stale" {
                return got;
            }
        }
    }
}

fn socket_of(w: &Seeded) -> PathBuf {
    w.dir.parent().unwrap().join("s")
}

/// Soul `h` (body `body`) walks to exactly `to`, by legs of one tick's step: it is there to 2 µm, or the reason why not.
fn exactly(
    (dir, socket, g): (&Path, &Path, Id),
    h: &mut Hand,
    body: Id,
    to: Vec3,
) -> Result<(), String> {
    let to = v3(whole(to.x), 0, whole(to.z));
    let at = || rest_on(dir, socket, &[body])[0];
    let from = at();
    let far = plan(from, to);
    if far > 320_000 {
        let near = |t: i64, f: i64| t + ((f - t) as i128 * 300_000 / far as i128) as i64;
        let way = v3(near(to.x, from.x), 0, near(to.z, from.z));
        h.walk_to(g, way);
        let got = socket_end(&mut h.s);
        say!(
            "{}: 0.3 m off {to:?}, sent to {way:?}: {got:?}; it is at {:?}",
            show(body),
            at()
        );
        if got.kind != 1 {
            return Err(format!("{}0.3 m off {to:?}: {got:?}", no_next_mark(&got)));
        }
    }
    let from = at();
    let legs = plan(from, to) / 65_000 + 1;
    for n in 1..=legs {
        let leg = |a: i64, b: i64| whole(a + (b - a) * n / legs);
        let way = v3(leg(from.x, to.x), 0, leg(from.z, to.z));
        h.walk_to(g, way);
        let got = socket_end(&mut h.s);
        let now = at();
        say!(
            "{}: leg {n} of {legs}, sent to {way:?}: {got:?}; it is at {now:?}",
            show(body)
        );
        if got.kind != 1 {
            return Err(format!(
                "{}leg {n} of {legs} to {to:?}: {got:?}; it is at {now:?}",
                no_next_mark(&got)
            ));
        }
    }
    let there = at();
    match plan(there, to) <= 2 {
        true => Ok(()),
        false => Err(format!("sent to {to:?}, it is at {there:?}")),
    }
}

/// What begins the words for an ordinary walk's refusal that names no next.
const NO_NEXT: &str = "REFUSED WITH NO NEXT: ";

fn no_next_mark(got: &Got) -> &'static str {
    match got.kind != 1 && !got.detail.contains("next:") {
        true => NO_NEXT,
        false => "",
    }
}

/// Whether the running ground holds a body at `p`, by a real walk: Soul `h` is sent there by one tick's legs from a
/// control 0.6 m back toward `from`, which must hold. `p` is rounded to the millimetre, toward `near`, so never to easier
/// ground. `Err` says why there is no reading.
fn stands_on(
    (dir, socket, g): (&Path, &Path, Id),
    h: &mut Hand,
    body: Id,
    (p, near, from): (Vec3, Vec3, Vec3),
) -> Result<bool, String> {
    let toward = |v: i64, n: i64| {
        let down = v.div_euclid(1000) * 1000;
        down + if n >= v && v > down { 1000 } else { 0 }
    };
    let to = v3(toward(p.x, near.x), 0, toward(p.z, near.z));
    let far = plan(from, to).max(1);
    let back = |a: i64, b: i64| whole(a + ((b - a) as i128 * 600_000 / far as i128) as i64);
    let control = v3(back(to.x, from.x), 0, back(to.z, from.z));
    h.walk_to(g, from);
    let got = socket_end(&mut h.s);
    if got.kind != 1 {
        return Err(format!("not at its start {from:?}: {got:?}"));
    }
    exactly((dir, socket, g), h, body, control).map_err(|e| format!("the control: {e}"))?;
    let got = exactly((dir, socket, g), h, body, to);
    let at = rest_on(dir, socket, &[body])[0];
    say!(
        "THE RUNNING GROUND by a real walk of {}: sent to {to:?} from the control {control:?}: {got:?}; it is {} µm off",
        show(body),
        plan(at, to)
    );
    Ok(plan(at, to) <= 2)
}

/// The creator's crate in the part's square, as [`solids`].
fn crate_op(w: &Seeded) -> Op {
    let mut op = solids(w, &[[0, 0, CRATE_HALF, CRATE_HALF]]);
    if let Op::Place { at, .. } = &mut op {
        at.position = Vec3::new(CRATE.0, 0, CRATE.1);
    }
    op
}

/// A place and turn in a node that has its own, in what that node is in.
fn compose((at, turn): (Vec3, Quat), (place, own): (Vec3, Quat)) -> Option<(Vec3, Quat)> {
    let o = turn.rotate(place).ok()?;
    let at = v3(at.x + o.x, at.y + o.y, at.z + o.z);
    Some((at, turn.then(own).ok()?))
}

/// Where the frame is on the ground, and its turn: held, by arithmetic (the crew node's place and the frame's in it, in
/// the tree); else by the tree itself. `true` with a held one. `Err` when it is neither, or can't be read.
fn frame_pose(w: &Seeded, (part, crew): (Id, Id)) -> Result<(bool, (Vec3, Quat)), String> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let node = |id: Id| t.handle(id).and_then(|h| t.node(h));
    let n = node(part).ok_or("the frame is not in the tree")?;
    if n.parent() != Some(crew) {
        let ends = t.handle(part).zip(t.handle(w.ground));
        let x = ends.and_then(|(p, g)| xform_to(t, p, g).ok());
        let x = x.ok_or("the frame is not held, and has no place on the ground")?;
        return Ok((false, (x.pos, x.rot)));
    }
    let c = node(crew).ok_or("the crew's node is not in the tree")?;
    if c.parent() != Some(w.ground) {
        return Err("the crew's node is not on the ground".to_owned());
    }
    let outer = c.place().map(|p| (p.position, p.orientation));
    let inner = n.place().map(|p| (p.position, p.orientation));
    let both = outer.zip(inner);
    let at = both.and_then(|(c, n)| compose(c, n));
    Ok((true, at.ok_or("the frame's place can't be worked out")?))
}

/// How far `p` is from the frame's nearest post: a held frame's by arithmetic, from a crew node that must be within 1 mm
/// of the middle of the carriers' places at rest (`both`); else by the tree. With whether it is held.
fn off_frame(w: &Seeded, ids: (Id, Id), both: &[Vec3], p: Vec3) -> Result<(bool, i64), String> {
    let (held, pose) = frame_pose(w, ids)?;
    if held {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let node = t
            .handle(ids.1)
            .and_then(|h| t.node(h))
            .and_then(|n| n.place());
        let node = node.ok_or("the crew's node has no place")?.position;
        let mid = v3((both[0].x + both[1].x) / 2, 0, (both[0].z + both[1].z) / 2);
        if plan(node, mid) > 1_000 {
            return Err(format!(
                "the crew's node is {} µm from the carriers' middle, so the held posts are not worked out",
                plan(node, mid)
            ));
        }
    }
    let off = off_boxes(pose, FRAME_POSTS, p).ok_or("the posts can't be worked out")?;
    Ok((held, off))
}

/// What was read of a body after one of its walks: each condition holds, fails, or could not be read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Facts {
    /// Its walk was done, and it is at rest at least 900 mm from where it was at rest before it ([`walked`]).
    walked: Option<bool>,
    /// At rest, by two agreeing reads.
    rest: Option<bool>,
    /// At least 280 mm from every box of the tree that a body meets.
    boxes: Option<bool>,
    /// At least 280 mm from each of the frame's posts (arithmetic when it is held).
    posts: Option<bool>,
    /// No other body's middle nearer than 300 mm.
    apart: Option<bool>,
    /// The mover holds where it stopped, by a real walk. Asked only of the third Soul in its first part.
    mover: Option<bool>,
    /// The world moved someone, anyone, since its walk was sent.
    moved: Option<bool>,
    /// It was moved before that walk, by the world or with no known reason.
    before: bool,
}

/// What its facts say of whether a body is out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LiveOut {
    Yes,
    No,
    /// All holds, but the world moved someone since its walk was sent: it doesn't show that it could have left by itself.
    AfterMove,
    /// All holds, but it was moved before its walk.
    MovedBefore,
    Undecided,
}

/// Whether a walk worked: answered done (kind 1), and at rest at least 900 mm from its place at rest before it. A
/// refused one did not, wherever its body is; a done one with a place that wasn't read is not known.
fn walked(kind: u64, from: Option<Vec3>, at: Option<Vec3>) -> Option<bool> {
    match (kind == 1, from.zip(at)) {
        (false, _) => Some(false),
        (true, both) => both.map(|(from, at)| plan(from, at) >= 900_000),
    }
}

/// What a walk's facts say of its body, only when it is `judge`d: a carrier's walk, or any walk after the leave, never
/// is, so none of them says out.
fn judged(f: Facts, judge: bool) -> Option<LiveOut> {
    judge.then(|| live_out(f))
}

/// How far from the frame's nearest post, with where that distance comes from.
fn said_off(off: &Result<(bool, i64), String>) -> String {
    match off {
        Ok((true, um)) => format!("{um} µm (held, so arithmetic)"),
        Ok((false, um)) => format!("{um} µm (not held, so from its place in the tree)"),
        Err(e) => format!("not read: {e}"),
    }
}

fn live_out(f: Facts) -> LiveOut {
    let all = [f.walked, f.rest, f.boxes, f.posts, f.apart, f.mover];
    if all.contains(&Some(false)) {
        LiveOut::No
    } else if all.contains(&None) || f.moved.is_none() {
        LiveOut::Undecided
    } else if f.moved == Some(true) {
        LiveOut::AfterMove
    } else if f.before {
        LiveOut::MovedBefore
    } else {
        LiveOut::Yes
    }
}

/// A 1 m step the way from `from` to `to`, µm, whole millimetres.
fn metre_from(from: Vec3, to: Vec3) -> (i64, i64) {
    let far = plan(from, to).max(1);
    let m = |a: i64, b: i64| whole(((b - a) as i128 * M as i128 / far as i128) as i64);
    (m(from.x, to.x), m(from.z, to.z))
}

/// Whether the frame is held in `copy` (its parent is the crew, both carriers have `souls:member` links with the crew,
/// and the tree's grips name the frame and both carriers), whether it lies on the ground, and all of it in words.
fn held_in(
    copy: &replica::apply::Replica,
    ground: Id,
    (part, crew): (Id, Id),
    bodies: &[Id],
) -> (bool, bool, String) {
    let t = copy.tree();
    let at = |id: Id| {
        t.handle(id).and_then(|h| t.node(h)).map(|n| {
            format!(
                "parent {:?}, slot {:?}, place {:?}, field numbers {:?}",
                n.parent().map(show),
                n.slot(),
                n.place(),
                n.fields().keys().collect::<Vec<_>>()
            )
        })
    };
    let parent = t
        .handle(part)
        .and_then(|h| t.node(h))
        .and_then(|n| n.parent());
    let on_ground = t
        .handle(part)
        .zip(t.handle(ground))
        .and_then(|(p, g)| xform_to(t, p, g).ok())
        .map(|x| x.pos);
    let mut links = Vec::new();
    let mut members = [false; 2];
    for (k, body) in bodies.iter().enumerate() {
        for e in t.links_at(*body) {
            let Some((ty, ends, ..)) = t.link(e.link) else {
                continue;
            };
            if ends.contains(&crew) {
                links.push(format!(
                    "{} between {} and {}",
                    ty.as_str(),
                    show(ends[0]),
                    show(ends[1])
                ));
                if k < 2 && ty.as_str() == "souls:member" {
                    members[k] = true;
                }
            }
        }
    }
    let grips = worldd::engine::holds_on(t, crew);
    let gripped = grips.as_ref().is_some_and(|h| {
        h.load == part
            && bodies[..2]
                .iter()
                .all(|b| h.holds.iter().any(|x| x.body == *b))
    });
    let held = parent == Some(crew) && members == [true; 2] && gripped;
    let said = grips.map(|h| {
        let holds: Vec<String> = (h.holds.iter())
            .map(|x| {
                format!(
                    "{} at {:?} by {:?}, hands {:?}",
                    show(x.body),
                    x.at,
                    x.grip,
                    x.hands
                )
            })
            .collect();
        format!(
            "load {}, phase {:?}, since {}, until {:?}, holds {holds:?}",
            show(h.load),
            h.phase,
            h.since,
            h.until
        )
    });
    (
        held,
        parent == Some(ground),
        format!(
            "HELD {held} (its parent is the crew {}, both members {members:?}, both in the grips {gripped}); the frame: {:?}, on the ground at {on_ground:?}; the crew's node: {:?}; links with the crew {links:?}; grips {said:?}",
            parent == Some(crew),
            at(part),
            at(crew)
        ),
    )
}

/// KNOWN ANSWERS for the reader of the world's moves, on records made with the engine's own functions and never
/// written to a world. This tests the reader, not the world.
#[test]
fn onto_0_move_reader() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::{entry, restarted, stepped_aside};
    let id = |n| Id::new(Scope([7; 16]), n).expect("an id");
    let (ground, walker, body, other) = (id(1), id(2), id(3), id(4));
    let (from, to) = (v3(M, 0, M), v3(2 * M, 0, M));
    let of = |who: Id, rung: Rung| {
        entry(&Record {
            at: 1,
            who,
            order: who,
            rung,
        })
    };
    let moved = |e: &replica::effects::Effect| -> Vec<Id> {
        let got = moves_in(std::iter::once((0, e))).expect("the reader reads it");
        got.into_iter().map(|m| m.1).collect()
    };
    let aside = of(
        walker,
        Rung::StepAside {
            body,
            node: ground,
            from,
            to,
        },
    );
    // Both ways the engine writes a step aside: it moves the body, never the walker.
    for e in [&aside, &stepped_aside(1, walker, body, ground, from, to)] {
        assert_eq!(moved(e), [body], "a step aside: {e:?}");
    }
    assert_eq!(
        moved(&restarted(1, body, "resume-placed", ground, from, to)),
        [body]
    );
    let out = Rung::WalkOut {
        node: ground,
        from,
        to,
    };
    assert_eq!(moved(&of(body, out)), [body]);
    assert_eq!(moved(&of(body, Rung::WalkedOut { at: to })), [body]);
    // Neither word moves anyone, and each is recorded for every body it names.
    let way = of(walker, Rung::MakeWay { to: body });
    let turn = of(walker, Rung::Shoulder);
    for (e, named) in [(&way, vec![walker, body]), (&turn, vec![walker])] {
        assert!(moved(e).is_empty(), "not a move: {e:?}");
        for b in [walker, body, other] {
            let words = asked_in(std::iter::once((0, e)), &[b]);
            assert_eq!(words.len(), usize::from(named.contains(&b)), "{b:?}: {e:?}");
        }
    }
    // A step aside written on another body, or that names no body, fails the reader.
    let mut elsewhere = aside.clone();
    elsewhere.envelope.node = walker;
    let mut nobody = aside.clone();
    nobody.events.as_mut().expect("its event")[0]
        .fields
        .remove(&3);
    let mut no_first = of(body, Rung::WalkedOut { at: to });
    no_first.events.as_mut().expect("its event")[0]
        .fields
        .remove(&1);
    for e in [&elsewhere, &nobody, &no_first] {
        let got = moves_in(std::iter::once((0, e)));
        say!("KNOWN: the reader on a record it must refuse: {got:?}");
        assert!(
            got.is_err_and(|e| e.starts_with("THE READER FAILS")),
            "THE READER CAN'T FAIL: {e:?}"
        );
    }
    // A walk's end: at its point only with the word `done` and 0 mm, and every field is given.
    let end = |word: &str, mm: Option<u64>, by: Option<Id>| {
        let mut e = way.clone();
        let ev = &mut e.events.as_mut().expect("its event")[0];
        ev.name = Name::new(answers::MOVE_ENDED).unwrap();
        ev.fields = BTreeMap::from([
            (1, body.to_value()),
            (2, Value::Bytes(word.as_bytes().to_vec())),
        ]);
        ev.fields.extend(mm.map(|mm| (7, Value::Uint(mm))));
        ev.fields.extend(by.map(|by| (11, by.to_value())));
        e
    };
    for (word, mm, by, there) in [
        ("done", Some(0), None, true),
        ("done", Some(697), None, false),
        ("done", None, None, false),
        (answers::DONE_SHORT, Some(412), Some(other), false),
        (answers::DONE_SHORT, Some(0), Some(other), false),
        (answers::GOAL_MOVED, Some(300), None, false),
        ("goal-unreachable", None, None, false),
    ] {
        let e = end(word, mm, by);
        let got = ends_in(std::iter::once((0, &e))).expect("the reader reads it");
        say!("KNOWN: a walk's end: {got:?}");
        assert_eq!(got.len(), 1);
        assert_eq!((got[0].0, got[0].1), (body, there), "{word} {mm:?}");
        assert!(got[0].2.contains(&format!("2: {word:?}")), "{got:?}");
        assert_eq!(got[0].2.contains("7: "), mm.is_some(), "{got:?}");
        assert_eq!(got[0].2.contains("11: "), by.is_some(), "{got:?}");
    }
    assert!(ends_in(std::iter::once((0, &aside))).is_ok_and(|e| e.is_empty()));
    let mut unnamed = end("done", Some(0), None);
    unnamed.events.as_mut().expect("its event")[0]
        .fields
        .remove(&1);
    let got = ends_in(std::iter::once((0, &unnamed)));
    assert!(
        got.is_err_and(|e| e.starts_with("THE READER FAILS")),
        "THE READER CAN'T FAIL: {unnamed:?}"
    );
    say!("KNOWN: the reader's every answer is as it must be");
}

/// KNOWN ANSWERS for a move with no known reason, and for what a move does to a result, by the very functions that the
/// counted starts call ([`a_shift`] and [`verdict`]). Its events are made with the engine's own functions, and never
/// written to a world. This tests these decisions, not the world.
#[test]
fn onto_0_unknown_move() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::{entry, restarted, stepped_aside};
    let id = |n| Id::new(Scope([9; 16]), n).expect("an id");
    let (ground, body, other) = (id(1), id(2), id(3));
    let (at, to) = (v3(M, 5, M), v3(2 * M, 5, M));
    let of = |who: Id, rung: Rung| {
        entry(&Record {
            at: 1,
            who,
            order: who,
            rung,
        })
    };
    let aside = |walker: Id, body: Id| {
        of(
            walker,
            Rung::StepAside {
                body,
                node: ground,
                from: at,
                to,
            },
        )
    };
    let out = |who: Id| {
        of(
            who,
            Rung::WalkOut {
                node: ground,
                from: at,
                to,
            },
        )
    };
    // Each named move of `who`, in the four words and in both ways the engine writes a step aside.
    let moves_of = |who: Id, by: Id| {
        vec![
            ("a step aside", aside(by, who)),
            (
                "a step aside for a form",
                stepped_aside(1, by, who, ground, at, to),
            ),
            ("a walk-out", out(who)),
            ("a walked-out", of(who, Rung::WalkedOut { at: to })),
            (
                "a restart",
                restarted(1, who, "resume-placed", ground, at, to),
            ),
        ]
    };
    let read = |e: &replica::effects::Effect| {
        moves_in(std::iter::once((0, e))).expect("the reader reads it")
    };
    let way = |to: Id, who: Id| of(who, Rung::MakeWay { to });
    let words = [
        ("a make-way to it", way(body, other)),
        ("a make-way from it", way(other, body)),
        ("its own shoulder turn", of(body, Rung::Shoulder)),
    ];
    // The same place, then 1 µm off on each axis.
    let same = (at, at);
    let off = [
        (at, v3(at.x + 1, at.y, at.z)),
        (at, v3(at.x, at.y + 1, at.z)),
        (at, v3(at.x, at.y, at.z + 1)),
    ];
    for still in [true, false] {
        let changed = if still {
            Shift::ReasonNotKnown
        } else {
            Shift::NotJudged
        };
        assert_eq!(a_shift(body, same, still, &[]), Shift::NotMoved);
        for places in off {
            assert_eq!(a_shift(body, places, still, &[]), changed, "{places:?}");
        }
        // A named move of its own body is the world's, its place the same or not.
        for (what, e) in moves_of(body, other) {
            let moves = read(&e);
            for places in std::iter::once(same).chain(off) {
                let got = a_shift(body, places, still, &moves);
                assert_eq!(got, Shift::ByWorld, "{what}, still {still}, {places:?}");
            }
        }
        // Another body's is not its own, a step aside done for this body among them; nor is either word.
        let others = moves_of(other, body).into_iter().chain(words.clone());
        for (what, e) in others {
            let moves = read(&e);
            assert_eq!(
                a_shift(body, same, still, &moves),
                Shift::NotMoved,
                "{what} of another, still {still}"
            );
            for places in off {
                let got = a_shift(body, places, still, &moves);
                assert_eq!(got, changed, "{what} of another, still {still}, {places:?}");
            }
        }
    }
    // Every combination: moved, a try got it out, a reading was undecided; its result, and whether it stops the job.
    let all = [
        ((false, false, false), (Verdict::NoTryGotOut, true)),
        ((false, false, true), (Verdict::Undecided, false)),
        ((false, true, false), (Verdict::Out, false)),
        ((false, true, true), (Verdict::Out, false)),
        ((true, false, false), (Verdict::Moved, true)),
        ((true, false, true), (Verdict::Moved, false)),
        ((true, true, false), (Verdict::Moved, false)),
        ((true, true, true), (Verdict::Moved, false)),
    ];
    for ((moved, out, undecided), want) in all {
        let got = verdict(moved, out, undecided);
        assert_eq!(got, want, "moved {moved}, out {out}, undecided {undecided}");
        say!("KNOWN: moved {moved}, out {out}, undecided {undecided}: {got:?}");
    }
    say!("KNOWN: every case of a move with no known reason, and every result, is as it must be");
}

/// KNOWN ANSWERS for what makes a body out ([`live_out`], the function the live test calls), over every combination.
#[test]
fn onto_0_live_out() {
    let p = |x: i64| Some(v3(x, 0, 0));
    for (kind, from, at, want) in [
        (1, p(0), p(900_000), Some(true)),
        (1, p(0), p(899_999), Some(false)),
        (1, p(0), p(0), Some(false)),
        (2, p(0), p(1_000_000), Some(false)),
        (2, p(0), p(0), Some(false)),
        (2, None, None, Some(false)),
        (1, None, p(0), None),
        (1, p(0), None, None),
    ] {
        assert_eq!(walked(kind, from, at), want, "{kind}: {from:?} to {at:?}");
    }
    let good = Facts {
        walked: Some(true),
        rest: Some(true),
        boxes: Some(true),
        posts: Some(true),
        apart: Some(true),
        mover: Some(true),
        moved: Some(false),
        before: false,
    };
    assert_eq!(live_out(good), LiveOut::Yes);
    let each: [fn(&mut Facts, Option<bool>); 6] = [
        |f, v| f.walked = v,
        |f, v| f.rest = v,
        |f, v| f.boxes = v,
        |f, v| f.posts = v,
        |f, v| f.apart = v,
        |f, v| f.mover = v,
    ];
    for set in each {
        for (value, want) in [(Some(false), LiveOut::No), (None, LiveOut::Undecided)] {
            let mut f = good;
            set(&mut f, value);
            assert_eq!(live_out(f), want, "{f:?}");
        }
    }
    // A Soul already clear of everything, whose own walk was refused (or got it no farther), is never out, even where
    // the mover holds its place.
    for (kind, at) in [(2, p(0)), (2, p(1_000_000)), (1, p(0)), (1, p(899_999))] {
        let f = Facts {
            walked: walked(kind, p(0), at),
            ..good
        };
        assert_eq!(judged(f, true), Some(LiveOut::No), "{kind}, to {at:?}");
        say!(
            "KNOWN: already clear, its walk of kind {kind} ended at {at:?}: {:?}",
            judged(f, true)
        );
    }
    for (moved, before, want) in [
        (Some(true), false, LiveOut::AfterMove),
        (Some(true), true, LiveOut::AfterMove),
        (Some(false), true, LiveOut::MovedBefore),
        (None, false, LiveOut::Undecided),
    ] {
        let f = Facts {
            moved,
            before,
            ..good
        };
        assert_eq!(live_out(f), want, "{f:?}");
    }
    // Over all 3^7 * 2 combinations: out only with every condition met, and not out whenever one fails.
    let values = [Some(true), Some(false), None];
    let (mut yes, mut all) = (0, 0);
    for n in 0..values.len().pow(7) * 2 {
        let v = |i: u32| values[n / values.len().pow(i) % values.len()];
        let f = Facts {
            rest: v(0),
            boxes: v(1),
            posts: v(2),
            apart: v(3),
            mover: v(4),
            moved: v(5),
            walked: v(6),
            before: n >= values.len().pow(7),
        };
        // No walk that isn't judged says anything, whatever its facts; nor could one whose mover isn't asked say out.
        assert_eq!(judged(f, false), None, "{f:?}");
        let unasked = live_out(Facts { mover: None, ..f });
        assert!(
            matches!(unasked, LiveOut::No | LiveOut::Undecided),
            "{f:?}: {unasked:?}"
        );
        let out = live_out(f);
        assert_eq!(judged(f, true), Some(out));
        let six = [f.walked, f.rest, f.boxes, f.posts, f.apart, f.mover];
        assert_eq!(out == LiveOut::Yes, f == good, "{f:?}: {out:?}");
        assert_eq!(
            out == LiveOut::No,
            six.contains(&Some(false)),
            "{f:?}: {out:?}"
        );
        assert!(
            f.walked == Some(true) || matches!(out, LiveOut::No | LiveOut::Undecided),
            "{f:?}: {out:?}"
        );
        (yes, all) = (yes + usize::from(out == LiveOut::Yes), all + 1);
    }
    assert_eq!((yes, all), (1, 4_374));
    say!("KNOWN: out in {yes} of {all} combinations, the one with every condition met");
    say!(
        "KNOWN: a walk that isn't judged (a carrier's, or any after the leave) says nothing in all {all}"
    );
}

// ---- The end of what is copied word for word. ----

/// How far from the frame's middle each carrier stands to take it, µm (1.0 m, so neither is on ground cut round a post
/// of a frame set down between them).
const HALF: i64 = M;
/// The walls' clear width, µm: the test world's own narrow corridor and door (0.9 m). Ground is cut 341 mm from each
/// wall, which leaves a band of 218 mm. A body keeps 315 mm from another's middle (165 mm in a shoulder turn).
const GAP: i64 = 900;
/// How near its target a walk must end to have got past, µm.
const AT: i64 = 50_000;

/// The events that say a load was set down, or that a crew broke, ended or lost a member.
const BREAKS: [&str; 9] = [
    "souls:carry-set-down",
    "souls:carry-blocked",
    "souls:carriers-apart",
    "souls:crew-held-up",
    "souls:partner-left",
    "souls:member-gone",
    "souls:activity-left",
    "souls:activity-ended",
    "souls:activity-expired",
];

/// A new folder for a test's world. Not [`scratch`], which deletes one of its name: this fails when there is one.
fn fresh(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    std::fs::create_dir(&d).expect("NO RESULT: a new folder");
    d
}

/// A served world. Soul `third` (an index into `hands` and `bodies`) is the walker. With a crew, 0 is its front and 1
/// its back, and the last Soul only reads ground in the known answers.
struct Crew {
    w: Seeded,
    run: Run,
    edits: Edits,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    third: usize,
    /// The part and the crew's node: none in a control.
    ids: Option<(Id, Id)>,
    span: i64,
}

impl Crew {
    /// A world with no crew and one Soul, the walker, which has walked once.
    fn none(tag: &str) -> Crew {
        let d = fresh(tag);
        let (facts, _) = yard_world(&d);
        let w = seed_entries(&d, &facts, 4, (52, -20), Some(&d.join("entries")));
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = d.join("s");
        let run = Run::start(&w.dir, &socket);
        let edits = Edits::on(&socket, actor);
        let mut hands = vec![Hand::new(&socket, &w, w.souls[2])];
        go(
            &mut hands,
            w.ground,
            &[(0, v3(54 * M, 0, -17 * M))],
            "its first walk",
        );
        let bodies = vec![body_of(&w, w.souls[2])];
        Crew {
            run,
            edits,
            hands,
            bodies,
            third: 0,
            ids: None,
            span: 0,
            w,
        }
    }

    /// #5623's `Crew::taken`, up to the second take in the yard, each carrier [`HALF`] from the frame's middle. Changed:
    /// a folder that is never deleted ([`fresh`]), this struct's fields, and always the legs of [`exactly`].
    fn taken(tag: &str) -> Result<Crew, String> {
        let d = fresh(tag);
        let (facts, _) = yard_world(&d);
        let w = seed_entries(&d, &facts, 4, (52, -20), Some(&d.join("entries")));
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = d.join("s");
        let run = Run::start(&w.dir, &socket);
        let (_, rules) = served_copy(&w);
        let mut edits = Edits::on(&socket, actor);
        let stand = Op::Place {
            name: 1,
            kind: full_kind(&rules, "mars:frame_stand"),
            parent: Ref::Node(w.ground),
            at: Spot {
                slot: None,
                position: Vec3::new(YARD.0, 0, YARD.1 - 6 * M),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: w.ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        let got = edits.send(&w, &[stand]);
        if got.kind != 1 {
            return Err(format!("the edit that places the stand: {got:?}"));
        }
        let stand = got.names[&1];
        let got = edits.send(&w, &[upright(&w, &rules, Some((stand, 1)), 0, 0)]);
        if got.kind != 1 {
            return Err(format!("the edit that places the frame: {got:?}"));
        }
        let part = got.names[&1];
        let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let g = w.ground;
        let mid = where_is(&w, part).2;
        go(
            &mut hands,
            g,
            &[(0, on(mid, EAST, M)), (1, on(mid, EAST, -M))],
            "to the part's edges",
        );
        for k in 2..4 {
            let to = v3((50 + 2 * k as i64) * M, 0, -17 * M);
            go(&mut hands, g, &[(k, to)], "its first walk");
        }
        let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
        let take = BTreeMap::from([(1, part.to_value())]);
        let crew = crew_of(&w, &mut hands[..2], &bodies);
        let got = hands[0].act("part:take", crew, take.clone());
        if got.kind != 1 {
            return Err(format!("the first take: {got:?}"));
        }
        let mark = all_parts(&w.dir).len();
        let mut c = Crew {
            run,
            edits,
            hands,
            bodies,
            third: 2,
            ids: Some((part, crew)),
            span: 0,
            w,
        };
        let at = c.rest();
        c.span = plan(at[0], at[1]);
        let out = at[0].z - FRAME_OUT;
        let to = c.span / 2;
        for to in [
            v3(at[0].x, 0, out),
            v3(YARD.0 + 4 * M, 0, out),
            v3(YARD.0 + 4 * M, 0, YARD.1),
            v3(YARD.0 + to, 0, YARD.1),
        ] {
            let end = c.led(to, EAST);
            if end.kind != 1 {
                still_held(&c, mark, tag);
                return Err(format!("the carry to the yard: {end:?}"));
            }
        }
        c.rest();
        let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
        if got.kind != 1 {
            still_held(&c, mark, tag);
            return Err(format!("the set-down in the yard: {got:?}"));
        }
        c.rest();
        let mid = where_is(&c.w, part).2;
        let mid = v3(whole(mid.x), 0, whole(mid.z));
        let far = 1_500_000;
        go(
            &mut c.hands,
            g,
            &[(0, on(mid, EAST, far)), (1, on(mid, EAST, -far))],
            "off its edges",
        );
        for (k, x) in [(0, HALF), (1, -HALF)] {
            c.exactly(k, v3(mid.x + x, 0, mid.z))?;
        }
        let at = c.rest();
        c.span = plan(at[0], at[1]);
        let got = c.hands[0].act("part:take", crew, take);
        match got.kind {
            1 => Ok(c),
            _ => Err(format!("SETUP: taken again in the yard: {got:?}")),
        }
    }

    fn socket(&self) -> PathBuf {
        socket_of(&self.w)
    }

    /// Every Soul's body at rest, in [`Crew::bodies`]' order.
    fn rest(&self) -> Vec<Vec3> {
        rest_on(&self.w.dir, &self.socket(), &self.bodies)
    }

    fn try_rest(&self) -> Result<Vec<Vec3>, String> {
        try_rest(&self.w.dir, &self.socket(), &self.bodies, 30)
    }

    /// The front's crew walk to `to`, the load's heading `dir`, its back the span behind: its end.
    fn led(&mut self, to: Vec3, dir: (i64, i64)) -> Got {
        let back = on(to, dir, -self.span);
        self.hands[0].send("eden:walk", self.w.ground, heading_walk(to, back));
        socket_end(&mut self.hands[0].s)
    }

    fn exactly(&mut self, k: usize, to: Vec3) -> Result<(), String> {
        let (dir, socket, g) = (self.w.dir.clone(), self.socket(), self.w.ground);
        exactly((&dir, &socket, g), &mut self.hands[k], self.bodies[k], to)
    }

    /// Whether the frame is held, and all of it in words: none without a crew. "Held" is decided by its parent ([`frame_pose`]).
    fn held(&self) -> Option<(Result<bool, String>, String)> {
        let ids = self.ids?;
        let (copy, _) = served_copy(&self.w);
        let pose = frame_pose(&self.w, ids);
        let words = held_in(&copy, self.w.ground, ids, &self.bodies).2;
        Some((
            pose.as_ref().map(|p| p.0).map_err(Clone::clone),
            format!("the frame's place and turn {pose:?}; {words}"),
        ))
    }

    /// Each event from part `from` on that says a load was set down, or that a crew broke, ended or lost a member
    /// ([`BREAKS`]). A set-down that a crew asks for needn't write one: only the frame's parent shows that one.
    fn carry_words(&self, from: usize) -> Vec<String> {
        let parts = all_parts(&self.w.dir);
        (effects_of(&parts, from))
            .flat_map(|(n, e)| e.events.iter().flatten().map(move |ev| (n, ev)))
            .filter(|(_, ev)| BREAKS.contains(&ev.name.as_str()))
            .map(|(n, ev)| format!("{} {} (part {n})", ev.name.as_str(), said(&ev.fields)))
            .collect()
    }
}

/// Which case, and so where everything is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Case {
    Open,
    Path,
    Room,
}

impl Case {
    /// The walls, mm: each box's west, north, east and south sides. One thing holds them all.
    fn walls(self) -> Vec<[i64; 4]> {
        let half = GAP / 2;
        let (n, s) = (-26_000 - half, -26_000 + half);
        // The room's west wall is at the door for the room, and at the path's east end for the path.
        let (w0, w1) = match self {
            Case::Open => return Vec::new(),
            Case::Path => (60_300, 60_500),
            Case::Room => (58_900, 59_100),
        };
        let mut all = vec![
            [w0, -29_200, w1, n],
            [w0, s, w1, -25_000],
            [w0, -29_200, 68_200, -29_000],
            [w0, -25_200, 68_200, -25_000],
            [68_000, -29_200, 68_200, -25_000],
        ];
        if self == Case::Path {
            all.push([57_500, n - 200, 60_500, n]);
            all.push([57_500, s, 60_500, s + 200]);
        }
        all
    }

    /// Where the third Soul starts, how it gets there, and its target.
    fn walk(self) -> (Vec3, Vec<Vec3>, Vec3) {
        let at = |x: i64, z: i64| v3(x * 1_000, 0, z * 1_000);
        let (out, inside) = (at(53_000, -26_000), at(64_000, -27_000));
        match self {
            Case::Open => (
                at(59_000, -30_000),
                vec![at(61_000, -20_000), at(61_000, -30_000)],
                at(59_000, -22_000),
            ),
            Case::Path => (out, vec![], inside),
            Case::Room => (inside, vec![at(58_200, -23_000)], out),
        }
    }

    /// Whether `p` is on the far side of the crew from where the third Soul starts.
    fn far(self, p: Vec3) -> bool {
        match self {
            Case::Open => p.z > GOAL.1 + M,
            Case::Path => p.x > 60_500_000,
            Case::Room => p.x < 58_900_000,
        }
    }

    /// The way round the crew, by points, for "walk by another way". The walls leave none in the other two cases.
    fn way_round(self) -> Vec<Vec3> {
        match self {
            Case::Open => vec![v3(63 * M, 0, -28 * M), v3(63 * M, 0, -24 * M)],
            Case::Path | Case::Room => Vec::new(),
        }
    }
}

fn walls_op(w: &Seeded, case: Case) -> Op {
    let boxes: Vec<[i64; 4]> = (case.walls().iter())
        .map(|[x0, z0, x1, z1]| {
            assert!((x1 - x0) % 2 == 0 && (z1 - z0) % 2 == 0, "whole halves");
            let (hx, hz) = ((x1 - x0) / 2, (z1 - z0) / 2);
            [x0 + hx - GOAL.0 / 1000, z0 + hz - GOAL.1 / 1000, hx, hz]
        })
        .collect();
    let mut op = solids(w, &boxes);
    if let Op::Place { at, .. } = &mut op {
        at.position = Vec3::new(GOAL.0, 0, GOAL.1);
    }
    op
}

/// Whether a walk got its Soul past the crew.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Past {
    Yes,
    /// It did, after the world moved someone since the first walk past was sent: not shown without that move.
    AfterMove,
    No,
    Undecided,
}

/// Past only when its own walk was answered done (kind 1) and it is at rest within [`AT`] of its target, on the far
/// side (`off`: how far from it, and whether on that side; none when not read), and the world moved nobody since the
/// first walk was sent (`moved`; none when not read).
fn past(kind: u64, off: Option<(i64, bool)>, moved: Option<bool>) -> Past {
    match (kind, off, moved) {
        (k, ..) if k != 1 => Past::No,
        (_, None, _) => Past::Undecided,
        (_, Some((um, far)), _) if um > AT || !far => Past::No,
        (_, _, None) => Past::Undecided,
        (_, _, Some(true)) => Past::AfterMove,
        (_, _, Some(false)) => Past::Yes,
    }
}

/// Whether a walk got its Soul out of the room: it really ended outside, #5623's whole "out" check holds for that walk
/// (`out`: answered done, at rest 900 mm or more from where it started, and the rest of [`live_out`]), and the world
/// moved nobody since the room's first walk was sent (`moved`). It needn't be at its target.
fn room_out(outside: bool, out: LiveOut, moved: Option<bool>) -> LiveOut {
    match (outside, out, moved) {
        (false, ..) => LiveOut::No,
        (_, LiveOut::Yes, Some(true)) => LiveOut::AfterMove,
        (_, LiveOut::Yes, None) => LiveOut::Undecided,
        (_, out, _) => out,
    }
}

/// What a refusal's next names.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Next {
    /// "ask those in the way to make way": the client's only act for it is to speak.
    Ask,
    /// "walk again", "walk there again".
    Again,
    /// "a point beside it": its left, then its right.
    Beside,
    /// "walk by another way".
    OtherWay,
    /// A point it names, by its (x, z).
    Point(i64, i64),
}

/// Every next that `detail` names, in its own order. `Err` with words of a next it can't read in full.
fn nexts(detail: &str) -> Result<Vec<Next>, String> {
    let Some((_, next)) = detail.split_once("next: ") else {
        return match detail.contains("try: ") {
            true => Err(format!("a \"try\" and no \"next\": {detail:?}")),
            false => Ok(Vec::new()),
        };
    };
    let mut left = next.to_owned();
    let mut found = Vec::new();
    for (words, n) in [
        ("ask those in the way to make way", Next::Ask),
        ("walk there again", Next::Again),
        ("then walk again", Next::Again),
        ("choose a point beside it", Next::Beside),
        ("walk by another way", Next::OtherWay),
    ] {
        if let Some(at) = next.find(words) {
            found.push((at, n));
            left = left.replace(words, "");
        }
    }
    for (at, _) in next.match_indices("walk:") {
        let words: String = (next[at + 5..].chars())
            .take_while(|c| "-.,0123456789".contains(*c))
            .collect();
        let n: Vec<i64> = (words.trim_end_matches(['.', ',']).split(','))
            .filter_map(|v| v.parse::<f64>().ok())
            .map(|v| (v * 1e6).round() as i64)
            .collect();
        let [x, z] = n[..] else {
            return Err(format!("a named point that can't be read: {next:?}"));
        };
        found.push((at, Next::Point(x, z)));
        left = left.replace(&format!("walk:{words}"), "");
    }
    found.sort_by_key(|(at, _)| *at);
    let rest: Vec<&str> = (left.split(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty() && !["or", "then", "and", "act"].contains(w))
        .collect();
    match rest.is_empty() {
        true => Ok(found.into_iter().map(|(_, n)| n).collect()),
        false => Err(format!(
            "words of a next that aren't in the plan: {rest:?} in {next:?}"
        )),
    }
}

/// A case's world as its third Soul walks: what has been read since its first walk was sent.
struct Walker {
    c: Crew,
    case: Case,
    what: String,
    /// The part count when the first walk was sent, and everyone's places then.
    first: (usize, Vec<Vec3>),
    /// The part count and everyone's places at the last reading that [`Walker::shifts`] compared.
    last: (usize, Vec<Vec3>),
    start: Vec3,
    target: Vec3,
    /// Whether the third Soul has itself been moved by the world or with no known reason.
    before: bool,
    /// Whether a walk got it out of the room, by [`room_out`]: each walk's answer before its walk back, in order.
    room: Vec<LiveOut>,
    stops: Vec<String>,
}

impl Walker {
    fn stop(&mut self, why: String) {
        say!("STOP-CLASS: {}: {why}", self.what);
        self.stops.push(why);
    }

    /// The world's own moves of anyone since part `from`: none when they can't be read, which is a stop.
    fn moves(&mut self, from: usize) -> Option<Vec<(usize, Id, String)>> {
        let parts = all_parts(&self.c.w.dir);
        match moves_in(effects_of(&parts, from)) {
            Ok(m) => Some(m),
            Err(e) => {
                self.stop(format!("a move can't be read: {e}"));
                None
            }
        }
    }

    /// Who moved since the last reading ([`a_shift`]), now that everyone is `at`: each Soul that was sent nothing, and
    /// the third Soul too unless it `walks`. Moved by the world or with no known reason, it is `before` from then on.
    fn shifts(&mut self, when: &str, at: &[Vec3], walks: bool) -> Option<()> {
        let (mark, was) = self.last.clone();
        let parts = all_parts(&self.c.w.dir);
        let since = self.moves(mark)?;
        for (o, b) in self.c.bodies.clone().into_iter().enumerate() {
            let still = o != self.c.third || !walks;
            let acts = acts_of(&parts, mark, b);
            let shift = a_shift(b, (was[o], at[o]), still && acts.is_empty(), &since);
            if still && (shift != Shift::NotMoved || !acts.is_empty()) {
                say!(
                    "REPORT: {}: {when}: Soul {o}, which was sent no walk: {shift:?}, {:?} to {:?} ({} µm); its acts {acts:?}",
                    self.what,
                    was[o],
                    at[o],
                    plan(was[o], at[o])
                );
            }
            self.before |=
                o == self.c.third && matches!(shift, Shift::ByWorld | Shift::ReasonNotKnown);
        }
        self.last = (parts.len(), at.to_vec());
        Some(())
    }

    /// What the body of Soul `k` overlaps with everyone at `all`, as #5623's `overlaps` says it: a post nearer than
    /// 280 mm (arithmetic while the frame is held), a box of the tree nearer than that, or a middle nearer than 300 mm.
    fn overlaps(&self, all: &[Vec3], k: usize) -> Vec<String> {
        let (c, p) = (&self.c, all[k]);
        let mut out = Vec::new();
        if let Some(ids) = c.ids {
            let off = off_frame(&c.w, ids, &all[..2], p);
            if off.as_ref().map_or(true, |o| o.1 < RADIUS) {
                out.push(format!("the frame's nearest post: {}", said_off(&off)));
            }
        }
        if let Some(mm) = off_a_box(&c.w, p).filter(|mm| *mm < HUMAN_RADIUS) {
            out.push(format!("a box, {mm} mm off: {:?}", solids_near(&c.w, p)));
        }
        for (o, q) in all.iter().enumerate() {
            if o != k && plan(p, *q) < 300_000 {
                out.push(format!("Soul {o}'s body, {} µm", plan(p, *q)));
            }
        }
        out
    }

    /// Says everyone's places and distances, the frame, the crew, and every move, make-way, shoulder turn and walk end
    /// since part `from`. A frame not held, a set-down or a break is a stop, and so is anything that can't be read.
    fn record(&mut self, when: &str, from: usize) -> Option<Vec<Vec3>> {
        let what = format!("{}: {when}", self.what);
        let at = match self.c.try_rest() {
            Ok(at) => at,
            Err(e) => {
                self.stop(format!("{when}: UNDECIDED: not at rest: {e}"));
                return None;
            }
        };
        for (k, p) in at.iter().enumerate() {
            let apart: Vec<i64> = at.iter().map(|q| plan(*p, *q)).collect();
            let read = (self.c.ids).map(|ids| off_frame(&self.c.w, ids, &at[..2], *p));
            if let Some(Err(e)) = &read {
                self.stop(format!(
                    "{when}: Soul {k}'s distance to the frame can't be read: {e}"
                ));
            }
            let off = read.as_ref().map(said_off);
            say!(
                "{what}: RECORD: Soul {k} ({}) at {p:?}; overlaps {:?}; the frame's nearest post {off:?}; {:?} mm from the nearest box; {apart:?} µm from each Soul, itself too; links with the crew {:?}",
                show(self.c.bodies[k]),
                self.overlaps(&at, k),
                off_a_box(&self.c.w, *p),
                (self.c.ids).map(|ids| linked(&self.c.w, self.c.bodies[k], ids.1))
            );
        }
        if let Some((held, words)) = self.c.held() {
            say!("{what}: RECORD: HELD BY ITS PARENT {held:?}; {words}");
            if held != Ok(true) {
                self.stop(format!("{when}: the frame is not held: {held:?}"));
            }
        }
        let parts = all_parts(&self.c.w.dir);
        let moves = self.moves(from);
        let ends = ends_in(effects_of(&parts, from));
        let bodies = self.c.bodies.clone();
        let heard = self.c.run.heard(&bodies);
        if heard.iter().any(|l| l.contains("could not walk out")) {
            self.stop(format!("{when}: {heard:?}"));
        }
        say!(
            "{what}: RECORD: from part {from} to {}: every move by the world {moves:?}; not moves {:?}; walk ends (body, at its point by its own words, all fields) {ends:?}; the world's output {:?}",
            parts.len(),
            asked_in(effects_of(&parts, from), &bodies),
            heard
        );
        if let Err(e) = ends {
            self.stop(format!("{when}: a walk's end can't be read: {e}"));
        }
        let words = self.c.carry_words(from);
        say!("{what}: RECORD: set-down and break words since part {from}: {words:?}");
        if !words.is_empty() {
            self.stop(format!("{when}: a set-down or break word: {words:?}"));
        }
        Some(at)
    }

    /// The third Soul's one walk to `to`, its answer and everything after it said, and whether it got past by `to`.
    /// With `judge`, it is also judged as a walk out, by #5623's check, whose mover reading is more walks of its own.
    fn step(&mut self, to: Vec3, how: &str, judge: bool) -> Option<(Got, Past, LiveOut)> {
        let k = self.c.third;
        let from = match self.c.try_rest() {
            Ok(at) => at,
            Err(e) => {
                self.stop(format!("{how}: UNDECIDED: not at rest before it: {e}"));
                return None;
            }
        };
        self.shifts(&format!("before {how}"), &from, false)?;
        let mark = all_parts(&self.c.w.dir).len();
        self.c.hands[k].crew = None;
        self.c.hands[k].walk_to(self.c.w.ground, to);
        let got = socket_end(&mut self.c.hands[k].s);
        say!(
            "{}: {how}: THE THIRD SOUL'S WALK from {:?} to {to:?}: {got:?}",
            self.what,
            from[k]
        );
        let at = self.record(&format!("after {how}"), mark)?;
        let p = at[k];
        say!(
            "{}: {how}: it moved {} µm and is at {p:?}, {} µm from its point (a done isn't an arrival), on the far side {}",
            self.what,
            plan(from[k], p),
            plan(p, to),
            self.case.far(p)
        );
        // A Soul that sent nothing: its change of place is the world's, or of no known reason.
        self.shifts(how, &at, true)?;
        let first = self.first.0;
        let moved = self.moves(first)?;
        if !moved.is_empty() {
            say!(
                "REPORT: MOVED BY THE WORLD since the first walk was sent: {}: {moved:?}",
                self.what
            );
        }
        let off = Some((plan(p, to), self.case.far(p)));
        let passed = past(got.kind, off, Some(!moved.is_empty()));
        let mut out = LiveOut::Undecided;
        // A walk past in the room case is judged as a way out only when it really ended outside.
        let outside = self.case.far(p);
        if judge || (self.case == Case::Room && outside) {
            out = self.judge(mark, &got, (from[k], &at), how)?;
        }
        if self.case == Case::Room && !judge {
            let moved = self.moves(first).map(|m| !m.is_empty());
            let room = room_out(outside, out, moved);
            say!(
                "{}: {how}: OUT OF THE ROOM: {room:?}; it began the walk outside {}, and ended outside {outside}",
                self.what,
                self.case.far(from[k])
            );
            self.room.push(room);
        }
        say!(
            "{}: {how}: PAST: {passed:?}; OUT, when judged ({judge}): {out:?}",
            self.what
        );
        Some((got, passed, out))
    }

    /// #5623's facts of a walk and what they say ([`live_out`]), with no frame in a control (so no post). The mover
    /// is asked only when all else holds, as #5623 asks it: 0.9 m farther from the frame's place, and back.
    fn judge(
        &mut self,
        mark: usize,
        got: &Got,
        (from, at): (Vec3, &[Vec3]),
        how: &str,
    ) -> Option<LiveOut> {
        let (k, p) = (self.c.third, at[self.c.third]);
        let mut f = Facts {
            walked: walked(got.kind, Some(from), Some(p)),
            rest: Some(true),
            boxes: Some(off_a_box(&self.c.w, p).is_none_or(|mm| mm >= HUMAN_RADIUS)),
            posts: match self.c.ids {
                Some(ids) => (off_frame(&self.c.w, ids, &at[..2], p).ok()).map(|o| o.1 >= RADIUS),
                None => Some(true),
            },
            apart: Some((0..at.len()).all(|o| o == k || plan(at[o], p) >= 300_000)),
            mover: None,
            moved: None,
            before: self.before,
        };
        if [f.walked, f.boxes, f.posts, f.apart] == [Some(true); 4] {
            let mid = match self.c.ids {
                Some(ids) => frame_pose(&self.c.w, ids).map(|f| f.1.0),
                None => Ok(v3(GOAL.0, 0, GOAL.1)),
            };
            let Ok(mid) = mid else {
                self.stop(format!("{how}: the frame's place can't be read: {mid:?}"));
                return None;
            };
            let (x, z) = metre_from(mid, p);
            let back = v3(whole(p.x + x * 9 / 10), 0, whole(p.z + z * 9 / 10));
            let (dir, socket, g) = (self.c.w.dir.clone(), self.c.socket(), self.c.w.ground);
            let read = stands_on(
                (&dir, &socket, g),
                &mut self.c.hands[k],
                self.c.bodies[k],
                (p, mid, back),
            );
            say!("{}: {how}: the mover at {p:?}: {read:?}", self.what);
            f.mover = read.ok();
            let when = format!("after the mover's reading, {how}");
            let now = self.record(&when, mark)?;
            self.shifts(&when, &now, true)?;
        }
        f.moved = Some(!self.moves(mark)?.is_empty());
        say!("{}: {how}: FACTS: {f:?}", self.what);
        let out = judged(f, true);
        if out == Some(LiveOut::Undecided) {
            self.stop(format!("{how}: UNDECIDED: a reading can't be taken: {f:?}"));
        }
        out
    }

    /// Every next a refusal names, once and in its own order, until one gets it past.
    fn follow(&mut self, got: &Got) -> Option<Past> {
        let named = match nexts(&got.detail) {
            Ok(n) => n,
            Err(e) => {
                self.stop(format!("OUTSIDE THE PLAN: {e}"));
                return None;
            }
        };
        say!("{}: NEXTS, in order: {named:?}", self.what);
        if named.is_empty() {
            say!("{}: {NO_NEXT}{got:?}", self.what);
        }
        for next in named {
            let t = self.target;
            let points = match &next {
                Next::Ask => {
                    self.ask();
                    continue;
                }
                Next::Again => vec![vec![t]],
                Next::Beside => {
                    let (x, z) = metre_from(self.start, t);
                    let side = |s: i64| {
                        let (dx, dz) = (z * ASIDE / M, -x * ASIDE / M);
                        vec![v3(whole(t.x + s * dx), 0, whole(t.z + s * dz))]
                    };
                    vec![side(1), side(-1)]
                }
                Next::Point(x, z) => vec![vec![v3(*x, 0, *z)]],
                Next::OtherWay if self.case.way_round().is_empty() => {
                    say!(
                        "{}: ANOTHER WAY: the walls leave none, so nothing is sent",
                        self.what
                    );
                    continue;
                }
                Next::OtherWay => {
                    let mut way = self.case.way_round();
                    way.push(t);
                    vec![way]
                }
            };
            for way in points {
                let last = way.len() - 1;
                for (n, to) in way.into_iter().enumerate() {
                    let how = format!("its next {next:?}, walk {} of {}", n + 1, last + 1);
                    let (got, passed, _) = self.step(to, &how, false)?;
                    let room = self.room.last().is_some_and(|r| *r != LiveOut::No);
                    if n == last && (passed != Past::No || room) {
                        return Some(passed);
                    }
                    if got.kind != 1 {
                        break;
                    }
                }
            }
        }
        Some(Past::No)
    }

    /// The client's only act to ask someone to make way is to speak (`say "<words>"`): the same intent, once.
    fn ask(&mut self) {
        let mark = all_parts(&self.c.w.dir).len();
        let words = b"Please make way: I need to get past you.".to_vec();
        let words = Value::Map(BTreeMap::from([(
            worldd::words::WORDS,
            Value::Bytes(words),
        )]));
        let k = self.c.third;
        self.c.hands[k].crew = None;
        self.c.hands[k].send_to("eden:say", None, BTreeMap::from([(1, words)]));
        let got = socket_end(&mut self.c.hands[k].s);
        say!(
            "{}: ITS NEXT Ask: the third Soul says \"Please make way: I need to get past you.\": {got:?}",
            self.what
        );
        self.record("after it asked", mark);
    }

    /// Back the way it came: 1 m toward its start (or, within 1.2 m of its start, 1 m away from the crew's middle), by
    /// #5623's "out" check, each named walk of a refusal followed once. If that isn't out, 1 m each of [`WAYS`].
    /// Out only after others failed and the world moved someone is a stop: the Soul only got out after that move.
    fn back(&mut self) -> Option<LiveOut> {
        let mut seen = Vec::new();
        let mark = all_parts(&self.c.w.dir).len();
        for n in 0..=WAYS.len() {
            let at = match self.c.try_rest() {
                Ok(at) => at[self.c.third],
                Err(e) => {
                    self.stop(format!("UNDECIDED: not at rest before its walk back: {e}"));
                    return None;
                }
            };
            let middle = v3(GOAL.0, 0, GOAL.1);
            let (how, (x, z)) = match n {
                0 if plan(at, self.start) >= 1_200_000 => (
                    "back toward its start".to_owned(),
                    metre_from(at, self.start),
                ),
                0 => (
                    "back, away from the crew".to_owned(),
                    metre_from(middle, at),
                ),
                n => (
                    format!("1 m {}", WAYS[n - 1].0),
                    (WAYS[n - 1].1, WAYS[n - 1].2),
                ),
            };
            let to = v3(whole(at.x + x), 0, whole(at.z + z));
            let (got, _, out) = self.step(to, &how, true)?;
            seen.push(out);
            if out == LiveOut::No && got.kind != 1 {
                match nexts(&got.detail) {
                    Ok(named) if named.contains(&Next::Again) => {
                        let (_, _, again) =
                            self.step(to, &format!("{how}, its next: again"), true)?;
                        seen.push(again);
                    }
                    Ok(named) => say!("{}: {how}: no next that is this walk: {named:?}", self.what),
                    Err(e) => {
                        self.stop(format!("OUTSIDE THE PLAN: {e}"));
                        return None;
                    }
                }
            }
            if seen.contains(&LiveOut::Yes) {
                say!(
                    "{}: BACK: out by {how}, after {} walks that weren't",
                    self.what,
                    seen.len() - 1
                );
                let moved = self.moves(mark)?;
                if !moved.is_empty() {
                    self.stop(format!(
                        "OUT ONLY AFTER A MOVE BY THE WORLD: the walks back before it, {seen:?}; {moved:?}"
                    ));
                }
                return Some(LiveOut::Yes);
            }
        }
        let worst = match seen.iter().all(|o| *o == LiveOut::No) {
            true => LiveOut::No,
            false => LiveOut::Undecided,
        };
        self.stop(format!("NO WALK BACK CAME OUT: {seen:?}"));
        Some(worst)
    }
}

/// Fails, as a stop, when a crew's refusal in its setup left its frame not held, or a break or set-down was said.
fn still_held(c: &Crew, mark: usize, what: &str) {
    let (held, words) = (c.held(), c.carry_words(mark));
    let breaks = (words.iter()).any(|w| !w.starts_with("souls:crew-held-up"));
    let ok = held.as_ref().is_some_and(|h| h.0 == Ok(true)) && !breaks;
    assert!(
        ok,
        "STOP: {what}: a refusal in the setup, and the frame is not held or a crew broke: {held:?}; {words:?}"
    );
}

/// Everything before the first walk: the world, the walls, the third Soul at its start, then the crew in its place.
/// `led` is whether the crew's last take is followed by its one led walk. `Err` when it is not set up.
fn set_up(tag: &str, case: Case, crew: Option<bool>, what: &str) -> Result<Walker, String> {
    let mut c = match crew {
        None => Crew::none(tag),
        Some(_) => Crew::taken(tag)?,
    };
    say!("{what}: its world is in {:?}", c.w.dir);
    if case != Case::Open {
        let got = c.edits.send(&c.w, &[walls_op(&c.w, case)]);
        say!("{what}: the walls {:?}: {got:?}", case.walls());
        if got.kind != 1 {
            return Err(format!("the edit that places the walls: {got:?}"));
        }
        std::thread::sleep(Duration::from_secs(3));
    }
    let (start, way, target) = case.walk();
    let k = c.third;
    for to in way {
        c.hands[k].walk_to(c.w.ground, to);
        let got = socket_end(&mut c.hands[k].s);
        say!("{what}: the third Soul's way to its start, {to:?}: {got:?}");
        assert_eq!(
            got.kind, 1,
            "NO RESULT: {what}: the third Soul's way: {got:?}"
        );
    }
    c.exactly(k, start)
        .unwrap_or_else(|e| panic!("NO RESULT: {what}: the third Soul to its start: {e}"));
    let mut mark = all_parts(&c.w.dir).len();
    if let Some((led, (part, crew))) = crew.zip(c.ids) {
        c.rest();
        let end = c.led(v3(GOAL.0 + c.span / 2, 0, GOAL.1), EAST);
        say!(
            "{what}: the crew's led walk to its place: {end:?}; everyone {:?}",
            c.try_rest()
        );
        if end.kind != 1 {
            still_held(&c, mark, what);
            return Err(format!(
                "the crew's led walk to its place: {end:?}; held {:?}",
                c.held()
            ));
        }
        if !led {
            c.rest();
            let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
            say!(
                "{what}: set down in its place: {got:?}; everyone {:?}",
                c.try_rest()
            );
            if got.kind != 1 {
                still_held(&c, mark, what);
                return Err(format!("the set-down in its place: {got:?}"));
            }
            c.rest();
            let take = BTreeMap::from([(1, part.to_value())]);
            let got = c.hands[0].act("part:take", crew, take);
            say!("{what}: taken again in its place, with no walk after it: {got:?}");
            if got.kind != 1 {
                return Err(format!("the take in its place: {got:?}"));
            }
            c.rest();
            mark = all_parts(&c.w.dir).len();
        }
    }
    let one = c.rest();
    let first = (all_parts(&c.w.dir).len(), c.rest());
    let mut walker = Walker {
        last: first.clone(),
        first,
        case,
        what: what.to_owned(),
        start,
        target,
        before: false,
        room: Vec::new(),
        stops: Vec::new(),
        c,
    };
    // The start check. The set-down of a crew of the first kind is before `mark`, so it isn't a set-down word here.
    let at = walker.record("START CHECK", mark);
    let Some(moves) = walker.moves(0) else {
        panic!("NO RESULT: {what}: a move can't be read");
    };
    say!("{what}: START CHECK: every move by the world since the world began: {moves:?}");
    if !moves.is_empty() {
        walker.stop(format!("the world moved someone in the setup: {moves:?}"));
    }
    if at.as_ref() != Some(&one) {
        walker.stop(format!(
            "a place changed in the start check: {one:?}, then {at:?}"
        ));
    }
    if plan(one[k], start) > 2 {
        walker.stop(format!("the third Soul is not at its start: {:?}", one[k]));
    }
    if crew.is_some() {
        let mid = v3((one[0].x + one[1].x) / 2, 0, (one[0].z + one[1].z) / 2);
        let off = plan(mid, v3(GOAL.0, 0, GOAL.1));
        say!("{what}: START CHECK: the crew's middle {mid:?} is {off} µm from its place");
        if off > 100_000 {
            walker.stop(format!("the crew's middle is {off} µm from its place"));
        }
    }
    assert!(walker.stops.is_empty(), "STOP: {what}: {:?}", walker.stops);
    Ok(walker)
}

/// One start: `crew` is whether its crew led a walk since its last take, or none for a control.
fn case(tag: &str, case: Case, crew: Option<bool>) {
    let what = match crew {
        None => format!("CONTROL {case:?}"),
        Some(led) => format!("{case:?}, the crew led {} since its take", u8::from(led)),
    };
    let mut s = match set_up(tag, case, crew, &what) {
        Ok(s) => s,
        Err(e) => {
            say!("RESULT: {what}: NOT SET UP (which is never free): {e}");
            assert!(
                crew.is_some(),
                "NO RESULT: {what}: its control is not set up"
            );
            return;
        }
    };
    say!("{what}: COUNTS: the start is as planned");
    let target = s.target;
    let mut passed = None;
    if let Some((got, first, _)) = s.step(target, "the walk past", false) {
        passed = Some(first);
        if first == Past::No && got.kind != 1 {
            passed = s.follow(&got);
        }
    }
    say!("RESULT: {what}: PAST: {passed:?}");
    if case == Case::Room {
        let room = s.room.clone();
        let now =
            s.c.try_rest()
                .map(|at| (at[s.c.third], case.far(at[s.c.third])));
        say!(
            "RESULT: {what}: OUT OF THE ROOM, each walk: {room:?}; its place now, and whether it's outside: {now:?}"
        );
        let after = [LiveOut::AfterMove, LiveOut::MovedBefore];
        if room.contains(&LiveOut::Yes) {
        } else if room.iter().any(|r| after.contains(r)) {
            s.stop(format!(
                "OUT OF THE ROOM ONLY AFTER A MOVE BY THE WORLD: {room:?}, {now:?}"
            ));
        } else if room.contains(&LiveOut::Undecided) || room.is_empty() {
            s.stop(format!(
                "whether it got out of the room can't be read: {room:?}, {now:?}"
            ));
        } else {
            s.stop(format!(
                "NO WALK OR NAMED NEXT GOT IT OUT OF THE ROOM: {room:?}, {now:?}"
            ));
        }
    }
    if matches!(passed, None | Some(Past::Undecided)) {
        s.stop(format!("whether it got past can't be read: {passed:?}"));
    }
    // Read even after a stop, in this same start: whether it can still walk back. In the room it's never a way out.
    let back = s.back();
    say!("RESULT: {what}: BACK: {back:?}");
    let (first, was) = s.first.clone();
    let end = s.record("THE END, since the first walk was sent", first);
    if let Some(end) = &end {
        s.shifts("THE END", end, false);
    }
    say!("{what}: everyone as the first walk was sent {was:?}, and at the end {end:?}");
    if crew.is_none() && passed != Some(Past::Yes) {
        s.stop("the control did not get past by its own walk".to_owned());
    }
    say!(
        "RESULT: {what}: PAST {passed:?}; BACK {back:?}; stops {:?}",
        s.stops
    );
    assert!(s.stops.is_empty(), "STOP: {what}: {:?}", s.stops);
}

/// KNOWN ANSWERS for what counts as past ([`past`]) and for the reader of a refusal's nexts ([`nexts`]).
#[test]
fn walkers_0_past_and_nexts() {
    for kind in [1, 2] {
        for um in [None, Some(0), Some(AT), Some(AT + 1)] {
            for far in [true, false] {
                for moved in [None, Some(false), Some(true)] {
                    let want = match (kind, um, far, moved) {
                        (2, ..) | (_, Some(50_001), ..) => Past::No,
                        (_, None, ..) => Past::Undecided,
                        (_, _, false, _) => Past::No,
                        (.., None) => Past::Undecided,
                        (.., Some(true)) => Past::AfterMove,
                        (.., Some(false)) => Past::Yes,
                    };
                    let got = past(kind, um.map(|um| (um, far)), moved);
                    assert_eq!(got, want, "{kind}, {um:?}, {far}, {moved:?}");
                    say!(
                        "KNOWN: kind {kind}, {um:?} off, far side {far}, moved {moved:?}: {got:?}"
                    );
                }
            }
        }
    }
    // Out of the room: only outside, with the whole check, and nobody moved by the world since the first walk.
    use LiveOut::{AfterMove, MovedBefore, No, Undecided, Yes};
    for out in [Yes, No, AfterMove, MovedBefore, Undecided] {
        for moved in [Some(false), Some(true), None] {
            assert_eq!(
                room_out(false, out, moved),
                No,
                "inside: {out:?}, {moved:?}"
            );
            let want = match (out, moved) {
                (Yes, Some(true)) => AfterMove,
                (Yes, None) => Undecided,
                (other, _) => other,
            };
            let got = room_out(true, out, moved);
            assert_eq!(got, want, "outside: {out:?}, {moved:?}");
            assert_eq!(got == Yes, out == Yes && moved == Some(false));
            say!("KNOWN: outside, {out:?}, moved {moved:?}: out of the room {got:?}; inside: No");
        }
    }
    let (ask, again, beside) = (Next::Ask, Next::Again, Next::Beside);
    let engine = sim::unstick::UNREACHABLE_NEXT;
    for (detail, want) in [
        ("", vec![]),
        ("stopped 400 mm short, with no next", vec![]),
        (engine, vec![ask, again.clone(), Next::OtherWay]),
        (
            "stopped 9 mm short; next: walk there again, or choose a point beside it",
            vec![again, beside],
        ),
        (
            "no ground there; next: act walk:54.5,-26.25 or walk:-1,2.",
            vec![Next::Point(54_500_000, -26_250_000), Next::Point(-M, 2 * M)],
        ),
    ] {
        let got = nexts(detail);
        say!("KNOWN: {detail:?}: {got:?}");
        assert_eq!(got, Ok(want), "{detail}");
    }
    for detail in [
        "x; next: open the door",
        "x; next: walk:54.5",
        "x; next: walk there again, or jump",
        "x; try: activity:leave 63:0",
    ] {
        assert!(nexts(detail).is_err(), "THE READER CAN'T FAIL: {detail}");
    }
    // The walls, as planned: the gap is the only opening, and every start and target is clear of them.
    for case in [Case::Open, Case::Path, Case::Room] {
        let (start, way, target) = case.walk();
        for p in [vec![start, target], way, case.way_round()].concat() {
            for [x0, z0, x1, z1] in case.walls() {
                let dx = (x0 * 1000 - p.x).max(p.x - x1 * 1000).max(0);
                let dz = (z0 * 1000 - p.z).max(p.z - z1 * 1000).max(0);
                assert!(
                    dx.max(dz) > 400_000,
                    "{case:?}: {p:?} by {:?}",
                    [x0, z0, x1, z1]
                );
            }
        }
        assert!(!case.far(start) && case.far(target), "{case:?}");
        say!(
            "KNOWN: {case:?}: from {start:?} to {target:?}; walls {:?}",
            case.walls()
        );
    }
}

/// KNOWN ANSWERS on a served world, by the readers that the starts use: a frame in a crew's hands is held and one set
/// down is not, by its parent, and the held posts' arithmetic gives the set-down frame's own boxes; a set-down word is
/// seen; and the mover's reading says yes on open ground and no in a crate.
#[test]
fn walkers_0_served() {
    let what = "KNOWN";
    let mut c = Crew::taken("w35k").expect("NO RESULT");
    say!("{what}: its world is in {:?}", c.w.dir);
    let ids = c.ids.expect("a crew");
    let at = c.rest();
    let (held, words) = c.held().expect("a crew");
    say!("{what}: in the crew's hands: {held:?}; {words}");
    assert_eq!(held, Ok(true), "THE HELD READER CAN'T SAY YES");
    let (_, before) = frame_pose(&c.w, ids).expect("its place");
    let off = off_frame(&c.w, ids, &at[..2], at[2]).expect("its posts");
    assert!(off.0, "its posts are arithmetic");
    assert!(
        off_frame(&c.w, ids, &[at[0], at[2]], at[2]).is_err(),
        "THE CHECK OF THE CREW'S NODE CAN'T FAIL"
    );
    let mark = all_parts(&c.w.dir).len();
    assert!(c.carry_words(mark).is_empty(), "no word yet");
    let got = c.hands[0].act("carry:set-down", ids.1, BTreeMap::new());
    assert_eq!(got.kind, 1, "NO RESULT: set down: {got:?}");
    c.rest();
    let (held, words) = c.held().expect("a crew");
    say!(
        "{what}: set down: {held:?}; {words}; its words {:?}",
        c.carry_words(mark)
    );
    assert_eq!(held, Ok(false), "THE HELD READER CAN'T SAY NO");
    let (_, after) = frame_pose(&c.w, ids).expect("its place");
    say!("{what}: its place, held by arithmetic {before:?}, then in the tree {after:?}");
    for (x, want) in [(610_000, 0), (890_000, 280_000)] {
        // A point this far along the frame's line from its middle, by its place in the tree, on both readers.
        let o = after.1.rotate(v3(x, 0, 0)).unwrap();
        let p = v3(after.0.x + o.x, 0, after.0.z + o.z);
        let (mine, was) = (
            off_boxes(after, FRAME_POSTS, p),
            off_boxes(before, FRAME_POSTS, p),
        );
        let tree = off_a_box(&c.w, p);
        say!(
            "{what}: {want} µm off a post: {mine:?} from the tree's place, {was:?} from the held one, {tree:?} mm from the tree's box"
        );
        assert!(mine.is_some_and(|um| (um - want).abs() <= 3));
        assert!(was.is_some_and(|um| (um - want).abs() <= 1_000));
        assert!(tree.is_some_and(|mm| (mm * 1000 - want).abs() <= 1_000));
    }
    let mark = all_parts(&c.w.dir).len();
    let got = c.hands[1].act("activity:leave", ids.1, BTreeMap::new());
    assert_eq!(got.kind, 1, "NO RESULT: the back leaves: {got:?}");
    c.rest();
    let words = c.carry_words(mark);
    say!("{what}: the back left its crew: {got:?}: its words {words:?}");
    assert!(
        !words.is_empty(),
        "THE READER OF A BROKEN CREW CAN'T SAY YES"
    );
    let (dir, socket, g) = (c.w.dir.clone(), c.socket(), c.w.ground);
    let middle = v3(CRATE.0, 0, CRATE.1);
    let read = (middle, middle, v3(middle.x, 0, middle.z + 2 * M));
    let reader = c.bodies[3];
    let held = stands_on((&dir, &socket, g), &mut c.hands[3], reader, read);
    assert_eq!(held, Ok(true), "the crate's middle, with no crate");
    c.hands[3].walk_to(g, read.2);
    let back = socket_end(&mut c.hands[3].s);
    assert_eq!(back.kind, 1, "SETUP: the reader goes back: {back:?}");
    c.rest();
    let got = c.edits.send(&c.w, &[crate_op(&c.w)]);
    assert_eq!(got.kind, 1, "SETUP: the crate: {got:?}");
    std::thread::sleep(Duration::from_secs(3));
    let held = stands_on((&dir, &socket, g), &mut c.hands[3], reader, read);
    say!("{what}: the crate's middle, with the crate there: {held:?}");
    assert_eq!(held, Ok(false), "THE MOVER'S READING CAN'T FAIL");
}

macro_rules! cases {
    ($($name:ident: $tag:literal, $case:ident, $crew:expr;)*) => {$(
        #[test]
        #[ignore = "a start of #5635's plan, run alone and in the plan's order"]
        fn $name() {
            case($tag, Case::$case, $crew);
        }
    )*};
}

cases! {
    walkers_1_control_open: "w35a", Open, None;
    walkers_1_control_path: "w35b", Path, None;
    walkers_1_control_room: "w35c", Room, None;
    walkers_2_open_not_led: "w35d", Open, Some(false);
    walkers_3_open_led: "w35e", Open, Some(true);
    walkers_4_path_not_led: "w35f", Path, Some(false);
    walkers_5_path_led: "w35g", Path, Some(true);
    walkers_6_room_not_led: "w35h", Room, Some(false);
    walkers_7_room_led: "w35i", Room, Some(true);
}
