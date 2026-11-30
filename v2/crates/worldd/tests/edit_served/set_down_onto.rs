//! #5623: a crew sets its part down onto a third Soul who already stands there, on a served world by Souls' intents.
//! What each start is, its tries, the directions and what counts as out were fixed before any start that counts (the
//! plan is on the issue). It changes no product code and never writes to a world's records.
//!
//! The readers, the crew's setup and the copies are from #5612's proof file (`step_out_proof.rs` at f7c06ea00); the box
//! readers and the client's own walks (`client_walks`, `carry_to` and the client script) are from `parts_ground.rs` at
//! 6062ebd8c, and `grow` from `set_down_leave.rs` at 447a64027. Every position
//! that decides anything is read at rest by the live sync and by the log's last body row of every record, which must
//! agree twice ([`try_rest`]). Only real walks read the running ground ([`stands_on`]); ground built whole from the log
//! ([`committed_town`]) is printed, and named as that.
use super::*;
use replica::world_model::plain;
use replica::world_model::show;
use sim::ground::HUMAN_RADIUS;
use sim::ground::scene::{Scene, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW};
use std::fmt::Write as _;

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
/// How far from the part's middle each carrier stands to take it, µm, one for each world tried.
const HALVES: [i64; 3] = [935_000, 1_000_000, 1_200_000];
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

/// How far `p` is from the nearest of the part's post boxes where the part is in the served copy's tree now, µm (none
/// where it has no place on the ground: in a crew's hands).
fn off_posts(w: &Seeded, part: Id, posts: &[(i64, i64, i64)], p: Vec3) -> Option<i64> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(part)?, t.handle(w.ground)?).ok()?;
    let back = conj(x.rot)
        .rotate(Vec3::new(p.x - x.pos.x, 0, p.z - x.pos.z))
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

fn effects_of(
    parts: &[replica::effects::Part],
    from: usize,
) -> impl Iterator<Item = (usize, &replica::effects::Effect)> {
    (parts.iter().enumerate().skip(from)).flat_map(|(n, p)| p.effects.iter().map(move |e| (n, e)))
}

/// Each of the world's own moves of one of `bodies`, from part `from` of `dir`'s log on ([`moves_in`], which must read
/// every one of them, whoever it moved).
fn moved_by_world(dir: &Path, from: usize, bodies: &[Id]) -> Vec<String> {
    let parts = all_parts(dir);
    let moves = moves_in(effects_of(&parts, from)).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    (moves.into_iter())
        .filter(|(_, b, _)| bodies.contains(b))
        .map(|(_, _, full)| full)
        .collect()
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

/// Which of the first three Souls were moved in a window, from part `from` on, by [`a_shift`]: each one's answer is
/// said. `still` marks the ones the test sent nothing in it, and `sent` is every intent it sent in it. One that acted in
/// it after all is said, and not judged by its places. A change undone between the readings is not seen, unless a named
/// move shows it, and nothing here shows that one marked as still was.
fn shifted(
    dir: &Path,
    from: usize,
    bodies: &[Id],
    (was, is): (&[Vec3], &[Vec3]),
    (still, sent): ([bool; 3], &str),
    what: &str,
) -> [bool; 3] {
    let parts = all_parts(dir);
    for word in asked_in(effects_of(&parts, from), &bodies[..3]) {
        say!("{what}: {word}");
    }
    let moves = moves_in(effects_of(&parts, from)).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    say!("{what}: the intents this test sent in this window: {sent}");
    [0, 1, 2].map(|k| {
        let acts = acts_of(&parts, from, bodies[k]);
        if still[k] && !acts.is_empty() {
            say!("{what}: Soul {k} acted in this window, so it isn't judged by its places: {acts:?}");
        }
        let still = still[k] && acts.is_empty();
        let shift = a_shift(bodies[k], (was[k], is[k]), still, &moves);
        let off = v3(is[k].x - was[k].x, is[k].y - was[k].y, is[k].z - was[k].z);
        say!(
            "{what}: Soul {k}, marked as still {still}: {shift:?}; {:?} to {:?} (by {off:?} µm)",
            was[k],
            is[k]
        );
        if shift == Shift::ReasonNotKnown {
            say!(
                "REPORT: MOVED, REASON NOT KNOWN: {what}: Soul {k}, by {off:?} µm, with no act or walk of its own that the log shows"
            );
        }
        matches!(shift, Shift::ByWorld | Shift::ReasonNotKnown)
    })
}

fn copy_world(from: &Path, to: &Path, checkpoints: bool) {
    std::fs::create_dir(to).expect("a new folder");
    for f in std::fs::read_dir(from).unwrap().flatten() {
        if f.file_name() == "checkpoints" && !checkpoints {
            continue;
        }
        let (p, t) = (f.path(), to.join(f.file_name()));
        let k = f.file_type().unwrap();
        if k.is_dir() {
            copy_world(&p, &t, true);
        } else if k.is_file() {
            std::fs::copy(&p, &t).unwrap();
        }
    }
}

fn checkpoints(dir: &Path) -> Vec<u64> {
    let mut v: Vec<u64> = std::fs::read_dir(dir.join("checkpoints"))
        .map(|d| {
            d.flatten()
                .filter_map(|f| f.file_name().to_str()?.strip_prefix("ckpt-")?.parse().ok())
                .collect()
        })
        .unwrap_or_default();
    v.sort_unstable();
    v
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

/// Whether the ground built whole from the log's tree holds a body at `p`: not the running ground.
fn whole_holds(w: &Seeded, p: Vec3) -> bool {
    let (copy, rules) = served_copy(w);
    committed_town(&copy, rules, w.ground).surfaces[&w.ground].holds([p.x, p.z])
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

/// Everything written from part `from` on that is on or names one of `bodies`, but a body's ordinary motion: when, on
/// what, by whom and why (the log's own actor and cause), each event and each change.
fn acts_on(dir: &Path, from: usize, bodies: &[Id]) -> Vec<String> {
    use replica::effects::{Body, Change};
    let mut out = Vec::new();
    for p in all_parts(dir).iter().skip(from) {
        for e in &p.effects {
            let on = bodies.contains(&e.envelope.node);
            let events: Vec<String> = (e.events.iter().flatten())
                .filter(|ev| {
                    on || bodies
                        .iter()
                        .any(|b| ev.fields.values().any(|v| *v == b.to_value()))
                })
                .filter(|ev| !ev.name.as_str().starts_with("souls:carry-"))
                .map(|ev| format!("{} {}", ev.name.as_str(), said(&ev.fields)))
                .collect();
            let changes: Vec<String> = match &e.body {
                Body::Changes(cs) if on => (cs.iter())
                    .filter(|c| !matches!(c.change, Change::Motion(_)))
                    .map(|c| format!("{:?}", c.change))
                    .collect(),
                _ => Vec::new(),
            };
            if !events.is_empty() || !changes.is_empty() {
                out.push(format!(
                    "at {} on {}, actor {:?}, cause {:?}: events {events:?}; changes {changes:?}",
                    e.envelope.at,
                    show(e.envelope.node),
                    e.envelope.actor,
                    e.envelope.cause
                ));
            }
        }
    }
    out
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

/// Souls 0 and 1 carry the frame; Soul 2, of no crew, is the one it is set down onto; Soul 3 reads the ground.
struct Crew {
    w: Seeded,
    run: Run,
    edits: Edits,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    part: Id,
    crew: Id,
    span: i64,
}

/// Where the third Soul stands: from the place where the part's middle comes down, µm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// Its feet in the east post's box, on its middle.
    InBox,
    /// Its feet 17 mm outside that box, to the south, its body overlapping it.
    Overlaps,
    /// The control: 1.0 m or more clear of both posts.
    Clear,
    /// Between the last two: never aimed at, only an extra.
    Near,
}

impl Kind {
    fn stand(self) -> (i64, i64) {
        match self {
            Kind::InBox => (572_000, 0),
            Kind::Overlaps => (560_000, 55_000),
            Kind::Clear => (800_000, 1_038_000),
            Kind::Near => unreachable!("never aimed at"),
        }
    }

    /// Where it stands for Start A, from the crew's target (x, z): 35 mm north of [`Kind::stand`], because the crew's
    /// middle came to rest about that far north of its target in each of the first six setup worlds.
    fn stand_a(self) -> (i64, i64) {
        let (x, z) = self.stand();
        (x, z - 35_000)
    }

    /// The kind of a body `off` µm from the nearest post's box.
    fn of(off: i64) -> Kind {
        match off {
            0 => Kind::InBox,
            o if o < RADIUS => Kind::Overlaps,
            o if o < M => Kind::Near,
            _ => Kind::Clear,
        }
    }
}

/// What the check says of a body after a walk.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Out {
    Yes,
    No(String),
    /// The world moved it: never out, and not by itself stuck.
    Moved(String),
    /// No reading: neither out nor stuck.
    Undecided(String),
}

/// What came of everything a body tried, in full.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Left {
    Out(String),
    NoTryGotOut(String),
    Moved(String),
    Undecided(String),
}

impl Crew {
    /// A world whose crew of two holds frame A, taken where it was set down in the yard, each carrier standing `half`
    /// from its middle.
    fn make(tag: &str, half: i64) -> Result<Crew, String> {
        let d = scratch(tag);
        let (facts, _) = yard_world(&d);
        let w = seed_entries(&d, &facts, 4, (52, -20), Some(&d.join("entries")));
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = d.join("s");
        let run = Run::start(&w.dir, &socket);
        let (_, rules) = served_copy(&w);
        let mut edits = Edits::on(&socket, actor);
        // The frame stands in the yard 6 m north of where the crew sets it down first, so the ground cut round it there
        // is nowhere near what follows (#5583).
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
        assert_eq!(got.kind, 1, "SETUP: the stand: {got:?}");
        let stand = got.names[&1];
        let got = edits.send(&w, &[upright(&w, &rules, Some((stand, 1)), 0, 0)]);
        assert_eq!(got.kind, 1, "SETUP: the frame: {got:?}");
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
        // A Soul has no body until its first intent (C3): the others walk once, well south of the crew's way.
        for k in 2..4 {
            let to = v3((50 + 2 * k as i64) * M, 0, -17 * M);
            go(&mut hands, g, &[(k, to)], "its first walk");
        }
        let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
        let take = BTreeMap::from([(1, part.to_value())]);
        let crew = crew_of(&w, &mut hands[..2], &bodies);
        let got = hands[0].act("part:take", crew, take.clone());
        assert_eq!(got.kind, 1, "SETUP: taken: {got:?}");
        let mut c = Crew {
            run,
            edits,
            hands,
            bodies,
            part,
            crew,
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
                return Err(format!("SETUP: to the yard: {end:?}"));
            }
        }
        c.rest();
        let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "SETUP: set down in the yard: {got:?}");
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
        c.exactly(0, v3(mid.x + half, 0, mid.z))?;
        c.exactly(1, v3(mid.x - half, 0, mid.z))?;
        let at = c.rest();
        c.span = plan(at[0], at[1]);
        let got = c.hands[0].act("part:take", crew, take);
        if got.kind != 1 {
            return Err(format!(
                "SETUP: taken again, each {half} from its middle: {got:?}"
            ));
        }
        c.rest();
        Ok(c)
    }

    /// Carried, its front leading, from where it was taken again to the test place.
    fn to_goal(mut self) -> Result<Crew, String> {
        let end = self.led(v3(GOAL.0 + self.span / 2, 0, GOAL.1), EAST);
        match end.kind {
            1 => Ok(self),
            _ => Err(format!("SETUP: carried to where it is set down: {end:?}")),
        }
    }

    fn socket(&self) -> PathBuf {
        socket_of(&self.w)
    }

    /// Every Soul's body at rest.
    fn rest(&self) -> Vec<Vec3> {
        rest_on(&self.w.dir, &self.socket(), &self.bodies)
    }

    /// The front's crew walk to `to`, the load's heading `dir`, its back the span behind: its end.
    fn led(&mut self, to: Vec3, dir: (i64, i64)) -> Got {
        let back = on(to, dir, -self.span);
        self.hands[0].send("eden:walk", self.w.ground, heading_walk(to, back));
        socket_end(&mut self.hands[0].s)
    }

    /// Soul `k` walks to exactly `to` (whole millimetres). A walk goes about 70 mm a tick and ends within 50 mm of its
    /// point; a leg of more than 50 and less than 70 mm is one tick's step, which ends on it.
    fn exactly(&mut self, k: usize, to: Vec3) -> Result<(), String> {
        let (dir, socket, g) = (self.w.dir.clone(), self.socket(), self.w.ground);
        exactly((&dir, &socket, g), &mut self.hands[k], self.bodies[k], to)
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

/// Soul `h` walks from the newest checkpoint's record on until there is one from record `least` or later.
fn grow(w: &Seeded, h: &mut Hand, least: u64) -> Result<(), String> {
    let t0 = Instant::now();
    let mut step = M;
    while checkpoints(&w.dir).last().is_none_or(|n| *n < least) {
        if t0.elapsed() > Duration::from_secs(120) {
            return Err(format!(
                "no checkpoint from record {least} on: {:?}",
                checkpoints(&w.dir)
            ));
        }
        h.walk_to(w.ground, v3(48 * M + step, 0, -17 * M));
        let _ = socket_end(&mut h.s);
        step = -step;
    }
    Ok(())
}

/// Every record of the log, its inputs too: a checkpoint counts them all.
fn records(dir: &Path) -> usize {
    sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
        .len()
}

/// A world a Soul walks in, whichever process serves it.
struct Place<'a> {
    w: &'a Seeded,
    part: Id,
}

impl Place<'_> {
    fn at(&self) -> (&Path, PathBuf, Id) {
        (&self.w.dir, socket_of(self.w), self.w.ground)
    }

    fn rest(&self, body: Id) -> Vec3 {
        rest_on(&self.w.dir, &socket_of(self.w), &[body])[0]
    }

    /// What `p` is to the part's boxes and the others', as read from the tree, and whether the whole build holds it
    /// there. The running ground is not read.
    fn says(&self, p: Vec3) -> String {
        format!(
            "{:?} µm from the part's posts, {:?} mm from the nearest box of the tree (a body's radius is {RADIUS} µm); \
             the whole build (not the running ground) holds it: {}; boxes near: {:?}",
            off_posts(self.w, self.part, FRAME_POSTS, p),
            off_a_box(self.w, p),
            whole_holds(self.w, p),
            solids_near(self.w, p)
        )
    }

    /// Whether `body`, its walk sent at part `mark`, is out: at rest, no part of it in a box of the tree, the world has
    /// not moved it since, and a real walk of its own comes back to that exact point.
    fn is_out(&self, h: &mut Hand, body: Id, mark: usize) -> Out {
        let (dir, socket, g) = self.at();
        let at = match try_rest(dir, &socket, &[body], 30) {
            Ok(at) => at[0],
            Err(e) => return Out::Undecided(e),
        };
        let moved = moved_by_world(dir, mark, &[body]);
        let posts = off_posts(self.w, self.part, FRAME_POSTS, at);
        let boxed = off_a_box(self.w, at);
        if !moved.is_empty() {
            return Out::Moved(format!("the world moved it: {moved:?}"));
        }
        if posts.is_some_and(|d| d < RADIUS) || boxed.is_some_and(|mm| mm < HUMAN_RADIUS) {
            return Out::No(format!(
                "its body is in a box: {posts:?} µm and {boxed:?} mm off"
            ));
        }
        // To a point 0.9 m farther from the part's middle, and back to exactly here.
        let mid = where_is(self.w, self.part).2;
        let far = plan(at, mid).max(1);
        let m = |a: i64, b: i64| whole(a + ((a - b) as i128 * 900_000 / far as i128) as i64);
        let from = v3(m(at.x, mid.x), 0, m(at.z, mid.z));
        let read = stands_on((dir, &socket, g), h, body, (at, mid, from));
        // A move by the world while the ground was read spoils the reading too.
        let moved = moved_by_world(dir, mark, &[body]);
        if !moved.is_empty() {
            return Out::Moved(format!(
                "the world moved it as its place was read: {moved:?}"
            ));
        }
        match read {
            Ok(true) => Out::Yes,
            Ok(false) => Out::No("the mover does not hold where it stood".to_owned()),
            Err(e) => Out::Undecided(format!("no reading of where it stood: {e}")),
        }
    }

    /// Soul `h` walks from where it is to `to`: every answer is printed, and what the world did meanwhile. Whether it is
    /// out then, and its answer.
    fn walk(&self, h: &mut Hand, body: Id, to: Vec3, what: &str) -> (Out, Got) {
        let from = self.rest(body);
        let mark = all_parts(&self.w.dir).len();
        h.crew = None;
        h.walk_to(self.w.ground, to);
        let got = socket_end(&mut h.s);
        let at = self.rest(body);
        say!(
            "{what}: from {from:?} to {to:?}: kind {}, reason {:?}, detail {:?}; at rest at {at:?}, moved {} µm, {} µm \
             from its point; {}; acts on it meanwhile {:?}",
            got.kind,
            got.reason,
            got.detail,
            plan(from, at),
            plan(at, to),
            self.says(at),
            acts_on(&self.w.dir, mark, &[body])
        );
        let out = self.is_out(h, body, mark);
        say!("{what}: OUT: {out:?}");
        (out, got)
    }

    /// Soul `h` tries to leave: a 1 m walk in each of [`WAYS`] from where it then is, in order. A refusal's named next
    /// is followed once for each direction: "walk there again" first, then both points beside it, left then right. A
    /// new next from one of those is not followed. Stops when it is out. Once the world has moved it (`before`, or
    /// during a try), every later try is only recorded, and nothing it does is "out".
    fn leave(&self, h: &mut Hand, body: Id, before: bool, what: &str) -> Left {
        let (mut moved, mut undecided) = (before, false);
        let mut all = Vec::new();
        let mut step = |h: &mut Hand, to: Vec3, how: &str| -> (bool, Got) {
            let after = if moved {
                " (after a move by the world)"
            } else {
                ""
            };
            let (out, got) = self.walk(h, body, to, &format!("{what}, {how}{after}"));
            all.push(format!(
                "{how}{after}: {} {:?}: {out:?}",
                got.kind, got.reason
            ));
            match &out {
                Out::Moved(why) => {
                    say!("MOVED BY THE WORLD: {what}, {how}: {why}");
                    moved = true;
                }
                Out::Undecided(why) => {
                    say!("UNDECIDED: {what}, {how}: {why}");
                    undecided = true;
                }
                Out::Yes | Out::No(_) => {}
            }
            (out == Out::Yes, got)
        };
        let mut left = false;
        'ways: for (way, x, z) in WAYS {
            let from = self.rest(body);
            let to = v3(whole(from.x + x), 0, whole(from.z + z));
            let (out, got) = step(h, to, way);
            if out {
                left = true;
                break;
            }
            if got.kind == 1 {
                continue;
            }
            let mut nexts = Vec::new();
            if let Some((_, next)) = got.detail.split_once("next: ") {
                if next.contains("walk there again") {
                    nexts.push(("walk there again", to));
                }
                if next.contains("choose a point beside it") {
                    let k = |v: i64| v * ASIDE / M;
                    for (side, s) in [
                        ("a point beside it, left", 1),
                        ("a point beside it, right", -1),
                    ] {
                        let p = v3(whole(to.x + s * k(z)), 0, whole(to.z - s * k(x)));
                        nexts.push((side, p));
                    }
                }
                if let Some((_, p)) = next.split_once("walk:") {
                    let n: Vec<i64> = p
                        .split(|c: char| !"-.,0123456789".contains(c))
                        .next()
                        .unwrap_or("")
                        .split(',')
                        .filter_map(|v| v.trim_end_matches('.').parse::<f64>().ok())
                        .map(|v| (v * 1e6).round() as i64)
                        .collect();
                    if let [x, z] = n[..] {
                        nexts.push(("the point it names", v3(x, 0, z)));
                    }
                }
            }
            if nexts.is_empty() {
                say!("{what}, {way}: NO NEXT TO FOLLOW: {got:?}");
            }
            for (how, to) in nexts {
                if step(h, to, &format!("{way}, its next: {how}")).0 {
                    if how.ends_with("right") {
                        say!(
                            "{what}: out only at the right-hand point: its refusal doesn't say which side"
                        );
                    }
                    left = true;
                    break 'ways;
                }
            }
        }
        let said = format!("{all:?}");
        let (result, stop) = verdict(moved, left, undecided);
        if stop {
            say!(
                "STOP-CLASS: {what}: no try got it out; it was moved before or during them: {moved}"
            );
        }
        match result {
            Verdict::Moved => Left::Moved(format!("after it, a try got it out: {left}; {said}")),
            Verdict::Out => Left::Out(said),
            Verdict::Undecided => Left::Undecided(said),
            Verdict::NoTryGotOut => Left::NoTryGotOut(said),
        }
    }
}

/// Where the crew, its part and the third Soul are, as the log and the tree say it.
fn describe(w: &Seeded, part: Id, crew: Id, bodies: &[Id], at: &[Vec3], what: &str) {
    let p = Place { w, part };
    let (node, slot, mid) = where_is(w, part);
    say!(
        "{what}: the part is on {:?} (slot {slot:?}) at {mid:?}; the third Soul at {:?}: {}",
        node.map(show),
        at[2],
        p.says(at[2])
    );
    let (copy, _) = served_copy(w);
    let scene = Scene::of(copy.tree(), w.ground).expect("the open ground's scene");
    let low = (scene.solids.iter())
        .filter(|s| within(&s.ring, [mid.x + 572_000, mid.z], 1_000))
        .map(|s| s.y0)
        .min();
    say!("{what}: the lowest box at the part's east post begins {low:?} µm up");
    if node != Some(w.ground) || low.is_none_or(|y| y > 10_000) {
        say!("STOP-CLASS: {what}: the part may be left hanging: on {node:?}, its box from {low:?}");
    }
    for k in 0..2 {
        say!(
            "{what}: carrier {k} at {:?}, {} µm from the third Soul; its links with the crew {:?}; {}",
            at[k],
            plan(at[k], at[2]),
            linked(w, bodies[k], crew),
            p.says(at[k])
        );
    }
}

/// A world in which the crew has set its part down with the third Soul where `kind` says, by the tree's own boxes.
struct Down {
    c: Crew,
    at: Vec<Vec3>,
    /// Which of the first three Souls changed place as the part was set down, with no act or walk of its own.
    shifted: [bool; 3],
    /// The part of the log the set-down was asked at, and its records.
    mark: usize,
    records: usize,
}

/// One try at a start. With `stop_before` nothing is set down (the setup check, which no result comes from).
fn try_down(
    tag: &str,
    kind: Kind,
    half: i64,
    stop_before: bool,
    what: &str,
) -> Result<Option<(Down, Kind)>, String> {
    let mut c = Crew::make(tag, half)?.to_goal()?;
    let at = c.rest();
    let mid = v3((at[0].x + at[1].x) / 2, 0, (at[0].z + at[1].z) / 2);
    let (x, z) = kind.stand();
    let stand = v3(whole(mid.x + x), 0, whole(mid.z + z));
    let g = c.w.ground;
    for to in [
        v3(mid.x + 4 * M, 0, mid.z + 4 * M),
        v3(stand.x, 0, stand.z + 2 * M),
    ] {
        c.hands[2].walk_to(g, to);
        let got = socket_end(&mut c.hands[2].s);
        if got.kind != 1 {
            return Err(format!("SETUP: the third Soul's way: {got:?}"));
        }
    }
    c.exactly(2, stand)
        .map_err(|e| format!("SETUP: the third Soul to its spot: {e}"))?;
    let before = c.rest();
    say!(
        "{what}: BEFORE THE SET-DOWN: the span {} µm, the crew's middle {mid:?}; the third Soul, sent to exactly {stand:?}, is at {:?} (the readers' known case); everyone {before:?}; {} and {} µm from the carriers; the whole build holds it: {}; the part is on {:?}; the third Soul's links with the crew {:?}",
        c.span,
        before[2],
        plan(before[0], before[2]),
        plan(before[1], before[2]),
        whole_holds(&c.w, before[2]),
        where_is(&c.w, c.part).0.map(show),
        linked(&c.w, c.bodies[2], c.crew)
    );
    if before[..2] != at[..2] {
        say!(
            "{what}: the carriers moved as it came: {:?} to {:?}",
            &at[..2],
            &before[..2]
        );
    }
    if stop_before {
        return Ok(None);
    }
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let _ = c.run.heard(&c.bodies.clone());
    let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
    let after = c.rest();
    say!("{what}: THE SET-DOWN: {got:?}");
    say!(
        "{what}: written on or naming the three since: {:?}; the world's output {:?}",
        acts_on(&c.w.dir, mark, &c.bodies[..3]),
        c.run.heard(&c.bodies.clone())
    );
    describe(&c.w, c.part, c.crew, &c.bodies, &after, what);
    for k in 0..3 {
        if before[k] != after[k] {
            say!(
                "{what}: Soul {k} moved {} µm in the set-down",
                plan(before[k], after[k])
            );
        }
    }
    if got.kind != 1 {
        if !got.detail.contains("next:") {
            say!(
                "{what}: REFUSED WITH NO NEXT (#5616), {got:?}; what its crew can still do, for diagnosis only:"
            );
            let to = v3(after[0].x, 0, after[0].z - M);
            let led = c.led(to, EAST);
            say!(
                "{what}: diagnosis: the crew walks 1 m north: {led:?}; everyone {:?}",
                c.rest()
            );
            for k in 0..2 {
                let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
                say!(
                    "{what}: diagnosis: carrier {k} leaves: {got:?}; everyone {:?}",
                    c.rest()
                );
                if got.kind != 1 {
                    say!("STOP-CLASS: {what}: carrier {k} can't leave its crew: {got:?}");
                }
            }
        }
        return Err(format!("the set-down was refused: {got:?}"));
    }
    let off = off_posts(&c.w, c.part, FRAME_POSTS, after[2]);
    let boxed = off_a_box(&c.w, after[2]);
    // Both box readers must agree where the part's posts are the nearest boxes.
    if let (Some(um), Some(mm)) = (off, boxed)
        && (um - mm * 1000).abs() > 1_000
    {
        return Err(format!(
            "SETUP: the box readers disagree: {um} µm and {mm} mm"
        ));
    }
    let Some(off) = off else {
        return Err("the part has no place on the ground".to_owned());
    };
    // The carriers lower the part: only the third Soul has no act here.
    let still = ([false, false, true], "the front's carry:set-down");
    let shifted = shifted(&c.w.dir, mark, &c.bodies, (&before, &after), still, what);
    let down = Down {
        shifted,
        at: after,
        mark,
        records: records(&c.w.dir),
        c,
    };
    Ok(Some((down, Kind::of(off))))
}

/// The state a start is run in: the start, the kind it really was and what to call it. Gives what must be reported: the
/// stops ("STOP-CLASS"), and the moves by the world and the undecided readings, which are neither out nor stuck.
type State = dyn Fn(Down, Kind, &str) -> Vec<String>;

/// The tries at a start of `kind` in state `state`, the first that is `kind` the one that counts. One that is another
/// kind is run as that kind, as an extra that counts for neither. Every try is said.
fn each(tag: &str, kind: Kind, state: &str, run: &State) {
    let (mut report, mut counted) = (Vec::new(), false);
    for (n, half) in HALVES.into_iter().enumerate() {
        let what = format!("aimed at {kind:?}, {state}, world {n} (carriers {half} µm out)");
        match try_down(&format!("{tag}{n}"), kind, half, false, &what) {
            Ok(Some((d, real))) => {
                counted = real == kind;
                let counts = if counted {
                    "COUNTS"
                } else {
                    "AN EXTRA, DOES NOT COUNT"
                };
                say!("{what}: it is {real:?}: {counts}");
                let name = format!("{real:?} ({counts}), {state}, world {n}");
                let ran =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(d, real, &name)));
                report.extend(
                    ran.unwrap_or_else(|_| {
                        vec![format!("{name}: ended early: its panic is above")]
                    }),
                );
                if counted {
                    break;
                }
            }
            Ok(None) => unreachable!("it was set down"),
            Err(e) => say!("{what}: DOES NOT COUNT: {e}"),
        }
    }
    say!("{kind:?}, {state}: TO REPORT: {report:?}");
    assert!(report.is_empty(), "{kind:?}, {state}: {report:?}");
    assert!(counted, "NO RESULT: {kind:?}, {state}: no try was {kind:?}");
}

/// Which of `bodies` the world has moved since part `mark`, each said with its reason and where from and to, and any
/// walk-out it began and has not ended.
fn moved_before(dir: &Path, mark: usize, bodies: &[Id], what: &str) -> Vec<bool> {
    let mut out = Vec::new();
    for (k, body) in bodies.iter().enumerate() {
        let moved = moved_by_world(dir, mark, &[*body]);
        if !moved.is_empty() {
            say!("MOVED BY THE WORLD: {what}: Soul {k}, before its tries: {moved:?}");
        }
        out.push(!moved.is_empty());
    }
    out
}

/// What everyone does in the state under test: the third Soul tries to leave with the carriers where they are, then each
/// carrier leaves the crew and walks away. In the control, the third Soul walks every direction from its spot and back.
/// `mark` is the part of the log the set-down was asked at. Gives what must be reported ([`State`]).
fn everyone(
    p: &Place<'_>,
    hands: &mut [Hand],
    (bodies, crew): (&[Id], Id),
    (mark, shifted): (usize, [bool; 3]),
    kind: Kind,
    what: &str,
) -> Vec<String> {
    let mut report = Vec::new();
    let mut moved = moved_before(&p.w.dir, mark, &bodies[..3], what);
    for (k, m) in moved.iter_mut().enumerate() {
        *m |= shifted[k];
    }
    let mut take = |who: &str, left: Left| {
        say!("{what}: RESULT, {who}: {left:?}");
        match left {
            Left::Out(_) => {}
            Left::NoTryGotOut(_) => {
                report.push(format!("STOP-CLASS: {who}: no try got it out"));
            }
            Left::Moved(how) => report.push(format!("MOVED BY THE WORLD: {who}: {how}")),
            Left::Undecided(_) => report.push(format!("UNDECIDED: {who}")),
        }
    };
    let mut control = Vec::new();
    if kind == Kind::Clear {
        let spot = p.rest(bodies[2]);
        for (way, x, z) in WAYS {
            let to = v3(whole(spot.x + x), 0, whole(spot.z + z));
            let said = format!("{what}: CONTROL, {way}");
            let (out, got) = p.walk(&mut hands[2], bodies[2], to, &said);
            let at = p.rest(bodies[2]);
            if out != Out::Yes || got.kind != 1 {
                control.push(format!("CONTROL FAILED, {way}: {got:?}: {out:?}"));
            }
            hands[2].walk_to(p.w.ground, spot);
            let back = socket_end(&mut hands[2].s);
            if back.kind != 1 {
                control.push(format!("CONTROL FAILED, back from {at:?}: {back:?}"));
            }
        }
        say!("{what}: CONTROL: faults {control:?}");
    } else {
        let name = format!("{what}: the third Soul");
        let left = p.leave(&mut hands[2], bodies[2], moved[2], &name);
        take("the third Soul", left);
    }
    for k in 0..2 {
        let got = hands[k].act("activity:leave", crew, BTreeMap::new());
        say!(
            "{what}: carrier {k} leaves its crew: {got:?}; its links now {:?}",
            linked(p.w, bodies[k], crew)
        );
        if got.kind != 1 {
            say!("STOP-CLASS: {what}: carrier {k} can't leave its crew: {got:?}");
            control.push(format!(
                "STOP-CLASS: carrier {k} can't leave its crew: {got:?}"
            ));
        }
        let name = format!("{what}: carrier {k}");
        let left = p.leave(&mut hands[k], bodies[k], moved[k], &name);
        take(&format!("carrier {k}"), left);
    }
    for (k, body) in bodies[..3].iter().enumerate() {
        let said = moved_by_world(&p.w.dir, mark, &[*body]);
        let began = said
            .iter()
            .filter(|s| s.starts_with("souls:walk-out "))
            .count();
        let ended = said
            .iter()
            .filter(|s| s.starts_with("souls:walked-out "))
            .count();
        if began > ended {
            say!("STOP-CLASS: {what}: Soul {k}'s walk-out has not ended: {said:?}");
            control.push(format!("STOP-CLASS: Soul {k}'s walk-out has not ended"));
        }
    }
    report.extend(control);
    report
}

fn live_state(tag: &str, kind: Kind) {
    each(tag, kind, "live", &|mut d, real, what| {
        let (w, part, crew) = (&d.c.w, d.c.part, d.c.crew);
        let p = Place { w, part };
        let ids = (&d.c.bodies[..], crew);
        let moved = d.shifted;
        let report = everyone(&p, &mut d.c.hands, ids, (d.mark, moved), real, what);
        say!(
            "{what}: written since the set-down: {:?}; the world's output {:?}",
            acts_on(&w.dir, d.mark, &d.c.bodies[..3]),
            d.c.run.heard(&d.c.bodies)
        );
        report
    });
}

/// The creator's crate in the part's square, as [`solids`].
fn crate_op(w: &Seeded) -> Op {
    let mut op = solids(w, &[[0, 0, CRATE_HALF, CRATE_HALF]]);
    if let Op::Place { at, .. } = &mut op {
        at.position = Vec3::new(CRATE.0, 0, CRATE.1);
    }
    op
}

fn rebuilt_state(tag: &str, kind: Kind) {
    let state = "after a live rebuild (it shows only that the square was cut again)";
    each(tag, kind, state, &|mut d, real, what| {
        let w = &d.c.w;
        let (dir, socket, g) = (&w.dir, socket_of(w), w.ground);
        let square = |p: Vec3| [p.x, p.z].map(|v| v.div_euclid(sim::ground::SQUARE * 1000));
        let middle = v3(CRATE.0, 0, CRATE.1);
        let from = v3(middle.x, 0, middle.z + 2 * M);
        say!(
            "{what}: the crate's square {:?}, the third Soul's {:?}, the part's {:?}",
            square(middle),
            square(d.at[2]),
            square(where_is(w, d.c.part).2)
        );
        assert_eq!(square(middle), square(d.at[2]), "SETUP: one square");
        let read = (middle, middle, from);
        let reader = d.c.bodies[3];
        let held = stands_on((dir, &socket, g), &mut d.c.hands[3], reader, read);
        assert_eq!(held, Ok(true), "SETUP: the crate's middle before the edit");
        d.c.hands[3].walk_to(g, from);
        let back = socket_end(&mut d.c.hands[3].s);
        assert_eq!(back.kind, 1, "SETUP: the reader goes back: {back:?}");
        d.c.rest();
        let edited = all_parts(dir).len();
        let got = d.c.edits.send(w, &[crate_op(w)]);
        say!("{what}: THE CREATOR'S CRATE at {middle:?}: {got:?}");
        assert_eq!(got.kind, 1, "NO RESULT: the edit was refused: {got:?}");
        std::thread::sleep(Duration::from_secs(3));
        let held = stands_on((dir, &socket, g), &mut d.c.hands[3], reader, read);
        say!("{what}: the crate's middle holds a body after the edit, by a real walk: {held:?}");
        assert_eq!(
            held,
            Ok(false),
            "NO RESULT: the square was not shown cut again"
        );
        let now = d.c.rest();
        for k in 0..3 {
            say!(
                "{what}: Soul {k} is {} µm from where it was",
                plan(now[k], d.at[k])
            );
        }
        say!(
            "{what}: written since the edit: {:?}; the world's output {:?}",
            acts_on(dir, edited, &d.c.bodies[..3]),
            d.c.run.heard(&d.c.bodies)
        );
        describe(w, d.c.part, d.c.crew, &d.c.bodies, &now, what);
        // Nobody here has acted since the set-down but the reader.
        let sent = "the creator's crate, then the fourth Soul's walks to read the crate's middle";
        let since = shifted(
            dir,
            edited,
            &d.c.bodies,
            (&d.at, &now),
            ([true; 3], sent),
            what,
        );
        let moved = [0, 1, 2].map(|k| d.shifted[k] || since[k]);
        let (part, crew) = (d.c.part, d.c.crew);
        let p = Place { w, part };
        let ids = (&d.c.bodies[..], crew);
        let report = everyone(&p, &mut d.c.hands, ids, (d.mark, moved), real, what);
        say!(
            "{what}: the world's output since: {:?}",
            d.c.run.heard(&d.c.bodies)
        );
        report
    });
}

/// One world, stopped after the set-down with a checkpoint from after it. A fresh copy starts from its log alone (its
/// checkpoints left out), and another from its newest checkpoint.
fn restarted_states(tag: &str, kind: Kind) {
    each(tag, kind, "restarted", &restarts);
}

fn restarts(mut d: Down, kind: Kind, name: &str) -> Vec<String> {
    let least = d.records as u64;
    grow(&d.c.w, &mut d.c.hands[3], least).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    let now = d.c.rest();
    assert_eq!(now[..3], d.at[..3], "STOP: someone moved before the stop");
    let before = d.shifted;
    let heard = d.c.run.heard(&d.c.bodies);
    say!("{name}, before the stop: the world's output since the set-down: {heard:?}");
    let Crew {
        w,
        run,
        hands,
        bodies,
        part,
        crew,
        edits,
        ..
    } = d.c;
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop((hands, edits));
    // Killed, as a restart's hardest case.
    drop(run);
    let stopped = records(&w.dir);
    let parts = all_parts(&w.dir).len();
    let mut report = Vec::new();
    for (start, with) in [("log", false), ("checkpoint", true)] {
        let what = format!("{name}, restarted from the {start}");
        let home = w.dir.parent().unwrap().join(start);
        std::fs::create_dir(&home).expect("a new folder");
        copy_world(&w.dir, &home.join("w"), with);
        let entries = w.dir.parent().unwrap().join("entries");
        copy_world(&entries, &home.join("entries"), true);
        let w2 = Seeded {
            dir: home.join("w"),
            souls: w.souls.clone(),
            root: w.root,
            zone: w.zone,
            ground: w.ground,
            wall: w.wall.clone(),
        };
        let kept = checkpoints(&w2.dir);
        let socket = socket_of(&w2);
        let mut run = Run::start(&w2.dir, &socket);
        std::thread::sleep(Duration::from_secs(3));
        let said = run.heard(&bodies);
        say!(
            "{what}: stopped at {stopped} records, the set-down answered by record {least}; checkpoints copied {kept:?}; it says {said:?}"
        );
        let line = said
            .iter()
            .find(|l| l.starts_with("restart: checkpoint "))
            .expect("NO RESULT: the restart's line");
        let from = line
            .strip_prefix("restart: checkpoint Some(")
            .and_then(|l| l.split(')').next()?.parse::<u64>().ok());
        let meant = match with {
            false => line.starts_with("restart: checkpoint None"),
            true => from.is_some_and(|n| n >= least),
        };
        assert!(meant, "DOES NOT COUNT: not the start meant: {line}");
        let what = format!("{what} [{line}]");
        let there = rest_on(&w2.dir, &socket, &bodies);
        say!(
            "{what}: written on or naming the three since the stop: {:?}",
            acts_on(&w2.dir, parts, &bodies[..3])
        );
        for k in 0..3 {
            let moved = moved_by_world(&w2.dir, parts, &bodies[k..=k]);
            say!(
                "{what}: Soul {k}: {:?} before the stop, {:?} after, {} µm; THE WORLD'S MOVES: {moved:?}",
                now[k],
                there[k],
                plan(now[k], there[k])
            );
            if !moved.is_empty() {
                report.push(format!("MOVED BY THE WORLD: {what}: Soul {k}"));
                let h = &mut Hand::new(&socket, &w2, w2.souls[k]);
                let out = Place { w: &w2, part }.is_out(h, bodies[k], parts);
                say!("{what}: KNOWN, Soul {k}, whom the world has moved: {out:?}");
                assert!(matches!(out, Out::Moved(_)), "THE CHECK MISSED A MOVE");
            }
        }
        let sent = "none, between the last reading before the stop and this one";
        let since = shifted(
            &w2.dir,
            parts,
            &bodies,
            (&now, &there),
            ([true; 3], sent),
            &what,
        );
        let moved = [0, 1, 2].map(|k| before[k] || since[k]);
        describe(&w2, part, crew, &bodies, &there, &what);
        let mut hands: Vec<Hand> = w2
            .souls
            .iter()
            .zip(&sequences)
            .map(|(soul, n)| {
                let mut h = Hand::new(&socket, &w2, *soul);
                h.sequence = *n;
                h
            })
            .collect();
        let p = Place { w: &w2, part };
        // A panic in one restart doesn't keep the other from being run. Any move since the stop is one before its tries.
        let ids = (&bodies[..], crew);
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            everyone(&p, &mut hands, ids, (parts, moved), kind, &what)
        }));
        say!("{what}: the world's output since: {:?}", run.heard(&bodies));
        match ran {
            Ok(more) => report.extend(more.into_iter().map(|m| format!("{what}: {m}"))),
            Err(_) => report.push(format!("{what}: ended early: its panic is above")),
        }
    }
    report
}

/// The setup only, nothing set down: whether the third Soul can stand where each kind says, for each distance tried. No
/// result comes from it.
#[test]
fn onto_0_setup_only() {
    let mut threads = Vec::new();
    for (k, kind) in [Kind::InBox, Kind::Overlaps, Kind::Clear]
        .into_iter()
        .enumerate()
    {
        for (n, half) in HALVES.into_iter().enumerate() {
            if kind == Kind::Clear && n > 0 {
                continue;
            }
            threads.push(
                std::thread::Builder::new()
                    .name(format!("setup::{kind:?}{n}"))
                    .spawn(move || {
                        let what = format!("SETUP ONLY {kind:?}, carriers {half} µm out");
                        let got = try_down(&format!("o23s{k}{n}"), kind, half, true, &what);
                        say!("{what}: {:?}", got.map(|_| "it stands there"));
                    })
                    .unwrap(),
            );
        }
    }
    for t in threads {
        let _ = t.join();
    }
}

// ---- Start A: the third Soul stands first, and the crew carries the frame onto it. ----

fn full(id: Id) -> String {
    format!("{:032x}-{}", 1, id.counter())
}

fn kinds_json() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let mut out = Vec::new();
    for f in std::fs::read_dir(root).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let t = std::fs::read_to_string(&p).unwrap();
        if let Ok(j) = json::parse(&t)
            && let Some(k) = j.get("kind").and_then(json::Value::str)
        {
            out.push(format!("\"{k}\":{t}"));
        }
    }
    format!("{{{}}}", out.join(","))
}

/// The client's walks for `carry to <crew> <stand> <k>` sent by `me`: each parameter 1 and heading 3; whether more follow.
#[allow(clippy::too_many_arguments)]
fn client_walks(
    w: &Seeded,
    crew: Id,
    (front, back): (Id, Id),
    me: Id,
    held: Id,
    req: &str,
    clear: bool,
) -> (Vec<BTreeMap<u64, Value>>, bool) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let g = t.handle(w.ground).unwrap();
    let mut rows = String::new();
    let mut ids: Vec<(Id, Id, Option<u64>)> = Vec::new();
    for h in t.children(g).unwrap() {
        let n = t.node(*h).unwrap();
        ids.push((n.id(), w.ground, None));
        for c in t.children(*h).unwrap_or(&[]) {
            let m = t.node(*c).unwrap();
            ids.push((m.id(), n.id(), m.slot()));
        }
    }
    for (id, parent, slot) in ids {
        let h = t.handle(id).unwrap();
        if [front, back].contains(&id) {
            continue;
        }
        let Ok(x) = sim::ground::scene::xform_to(t, h, g) else {
            continue;
        };
        let ax = x.rot.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
        let half = -(ax.z as f64).atan2(ax.x as f64) / 2.0;
        let _ = write!(
            rows,
            "{}{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":{},\"kind\":\"{}\",\"pos\":[{},{},{}],\"rot\":[{},0,{},0]}}",
            if rows.is_empty() { "" } else { "," },
            full(id),
            full(parent),
            slot.map_or("null".into(), |s| s.to_string()),
            plain(t.node(h).unwrap().kind().as_str()),
            x.pos.x,
            x.pos.y,
            x.pos.z,
            half.cos() * f64::from(1 << 30),
            half.sin() * f64::from(1 << 30),
        );
    }
    for b in [front, back] {
        let p = last_rows(&w.dir, &[b])[0];
        let _ = write!(
            rows,
            ",{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":null,\"kind\":\"humanoid\",\"pos\":[{},{},{}],\"rot\":[{},0,0,0]}}",
            full(b),
            full(w.ground),
            p.x,
            p.y,
            p.z,
            1 << 30
        );
    }
    let snap = format!(
        "{{\"ground\":\"{}\",\"me\":\"{}\",\"crew\":\"{}\",\"req\":{req},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear},\"rows\":[{rows}],\"kinds\":{}}}",
        full(w.ground),
        full(me),
        full(crew),
        full(held),
        full(front),
        full(back),
        kinds_json()
    );
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("node")
        .arg(base.join("tests/edit_served/set_down_onto_client.mjs"))
        .arg(base.join("../../client/src/carry/carry.mjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(snap.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    say!("the client's answer to {req}: {}", text.trim());
    let j = json::parse(text.trim()).unwrap();
    let n = |v: &json::Value| match v {
        json::Value::Int(i) => i64::try_from(*i).unwrap(),
        v => v.to_json().parse::<f64>().unwrap() as i64,
    };
    let arr = |v: &json::Value| match v {
        json::Value::Arr(a) => Value::Array(a.iter().map(|x| int(n(x))).collect()),
        _ => panic!("{v:?}"),
    };
    let walks = match j.get("walks") {
        Some(json::Value::Arr(a)) => a
            .iter()
            .map(|p| {
                if let Some(json::Value::Str(_)) = p.get("1") {
                    return BTreeMap::from([
                        (1, w.ground.to_value()),
                        (3, arr(p.get("3").unwrap())),
                    ]);
                }
                let mut m = BTreeMap::from([(1, arr(p.get("1").unwrap()))]);
                if let Some(h) = p.get("3") {
                    m.insert(3, arr(h));
                }
                m
            })
            .collect(),
        _ => Vec::new(),
    };
    (walks, text.contains("\"then\":true"))
}

/// `carry to <crew> <where_> <degrees>` by Soul `k`, as the client sends it (a first walk round something, then the
/// rest): its last answer, or that it gave no walk. Every walk and its whole answer are printed.
fn carry_to(c: &mut Crew, k: usize, where_: &str, degrees: i64, what: &str) -> Result<Got, String> {
    let req = format!(
        r#"{{"kind":"carry","do":"to","crew":"{}","where":"{where_}","slot":"{degrees}"}}"#,
        full(c.crew)
    );
    let mut clear = true;
    loop {
        let ends = (c.bodies[0], c.bodies[1]);
        let (walks, then) = client_walks(&c.w, c.crew, ends, c.bodies[k], c.part, &req, clear);
        if walks.is_empty() {
            return Err("the client gives no walk".to_owned());
        }
        let mut last = None;
        for p in walks {
            let sent = format!("{p:?}");
            let got = c.hands[k].act("eden:walk", c.w.ground, p);
            say!(
                "{what}: `carry to {where_} {degrees}` by Soul {k}, the walk {sent}: {got:?}; everyone {:?}",
                try_rest(&c.w.dir, &c.socket(), &c.bodies, 30)
            );
            let done = got.kind == 1;
            last = Some(got);
            if !done {
                break;
            }
        }
        let got = last.expect("a walk");
        if got.kind != 1 || !then || !clear {
            return Ok(got);
        }
        clear = false;
    }
}

/// The way `body` faces by its last row: its own forward axis, +x, on the plan (µm of a metre).
fn faces(dir: &Path, body: Id) -> Option<(i64, i64)> {
    let mut q = None;
    for p in all_parts(dir) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    q = Some(pose.orientation);
                }
            }
        }
    }
    let f = q?.rotate(Vec3::new(M, 0, 0)).ok()?;
    Some((f.x, f.z))
}

/// Soul `k` (who carries nothing) walks 1 m the way `(x, z)`: whether it was done and went 900 mm, and its answer.
fn metre(c: &mut Crew, k: usize, (x, z): (i64, i64), what: &str) -> (bool, Got) {
    let from = c.rest()[k];
    let to = v3(whole(from.x + x), 0, whole(from.z + z));
    c.hands[k].crew = None;
    c.hands[k].walk_to(c.w.ground, to);
    let got = socket_end(&mut c.hands[k].s);
    let at = c.rest()[k];
    let went = plan(from, at);
    say!("{what}: Soul {k} walks 1 m, {from:?} to {to:?}: {got:?}; at {at:?}, {went} µm");
    (got.kind == 1 && went >= 900_000, got)
}

/// After a refusal with no next, Soul `k` tries 1 m the way its body faces, then to its left, then to its right. Stops
/// at the first that moves it.
fn after_no_next(c: &mut Crew, k: usize, what: &str) {
    let Some((x, z)) = faces(&c.w.dir, c.bodies[k]) else {
        say!("REPORT: {what}: Soul {k}: no row says which way it faces, so nothing was tried");
        return;
    };
    for (way, d) in [("ahead", (x, z)), ("left", (z, -x)), ("right", (-z, x))] {
        if metre(
            c,
            k,
            d,
            &format!("{what}: after a refusal with no next, {way} {d:?}"),
        )
        .0
        {
            return;
        }
    }
    say!(
        "REPORT: STOP-CLASS: {what}: Soul {k}: refused with no next, and none of the three walks moved it"
    );
}

/// After a setup try, whatever came of it: each named world move since the world began, everything else written since
/// part `mark`, what the world said, whether each Soul can walk 1 m, and the crew its 1 m. Nothing is set down.
fn checks(c: &mut Crew, mark: usize, what: &str) {
    let all = c.bodies.clone();
    let parts = all_parts(&c.w.dir);
    for word in asked_in(effects_of(&parts, 0), &all) {
        say!("{what}: {word}");
    }
    for (k, body) in all.iter().enumerate() {
        let moves = moved_by_world(&c.w.dir, 0, &[*body]);
        if !moves.is_empty() {
            say!("MOVED BY THE WORLD: {what}: Soul {k}, since the world began: {moves:?}");
        }
        let count = |n: &str| moves.iter().filter(|m| m.starts_with(n)).count();
        if count("souls:walk-out ") > count("souls:walked-out ") {
            say!("REPORT: STOP-CLASS: {what}: Soul {k}'s walk-out has not ended");
        }
    }
    say!(
        "{what}: written on or naming anyone since the crew's carry: {:?}; the world's output {:?}",
        acts_on(&c.w.dir, mark, &all),
        c.run.heard(&all)
    );
    let at = c.rest();
    for (k, p) in at.iter().enumerate() {
        say!(
            "{what}: Soul {k} at {p:?}; ground built whole (not the running ground) holds it: {}",
            whole_holds(&c.w, *p)
        );
    }
    for k in 2..4 {
        let (_, x, z) = WAYS[0];
        let (moved, got) = metre(c, k, (x, z), what);
        if !moved {
            say!("REPORT: {what}: Soul {k}'s first 1 m walk did not move it 900 mm: {got:?}");
            if !no_next_mark(&got).is_empty() {
                after_no_next(c, k, what);
            }
        }
    }
    let before = c.rest();
    let led = c.led(v3(before[0].x, 0, before[0].z - M), EAST);
    let after = c.rest();
    let went = [0, 1].map(|k| plan(before[k], after[k]));
    say!(
        "{what}: the crew's 1 m walk north: {led:?}; its carriers went {went:?} µm; everyone {after:?}"
    );
    if led.kind != 1 || went.iter().any(|w| *w < 900_000) {
        say!(
            "REPORT: STOP-CLASS: {what}: the crew's walk did not move both carriers 900 mm: {led:?}, {went:?} µm"
        );
    }
    say!("{what}: the checks ended");
}

/// Start A's carry, up to the set-down: whether the third Soul is where it stood and the crew is in its place, or why
/// not. Nothing is set down. `mark` is set to the part the crew's carry began at.
fn start_a(c: &mut Crew, kind: Kind, mark: &mut usize, what: &str) -> Result<Vec<Vec3>, String> {
    let g = c.w.ground;
    for to in [(YARD.0, GOAL.1 - 2 * M), (GOAL.0, GOAL.1 - 2 * M)] {
        let end = c.led(v3(to.0 + c.span / 2, 0, to.1), EAST);
        say!("{what}: the crew, by the test's own walk, to {to:?}: {end:?}");
        if end.kind != 1 {
            return Err(format!("the crew's way: {end:?}"));
        }
    }
    let away = c.rest();
    let (x, z) = kind.stand_a();
    let stand = v3(GOAL.0 + x, 0, GOAL.1 + z);
    for to in [
        v3(GOAL.0 + 4 * M, 0, GOAL.1 + 4 * M),
        v3(stand.x, 0, stand.z + 2 * M),
    ] {
        c.hands[2].walk_to(g, to);
        let got = socket_end(&mut c.hands[2].s);
        say!(
            "{what}: the third Soul's way, to {to:?}: {got:?}; everyone {:?}",
            c.rest()
        );
        if got.kind != 1 {
            if !no_next_mark(&got).is_empty() {
                after_no_next(c, 2, what);
            }
            return Err(format!("the third Soul's way: {got:?}"));
        }
    }
    if let Err(e) = c.exactly(2, stand) {
        if e.starts_with(NO_NEXT) {
            after_no_next(c, 2, what);
        }
        return Err(format!("the third Soul to its spot: {e}"));
    }
    let before = c.rest();
    say!(
        "{what}: THE THIRD SOUL STANDS, sent to exactly {stand:?}, at {:?}; everyone {before:?}; the crew came to rest at {:?}; the whole build (not the running ground) holds it: {}",
        before[2],
        &away[..2],
        whole_holds(&c.w, before[2])
    );
    *mark = all_parts(&c.w.dir).len();
    let got = carry_to(c, 0, "59,-26", 0, what);
    let after = c.rest();
    let moves = moved_by_world(&c.w.dir, *mark, &[c.bodies[2]]);
    say!(
        "{what}: THE CARRY: {got:?}; everyone {after:?}; world moves of the third Soul {moves:?}; its rows: {:?}",
        rows_since(&c.w.dir, *mark, &c.bodies)
    );
    // The crew carries the frame: only the third Soul has no act here.
    let still = (
        [false, false, true],
        "the front's `carry to`, by the client's own walks",
    );
    let moved = shifted(&c.w.dir, *mark, &c.bodies, (&before, &after), still, what);
    if moved[2] || after[2] != before[2] || !moves.is_empty() {
        let acts = acts_of(&all_parts(&c.w.dir), *mark, c.bodies[2]);
        let name = if !moves.is_empty() {
            "MOVED BY THE WORLD"
        } else if !acts.is_empty() {
            "MOVED AFTER AN ACT OF ITS OWN"
        } else {
            "MOVED, REASON NOT KNOWN"
        };
        say!(
            "REPORT: {name}: {what}: the third Soul, {:?} to {:?}, {} µm: {moves:?}",
            before[2],
            after[2],
            plan(before[2], after[2])
        );
        return Err(format!("{name}: {moves:?}"));
    }
    let got = got?;
    let mid = v3(
        (after[0].x + after[1].x) / 2,
        0,
        (after[0].z + after[1].z) / 2,
    );
    let short = plan(mid, v3(GOAL.0, 0, GOAL.1));
    let line = (after[0].x - after[1].x, after[0].z - after[1].z);
    say!(
        "{what}: the crew's middle is at {mid:?}, {short} µm from its place; its line from back to front is {line:?}; by arithmetic, the third Soul is {:?} from that middle",
        (after[2].x - mid.x, after[2].z - mid.z)
    );
    if got.kind != 1 {
        return Err(format!("the crew's carry was refused: {got:?}"));
    }
    if short > 50_000 {
        return Err(format!("the crew is {short} µm from its place"));
    }
    Ok(after)
}

/// Each row of `bodies` from part `from` on, by body.
fn rows_since(dir: &Path, from: usize, bodies: &[Id]) -> Vec<String> {
    let parts = all_parts(dir);
    let mut out = vec![Vec::new(); bodies.len()];
    for p in parts.iter().skip(from) {
        for (b, at) in rows_of(p) {
            if let Some(k) = bodies.iter().position(|x| *x == b) {
                out[k].push((at.x, at.z));
            }
        }
    }
    (out.iter().enumerate())
        .map(|(k, v)| format!("Soul {k}: {v:?}"))
        .collect()
}

/// Start A's setup only: six worlds, nothing set down at the test place. It prints and asserts nothing, so its `ok` is
/// not a pass. The checks run after every try, a refused one too.
#[test]
fn onto_0_start_a_setup() {
    let mut threads = Vec::new();
    for (k, kind) in [Kind::InBox, Kind::Overlaps].into_iter().enumerate() {
        for (n, half) in HALVES.into_iter().enumerate() {
            let name = format!("a_setup::{kind:?}{n}");
            threads.push(std::thread::Builder::new().name(name).spawn(move || {
                let what = format!("START A SETUP {kind:?}, carriers {half} µm out");
                let mut c = match Crew::make(&format!("o23a{k}{n}"), half) {
                    Ok(c) => c,
                    Err(e) => {
                        say!("{what}: RESULT: NOT SET UP: {e}; NO CHECKS WERE MADE");
                        return;
                    }
                };
                let mut mark = all_parts(&c.w.dir).len();
                let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    start_a(&mut c, kind, &mut mark, &what)
                }));
                match ran {
                    Ok(Ok(_)) => say!("{what}: RESULT: SET UP"),
                    Ok(Err(e)) => say!("{what}: RESULT: NOT SET UP: {e}"),
                    Err(_) => say!("{what}: RESULT: NOT SET UP: its panic is above"),
                }
                let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    checks(&mut c, mark, &what);
                }));
                if checked.is_err() {
                    say!("REPORT: {what}: A CHECK ENDED EARLY: the ones after its panic were not made");
                }
            }).unwrap());
        }
    }
    for t in threads {
        if t.join().is_err() {
            say!("REPORT: a world ended early, and no checks were made in it");
        }
    }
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

/// Reads kept worlds' logs, and changes nothing: each run folder named in `ONTO_KEPT` (joined by `:`) holds its worlds
/// under `t`, and there must be `ONTO_KEPT_WORLDS` of them. From each log's first record to its last, says every move by
/// the world, every make-way and shoulder turn, and every body's first and last place and its longest step between two
/// rows. Fails on any move, or on a record the reader can't read. A move with no event is not seen here.
#[test]
#[ignore = "reads the logs that earlier runs kept: ONTO_KEPT and ONTO_KEPT_WORLDS name them"]
fn onto_0_kept_logs() {
    let runs = std::env::var("ONTO_KEPT").expect("NO RESULT: ONTO_KEPT");
    let want: usize = std::env::var("ONTO_KEPT_WORLDS")
        .expect("NO RESULT: ONTO_KEPT_WORLDS")
        .parse()
        .expect("NO RESULT: a number of worlds");
    let mut worlds: Vec<PathBuf> = Vec::new();
    for run in runs.split(':') {
        let t = Path::new(run).join("t");
        let all = std::fs::read_dir(&t).unwrap_or_else(|e| panic!("NO RESULT: {t:?}: {e}"));
        for w in all {
            let w = w.expect("NO RESULT: an entry").path().join("w");
            if w.join("log").is_file() {
                worlds.push(w);
            }
        }
    }
    worlds.sort();
    assert_eq!(
        worlds.len(),
        want,
        "NO RESULT: the worlds found: {worlds:?}"
    );
    let mut wrong = Vec::new();
    for w in &worlds {
        let name = w.parent().and_then(Path::file_name).expect("its folder");
        let name = name.to_string_lossy().into_owned();
        let parts = all_parts(w);
        let mut rows: BTreeMap<Id, Vec<(usize, Vec3)>> = BTreeMap::new();
        for (n, p) in parts.iter().enumerate() {
            for (b, at) in rows_of(p) {
                rows.entry(b).or_default().push((n, at));
            }
        }
        say!(
            "KEPT {name}: {} records, {} of them parts; {} bodies with rows",
            records(w),
            parts.len(),
            rows.len()
        );
        match moves_in(effects_of(&parts, 0)) {
            Ok(moves) => {
                for (part, body, full) in &moves {
                    say!(
                        "KEPT {name}: REPORT: MOVED BY THE WORLD: {} in part {part}: {full}",
                        show(*body)
                    );
                }
                say!("KEPT {name}: {} moves by the world", moves.len());
                if !moves.is_empty() {
                    wrong.push(format!("{name}: {} moves by the world", moves.len()));
                }
            }
            Err(e) => {
                say!("KEPT {name}: REPORT: {e}");
                wrong.push(format!("{name}: {e}"));
            }
        }
        let bodies: Vec<Id> = rows.keys().copied().collect();
        let words = asked_in(effects_of(&parts, 0), &bodies);
        say!("KEPT {name}: make-ways and shoulder turns: {words:?}");
        for (b, at) in &rows {
            let far = (at.windows(2))
                .map(|w| (plan(w[0].1, w[1].1), w[1].0))
                .max_by_key(|f| f.0);
            say!(
                "KEPT {name}: {}: {} rows, first {:?}, last {:?}; its longest step between two rows (µm, and the part of the second): {far:?}",
                show(*b),
                at.len(),
                at[0],
                at[at.len() - 1]
            );
        }
        say!("KEPT {name}: read to its end");
    }
    say!("KEPT: {} worlds read; wrong: {wrong:?}", worlds.len());
    assert!(wrong.is_empty(), "{wrong:?}");
}

/// A kept world's folder as [`served_copy`] needs it, from the files its own seed left beside it. Nothing is served.
fn kept_world(dir: &Path) -> Seeded {
    let home = dir.parent().expect("its folder");
    let text = std::fs::read_to_string(home.join("facts.json")).expect("NO RESULT: its facts");
    let im = import_eden::load(&text).expect("NO RESULT: its facts load");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let meta = std::fs::read_to_string(dir.join("world.json")).expect("NO RESULT: world.json");
    let meta = json::parse(&meta).expect("NO RESULT: world.json");
    let scope = meta.get("souls_scope").and_then(json::Value::str);
    let scope: [u8; 16] = from_hex(scope.expect("NO RESULT: a scope"))
        .expect("NO RESULT: a scope")
        .try_into()
        .expect("NO RESULT: 16 bytes");
    Seeded {
        dir: dir.to_owned(),
        souls: (1..=4)
            .map(|n| Id::new(Scope(scope), n).expect("an id"))
            .collect(),
        root,
        zone: import_eden::header(root, &im.rules)
            .expect("NO RESULT: a header")
            .zone,
        ground,
        wall: Name::new("kept:none").expect("a name"),
    }
}

/// Whether `v` holds the id `id` anywhere in it.
fn holds_id(v: &Value, id: &Value) -> bool {
    v == id
        || match v {
            Value::Array(a) => a.iter().any(|x| holds_id(x, id)),
            Value::Map(m) => m.values().any(|x| holds_id(x, id)),
            _ => false,
        }
}

/// Every node the log creates of a kind that begins with `kind`, with the part and the node each was created on.
fn created_of(parts: &[replica::effects::Part], kind: &str) -> Vec<(Id, usize, Id)> {
    use replica::effects::{Body, Change};
    let mut out = Vec::new();
    for (n, e) in effects_of(parts, 0) {
        if let Body::Changes(cs) = &e.body {
            for c in cs {
                if let Change::Create { node, kind: k, .. } = &c.change
                    && k.as_str().starts_with(kind)
                {
                    out.push((*node, n, e.envelope.node));
                }
            }
        }
    }
    out
}

/// The one crew and the one load that every `souls:carry-grips` in the log names, read by the engine's own reader.
/// `Err` when there is none, one can't be read, or they name more than one crew or load.
fn gripped_load(parts: &[replica::effects::Part]) -> Result<(Id, Id), String> {
    use sim::activity::carry::grips::{GRIPS, Holds};
    let mut seen: Vec<(Id, Id)> = Vec::new();
    let mut count = 0;
    for (n, e) in effects_of(parts, 0) {
        for ev in e
            .events
            .iter()
            .flatten()
            .filter(|ev| ev.name.as_str() == GRIPS)
        {
            count += 1;
            let crew = ev
                .fields
                .get(&1)
                .and_then(|v| replica::effects::read_id(v).ok());
            let load = Holds::read(&Value::Map(ev.fields.clone())).map(|h| h.load);
            let (Some(crew), Some(load)) = (crew, load) else {
                return Err(format!(
                    "a {GRIPS} that can't be read (part {n}): {}",
                    said(&ev.fields)
                ));
            };
            if !seen.contains(&(crew, load)) {
                seen.push((crew, load));
            }
        }
    }
    match seen[..] {
        [one] => Ok(one),
        _ => Err(format!(
            "{count} {GRIPS} events name {} pairs of a crew and a load: {:?}",
            seen.len(),
            seen.iter()
                .map(|(c, l)| (show(*c), show(*l)))
                .collect::<Vec<_>>()
        )),
    }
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

/// Reads one kept world, whose frame is the load that its crew's own grips events name ([`gripped_load`]) and the only
/// thing the crew's node ever has in it before the step aside: whether its frame is held at the end (the known answers), or (`asides`) around each step aside.
/// Gives whether it is held and on the ground at the end, and what must be reported.
fn read_held(dir: &Path, name: &str, asides: bool) -> (bool, bool, Vec<String>) {
    use replica::effects::{Body, Cause, Change};
    let w = kept_world(dir);
    let parts = all_parts(dir);
    let (full, _) = served_copy(&w);
    let (uprights, crews) = (
        created_of(&parts, "mars:rack_upright@"),
        created_of(&parts, "mars:carry_activity@"),
    );
    for (id, n, on) in &uprights {
        say!(
            "HELD {name}: an upright created: {} in part {n}, on {}",
            show(*id),
            show(*on)
        );
    }
    let (crew, part) = gripped_load(&parts).unwrap_or_else(|e| panic!("NO RESULT: {name}: {e}"));
    assert!(
        uprights.iter().any(|u| u.0 == part),
        "NO RESULT: {name}: the load {} is no upright that the log creates",
        show(part)
    );
    assert_eq!(
        crews.iter().map(|c| c.0).collect::<Vec<_>>(),
        [crew],
        "NO RESULT: {name}: the grips' crew {} is not the only crew the log creates",
        show(crew)
    );
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    say!(
        "HELD {name}: the frame {}, the crew {}; the bodies by each Soul's souls:body-of link: front {}, back {}, third {}, fourth {}",
        show(part),
        show(crew),
        show(bodies[0]),
        show(bodies[1]),
        show(bodies[2]),
        show(bodies[3])
    );
    let moves =
        moves_in(effects_of(&parts, 0)).unwrap_or_else(|e| panic!("NO RESULT: {name}: {e}"));
    let stops: Vec<usize> = match asides {
        true => moves.iter().map(|m| m.0).collect(),
        false => Vec::new(),
    };
    for (n, body, full) in moves.iter().filter(|_| asides) {
        let who = bodies.iter().position(|b| b == body);
        let who = who.map_or("nobody of these four".to_owned(), |k| {
            ["the front", "the back", "the third", "the fourth"][k].to_owned()
        });
        say!(
            "HELD {name}: the world moved {} ({who}) in part {n}: {full}",
            show(*body)
        );
    }
    // The log's own entries rebuild the tree one part at a time, as `served_copy` rebuilds it whole.
    let mut copy = replica::apply::Replica::start(full.header().stored()).expect("a header");
    let (mut last, mut motion) = (None, None);
    let mut before = BTreeMap::new();
    let mut report = Vec::new();
    // Each change in what the crew's node has in it, up to the part before the first step aside, or the whole log.
    let upto = stops.first().copied().unwrap_or(parts.len());
    let (mut inside, mut crew_seen): (Option<Vec<Id>>, bool) = (None, false);
    let mut held_once = false;
    for (n, p) in parts.iter().enumerate() {
        if stops.contains(&n) {
            let state = held_in(&copy, w.ground, (part, crew), &bodies);
            say!(
                "HELD {name}: JUST BEFORE part {n}: {}; the crew node's last motion entry (its part, place and velocity) {motion:?}",
                state.2
            );
            before.insert(n, state.0);
        }
        if !p.effects.is_empty() {
            copy.apply(p).expect("the log's own part applies");
        }
        for e in &p.effects {
            if let Body::Changes(cs) = &e.body {
                for c in cs {
                    if let Change::Motion(h) = &c.change
                        && e.envelope.node == crew
                    {
                        motion = Some((n, h.pose.position, h.linear));
                    }
                }
            }
        }
        if stops.contains(&n) {
            let state = held_in(&copy, w.ground, (part, crew), &bodies);
            say!(
                "HELD {name}: AT part {n}: {}; the crew node's last motion entry {motion:?}",
                state.2
            );
            if before[&n] && state.0 {
                let said = format!("{name}: HELD BEFORE AND AT part {n}");
                say!(
                    "REPORT: THE WORLD MOVED A CARRIER OF A HELD LOAD, if the body moved is one of its two carriers: {said}"
                );
                report.push(said);
            }
        }
        let t = copy.tree();
        if n < upto {
            let has: Option<Vec<Id>> = t.handle(crew).map(|h| {
                (t.children(h).unwrap_or(&[]).iter())
                    .filter_map(|c| Some(t.node(*c)?.id()))
                    .collect()
            });
            crew_seen |= has.is_some();
            let has = has.unwrap_or_default();
            if inside.as_ref() != Some(&has) {
                say!(
                    "HELD {name}: from part {n}: in the crew's node: {:?}",
                    has.iter().map(|i| show(*i)).collect::<Vec<_>>()
                );
                assert!(
                    has.iter().all(|i| *i == part),
                    "NO RESULT: {name}: in part {n} the crew's node has something other than the frame {}: {has:?}",
                    show(part)
                );
                held_once |= has.contains(&part);
                inside = Some(has);
            }
            for e in &p.effects {
                let names = |v: &Value| holds_id(v, &crew.to_value());
                let moved: Vec<String> = match &e.body {
                    Body::Changes(cs) => (cs.iter())
                        .filter(|c| {
                            matches!(c.change, Change::Reparent { .. }) && names(&c.to_value())
                        })
                        .map(|c| format!("{:?}", c.change))
                        .collect(),
                    Body::Transfer(x) if names(&x.to_value()) || e.envelope.node == crew => {
                        vec![format!("{x:?}")]
                    }
                    _ => Vec::new(),
                };
                if !moved.is_empty() {
                    say!(
                        "HELD {name}: part {n}, written on {}: a reparent or transfer naming the crew: {moved:?}",
                        show(e.envelope.node)
                    );
                }
            }
        }
        let now = (
            t.handle(part)
                .and_then(|h| t.node(h))
                .map(|x| (x.parent(), x.slot())),
            t.handle(crew).is_some(),
        );
        if last != Some(now) {
            say!(
                "HELD {name}: from part {n}: the frame's parent and slot are {:?}, and the crew's node is there: {}",
                now.0.map(|(p, s)| (p.map(show), s)),
                now.1
            );
            last = Some(now);
        }
    }
    assert!(
        crew_seen && held_once,
        "NO RESULT: {name}: before part {upto}, the log doesn't show the crew's node ({crew_seen}) holding the frame ({held_once})"
    );
    say!(
        "HELD {name}: ONE FRAME: before part {upto}, the crew's node only ever had the frame {}",
        show(part)
    );
    let (held, ground, end) = held_in(&copy, w.ground, (part, crew), &bodies);
    say!(
        "HELD {name}: AT THE END (after part {}): {end}",
        parts.len() - 1
    );
    if let Some(first) = stops.first() {
        // Everything on or naming the crew, the frame, both carriers or the third Soul, but motion and order inputs.
        let ids = [crew, part, bodies[0], bodies[1], bodies[2]];
        let values: Vec<Value> = ids.iter().map(|i| i.to_value()).collect();
        let names = |v: &Value| values.iter().any(|i| holds_id(v, i));
        for (n, e) in effects_of(&parts, first.saturating_sub(20)) {
            let on = ids.contains(&e.envelope.node);
            let intent = match &e.envelope.cause {
                Cause::Intent(i) => format!("intent {}", show(*i)),
                other => format!("{other:?}"),
            };
            let events: Vec<String> = (e.events.iter().flatten())
                .filter(|ev| ev.name.as_str() != "souls:order-input")
                .filter(|ev| on || ev.fields.values().any(names))
                .map(|ev| format!("{} {}", ev.name.as_str(), said(&ev.fields)))
                .collect();
            let changes: Vec<String> = match &e.body {
                Body::Changes(cs) => (cs.iter())
                    .filter(|c| !matches!(c.change, Change::Motion(_)))
                    .filter(|c| on || names(&c.to_value()))
                    .map(|c| format!("{:?}", c.change))
                    .collect(),
                Body::Transfer(x) if on || names(&x.to_value()) => vec![format!("{x:?}")],
                _ => Vec::new(),
            };
            if !events.is_empty() || !changes.is_empty() {
                say!(
                    "HELD {name}: part {n} at {} on {}, by {:?}, cause {intent}: events {events:?}; changes {changes:?}",
                    e.envelope.at,
                    show(e.envelope.node),
                    e.envelope.actor
                );
            }
        }
    }
    for stop in &stops {
        let mut at: BTreeMap<Id, (usize, Vec3)> = BTreeMap::new();
        for (n, p) in parts.iter().enumerate() {
            let mut any = false;
            for (b, place) in rows_of(p) {
                if bodies[..3].contains(&b) {
                    at.insert(b, (n, place));
                    any = true;
                }
            }
            if any && n + 5 >= *stop && n <= stop + 60 {
                let known: Vec<_> = bodies[..3].iter().map(|b| at.get(b)).collect();
                let apart = known[0].zip(known[1]).map(|(a, b)| plan(a.1, b.1));
                say!(
                    "HELD {name}: rows by part {n} (each one's part and place): front, back and third {known:?}; the carriers are {apart:?} µm apart by their latest rows"
                );
            }
        }
        let ends: Vec<_> = bodies[..3].iter().map(|b| at.get(b)).collect();
        say!("HELD {name}: the last rows in the log (front, back, third): {ends:?}");
    }
    (held, ground, report)
}

/// Whether each frame was held when the world moved a body in run 1's failed setups: reads the same kept worlds as
/// [`onto_0_kept_logs`] and changes nothing. First the known answers: held at the end of each of the six old Start A
/// worlds, and not held but on the ground at the end of run 1's known-answers world. If one is wrong, no other world is
/// read. Then it reads the six failed setups and fails on any frame that was held just before and at a step aside.
#[test]
#[ignore = "reads the logs that earlier runs kept: ONTO_KEPT names their run folders"]
fn onto_0_was_it_held() {
    let runs = std::env::var("ONTO_KEPT").expect("NO RESULT: ONTO_KEPT");
    let mut worlds: Vec<(String, PathBuf)> = Vec::new();
    for run in runs.split(':') {
        let t = Path::new(run).join("t");
        let all = std::fs::read_dir(&t).unwrap_or_else(|e| panic!("NO RESULT: {t:?}: {e}"));
        for d in all {
            let d = d.expect("NO RESULT: an entry");
            let w = d.path().join("w");
            if w.join("log").is_file() {
                worlds.push((d.file_name().to_string_lossy().into_owned(), w));
            }
        }
    }
    worlds.sort();
    let of = |tag: &str| -> Vec<&(String, PathBuf)> {
        worlds.iter().filter(|(n, _)| n.starts_with(tag)).collect()
    };
    let (start_a, set_down) = (of("o23a"), of("o23k"));
    let failed: Vec<_> = of("o23s0").into_iter().chain(of("o23s1")).collect();
    assert_eq!(
        (start_a.len(), set_down.len(), failed.len()),
        (6, 1, 6),
        "NO RESULT: the worlds found: {worlds:?}"
    );
    for (name, w) in start_a {
        let (held, ground, _) = read_held(w, name, false);
        assert!(
            held && !ground,
            "KNOWN: {name}: its frame is held at the end"
        );
    }
    for (name, w) in set_down {
        let (held, ground, _) = read_held(w, name, false);
        assert!(
            !held && ground,
            "KNOWN: {name}: its frame is on the ground at the end"
        );
    }
    say!("KNOWN: held in all six, and set down in the one that was: the reader says both");
    let mut report = Vec::new();
    for (name, w) in failed {
        report.extend(read_held(w, name, true).2);
        say!("HELD {name}: read to its end");
    }
    say!("HELD: the six failed setups are read; to report: {report:?}");
    assert!(report.is_empty(), "REPORT: {report:?}");
}

/// KNOWN ANSWERS, and no result: in a world of its own, with the third Soul clear of the part, the "out" check says yes
/// on open ground and no in the post's box, and a real walk says the mover holds a crate's middle before the crate is
/// placed and not after. The check's third reason, a move by the world, is shown only in a restart that moves the Soul.
#[test]
fn onto_0_known_answers() {
    let what = "KNOWN ANSWERS";
    let mut d = HALVES
        .into_iter()
        .enumerate()
        .find_map(|(n, half)| {
            let what = format!("{what}, world {n}");
            match try_down(&format!("o23k{n}"), Kind::Clear, half, false, &what) {
                Ok(Some((d, Kind::Clear))) => Some(d),
                Ok(other) => {
                    say!("{what}: not clear of the part: {:?}", other.map(|o| o.1));
                    None
                }
                Err(e) => {
                    say!("{what}: {e}");
                    None
                }
            }
        })
        .expect("NO RESULT: no start with the third Soul clear");
    let w = &d.c.w;
    let part = d.c.part;
    let p = Place { w, part };
    let (dir, socket, g) = (&w.dir, socket_of(w), w.ground);
    let (third, reader) = (d.c.bodies[2], d.c.bodies[3]);
    let from = p.rest(third);
    let (_, x, z) = WAYS[0];
    let to = v3(whole(from.x + x), 0, whole(from.z + z));
    let (out, got) = p.walk(&mut d.c.hands[2], third, to, what);
    say!("{what}: on open ground: {got:?}; OUT: {out:?}");
    assert_eq!(out, Out::Yes, "THE OUT CHECK CAN'T PASS");
    let mid = where_is(w, part).2;
    let post = v3(whole(mid.x + 572_000), 0, whole(mid.z));
    let mark = all_parts(dir).len();
    d.c.hands[2].walk_to(g, v3(post.x, 0, post.z + M));
    let got = socket_end(&mut d.c.hands[2].s);
    let went = exactly((dir, &socket, g), &mut d.c.hands[2], third, post);
    let at = p.rest(third);
    say!(
        "{what}: into the post: {got:?}, {went:?}: at {at:?}; {}",
        p.says(at)
    );
    let off = off_posts(w, part, FRAME_POSTS, at);
    assert!(
        off.is_some_and(|d| d < RADIUS),
        "NO RESULT: it is not in the post: {off:?}"
    );
    let out = p.is_out(&mut d.c.hands[2], third, mark);
    say!("{what}: a Soul whose body is in the post's box: OUT: {out:?}");
    assert!(
        matches!(&out, Out::No(e) if e.starts_with("its body is in a box")),
        "THE OUT CHECK CAN'T FAIL: {out:?}"
    );
    let middle = v3(CRATE.0, 0, CRATE.1);
    let read = (middle, middle, v3(middle.x, 0, middle.z + 2 * M));
    let held = stands_on((dir, &socket, g), &mut d.c.hands[3], reader, read);
    assert_eq!(held, Ok(true), "the crate's middle, with no crate");
    d.c.hands[3].walk_to(g, read.2);
    let back = socket_end(&mut d.c.hands[3].s);
    assert_eq!(back.kind, 1, "SETUP: the reader goes back: {back:?}");
    d.c.rest();
    let got = d.c.edits.send(w, &[crate_op(w)]);
    assert_eq!(got.kind, 1, "SETUP: the crate: {got:?}");
    std::thread::sleep(Duration::from_secs(3));
    let held = stands_on((dir, &socket, g), &mut d.c.hands[3], reader, read);
    say!("{what}: the crate's middle, with the crate there: {held:?}");
    assert_eq!(held, Ok(false), "THE MOVER'S READING CAN'T FAIL");
}

macro_rules! states {
    ($($name:ident: $state:ident, $tag:literal, $kind:ident;)*) => {$(
        #[test]
        fn $name() {
            $state($tag, Kind::$kind);
        }
    )*};
}

states! {
    onto_1_control_live: live_state, "o23cl", Clear;
    onto_1_control_rebuilt: rebuilt_state, "o23cb", Clear;
    onto_1_control_restarted: restarted_states, "o23cr", Clear;
    onto_2_in_box_live: live_state, "o23il", InBox;
    onto_2_in_box_rebuilt: rebuilt_state, "o23ib", InBox;
    onto_2_in_box_restarted: restarted_states, "o23ir", InBox;
    onto_3_overlaps_live: live_state, "o23ol", Overlaps;
    onto_3_overlaps_rebuilt: rebuilt_state, "o23ob", Overlaps;
    onto_3_overlaps_restarted: restarted_states, "o23or", Overlaps;
}
