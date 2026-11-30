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
    off_boxes((x.pos, x.rot), posts, p)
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
    /// Each line it has printed that says a body "could not walk out".
    failed: Vec<String>,
}

impl Run {
    /// Starts the world in `dir`, checkpointing every 2,048 bytes of its log, and waits until it listens.
    fn start(dir: &Path, socket: &Path) -> Run {
        let s = serve_dir(dir, socket, &["--checkpoint-every", "2048"]);
        let mut r = Run {
            s,
            said: Vec::new(),
            failed: Vec::new(),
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
            self.failed.push(l.clone());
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
        match (self, self.stand()) {
            // The control's spot was never shifted.
            (Kind::Clear, at) => at,
            (_, (x, z)) => (x, z - 35_000),
        }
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

impl Crew {
    /// A world whose crew of two holds frame A, taken where it was set down in the yard, each carrier standing `half`
    /// from its middle.
    fn make(tag: &str, half: i64) -> Result<Crew, String> {
        let c = Crew::taken(tag, half, false)?;
        c.rest();
        Ok(c)
    }

    /// [`Crew::make`] up to its second take, or, with `run1`, as e47f74221 made it: with its leg function ([`exactly_run1`])
    /// and no rest after that take.
    fn taken(tag: &str, half: i64, run1: bool) -> Result<Crew, String> {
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
        for (k, x) in [(0, half), (1, -half)] {
            let to = v3(mid.x + x, 0, mid.z);
            if run1 {
                let (dir, socket) = (c.w.dir.clone(), c.socket());
                exactly_run1(
                    (&dir, &socket, g),
                    &mut c.hands[k],
                    c.bodies[k],
                    to,
                    "a carrier's legs",
                )
                .map_err(|(e, _)| e)?;
            } else {
                c.exactly(k, to)?;
            }
        }
        let at = c.rest();
        c.span = plan(at[0], at[1]);
        let got = c.hands[0].act("part:take", crew, take);
        if got.kind != 1 {
            return Err(format!(
                "SETUP: taken again, each {half} from its middle: {got:?}"
            ));
        }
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

    fn place(&self) -> Place<'_> {
        Place {
            w: &self.w,
            part: self.part,
            crew: self.crew,
            bodies: &self.bodies,
        }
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
#[derive(Clone, Copy)]
struct Place<'a> {
    w: &'a Seeded,
    part: Id,
    crew: Id,
    /// Every Soul's body: the front's, the back's, the third Soul's and the reader's.
    bodies: &'a [Id],
}

/// What came of all of a body's tries.
#[derive(Debug)]
struct Tries {
    /// Judged: a try's facts all hold, whatever the world did. Not judged: a walk worked.
    worked: bool,
    /// It was moved before them, or the world moved someone during one.
    moved: bool,
    /// The world moved someone during one.
    during: bool,
    undecided: bool,
    last: Option<Facts>,
    said: Vec<String>,
}

impl Place<'_> {
    fn rest(&self) -> Result<Vec<Vec3>, String> {
        try_rest(&self.w.dir, &socket_of(self.w), self.bodies, 30)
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

    /// Who the front is, and the frame's place and turn: in what it is in, its crew's node's, and on the ground.
    fn turns(&self) -> String {
        let turned = |q: Quat| {
            let [w, _, y, _] = q.parts();
            let deg = (2.0 * (y as f64).atan2(w as f64)).to_degrees();
            format!("{deg:.3} degrees (w {w}, y {y})")
        };
        let (copy, _) = served_copy(self.w);
        let t = copy.tree();
        let place = |id: Id| {
            let n = t.handle(id).and_then(|h| t.node(h))?;
            let at = n.place().map(|p| (p.position, turned(p.orientation)));
            Some((n.parent().map(show), at))
        };
        format!(
            "THE FRONT is {} and the back {}; THE FRAME (its parent, its place and own turn in it) {:?}; the crew's node {:?}; the frame on the ground (held, place, turn) {:?}",
            show(self.bodies[0]),
            show(self.bodies[1]),
            place(self.part),
            place(self.crew),
            frame_pose(self.w, (self.part, self.crew)).map(|(h, (at, q))| (h, at, turned(q)))
        )
    }

    /// What the body of Soul `k` overlaps with everyone at `all`: a post of the frame or a box of the tree nearer than
    /// 280 mm, or a body whose middle is nearer than 300 mm. Also what can't be read.
    fn overlaps(&self, all: &[Vec3], k: usize) -> Vec<String> {
        let p = all[k];
        let mut out = Vec::new();
        let off = off_frame(self.w, (self.part, self.crew), &all[..2], p);
        if off.as_ref().map_or(true, |o| o.1 < RADIUS) {
            out.push(format!("the frame's nearest post: {}", said_off(&off)));
        }
        if let Some(mm) = off_a_box(self.w, p).filter(|mm| *mm < HUMAN_RADIUS) {
            out.push(format!(
                "a box of the tree, {mm} mm off; boxes near: {:?}",
                solids_near(self.w, p)
            ));
        }
        for (o, q) in all.iter().enumerate() {
            if o != k && plan(p, *q) < 300_000 {
                out.push(format!(
                    "Soul {o}'s body, {} µm middle to middle",
                    plan(p, *q)
                ));
            }
        }
        out
    }

    /// What is read of Soul `k`, everyone at `at`, after a walk of its own that was sent at part `mark`, and whether that
    /// worked (`went`, by [`walked`]). With `judge` the mover is asked too, by more walks of its own, but only after a
    /// walk that worked and where its place says nothing against it. The world's moves are read last, of anyone.
    fn facts(
        &self,
        h: &mut Hand,
        k: usize,
        at: &Result<Vec<Vec3>, String>,
        (went, before, mark): (Option<bool>, bool, usize),
        judge: bool,
        what: &str,
    ) -> Facts {
        let mut f = Facts {
            walked: went,
            rest: None,
            boxes: None,
            posts: None,
            apart: None,
            mover: None,
            moved: None,
            before,
        };
        let ids = (self.part, self.crew);
        let mut off = Err("not read".to_owned());
        if let Ok(all) = at {
            let p = all[k];
            f.rest = Some(true);
            f.boxes = Some(off_a_box(self.w, p).is_none_or(|mm| mm >= HUMAN_RADIUS));
            off = off_frame(self.w, ids, &all[..2], p);
            f.posts = off.as_ref().ok().map(|o| o.1 >= RADIUS);
            let near = (0..all.len()).any(|o| o != k && plan(all[o], p) < 300_000);
            f.apart = Some(!near);
            // To 0.9 m farther from the frame, and back.
            let clear = judge && [f.walked, f.boxes, f.posts, f.apart] == [Some(true); 4];
            if let (true, Ok((_, (mid, _)))) = (clear, frame_pose(self.w, ids)) {
                let far = plan(p, mid).max(1);
                let m =
                    |a: i64, b: i64| whole(a + ((a - b) as i128 * 900_000 / far as i128) as i64);
                let out = v3(m(p.x, mid.x), 0, m(p.z, mid.z));
                let (dir, socket, g) = (&self.w.dir, socket_of(self.w), self.w.ground);
                let read = stands_on((dir, &socket, g), h, self.bodies[k], (p, mid, out));
                say!("{what}: the mover at {p:?}: {read:?}");
                f.mover = read.ok();
            }
        }
        let parts = all_parts(&self.w.dir);
        let moves = moves_in(effects_of(&parts, mark));
        f.moved = moves.as_ref().ok().map(|m| !m.is_empty());
        if moves.as_ref().is_ok_and(|m| !m.is_empty()) {
            say!("REPORT: MOVED BY THE WORLD: {what}, since its walk was sent: {moves:?}");
        }
        say!(
            "{what}: FACTS: from the frame's nearest post {}; {f:?}; moves since it was sent {moves:?}",
            said_off(&off)
        );
        f
    }

    /// Soul `k`'s walk, with no crew named, to `to`: its whole answer, how it ended, and its facts ([`Place::facts`]) are
    /// said. `before` is whether it was moved before it. Without `judge`, this is the only walk sent, and nothing says
    /// out or free.
    fn walk(
        &self,
        h: &mut Hand,
        k: usize,
        to: Vec3,
        what: &str,
        (judge, before): (bool, bool),
    ) -> (Facts, Got) {
        let from = self.rest();
        let mark = all_parts(&self.w.dir).len();
        h.crew = None;
        h.walk_to(self.w.ground, to);
        let got = socket_end(&mut h.s);
        let at = self.rest();
        let place = |all: &Result<Vec<Vec3>, String>| all.as_ref().ok().map(|all| all[k]);
        let ends = ends_in(effects_of(&all_parts(&self.w.dir), mark));
        say!(
            "{what}: ITS WALK: {got:?}; it moved {:?} µm, and is at {:?}, {:?} µm from its point (a done isn't an arrival); its body overlaps {:?}; how walks ended since it was sent (body, at its point by its own words, all fields; none if refused before it started): {ends:?}",
            place(&from).zip(place(&at)).map(|(a, b)| plan(a, b)),
            place(&at),
            place(&at).map(|p| plan(p, to)),
            at.as_ref().map(|all| self.overlaps(all, k))
        );
        say!(
            "{what}: there: {:?}; acts on it since it was sent {:?}",
            place(&at).map(|p| self.says(p)),
            acts_on(&self.w.dir, mark, &self.bodies[k..=k])
        );
        let went = walked(got.kind, place(&from), place(&at));
        let f = self.facts(h, k, &at, (went, before, mark), judge, what);
        let out = match judged(f, judge) {
            Some(out) => format!("OUT: {out:?}"),
            None => format!("NOT JUDGED; it walked: {:?}", f.walked),
        };
        say!("{what}: from {from:?} to {to:?}: {got:?}; now {at:?}: {out}");
        (f, got)
    }

    /// One try of [`Place::leave`], kept in `t`.
    fn one(
        &self,
        h: &mut Hand,
        (k, judge): (usize, bool),
        (to, how): (Vec3, &str),
        t: &mut Tries,
        what: &str,
    ) -> Got {
        let after = if t.moved {
            " (after a move by the world)"
        } else {
            ""
        };
        let said = format!("{what}, {how}{after}");
        let (f, got) = self.walk(h, k, to, &said, (judge, t.moved));
        let out = judged(f, judge);
        t.worked = worked(f, judge);
        t.undecided |= match out {
            Some(out) => out == LiveOut::Undecided,
            None => f.walked.is_none(),
        };
        t.during |= f.moved == Some(true);
        t.moved |= t.during;
        t.last = Some(f);
        t.said.push(format!(
            "{how}{after}: {} {:?}: out {out:?}, walked {:?}",
            got.kind, got.reason, f.walked
        ));
        got
    }

    /// Soul `k` tries to walk away: 1 m in each of [`WAYS`] from where it then is, in order, each refusal's named next
    /// followed once ([`nexts_of`]); a new next from one of those is not. Stops at the first try that worked
    /// ([`worked`]). Once the world has moved it (`before`), or anyone during a try, nothing it does after says out.
    fn leave(&self, h: &mut Hand, k: usize, (judge, before): (bool, bool), what: &str) -> Tries {
        let mut t = Tries {
            worked: false,
            moved: before,
            during: false,
            undecided: false,
            last: None,
            said: Vec::new(),
        };
        for (way, x, z) in WAYS {
            let from = match self.rest() {
                Ok(all) => all[k],
                Err(e) => {
                    say!("UNDECIDED: {what}, {way}: not at rest before it: {e}");
                    t.undecided = true;
                    return t;
                }
            };
            let to = v3(whole(from.x + x), 0, whole(from.z + z));
            let got = self.one(h, (k, judge), (to, way), &mut t, what);
            if t.worked {
                return t;
            }
            if got.kind == 1 {
                continue;
            }
            let nexts = nexts_of(&got, to, (x, z));
            if nexts.is_empty() {
                say!("{what}, {way}: REFUSED WITH NO NEXT THAT IS A WALK: {got:?}");
            }
            for (next, to) in nexts {
                let how = format!("{way}, its next: {next}");
                self.one(h, (k, judge), (to, &how), &mut t, what);
                if t.worked {
                    if next.ends_with("right") {
                        say!(
                            "{what}: it worked only at the right-hand point: its refusal doesn't say which side"
                        );
                    }
                    return t;
                }
            }
        }
        t
    }
}

/// Whether a try worked: judged, all its facts hold, whatever the world did; not judged, its walk worked.
fn worked(f: Facts, judge: bool) -> bool {
    match judged(f, judge) {
        Some(out) => !matches!(out, LiveOut::No | LiveOut::Undecided),
        None => f.walked == Some(true),
    }
}

/// Whether a judged body's tries need no report: a try's facts all hold, none was undecided, the world moved nobody
/// during one, and it wasn't moved before them, unless a restart's own recorded move did that (`excused`). Then it is
/// still never out: its result is moved by the world.
fn goes_on(t: &Tries, excused: bool) -> bool {
    t.worked && !t.undecided && !t.during && (!t.moved || excused)
}

/// The file beside a restart copy's world, never in it, that has the restart's own moves as the test read them.
const TEST_RECORD: &str = "restart-moves-the-test-read.txt";

/// What the test records of a restart's `moves`: its own named ones (`souls:restarted`) in full, only when the kind's
/// live tries all went on (`live`), so that they don't stop the job. Nothing else is ever recorded.
fn restart_record(live: bool, moves: &[(usize, Id, String)]) -> Vec<String> {
    let own = format!("{} ", worldd::unstick::RESTARTED);
    (moves.iter())
        .filter(|m| live && m.2.starts_with(&own))
        .map(|m| m.2.clone())
        .collect()
}

/// What stops the job of named moves by the world, read from a log, against the test's own `record` of them: each that
/// is not a restart's own, each that the record does not have as often, and each in the record that the log does not
/// have as often.
fn unrecorded(moves: &[(usize, Id, String)], record: &[String]) -> Vec<String> {
    let own = format!("{} ", worldd::unstick::RESTARTED);
    let mut left = record.to_vec();
    let mut out = Vec::new();
    for (_, _, full) in moves {
        match left.iter().position(|l| l == full) {
            Some(n) if full.starts_with(&own) => {
                left.remove(n);
            }
            _ => out.push(format!(
                "MOVED BY THE WORLD, and not an allowed recorded restart: {full}"
            )),
        }
    }
    out.extend((left.iter()).map(|l| format!("THE TEST'S RECORD HAS WHAT THE LOG DOESN'T: {l}")));
    out
}

/// The walks that the refusal `got` of a walk to `to`, the way `(x, z)`, names as its next, each to be followed once: the
/// same walk again, a point beside it on its left then on its right, then each point it names.
fn nexts_of(got: &Got, to: Vec3, (x, z): (i64, i64)) -> Vec<(String, Vec3)> {
    let mut nexts = Vec::new();
    let Some((_, next)) = got.detail.split_once("next: ") else {
        return nexts;
    };
    if next.contains("walk there again") {
        nexts.push(("walk there again".to_owned(), to));
    }
    if next.contains("choose a point beside it") {
        let k = |v: i64| v * ASIDE / M;
        for (side, s) in [("left", 1), ("right", -1)] {
            let p = v3(whole(to.x + s * k(z)), 0, whole(to.z - s * k(x)));
            nexts.push((format!("a point beside it, {side}"), p));
        }
    }
    for named in next.split("walk:").skip(1) {
        let n: Vec<i64> = (named.split(|c: char| !"-.,0123456789".contains(c)).next())
            .unwrap_or("")
            .split(',')
            .filter_map(|v| v.trim_end_matches('.').parse::<f64>().ok())
            .map(|v| (v * 1e6).round() as i64)
            .collect();
        if let [x, z] = n[..] {
            nexts.push(("a point it names".to_owned(), v3(x, 0, z)));
        }
    }
    nexts
}

/// What the log says of a walk-out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum WalkOut {
    Finished,
    /// It began, and no finish of the same body follows it.
    Unfinished,
    /// A finish with no start before it.
    NoStart,
}

/// Each walk-out in `effects`: its body, what came of it, and each event of it in full, with when it was written: its
/// start (`souls:walk-out`), its finish (`souls:walked-out`), and each order of that body that ended while it was under
/// way. One that was asked for and wrote nothing isn't here. Fails when one of these names no body.
fn walk_outs<'a>(
    effects: impl Iterator<Item = (usize, &'a replica::effects::Effect)>,
) -> Result<Vec<(Id, WalkOut, String)>, String> {
    let mut out: Vec<(Id, WalkOut, String)> = Vec::new();
    for (part, e) in effects {
        for ev in e.events.iter().flatten() {
            let name = ev.name.as_str();
            if !["souls:walk-out", "souls:walked-out", "souls:order-ended"].contains(&name) {
                continue;
            }
            let full = format!(
                "{name} {} (part {part}, at {}, written on {})",
                said(&ev.fields),
                e.envelope.at,
                show(e.envelope.node)
            );
            let body = (ev.fields.get(&1))
                .and_then(|v| replica::effects::read_id(v).ok())
                .ok_or_else(|| format!("THE READER FAILS: no body in field 1: {full}"))?;
            let open = out
                .iter()
                .rposition(|w| w.0 == body && w.1 == WalkOut::Unfinished);
            match (name, open) {
                ("souls:walk-out", _) => out.push((body, WalkOut::Unfinished, full)),
                ("souls:walked-out", None) => out.push((body, WalkOut::NoStart, full)),
                ("souls:walked-out", Some(n)) => {
                    out[n].1 = WalkOut::Finished;
                    out[n].2 = format!("{}; {full}", out[n].2);
                }
                (_, Some(n)) => out[n].2 = format!("{}; {full}", out[n].2),
                (_, None) => {}
            }
        }
    }
    Ok(out)
}

/// What of the walk-outs stops the job: each that has not finished, each finish with no start, and each the world said
/// could not start (`lines`, what it printed).
fn walk_out_stops(outs: &[(Id, WalkOut, String)], lines: &[String]) -> Vec<String> {
    let mut stops = Vec::new();
    for (body, how, full) in outs {
        match how {
            WalkOut::Finished => {}
            WalkOut::Unfinished => stops.push(format!(
                "STOP-CLASS: {}'s walk-out started and has not finished: {full}",
                show(*body)
            )),
            WalkOut::NoStart => stops.push(format!(
                "STOP-CLASS: {}'s walk-out finished, with no start before it: {full}",
                show(*body)
            )),
        }
    }
    for l in lines.iter().filter(|l| l.contains("could not walk out")) {
        stops.push(format!("STOP-CLASS: a walk-out failed to start: {l}"));
    }
    stops
}

/// What is read at the end of a state, of the whole log and what the world printed: how walks ended, every walk-out,
/// and the world's moves from part `mark` on, against the test's `record` of a restart's own ([`unrecorded`]). Gives
/// what must be reported ([`State`]).
fn closing(
    p: &Place<'_>,
    run: &mut Run,
    (mark, record): (usize, &[String]),
    what: &str,
) -> Vec<String> {
    let heard = run.heard(p.bodies);
    let parts = all_parts(&p.w.dir);
    let mut report = Vec::new();
    let ends = ends_in(effects_of(&parts, 0));
    say!(
        "{what}: CLOSING: the world's output since {heard:?}; how each walk since the world began ended, where it doesn't say it ended at its point: {:?}",
        ends.map(|all| all.into_iter().filter(|e| !e.1).collect::<Vec<_>>())
    );
    match walk_outs(effects_of(&parts, 0)) {
        Ok(outs) => {
            say!(
                "{what}: CLOSING: WALK-OUTS recorded since the world began {outs:?}; the world's lines that one could not start {:?} (none recorded doesn't say none was asked for)",
                run.failed
            );
            report.extend(walk_out_stops(&outs, &run.failed));
        }
        Err(e) => report.push(e),
    }
    let words = asked_in(effects_of(&parts, mark), p.bodies);
    match moves_in(effects_of(&parts, mark)) {
        Ok(moves) => {
            say!(
                "{what}: CLOSING: named moves by the world from part {mark} on {moves:?}; {words:?}"
            );
            report.extend(unrecorded(&moves, record));
        }
        Err(e) => report.push(e),
    }
    for line in &report {
        say!("REPORT: {what}: {line}");
    }
    report
}

/// [`closing`] for a crew's own world.
fn close(c: &mut Crew, mark: usize, what: &str) -> Vec<String> {
    let p = Place {
        w: &c.w,
        part: c.part,
        crew: c.crew,
        bodies: &c.bodies,
    };
    closing(&p, &mut c.run, (mark, &[]), what)
}

/// Where the crew, its part and the third Soul are, as the log and the tree say it. Gives what must be reported: a part
/// left hanging.
fn describe(p: &Place<'_>, at: &[Vec3], what: &str) -> Vec<String> {
    let (w, part, crew, bodies) = (p.w, p.part, p.crew, p.bodies);
    let mut report = Vec::new();
    say!("{what}: {}", p.turns());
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
        report.push(format!(
            "STOP-CLASS: the part may be left hanging: on {node:?}, its box from {low:?}"
        ));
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
    report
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
    /// What must be reported of the set-down itself. With anything here, only live tries are made in its world.
    report: Vec<String>,
}

/// How a start is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Start {
    /// The third Soul stands at its spot first, and the crew then carries the frame there ([`start_a`]).
    A,
    /// The third Soul walks to its spot beside the crew that already holds the frame there (the first order).
    Old,
}

/// Why a start doesn't count, and whether it is to be reported first, with nothing run after it.
struct Not {
    why: String,
    stop: bool,
}

/// The old order, up to the set-down: the world and where everyone is. Nothing is set down at the test place.
fn old_start(tag: &str, kind: Kind, half: i64, what: &str) -> Result<(Crew, Vec<Vec3>), String> {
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
    Ok((c, before))
}

/// One try at a start, up to the set-down by [`Start`], then the set-down: the world, and the kind it really is.
fn set_down(
    tag: &str,
    kind: Kind,
    start: Start,
    half: i64,
    what: &str,
) -> Result<(Down, Kind), Not> {
    let not = |why: String| Not { why, stop: false };
    let (c, before) = match start {
        Start::Old => old_start(tag, kind, half, what).map_err(not)?,
        Start::A => {
            let mut c = Crew::make(tag, half).map_err(not)?;
            let mut mark = all_parts(&c.w.dir).len();
            match start_a(&mut c, kind, &mut mark, what) {
                Ok(before) => (c, before),
                Err(why) => {
                    let found = checks(&mut c, mark, what);
                    let stop =
                        !found.is_empty() || why.contains("MOVED") || why.contains("STOP-CLASS");
                    let why = format!("{why}; its checks must report {found:?}");
                    return Err(Not { why, stop });
                }
            }
        }
    };
    put_down(c, &before, what)
}

/// The front's `carry:set-down`, everyone at `before`: what it did, and the kind of start it made, from the part's own
/// boxes in the tree and the third Soul's place after it.
fn put_down(mut c: Crew, before: &[Vec3], what: &str) -> Result<(Down, Kind), Not> {
    say!("{what}: BEFORE THE SET-DOWN: {}", c.place().turns());
    let moves = moves_in(effects_of(&all_parts(&c.w.dir), 0));
    if moves.as_ref().map_or(true, |m| !m.is_empty()) {
        let why = format!("MOVED BY THE WORLD before the set-down, or not read: {moves:?}");
        return Err(Not { why, stop: true });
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
    let mut report = describe(&c.place(), &after, what);
    let just = format!("{what}: just after the set-down");
    report.extend(close(&mut c, mark, &just));
    for k in 0..3 {
        if before[k] != after[k] {
            say!(
                "{what}: Soul {k} moved {} µm in the set-down",
                plan(before[k], after[k])
            );
        }
    }
    if got.kind != 1 {
        // It is reported first, always. With no next, what its crew can do is diagnosed too.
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
            report.extend(close(&mut c, mark, &format!("{what}: after the diagnosis")));
        }
        let why = format!("the set-down was refused: {got:?}; to report {report:?}");
        return Err(Not { why, stop: true });
    }
    let off = off_posts(&c.w, c.part, FRAME_POSTS, after[2]);
    let boxed = off_a_box(&c.w, after[2]);
    // Both box readers must agree where the part's posts are the nearest boxes.
    if let (Some(um), Some(mm)) = (off, boxed)
        && (um - mm * 1000).abs() > 1_000
    {
        let why = format!("SETUP: the box readers disagree: {um} µm and {mm} mm");
        return Err(Not { why, stop: true });
    }
    let Some(off) = off else {
        let why = "the part has no place on the ground".to_owned();
        return Err(Not { why, stop: true });
    };
    let real = Kind::of(off);
    say!(
        "{what}: the third Soul is {off} µm from the nearest post's box and {boxed:?} mm from the nearest box of the tree (none: over 2 m)"
    );
    if real == Kind::Clear && boxed.is_some_and(|mm| mm < HUMAN_RADIUS) {
        let why = format!("a control's body is {boxed:?} mm from a box; to report {report:?}");
        let stop = !report.is_empty();
        return Err(Not { why, stop });
    }
    // The carriers lower the part: only the third Soul has no act here.
    let still = ([false, false, true], "the front's carry:set-down");
    let shifted = shifted(&c.w.dir, mark, &c.bodies, (before, &after), still, what);
    for k in (0..3).filter(|k| shifted[*k]) {
        report.push(format!("MOVED in the set-down: Soul {k}"));
    }
    let down = Down {
        shifted,
        at: after,
        mark,
        records: records(&c.w.dir),
        report,
        c,
    };
    Ok((down, real))
}

/// The state a start is run in: the start, the kind it really was and what to call it. Gives what must be reported: the
/// stops ("STOP-CLASS"), and the moves by the world and the undecided readings, which are neither out nor stuck.
type State = dyn Fn(Down, Kind, &str) -> Vec<String>;

/// The tries at a start of `kind` in state `state`, the first that is `kind` the one that counts. One that is another
/// kind is run as that kind, as an extra that counts for neither. Every try is said. No try is made after one with
/// anything to report.
fn each(tag: &str, kind: Kind, start: Start, state: &str, run: &State) {
    let (mut report, mut counted) = (Vec::new(), false);
    for (n, half) in HALVES.into_iter().enumerate() {
        let what = format!(
            "aimed at {kind:?}, start {start:?}, {state}, world {n} (carriers {half} µm out)"
        );
        match set_down(&format!("{tag}{n}"), kind, start, half, &what) {
            Ok((d, real)) => {
                counted = real == kind;
                let counts = if counted {
                    "COUNTS"
                } else {
                    "AN EXTRA, DOES NOT COUNT"
                };
                say!("{what}: it is {real:?}: {counts}");
                let name = format!("{real:?} ({counts}), start {start:?}, {state}, world {n}");
                report.extend(d.report.clone());
                let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                    if d.report.is_empty() {
                        return run(d, real, &name);
                    }
                    let name = format!("{name}: REPORTED AT THE SET-DOWN, so only its live tries");
                    live_tries(d, real, &name)
                }));
                report.extend(
                    ran.unwrap_or_else(|_| {
                        vec![format!("{name}: ended early: its panic is above")]
                    }),
                );
            }
            Err(no) => {
                say!(
                    "{what}: DOES NOT COUNT (reported first: {}): {}",
                    no.stop,
                    no.why
                );
                if no.stop {
                    report.push(format!("{what}: {}", no.why));
                }
            }
        }
        if counted || !report.is_empty() {
            break;
        }
    }
    say!("{kind:?}, {state}: TO REPORT: {report:?}");
    assert!(report.is_empty(), "{kind:?}, {state}: {report:?}");
    if !counted {
        say!("NOT REACHED, with nothing to report: {kind:?}, {state}");
    }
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

/// What everyone does in the state under test: the third Soul tries to leave with the carriers where they are, judged by
/// [`live_out`]; then each carrier leaves its crew and walks, which is never judged, so never called out or free. In the
/// control, the third Soul walks every direction from its spot and back. `mark` is the part of the log that the world's
/// moves count from. `excused` marks the ones that a restart's own recorded move moved: that isn't reported by itself,
/// but nothing they do after it is out. Gives what must be reported ([`State`]).
fn everyone(
    p: &Place<'_>,
    hands: &mut [Hand],
    (mark, shifted, excused): (usize, [bool; 3], [bool; 3]),
    kind: Kind,
    what: &str,
) -> Vec<String> {
    let mut report = Vec::new();
    let mut moved = moved_before(&p.w.dir, mark, &p.bodies[..3], what);
    for (k, m) in moved.iter_mut().enumerate() {
        *m |= shifted[k];
        if excused[k] {
            say!("{what}: RESULT, Soul {k}: MOVED BY THE WORLD AT THE RESTART, so it is never out");
        } else if *m {
            report.push(format!("MOVED before its tries: Soul {k}"));
        }
    }
    if kind == Kind::Clear {
        let mut faults = Vec::new();
        let mut before = moved[2];
        // After a restart's own move, its walks must still all work, but none is out.
        let want = match excused[2] {
            true => LiveOut::MovedBefore,
            false => LiveOut::Yes,
        };
        match p.rest() {
            Err(e) => faults.push(format!("UNDECIDED: the control is not at rest: {e}")),
            Ok(all) => {
                let spot = all[2];
                for (way, x, z) in WAYS {
                    let to = v3(whole(spot.x + x), 0, whole(spot.z + z));
                    let said = format!("{what}: CONTROL, {way}");
                    let (f, got) = p.walk(&mut hands[2], 2, to, &said, (true, before));
                    before |= f.moved == Some(true);
                    if live_out(f) != want {
                        faults.push(format!("CONTROL FAILED, {way}: {got:?}: {f:?}"));
                    }
                    let said = format!("{what}: CONTROL, back from {way}");
                    let (f, got) = p.walk(&mut hands[2], 2, spot, &said, (false, before));
                    before |= f.moved == Some(true);
                    if got.kind != 1 || f.moved != Some(false) {
                        faults.push(format!("CONTROL FAILED, back from {way}: {got:?}: {f:?}"));
                    }
                }
            }
        }
        say!("{what}: CONTROL: faults {faults:?}");
        report.extend(faults);
    } else {
        let name = format!("{what}: the third Soul");
        let t = p.leave(&mut hands[2], 2, (true, moved[2]), &name);
        let (result, stop) = verdict(t.moved, t.worked, t.undecided);
        say!("{what}: RESULT, the third Soul: {result:?}: {t:?}");
        if !goes_on(&t, excused[2]) {
            let at = p.rest();
            let class = if stop { "STOP-CLASS" } else { "REPORT" };
            let now = format!(
                "{class}: the third Soul: {result:?} (by itself that isn't stuck); a try's facts all held: {}; at {:?}, its body overlaps {:?}",
                t.worked,
                at.as_ref().map(|all| all[2]),
                at.as_ref().map(|all| p.overlaps(all, 2))
            );
            say!("{now}: {what}");
            report.push(now);
        }
    }
    for k in 0..2 {
        let got = hands[k].act("activity:leave", p.crew, BTreeMap::new());
        say!(
            "{what}: carrier {k} leaves its crew: {got:?}; its links now {:?}",
            linked(p.w, p.bodies[k], p.crew)
        );
        if got.kind != 1 {
            say!("STOP-CLASS: {what}: carrier {k} can't leave its crew: {got:?}");
            report.push(format!(
                "STOP-CLASS: carrier {k} can't leave its crew: {got:?}"
            ));
        }
        let name = format!("{what}: carrier {k}");
        let t = p.leave(&mut hands[k], k, (false, moved[k]), &name);
        say!(
            "{what}: CARRIER {k}, never called out or free: one of its walks worked: {}: {t:?}",
            t.worked
        );
        if !t.worked {
            say!("STOP-CLASS: {what}: none of carrier {k}'s walks worked");
            report.push(format!(
                "STOP-CLASS: none of carrier {k}'s walks worked (by itself that isn't stuck): {t:?}"
            ));
        }
        let fine = (t.last).is_some_and(|f| {
            [f.rest, f.boxes, f.posts, f.apart] == [Some(true); 4] && f.moved == Some(false)
        });
        if !goes_on(&t, excused[k]) || !fine {
            report.push(format!("carrier {k}'s walks: {t:?}"));
        }
    }
    report
}

/// The live tries in a world whose part has been set down.
fn live_tries(mut d: Down, real: Kind, what: &str) -> Vec<String> {
    let c = &mut d.c;
    let p = Place {
        w: &c.w,
        part: c.part,
        crew: c.crew,
        bodies: &c.bodies,
    };
    let mut report = everyone(
        &p,
        &mut c.hands,
        (d.mark, d.shifted, [false; 3]),
        real,
        what,
    );
    say!(
        "{what}: written since the set-down: {:?}",
        acts_on(&c.w.dir, d.mark, &c.bodies[..3])
    );
    report.extend(closing(&p, &mut c.run, (d.mark, &[]), what));
    report
}

fn live_state(tag: &str, kind: Kind, start: Start) {
    each(tag, kind, start, "live", &live_tries);
}

/// The creator's crate in the part's square, as [`solids`].
fn crate_op(w: &Seeded) -> Op {
    let mut op = solids(w, &[[0, 0, CRATE_HALF, CRATE_HALF]]);
    if let Op::Place { at, .. } = &mut op {
        at.position = Vec3::new(CRATE.0, 0, CRATE.1);
    }
    op
}

fn rebuilt_state(tag: &str, kind: Kind, start: Start) {
    let state = "after a live rebuild (it shows only that the square was cut again)";
    each(tag, kind, start, state, &|mut d, real, what| {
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
        let p = Place {
            w,
            part: d.c.part,
            crew: d.c.crew,
            bodies: &d.c.bodies,
        };
        let mut report = describe(&p, &now, what);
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
        let seen = (d.mark, moved, [false; 3]);
        report.extend(everyone(&p, &mut d.c.hands, seen, real, what));
        report.extend(closing(&p, &mut d.c.run, (d.mark, &[]), what));
        report
    });
}

/// One world, stopped after the set-down with a checkpoint from after it. A fresh copy starts from its log alone (its
/// checkpoints left out), and another from its newest checkpoint. The second isn't started if the first has anything
/// to report. A restart's own named move (`souls:restarted`) isn't reported, only recorded, when `ONTO_LIVE` names the
/// kind, as it does once the kind's live test has passed. It is its own result, never out.
fn restarted_states(tag: &str, kind: Kind, start: Start) {
    each(tag, kind, start, "restarted", &restarts);
}

fn restarts(mut d: Down, kind: Kind, name: &str) -> Vec<String> {
    let least = d.records as u64;
    grow(&d.c.w, &mut d.c.hands[3], least).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    let now = d.c.rest();
    assert_eq!(now[..3], d.at[..3], "STOP: someone moved before the stop");
    let before = d.shifted;
    let found = close(&mut d.c, d.mark, &format!("{name}, before the stop"));
    if !found.is_empty() {
        say!(
            "{name}: REPORTED BEFORE THE STOP, so it isn't restarted, and only live tries are made"
        );
        return [found, live_tries(d, kind, name)].concat();
    }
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
    let live = std::env::var("ONTO_LIVE").unwrap_or_default();
    let live = live.split(',').any(|k| k == format!("{kind:?}"));
    say!("{name}: the kind's live test passed in this job: {live}");
    for (start, with) in [("log", false), ("checkpoint", true)] {
        if !report.is_empty() {
            say!(
                "{name}: NOT RUN: the restart from the {start}: the one before it has something to report"
            );
            break;
        }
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
        let p = Place {
            w: &w2,
            part,
            crew,
            bodies: &bodies,
        };
        let there = rest_on(&w2.dir, &socket, &bodies);
        say!(
            "{what}: written on or naming the three since the stop: {:?}",
            acts_on(&w2.dir, parts, &bodies[..3])
        );
        let now_parts = all_parts(&w2.dir);
        let moves = moves_in(effects_of(&now_parts, parts));
        let moves = moves.unwrap_or_else(|e| panic!("NO RESULT: {e}"));
        let record = restart_record(live, &moves);
        let file = home.join(TEST_RECORD);
        std::fs::write(&file, record.join("\n")).expect("the test's record of the restart");
        say!(
            "{what}: THE TEST'S RECORD of the restart's own moves: {record:?}; all its named moves {moves:?}"
        );
        report.extend(unrecorded(&moves, &record));
        let excused = [0, 1, 2].map(|k| {
            moves
                .iter()
                .any(|m| m.1 == bodies[k] && record.contains(&m.2))
        });
        for k in 0..3 {
            let moved = moved_by_world(&w2.dir, parts, &bodies[k..=k]);
            say!(
                "{what}: Soul {k}: {:?} before the stop, {:?} after, {} µm; THE WORLD'S MOVES: {moved:?}",
                now[k],
                there[k],
                plan(now[k], there[k])
            );
            if !moved.is_empty() {
                // Even with its walk and the mover taken as holding, it is never out.
                let h = &mut Hand::new(&socket, &w2, w2.souls[k]);
                let after = (Some(true), false, parts);
                let f = p.facts(h, k, &p.rest(), after, false, &what);
                let out = live_out(Facts {
                    mover: Some(true),
                    ..f
                });
                say!("{what}: KNOWN, Soul {k}, whom the world has moved: {out:?}: {f:?}");
                assert!(
                    out != LiveOut::Yes && f.moved == Some(true),
                    "THE CHECK MISSED A MOVE"
                );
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
        // Moved, with no named reason.
        for k in (0..3).filter(|k| since[*k] && !excused[*k]) {
            report.push(format!("MOVED since the stop: {what}: Soul {k}"));
        }
        report.extend(describe(&p, &there, &what));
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
        // Any move since the stop is one before its tries.
        let ran = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            everyone(&p, &mut hands, (parts, moved, excused), kind, &what)
        }));
        report.extend(closing(&p, &mut run, (parts, &record), &what));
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
                        let got = old_start(&format!("o23s{k}{n}"), kind, half, &what);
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
/// at the first that moves it. Gives what must be reported, which is empty when one did.
fn after_no_next(c: &mut Crew, k: usize, what: &str) -> String {
    let Some((x, z)) = faces(&c.w.dir, c.bodies[k]) else {
        say!("REPORT: {what}: Soul {k}: no row says which way it faces, so nothing was tried");
        return format!(
            "STOP-CLASS: Soul {k}: which way it faces isn't known, so nothing was tried"
        );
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
            return String::new();
        }
    }
    say!(
        "REPORT: STOP-CLASS: {what}: Soul {k}: refused with no next, and none of the three walks moved it"
    );
    format!("STOP-CLASS: Soul {k}: refused with no next, and none of the three walks moved it")
}

/// After a setup try, whatever came of it: each named world move since the world began, everything else written since
/// part `mark`, what the world said, whether each Soul can walk 1 m, and the crew its 1 m. Nothing is set down. Gives
/// what must be reported.
fn checks(c: &mut Crew, mark: usize, what: &str) -> Vec<String> {
    let mut report = Vec::new();
    let all = c.bodies.clone();
    let parts = all_parts(&c.w.dir);
    for word in asked_in(effects_of(&parts, 0), &all) {
        say!("{what}: {word}");
    }
    for (k, body) in all.iter().enumerate() {
        let moves = moved_by_world(&c.w.dir, 0, &[*body]);
        if !moves.is_empty() {
            say!("MOVED BY THE WORLD: {what}: Soul {k}, since the world began: {moves:?}");
            report.push(format!("MOVED BY THE WORLD: Soul {k}: {moves:?}"));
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
    match walk_outs(effects_of(&parts, 0)) {
        Ok(outs) => {
            say!("{what}: WALK-OUTS recorded since the world began {outs:?}");
            report.extend(walk_out_stops(&outs, &c.run.failed));
        }
        Err(e) => report.push(e),
    }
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
            report.push(format!("Soul {k}'s first 1 m walk: {got:?}"));
            if !no_next_mark(&got).is_empty() {
                report.push(after_no_next(c, k, what));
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
        report.push(format!("STOP-CLASS: the crew's walk: {led:?}, {went:?} µm"));
    }
    let moves = moves_in(effects_of(&all_parts(&c.w.dir), 0));
    say!("{what}: named moves by the world since it began, to the end of these checks: {moves:?}");
    if moves.as_ref().map_or(true, |m| !m.is_empty()) {
        report.push(format!("MOVED BY THE WORLD, or not read: {moves:?}"));
    }
    say!("{what}: the checks ended; to report: {report:?}");
    report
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
            let found = match no_next_mark(&got) {
                "" => String::new(),
                _ => after_no_next(c, 2, what),
            };
            return Err(format!("the third Soul's way: {got:?} {found}"));
        }
    }
    if let Err(e) = c.exactly(2, stand) {
        let found = match e.starts_with(NO_NEXT) {
            true => after_no_next(c, 2, what),
            false => String::new(),
        };
        return Err(format!("the third Soul to its spot: {e} {found}"));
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
    say!("{what}: AFTER THE CARRY: {}", c.place().turns());
    let all = moves_in(effects_of(&all_parts(&c.w.dir), 0));
    if all.as_ref().map_or(true, |m| !m.is_empty()) || moved.contains(&true) {
        say!("REPORT: MOVED BY THE WORLD: {what}: since the world began: {all:?}; {moved:?}");
        return Err(format!(
            "MOVED BY THE WORLD since the world began, or not read: {all:?}; {moved:?}"
        ));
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
    a_setups(&[(0, Kind::InBox), (1, Kind::Overlaps)]);
}

/// The control's, the same way: three worlds. Its `ok` is not a pass either.
#[test]
fn onto_0_control_setup() {
    a_setups(&[(2, Kind::Clear)]);
}

fn a_setups(kinds: &[(usize, Kind)]) {
    let mut threads = Vec::new();
    for (k, kind) in kinds.iter().copied() {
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
                    checks(&mut c, mark, &what)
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

/// KNOWN ANSWERS for the walk-out records ([`walk_outs`] and [`walk_out_stops`]), on records made with the engine's own
/// functions and made-up lines, never written to a world. This tests the reader, not the world.
#[test]
fn onto_0_walk_outs() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::entry;
    let id = |n| Id::new(Scope([7; 16]), n).expect("an id");
    let (ground, a, b, c, d) = (id(1), id(2), id(3), id(4), id(5));
    let (from, to) = (v3(M, 0, M), v3(2 * M, 0, M));
    let of = |who: Id, rung: Rung| {
        entry(&Record {
            at: 1,
            who,
            order: who,
            rung,
        })
    };
    let began = |who| {
        let node = ground;
        of(who, Rung::WalkOut { node, from, to })
    };
    let ended = |who| of(who, Rung::WalkedOut { at: to });
    let order = |who| {
        let (name, detail) = ("act.made-up", "made up".to_owned());
        of(who, Rung::Ended { name, detail })
    };
    let read = |all: &[replica::effects::Effect]| {
        let got = walk_outs(all.iter().enumerate()).expect("the reader reads it");
        let how: Vec<(Id, WalkOut)> = got.iter().map(|w| (w.0, w.1)).collect();
        (how, got)
    };
    use WalkOut::{Finished, NoStart, Unfinished};
    // Started and finished; started and not, its order ended by name; a finish of another body ends neither.
    let all = [order(a), began(a), began(b), ended(a), order(b), ended(d)];
    let (how, got) = read(&all);
    say!("KNOWN: walk-outs: {got:?}");
    assert_eq!(how, [(a, Finished), (b, Unfinished), (d, NoStart)]);
    assert!(got[0].2.contains("souls:walked-out") && !got[0].2.contains("order-ended"));
    assert!(got[1].2.contains("souls:order-ended") && got[1].2.contains("act.made-up"));
    // A failed start is only in what the world prints, whoever's it is.
    let lines = [
        format!("worldd: {} could not walk out: no-ground", show(c)),
        "worldd: something else".to_owned(),
    ];
    let stops = walk_out_stops(&got, &lines);
    say!("KNOWN: what stops the job: {stops:?}");
    assert_eq!(stops.len(), 3, "{stops:?}");
    assert!(stops[0].contains("has not finished") && stops[0].contains(&show(b)));
    assert!(stops[1].contains("with no start") && stops[1].contains(&show(d)));
    assert!(stops[2].contains("failed to start") && stops[2].contains(&show(c)));
    // A finished one, and none at all, stop nothing here. (A finished one is a move by the world.)
    let (how, got) = read(&[began(a), order(a), ended(a)]);
    assert_eq!(how, [(a, Finished)]);
    assert!(walk_out_stops(&got, &lines[1..]).is_empty());
    assert!(moves_in([(0, &ended(a))].into_iter()).is_ok_and(|m| m.len() == 1));
    assert!(read(&[order(a)]).0.is_empty());
    assert!(walk_out_stops(&[], &[]).is_empty());
    // A finish before a start doesn't end it, and one finish doesn't end two starts.
    assert_eq!(
        read(&[ended(a), began(a)]).0,
        [(a, NoStart), (a, Unfinished)]
    );
    assert_eq!(
        read(&[began(a), began(a), ended(a)]).0,
        [(a, Unfinished), (a, Finished)]
    );
    for mut e in [began(a), ended(a), order(a)] {
        e.events.as_mut().expect("its event")[0].fields.remove(&1);
        assert!(
            walk_outs(std::iter::once((0, &e))).is_err_and(|e| e.starts_with("THE READER FAILS")),
            "THE READER CAN'T FAIL: {e:?}"
        );
    }
    say!("KNOWN: finished, unfinished and failed walk-outs, and none, are told apart");
}

/// KNOWN ANSWERS for a restart's own moves, by the very functions that the restarts and the whole-log reader call
/// ([`restart_record`], [`unrecorded`] and [`goes_on`]), on events made with the engine's own functions and never
/// written to a world. This tests these decisions, not the world.
#[test]
fn onto_0_restart_moves() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::{entry, restarted, stepped_aside};
    let id = |n| Id::new(Scope([7; 16]), n).expect("an id");
    let (ground, a, b) = (id(1), id(2), id(3));
    let (from, to) = (v3(M, 0, M), v3(2 * M, 0, M));
    let placed = |who| restarted(1, who, "resume-placed", ground, from, to);
    let read = |all: &[(usize, replica::effects::Effect)]| {
        moves_in(all.iter().map(|(n, e)| (*n, e))).expect("the reader reads it")
    };
    let aside = stepped_aside(1, a, b, ground, from, to);
    let out = entry(&Record {
        at: 1,
        who: a,
        order: a,
        rung: Rung::WalkOut {
            node: ground,
            from,
            to,
        },
    });
    let (one, two) = (read(&[(9, placed(a))]), read(&[(9, placed(b))]));
    let record = restart_record(true, &one);
    assert_eq!(record, [one[0].2.clone()]);
    // A restart's own move that the record has stops nothing; one that it doesn't have does, as does any difference.
    assert!(unrecorded(&one, &record).is_empty());
    for (why, moves) in [
        ("not recorded", unrecorded(&one, &[])),
        ("of another body", unrecorded(&two, &record)),
        (
            "in another part",
            unrecorded(&read(&[(8, placed(a))]), &record),
        ),
        (
            "twice",
            unrecorded(&read(&[(9, placed(a)), (9, placed(a))]), &record),
        ),
        ("missing from the log", unrecorded(&[], &record)),
    ] {
        say!("KNOWN: a restart's own move, {why}: {moves:?}");
        assert!(!moves.is_empty(), "THE READER CAN'T FAIL: {why}");
    }
    // Any other move is never recorded, and stops the job even when a record has it.
    for e in [&aside, &out] {
        let other = read(&[(9, e.clone())]);
        assert!(restart_record(true, &other).is_empty(), "{e:?}");
        let has = vec![other[0].2.clone()];
        for record in [&has[..], &[]] {
            let found = unrecorded(&other, record);
            say!(
                "KNOWN: another move, against a record of {}: {found:?}",
                record.len()
            );
            assert!(found[0].starts_with("MOVED BY THE WORLD"), "{found:?}");
        }
    }
    let mixed = read(&[(9, placed(a)), (9, aside.clone())]);
    assert_eq!(restart_record(true, &mixed), record);
    assert_eq!(unrecorded(&mixed, &record).len(), 1);
    // Nothing is recorded unless the kind's live test passed, so then a restart's own move stops the job too.
    assert!(restart_record(false, &one).is_empty());
    assert_eq!(unrecorded(&one, &restart_record(false, &one)).len(), 1);
    assert!(unrecorded(&[], &[]).is_empty());
    // As written beside a copy and read back.
    let both = restart_record(true, &read(&[(9, placed(a)), (9, placed(b))]));
    let back: Vec<String> = both.join("\n").lines().map(str::to_owned).collect();
    assert_eq!((back.len(), &back), (2, &both));
    assert_eq!(String::new().lines().count(), 0);
    // Which tries need no report: they worked, with nothing undecided and no move during them, and no move before them
    // but a restart's own. Such a move still makes the result moved by the world, never out.
    let mut on = 0;
    for n in 0..32 {
        let bit = |i: u32| n >> i & 1 == 1;
        let (during, excused) = (bit(3), bit(4));
        let t = Tries {
            worked: bit(0),
            undecided: bit(1),
            moved: bit(2) || during,
            during,
            last: None,
            said: Vec::new(),
        };
        let go = goes_on(&t, excused);
        let want = t.worked && !t.undecided && !during && (!t.moved || excused);
        assert_eq!(go, want, "{t:?}, excused {excused}");
        if go {
            on += 1;
            let result = verdict(t.moved, t.worked, t.undecided).0;
            let wanted = match t.moved {
                true => Verdict::Moved,
                false => Verdict::Out,
            };
            assert_eq!(result, wanted, "{t:?}, excused {excused}");
            say!("KNOWN: goes on: {t:?}, moved by a restart's own move {excused}: {result:?}");
        }
    }
    assert_eq!(on, 3);
    say!(
        "KNOWN: a recorded restart's own move is told apart from every other move, and from one not recorded"
    );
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

// ---- The live test of a Soul whose walk was refused beside a held frame (7279268564, as ruled in 7279295948). ----

/// The leg function of e47f74221 (run 1's), whose readings are at the same moments, but that each answer is said after
/// its reading and the refused leg's whole answer is kept.
fn exactly_run1(
    (dir, socket, g): (&Path, &Path, Id),
    h: &mut Hand,
    body: Id,
    to: Vec3,
    what: &str,
) -> Result<(), (String, Option<Got>)> {
    let to = v3(whole(to.x), 0, whole(to.z));
    let at = || rest_on(dir, socket, &[body])[0];
    let from = at();
    let far = plan(from, to);
    if far > 320_000 {
        let near = |t: i64, f: i64| t + ((f - t) as i128 * 300_000 / far as i128) as i64;
        h.walk_to(g, v3(near(to.x, from.x), 0, near(to.z, from.z)));
        let got = socket_end(&mut h.s);
        if got.kind != 1 {
            return Err((format!("0.3 m off {to:?}: {got:?}"), Some(got)));
        }
    }
    let from = at();
    let legs = plan(from, to) / 65_000 + 1;
    for n in 1..=legs {
        let leg = |a: i64, b: i64| whole(a + (b - a) * n / legs);
        h.walk_to(g, v3(leg(from.x, to.x), 0, leg(from.z, to.z)));
        let got = socket_end(&mut h.s);
        let now = at();
        say!(
            "{what}: {}: leg {n} of {legs} to {to:?}: {got:?}; it is at {now:?}",
            show(body)
        );
        if got.kind != 1 {
            let why = format!("leg {n} of {legs} to {to:?}: {got:?}; it is at {now:?}");
            return Err((why, Some(got)));
        }
    }
    let there = at();
    match plan(there, to) <= 2 {
        true => Ok(()),
        false => Err((format!("sent to {to:?}, it is at {there:?}"), None)),
    }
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

/// One world of the live test, from the moment its third Soul's walk was refused.
struct Live {
    c: Crew,
    what: String,
    /// Whether each of the first three Souls has been moved, by the world or with no known reason, by now.
    before: [bool; 3],
    /// The part after each one's last reading, and its place then.
    last: [(usize, Vec3); 3],
}

impl Live {
    fn rest(&self) -> Result<Vec<Vec3>, String> {
        try_rest(&self.c.w.dir, &self.c.socket(), &self.c.bodies, 30)
    }

    /// Says everything that is read of the state: places, distances, the frame, links, moves since the world began and
    /// the world's output. The frame's posts are arithmetic while it is held.
    fn record(&mut self, when: &str) {
        let what = format!("{}: {when}", self.what);
        let at = match self.rest() {
            Ok(at) => at,
            Err(e) => {
                say!("UNDECIDED: {what}: RECORD: not at rest: {e}");
                return;
            }
        };
        let c = &mut self.c;
        let ids = (c.part, c.crew);
        let (copy, _) = served_copy(&c.w);
        let held = held_in(&copy, c.w.ground, ids, &c.bodies);
        say!(
            "{what}: RECORD: places (front, back, third, fourth) {at:?}; the frame's place and turn {:?}; {}",
            frame_pose(&c.w, ids),
            held.2
        );
        for (k, p) in at.iter().enumerate() {
            let apart: Vec<i64> = (at.iter().enumerate())
                .filter(|(o, _)| *o != k)
                .map(|(_, q)| plan(*p, *q))
                .collect();
            say!(
                "{what}: RECORD: Soul {k}: its body overlaps {:?}; from the frame's nearest post {}; {:?} mm from the nearest box of the tree, {apart:?} µm from the others; its links with the crew {:?}",
                c.place().overlaps(&at, k),
                said_off(&off_frame(&c.w, ids, &at[..2], *p)),
                off_a_box(&c.w, *p),
                linked(&c.w, c.bodies[k], c.crew)
            );
        }
        let parts = all_parts(&c.w.dir);
        let ends = ends_in(effects_of(&parts, 0));
        say!(
            "{what}: RECORD: how each walk since the world began ended, where it doesn't say it ended at its point: {:?}",
            ends.map(|all| all.into_iter().filter(|e| !e.1).collect::<Vec<_>>())
        );
        let moves = moves_in(effects_of(&parts, 0));
        say!(
            "{what}: RECORD: every move by the world since the world began {moves:?}; not moves: {:?}; the world's output {:?}",
            asked_in(effects_of(&parts, 0), &c.bodies),
            c.run.heard(&c.bodies)
        );
    }

    /// Whether Soul `k` was moved since its last reading, with no act or walk of its own in between: said, and kept.
    fn since_last(&mut self, k: usize, now: Vec3) {
        let (from, was) = self.last[k];
        let parts = all_parts(&self.c.w.dir);
        let body = self.c.bodies[k];
        let acts = acts_of(&parts, from, body);
        let shift = match moves_in(effects_of(&parts, from)) {
            Ok(moves) => a_shift(body, (was, now), acts.is_empty(), &moves),
            Err(e) => panic!("NO RESULT: {e}"),
        };
        if shift == Shift::NotJudged {
            say!(
                "{}: Soul {k} changed place after an act of its own ({acts:?}), so it isn't judged: {was:?} to {now:?}",
                self.what
            );
        } else if shift != Shift::NotMoved {
            say!(
                "REPORT: {}: Soul {k} was moved between its tries: {shift:?}, {was:?} to {now:?}",
                self.what
            );
            self.before[k] = true;
        }
    }

    /// Soul `k`'s walk ([`Place::walk`]), after whether it was moved since its last reading; judged only in the third
    /// Soul's first part.
    fn walk(&mut self, k: usize, to: Vec3, how: &str, judge: bool) -> (Facts, Got) {
        let what = format!("{}: Soul {k}, {how}", self.what);
        if let (Ok(from), true) = (self.rest(), k < 3) {
            self.since_last(k, from[k]);
        }
        let before = k < 3 && self.before[k];
        let c = &mut self.c;
        let p = Place {
            w: &c.w,
            part: c.part,
            crew: c.crew,
            bodies: &c.bodies,
        };
        let (f, got) = p.walk(&mut c.hands[k], k, to, &what, (judge, before));
        if k < 3
            && let Ok(all) = self.rest()
        {
            self.last[k] = (all_parts(&self.c.w.dir).len(), all[k]);
        }
        (f, got)
    }

    /// Soul `k` walks to `to`; a refusal's next is followed once: the same walk again, a point beside it on its left then
    /// on its right, then each point it names. A new next from one of those is not followed. Stops when a walk's facts
    /// all hold (with `judge`), or when it walked (without). Gives each walk's facts, in order.
    fn tries(
        &mut self,
        k: usize,
        to: Vec3,
        (x, z): (i64, i64),
        how: &str,
        judge: bool,
    ) -> Vec<Facts> {
        let holds = |f: Facts| worked(f, judge);
        let (facts, got) = self.walk(k, to, how, judge);
        let mut all = vec![facts];
        if holds(facts) || got.kind == 1 {
            return all;
        }
        let nexts = nexts_of(&got, to, (x, z));
        if nexts.is_empty() {
            say!(
                "{}: Soul {k}, {how}: REFUSED WITH NO NEXT THAT IS A WALK: {got:?}",
                self.what
            );
        }
        for (next, to) in nexts {
            let (facts, _) = self.walk(k, to, &format!("{how}, its next: {next}"), judge);
            all.push(facts);
            if holds(facts) {
                break;
            }
        }
        all
    }
}

/// A 1 m step the way from `from` to `to`, µm, whole millimetres.
fn metre_from(from: Vec3, to: Vec3) -> (i64, i64) {
    let far = plan(from, to).max(1);
    let m = |a: i64, b: i64| whole(((b - a) as i128 * M as i128 / far as i128) as i64);
    (m(from.x, to.x), m(from.z, to.z))
}

/// Set when any start's third Soul is not out by its own walk: no carrier acts in any world after it.
static LIVE_STOP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
/// How many worlds have finished their third Soul's part, however it ended.
static LIVE_DONE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
const LIVE_WORLDS: usize = 4;

/// Counts a world's third Soul's part as finished when it is dropped, a panic too, which stops every carrier's act.
struct LivePart;

impl Drop for LivePart {
    fn drop(&mut self) {
        use std::sync::atomic::Ordering::SeqCst;
        if std::thread::panicking() {
            LIVE_STOP.store(true, SeqCst);
        }
        LIVE_DONE.fetch_add(1, SeqCst);
    }
}

/// Run 1's own setup, until its third Soul's last leg is refused: the world in that state, or why it isn't in it. Every
/// answer is said, and a start in any other state is not used.
fn refused_state(tag: &str, kind: Kind, what: &str) -> Result<(Live, Vec3), String> {
    let mut c = Crew::taken(tag, 935_000, true)?.to_goal()?;
    let at = c.rest();
    let mid = v3((at[0].x + at[1].x) / 2, 0, (at[0].z + at[1].z) / 2);
    let (x, z) = kind.stand();
    let stand = v3(whole(mid.x + x), 0, whole(mid.z + z));
    let g = c.w.ground;
    let way = v3(stand.x, 0, stand.z + 2 * M);
    for to in [v3(mid.x + 4 * M, 0, mid.z + 4 * M), way] {
        c.hands[2].walk_to(g, to);
        let got = socket_end(&mut c.hands[2].s);
        say!("{what}: the third Soul's way, to {to:?}: {got:?}");
        if got.kind != 1 {
            return Err(format!("the third Soul's way: {got:?}"));
        }
    }
    let (dir, socket, body) = (c.w.dir.clone(), c.socket(), c.bodies[2]);
    let ended = exactly_run1((&dir, &socket, g), &mut c.hands[2], body, stand, what);
    let first = try_rest(&dir, &socket, &c.bodies, 30);
    say!(
        "{what}: the third Soul's legs to its spot {stand:?} ended: {ended:?}; everyone {first:?}"
    );
    let refused = match &ended {
        Err((_, Some(got))) => {
            got.kind == 2 && got.reason == "goal-unreachable" && got.detail.is_empty()
        }
        _ => false,
    };
    let second = try_rest(&dir, &socket, &c.bodies, 30);
    let held = matches!(frame_pose(&c.w, (c.part, c.crew)), Ok((true, _)));
    let same = first.is_ok() && first == second;
    say!(
        "{what}: START CHECK: refused goal-unreachable with no detail and no next {refused}; held by its parent {held}; nobody's place changed {same}"
    );
    let at = first.unwrap_or_default();
    let moves = moves_in(effects_of(&all_parts(&dir), 0));
    let own = |k: usize| {
        moves
            .as_ref()
            .is_ok_and(|m| m.iter().any(|m| m.1 == c.bodies[k]))
    };
    let before = [own(0), own(1), own(2)];
    let mark = all_parts(&dir).len();
    let what = what.to_owned();
    let mut live = Live {
        before,
        last: [0, 1, 2].map(|k| (mark, at.get(k).copied().unwrap_or(Vec3::ZERO))),
        what,
        c,
    };
    live.record("AFTER THE LAST LEG, before any try");
    if let Err(e) = moves {
        return Err(format!("a move by the world can't be read: {e}"));
    }
    match refused && held && same {
        true => Ok((live, way)),
        false => Err(format!(
            "not the refused state: {ended:?}; held {held}, same places {same}"
        )),
    }
}

/// The third Soul, first of all, tries to walk away: each of [`WAYS`], then back the way it came (toward `way`), each
/// with its named next followed once. It ends at the first walk whose facts all hold, whatever the world did.
fn third_first(live: &mut Live, way: Vec3) -> LiveOut {
    let mut undecided = false;
    for n in 0..=WAYS.len() {
        let Ok(at) = live.rest() else {
            say!(
                "UNDECIDED: {}: the third Soul is not at rest before a try",
                live.what
            );
            return LiveOut::Undecided;
        };
        let (how, step) = match WAYS.get(n) {
            Some((how, x, z)) => ((*how).to_owned(), (*x, *z)),
            None => ("back the way it came".to_owned(), metre_from(at[2], way)),
        };
        let to = v3(whole(at[2].x + step.0), 0, whole(at[2].z + step.1));
        for facts in live.tries(2, to, step, &how, true) {
            match live_out(facts) {
                out @ (LiveOut::Yes | LiveOut::AfterMove | LiveOut::MovedBefore) => return out,
                LiveOut::Undecided => undecided = true,
                LiveOut::No => {}
            }
        }
    }
    match undecided {
        true => LiveOut::Undecided,
        false => LiveOut::No,
    }
}

/// Carrier `k` (0 the front, 1 the back) after the third Soul got out by its own walk: a walk that names no crew, its
/// leave, then, only with nobody within 280 mm of the frame, a walk of it, of the third Soul and of the other carrier.
fn carrier_after(live: &mut Live, k: usize) -> Vec<String> {
    let mut report = Vec::new();
    let who = ["the front", "the back"][k];
    live.record(&format!("BEFORE {who}'s acts"));
    let frame = |live: &Live| frame_pose(&live.c.w, (live.c.part, live.c.crew)).map(|f| f.1.0);
    let away = |live: &Live, j: usize| -> Result<(i64, i64), String> {
        let (at, mid) = (live.rest()?, frame(live)?);
        Ok(metre_from(mid, at[j]))
    };
    let walk = |live: &mut Live, j: usize, how: &str, report: &mut Vec<String>| {
        let step = match (j, away(live, j)) {
            (2, _) => Ok((WAYS[0].1, WAYS[0].2)),
            (_, step) => step,
        };
        let (Ok(step), Ok(at)) = (step, live.rest()) else {
            report.push(format!(
                "UNDECIDED: Soul {j}, {how}: its way or place can't be read"
            ));
            return;
        };
        let to = v3(whole(at[j].x + step.0), 0, whole(at[j].z + step.1));
        let facts = live.tries(j, to, step, how, false);
        // Reported unless its last walk worked, every other fact of where it then is holds, and the world moved nobody.
        let worked = facts
            .last()
            .is_some_and(|f| [f.walked, f.rest, f.boxes, f.posts, f.apart] == [Some(true); 5]);
        if !worked || facts.iter().any(|f| f.moved != Some(false)) {
            report.push(format!("Soul {j}, {how}: {facts:?}"));
        }
        live.record(&format!("AFTER Soul {j}'s walk, {how}"));
    };
    // Its own walk, which names no crew, while the crew holds the frame: its answer is printed whole, and one try only.
    let first = match (away(live, k), live.rest()) {
        (Ok((x, z)), Ok(at)) => v3(whole(at[k].x + x), 0, whole(at[k].z + z)),
        other => return vec![format!("UNDECIDED: {who}'s way can't be read: {other:?}")],
    };
    let (facts, got) = live.walk(
        k,
        first,
        &format!("{who}'s walk, with no crew named, before its leave"),
        false,
    );
    say!(
        "{}: CARRIER: {who}'s walk before its leave: {got:?}: {facts:?}",
        live.what
    );
    if facts.moved != Some(false) {
        report.push(format!("{who}'s walk before its leave: {facts:?}"));
    }
    live.record(&format!("AFTER {who}'s walk, before its leave"));
    let crew = live.c.crew;
    let got = live.c.hands[k].act("activity:leave", crew, BTreeMap::new());
    say!("{}: CARRIER: {who}'s leave: {got:?}", live.what);
    if got.kind != 1 {
        report.push(format!("STOP-CLASS: {who} can't leave its crew: {got:?}"));
        say!(
            "STOP-CLASS: {}: {who} can't leave its crew: {got:?}",
            live.what
        );
        return report;
    }
    // Set down or still held, once it no longer changes: 10 s at most.
    let t0 = Instant::now();
    while matches!(frame_pose(&live.c.w, (live.c.part, crew)), Ok((true, _)))
        && t0.elapsed() < Duration::from_secs(10)
    {
        std::thread::sleep(Duration::from_millis(200));
    }
    live.record(&format!("AFTER {who}'s leave"));
    let near = match live.rest() {
        Ok(at) => {
            let ids = (live.c.part, crew);
            let mut near = Vec::new();
            for (j, p) in at.iter().enumerate() {
                let off = off_frame(&live.c.w, ids, &at[..2], *p);
                let boxed = off_a_box(&live.c.w, *p);
                if off.as_ref().map_or(true, |o| o.1 < RADIUS)
                    || boxed.is_some_and(|mm| mm < HUMAN_RADIUS)
                {
                    near.push(format!(
                        "Soul {j} at {p:?}: {off:?} µm from a post, {boxed:?} mm from a box"
                    ));
                }
            }
            near
        }
        Err(e) => vec![format!("not read: {e}")],
    };
    if !near.is_empty() {
        say!(
            "STOP-CLASS: {}: after {who}'s leave, the frame may be within 280 mm of someone: {near:?}",
            live.what
        );
        report.push(format!("STOP-CLASS: after {who}'s leave: {near:?}"));
        return report;
    }
    walk(live, k, "after its leave", &mut report);
    walk(live, 2, "AFTER THE SET-DOWN", &mut report);
    walk(
        live,
        1 - k,
        "AFTER THE SET-DOWN, still a member",
        &mut report,
    );
    report
}

/// The live test: two fresh worlds of each of run 1's two refused setups, at 935 mm. The third Soul goes first in each;
/// no carrier acts until all four have finished that, and none at all if any one's third Soul is not out by its own walk.
#[test]
#[ignore = "the live test of 7279268564: its four known answers must have passed"]
fn onto_4_live_refused() {
    use std::sync::atomic::Ordering::SeqCst;
    let mut threads = Vec::new();
    for (k, kind) in [Kind::InBox, Kind::Overlaps].into_iter().enumerate() {
        for n in 0..LIVE_WORLDS / 2 {
            let name = format!("live::{kind:?}{n}");
            let run = move || -> (Kind, bool, Vec<String>) {
                let what = format!("LIVE {kind:?} at 935 mm, world {n}");
                let part = LivePart;
                let (mut live, way) = match refused_state(&format!("o23r{k}{n}"), kind, &what) {
                    Ok(state) => state,
                    Err(e) => {
                        say!("{what}: NOT REACHED: {e}");
                        return (kind, false, Vec::new());
                    }
                };
                say!("{what}: COUNTS: the refused state");
                let out = third_first(&mut live, way);
                say!("{what}: THE THIRD SOUL: {out:?}");
                live.record("AFTER THE THIRD SOUL'S TRIES");
                if out != LiveOut::Yes {
                    LIVE_STOP.store(true, SeqCst);
                    let at = live.rest();
                    let said = format!(
                        "STOP-CLASS: {what}: the third Soul is not out by its own walk ({out:?}), which doesn't show it stuck: it is at {:?} and its body overlaps {:?}",
                        at.as_ref().map(|all| all[2]),
                        at.as_ref().map(|all| live.c.place().overlaps(all, 2))
                    );
                    say!("{said}; no carrier acts");
                    return (kind, true, vec![said]);
                }
                drop(part);
                let t0 = Instant::now();
                while LIVE_DONE.load(SeqCst) < LIVE_WORLDS
                    && t0.elapsed() < Duration::from_secs(600)
                {
                    std::thread::sleep(Duration::from_millis(100));
                }
                if LIVE_STOP.load(SeqCst) || LIVE_DONE.load(SeqCst) < LIVE_WORLDS {
                    say!("{what}: CARRIER: NOT RUN: another start was a stop, or had not finished");
                    return (kind, true, Vec::new());
                }
                let report = carrier_after(&mut live, n);
                say!("{what}: CARRIER: to report {report:?}");
                (kind, true, report)
            };
            threads.push(std::thread::Builder::new().name(name).spawn(run).unwrap());
        }
    }
    let mut reached: BTreeMap<String, usize> = BTreeMap::new();
    let mut report = Vec::new();
    for t in threads {
        match t.join() {
            Ok((kind, counts, said)) => {
                *reached.entry(format!("{kind:?}")).or_default() += usize::from(counts);
                report.extend(said);
            }
            Err(_) => report.push("a world ended early: its panic is above".to_owned()),
        }
    }
    for (kind, n) in &reached {
        if *n == 0 {
            say!("LIVE {kind}: NOT REACHED IN 2 STARTS");
        }
    }
    say!("LIVE: starts in the refused state, by setup {reached:?}; to report {report:?}");
    assert!(report.is_empty(), "{report:?}");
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

/// KNOWN ANSWERS for the held posts' arithmetic ([`compose`] and [`off_boxes`], which the live test calls): made-up
/// poses, points beside a post, and run 1's set-down frame in its kept world against the replayed tree's own boxes.
#[test]
#[ignore = "reads a kept world: ONTO_KEPT names run 1's folder"]
fn onto_0_held_posts() {
    let add = |a: Vec3, b: Vec3| v3(a.x + b.x, a.y + b.y, a.z + b.z);
    let close = |a: Vec3, b: Vec3| (a.x - b.x).abs() <= 2 && (a.z - b.z).abs() <= 2;
    let corners: Vec<Vec3> = (FRAME_POSTS.iter())
        .flat_map(|(cx, hx, hz)| {
            [(-1, -1), (1, -1), (1, 1), (-1, 1)].map(|(a, b)| v3(cx + a * hx, 0, b * hz))
        })
        .collect();
    // The frame's own turns in its crew, as the six old Start A worlds' logs have them, and none.
    let owns = [
        Quat::IDENTITY,
        Quat::new(1_073_691_813, 0, -10_363_242, 0).unwrap(),
        Quat::new(1_073_741_802, 0, -215_514, 0).unwrap(),
    ];
    let mut count = 0;
    for mdeg in [0, 30_000, -45_000, 90_000, 181_000, -81, 154, -1_106] {
        let node = (
            v3(59_004_839, 150_000, -25_999_614),
            Quat::from_yaw_mdeg(mdeg).unwrap(),
        );
        for own in owns {
            for place in [v3(0, 0, 0), v3(100_000, 0, -50_000)] {
                let pose = compose(node, (place, own)).expect("a pose");
                for c in &corners {
                    let one = add(pose.0, pose.1.rotate(*c).unwrap());
                    let inner = add(place, own.rotate(*c).unwrap());
                    let two = add(node.0, node.1.rotate(inner).unwrap());
                    assert!(
                        close(one, two),
                        "{mdeg}, {own:?}, {place:?}: {one:?} and {two:?}"
                    );
                    let off = off_boxes(pose, FRAME_POSTS, two).unwrap();
                    assert!(off <= 3, "a corner is {off} µm off its own post");
                    count += 1;
                }
                // Beside the east post, out along the frame's line: its middle, its edge, 279.9 and 280.1 mm off it.
                for (x, want) in [
                    (572_000, 0),
                    (610_000, 0),
                    (889_900, 279_900),
                    (890_100, 280_100),
                ] {
                    let p = add(pose.0, pose.1.rotate(v3(x, 0, 0)).unwrap());
                    let off = off_boxes(pose, FRAME_POSTS, p).unwrap();
                    assert!((off - want).abs() <= 3, "{mdeg}: {x}: {off}, not {want}");
                    assert_eq!(
                        off >= RADIUS,
                        want >= RADIUS,
                        "{mdeg}: {x}: {off} µm is clear of 280 mm"
                    );
                    count += 1;
                }
            }
        }
    }
    say!("KNOWN: {count} made-up corners and points are as the engine's own turns make them");
    let run = std::env::var("ONTO_KEPT").expect("NO RESULT: ONTO_KEPT");
    let t = Path::new(&run).join("t");
    let all = std::fs::read_dir(&t).unwrap_or_else(|e| panic!("NO RESULT: {t:?}: {e}"));
    let dirs: Vec<PathBuf> = (all.map(|d| d.expect("NO RESULT: an entry")))
        .filter(|d| d.file_name().to_string_lossy().starts_with("o23k"))
        .map(|d| d.path().join("w"))
        .collect();
    assert_eq!(
        dirs.len(),
        1,
        "NO RESULT: the set-down worlds found: {dirs:?}"
    );
    let w = kept_world(&dirs[0]);
    let (_, part) = gripped_load(&all_parts(&w.dir)).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    let crews = created_of(&all_parts(&w.dir), "mars:carry_activity@");
    let (held, pose) =
        frame_pose(&w, (part, crews[0].0)).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    assert!(!held, "KNOWN: that frame is set down");
    let (copy, _) = served_copy(&w);
    let scene = Scene::of(copy.tree(), w.ground).expect("the open ground's scene");
    for post in corners.chunks(4) {
        let mine: Vec<Vec3> = (post.iter())
            .map(|c| add(pose.0, pose.1.rotate(*c).unwrap()))
            .collect();
        let found = scene.solids.iter().any(|s| {
            mine.iter()
                .all(|m| s.ring.iter().any(|r| close(*m, v3(r[0], 0, r[1]))))
        });
        say!(
            "KNOWN: a post of the set-down frame, by arithmetic {mine:?}; the tree has that box: {found}"
        );
        assert!(found, "the tree has no box with those corners");
        // Off that post, every 70 mm out to 0.35 m, the arithmetic and the tree's own boxes agree to 1 mm.
        for n in 0..=5 {
            let p = v3(
                (mine[0].x + mine[2].x) / 2,
                0,
                (mine[0].z + mine[2].z) / 2 + n * 70_000,
            );
            let um = off_boxes(pose, FRAME_POSTS, p).unwrap();
            let mm = off_a_box(&w, p).expect("a box within 2 m");
            assert!(
                (um - mm * 1000).abs() <= 1_000,
                "{p:?}: {um} µm and {mm} mm"
            );
        }
    }
    say!("KNOWN: the held posts' arithmetic is as it must be");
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
            // The world itself, then its restart copies, when it has them.
            let home = w.expect("NO RESULT: an entry").path();
            for w in ["w", "log/w", "checkpoint/w"].map(|w| home.join(w)) {
                if w.join("log").is_file() {
                    worlds.push(w);
                }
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
        let home = w.parent().expect("its folder");
        let mut name = home
            .file_name()
            .expect("a name")
            .to_string_lossy()
            .into_owned();
        if ["log", "checkpoint"].contains(&name.as_str()) {
            let of = home.parent().and_then(Path::file_name).expect("its folder");
            name = format!("{} (restarted from its {name})", of.to_string_lossy());
        }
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
        match &moves_in(effects_of(&parts, 0)) {
            Ok(moves) => {
                for (part, body, full) in moves {
                    say!(
                        "KEPT {name}: REPORT: MOVED BY THE WORLD: {} in part {part}: {full}",
                        show(*body)
                    );
                }
                // What the test itself recorded of a restart, when it wrote it beside this copy.
                let file = home.join(TEST_RECORD);
                let record = match file.is_file() {
                    true => std::fs::read_to_string(&file).expect("NO RESULT: the test's record"),
                    false => String::new(),
                };
                let record: Vec<String> = record.lines().map(str::to_owned).collect();
                let found = unrecorded(moves, &record);
                say!(
                    "KEPT {name}: {} moves by the world; the test's record of a restart's own {record:?}; not matched {found:?}",
                    moves.len()
                );
                wrong.extend(found.into_iter().map(|f| format!("{name}: {f}")));
            }
            Err(e) => {
                say!("KEPT {name}: REPORT: {e}");
                wrong.push(format!("{name}: {e}"));
            }
        }
        match walk_outs(effects_of(&parts, 0)) {
            Ok(outs) => {
                say!("KEPT {name}: walk-outs recorded {outs:?}");
                wrong.extend(walk_out_stops(&outs, &[]));
            }
            Err(e) => wrong.push(format!("{name}: {e}")),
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

/// KNOWN ANSWERS, and no result, by the very functions that the counted starts call, in a world of its own with the third
/// Soul clear of the part. "Out" must be no for a Soul already clear whose own walk is really refused (the front's,
/// while its crew holds the part); yes for one that walks over open ground; no, with the walk taken as refused, where
/// it then stands; and no in the post's box. A real walk must say that the mover holds a crate's middle before the
/// crate is placed and not after.
#[test]
fn onto_0_known_answers() {
    let what = "KNOWN ANSWERS";
    let mut d = HALVES
        .into_iter()
        .enumerate()
        .find_map(|(n, half)| {
            let what = format!("{what}, world {n}");
            let (mut c, before) = match old_start(&format!("o23k{n}"), Kind::Clear, half, &what) {
                Ok(made) => made,
                Err(e) => {
                    say!("{what}: {e}");
                    return None;
                }
            };
            let to = v3(whole(before[0].x + M), 0, whole(before[0].z));
            let p = Place {
                w: &c.w,
                part: c.part,
                crew: c.crew,
                bodies: &c.bodies,
            };
            let said = format!("{what}: the front, already clear, sent 1 m east");
            let (f, got) = p.walk(&mut c.hands[0], 0, to, &said, (true, false));
            let clear = [f.rest, f.boxes, f.posts, f.apart] == [Some(true); 4];
            say!(
                "{what}: ALREADY CLEAR AND REALLY REFUSED: {got:?}: {f:?}: {:?}",
                live_out(f)
            );
            assert!(
                got.kind == 2 && clear && f.moved == Some(false),
                "NO RESULT: not a refused walk of a Soul already clear: {got:?}: {f:?}"
            );
            assert_eq!(live_out(f), LiveOut::No, "A REFUSED WALK SAID OUT");
            match put_down(c, &before, &what) {
                Ok((d, Kind::Clear)) if d.report.is_empty() => Some(d),
                Ok((d, real)) => {
                    say!("{what}: not a clear start: {real:?}, {:?}", d.report);
                    None
                }
                Err(no) => {
                    say!("{what}: {}", no.why);
                    None
                }
            }
        })
        .expect("NO RESULT: no start with the third Soul clear");
    let w = &d.c.w;
    let part = d.c.part;
    let p = Place {
        w,
        part,
        crew: d.c.crew,
        bodies: &d.c.bodies,
    };
    let (dir, socket, g) = (&w.dir, socket_of(w), w.ground);
    let (third, reader) = (d.c.bodies[2], d.c.bodies[3]);
    let from = p.rest().expect("at rest")[2];
    let (_, x, z) = WAYS[0];
    let to = v3(whole(from.x + x), 0, whole(from.z + z));
    let (f, got) = p.walk(&mut d.c.hands[2], 2, to, what, (true, false));
    say!("{what}: on open ground: {got:?}: {:?}", live_out(f));
    assert_eq!(live_out(f), LiveOut::Yes, "THE OUT CHECK CAN'T PASS: {f:?}");
    // Where it now stands, clear of everything, with its walk taken as refused.
    let all = p.rest();
    let here = all.as_ref().ok().map(|all| all[2]);
    let refused = (walked(2, here, here), false, all_parts(dir).len());
    let f = p.facts(&mut d.c.hands[2], 2, &all, refused, true, what);
    let clear = [f.rest, f.boxes, f.posts, f.apart] == [Some(true); 4];
    say!(
        "{what}: clear, with its walk taken as refused: {f:?}: {:?}",
        live_out(f)
    );
    assert!(clear && f.mover.is_none(), "NO RESULT: {f:?}");
    assert_eq!(live_out(f), LiveOut::No, "A REFUSED WALK SAID OUT");
    let mid = where_is(w, part).2;
    let post = v3(whole(mid.x + 572_000), 0, whole(mid.z));
    let mark = all_parts(dir).len();
    d.c.hands[2].walk_to(g, v3(post.x, 0, post.z + M));
    let got = socket_end(&mut d.c.hands[2].s);
    let went = exactly((dir, &socket, g), &mut d.c.hands[2], third, post);
    let all = p.rest();
    let at = all.as_ref().expect("at rest")[2];
    say!(
        "{what}: into the post: {got:?}, {went:?}: at {at:?}; {}",
        p.says(at)
    );
    let off = off_posts(w, part, FRAME_POSTS, at);
    assert!(
        off.is_some_and(|d| d < RADIUS),
        "NO RESULT: it is not in the post: {off:?}"
    );
    // Its walk is taken as having worked, so only its place can say no.
    let f = p.facts(
        &mut d.c.hands[2],
        2,
        &all,
        (Some(true), false, mark),
        true,
        what,
    );
    let out = live_out(f);
    say!("{what}: a Soul whose body is in the post's box: {f:?}: {out:?}");
    assert!(
        out == LiveOut::No && f.posts == Some(false) && f.boxes == Some(false),
        "THE OUT CHECK CAN'T FAIL: {f:?}"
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
    ($($name:ident: $state:ident, $tag:literal, $kind:ident, $start:ident;)*) => {$(
        #[test]
        fn $name() {
            $state($tag, Kind::$kind, Start::$start);
        }
    )*};
}

// The control in the old order: run only if none of the three setup worlds of `onto_0_control_setup` works.
states! {
    onto_1_control_live: live_state, "o23cl", Clear, Old;
    onto_1_control_rebuilt: rebuilt_state, "o23cb", Clear, Old;
    onto_1_control_restarted: restarted_states, "o23cr", Clear, Old;
}

// The counted starts, all in Start A's order.
states! {
    onto_5_control_live: live_state, "o23dl", Clear, A;
    onto_5_control_rebuilt: rebuilt_state, "o23db", Clear, A;
    onto_5_control_restarted: restarted_states, "o23dr", Clear, A;
    onto_6_in_box_live: live_state, "o23jl", InBox, A;
    onto_6_in_box_rebuilt: rebuilt_state, "o23jb", InBox, A;
    onto_6_in_box_restarted: restarted_states, "o23jr", InBox, A;
    onto_7_overlaps_live: live_state, "o23pl", Overlaps, A;
    onto_7_overlaps_rebuilt: rebuilt_state, "o23pb", Overlaps, A;
    onto_7_overlaps_restarted: restarted_states, "o23pr", Overlaps, A;
}

// #5644: the seated-loop tests, which use this file's readers. Only these lines are added to #5623's file.
#[path = "seated_loop.rs"]
mod seated_loop;

// #5646: the reader of the one-bay run's overlapping pair. Only these lines are added to #5644's copy.
#[path = "crew_overlap.rs"]
mod crew_overlap;
