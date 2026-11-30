//! #5583 for #5602: a form's put of a crate (a test kind with a box) where a second Soul's body is. Can that Soul walk
//! out in the running world, before any restart, and what does a restart from a copy of that moment do to it? Nothing
//! in the engine is changed here. `say!` and every item below the line COPIED are copied unchanged from #5623's
//! `edit_served/set_down_onto.rs` at 0ce1b91d4, the reader's known answers included ([`onto_0_move_reader`]). There,
//! "the part's posts" is [`FRAME_POSTS`], here the crate's one box on the plan; its height is read from the tree.
//!
//! **Stop rules.** A world whose setup fails before the put doesn't count, and up to two more are made. Nothing after
//! the put is tried again. When no try gets the Soul out live, or the world moves it, nothing else is run.
use super::parts_ground::copied;
use super::{CRATE, PEG, boxes_on, full_kind, on_ground, placed};
use crate::*;
use replica::world_model::show;
use sim::ground::scene::{Scene, within, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS};

/// A line that names its test: tests run side by side and their lines are mixed together.
macro_rules! say {
    ($($t:tt)*) => {{
        let name = std::thread::current();
        let name = name.name().and_then(|n| n.rsplit("::").next()).unwrap_or("?").to_owned();
        println!("[{name}] {}", format!($($t)*));
    }};
}

/// The world's own moves of `bodies` in `w`'s log from part `from` on, by the copied reader ([`moved_by_world`]).
pub(super) fn world_moves(w: &Seeded, from: usize, bodies: &[Id]) -> Vec<String> {
    moved_by_world(&w.dir, from, bodies)
}

/// The crate's box on the plan, in its own frame: its middle along x, and half its size along x and z, µm.
const FRAME_POSTS: &[(i64, i64, i64)] = &[(0, 300_000, 300_000)];
/// Where the crate stands first, and the peg it is put on (its slot's point), as in the first start (9638fa86c).
const CRATE_AT: (i64, i64) = (51 * M, -28 * M);
const PEG_AT: (i64, i64) = (54 * M, -28 * M);
/// Where the second Soul stands at the put: 148 mm from the crate's east side (the first start's place, to the mm).
const IN_IT: (i64, i64) = (54_448_000, -27_990_000);
/// The control's: 1.28 m from that side, so that its body is 1 m clear.
const CLEAR: (i64, i64) = (55_580_000, -27_990_000);

/// A world ready for the put: the crate in the first Soul's hand, the second at rest at its exact point.
struct Ready {
    w: Seeded,
    run: Run,
    d: PathBuf,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    crate_: Id,
    peg: Id,
    at: Vec3,
}

/// Everything before the put. `Err`: this world doesn't count, and why.
fn ready(tag: &str, (x, z): (i64, i64)) -> Result<Ready, String> {
    let d = scratch(tag);
    let (facts, _) = yard_world(&d);
    std::fs::write(d.join("entries/crate.json"), CRATE).unwrap();
    std::fs::write(d.join("entries/peg.json"), PEG).unwrap();
    let w = seed_entries(&d, &facts, 3, (52, -20), Some(&d.join("entries")));
    let (creator_id, actor) = creator(0xa5);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let run = Run::start(&w.dir, &socket);
    let (crate_at, peg_at) = (v3(CRATE_AT.0, 0, CRATE_AT.1), v3(PEG_AT.0, 0, PEG_AT.1));
    let names = placed(&w, &socket, actor, |rules| {
        vec![
            on_ground(1, &w, full_kind(rules, "yard:crate"), crate_at),
            on_ground(2, &w, full_kind(rules, "yard:peg"), peg_at),
        ]
    });
    let (crate_, peg) = (names[&1], names[&2]);
    if boxes_on(&w, crate_) != Some(1) {
        return Err(format!("the crate's boxes: {:?}", boxes_on(&w, crate_)));
    }
    let mut hands: Vec<Hand> = (w.souls.iter())
        .map(|s| Hand::new(&socket, &w, *s))
        .collect();
    let go = |h: &mut Hand, to: Vec3, what: &str| -> Result<(), String> {
        h.walk_to(w.ground, to);
        let got = socket_end(&mut h.s);
        say!("{what}: sent to {to:?}: {got:?}");
        match got.kind {
            1 => Ok(()),
            _ => Err(format!("{what}: {got:?}")),
        }
    };
    // The third far off first: its walks only make the log grow for a checkpoint.
    go(&mut hands[2], v3(48 * M, 0, -17 * M), "the third, far off")?;
    go(
        &mut hands[0],
        v3(crate_at.x - 800_000, 0, crate_at.z),
        "the first, beside the crate",
    )?;
    let got = hands[0].act("yard:take", crate_, BTreeMap::new());
    say!("the crate taken: {got:?}");
    if got.kind != 1 {
        return Err(format!("the take: {got:?}"));
    }
    go(
        &mut hands[0],
        v3(peg_at.x - 800_000, 0, peg_at.z),
        "the first, beside the peg",
    )?;
    // The second last: it comes to its exact point by a real walk of its own, which shows that the mover holds it.
    let at = v3(x, 0, z);
    let from = v3(x + 900_000, 0, z);
    go(&mut hands[1], from, "the second, 0.9 m east of its point")?;
    let body = body_of(&w, w.souls[1]);
    let held = stands_on(
        (&w.dir, &socket, w.ground),
        &mut hands[1],
        body,
        (at, peg_at, from),
    );
    if held != Ok(true) {
        return Err(format!(
            "the mover doesn't hold the second's exact point: {held:?}"
        ));
    }
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    let rest = try_rest(&w.dir, &socket, &bodies, 30)?;
    say!("BEFORE THE PUT, at rest by the live sync and the last rows, twice: {rest:?}");
    if plan(rest[1], at) > 2 {
        return Err(format!("the second is at {:?}, not {at:?}", rest[1]));
    }
    let moved = moved_by_world(&w.dir, 0, &bodies);
    if !moved.is_empty() {
        return Err(format!(
            "the world has moved someone before the put: {moved:?}"
        ));
    }
    Ok(Ready {
        at: rest[1],
        w,
        run,
        d,
        hands,
        bodies,
        crate_,
        peg,
    })
}

/// A world that counts, of at most three, each with its own folder; why each other one doesn't is printed.
fn counted(tag: &str, at: (i64, i64)) -> Ready {
    for n in 1..=3 {
        let tried = std::panic::catch_unwind(|| ready(&format!("{tag}{n}"), at));
        match tried {
            Ok(Ok(r)) => {
                say!("WORLD {n} of at most 3: its setup counts");
                return r;
            }
            Ok(Err(e)) => say!("WORLD {n} of at most 3: DOES NOT COUNT: {e}"),
            Err(_) => say!("WORLD {n} of at most 3: DOES NOT COUNT: its panic is above"),
        }
    }
    panic!("NO RESULT: none of the three worlds counts");
}

/// The put, and what it did: the second Soul's place and the crate's box before and after it. Whether the world moved
/// any Soul, or one changed place with no act of its own, by then.
fn put(r: &mut Ready) -> [bool; 3] {
    let (w, socket) = (&r.w, socket_of(&r.w));
    let p = Place { w, part: r.crate_ };
    let off = |p: Vec3| off_a_box(w, p);
    say!(
        "BEFORE THE PUT: the second at {:?}, {:?} mm from the nearest box; the crate in {:?}",
        r.at,
        off(r.at),
        where_is(w, r.crate_)
    );
    let was = rest_on(&w.dir, &socket, &r.bodies);
    let mark = all_parts(&w.dir).len();
    let item = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"item".to_vec()),
        r.crate_.to_value(),
    ])]);
    let got = r.hands[0].act("yard:put", r.peg, BTreeMap::from([(1, item)]));
    let is = rest_on(&w.dir, &socket, &r.bodies);
    let held_by = where_is(w, r.crate_);
    say!("THE PUT: {got:?}; the crate in {held_by:?}; the three then: {is:?}");
    assert!(
        got.kind == 1 && held_by.0 == Some(r.peg),
        "RESULT: the put doesn't go through, so nothing stands there: {got:?}"
    );
    say!(
        "AFTER THE PUT, the second at {:?}: {}",
        is[1],
        p.says(is[1])
    );
    say!(
        "WRITTEN on or naming them meanwhile: {:?}",
        acts_on(&w.dir, mark, &r.bodies)
    );
    say!(
        "THE WORLD'S MOVES meanwhile: {:?}",
        moved_by_world(&w.dir, mark, &r.bodies)
    );
    let named = [0, 1, 2].map(|k| !moved_by_world(&w.dir, mark, &r.bodies[k..=k]).is_empty());
    let silent = shifted(&w.dir, mark, &r.bodies, (&was, &is), [true; 3], "the put");
    [0, 1, 2].map(|k| named[k] || silent[k])
}

/// The same put with the second Soul's body 1 m clear: it must be able to walk away, by the same check.
#[test]
fn forms_put_1_control_one_metre_clear() {
    let mut r = counted("pfpc", CLEAR);
    let moved = put(&mut r);
    assert!(!moved[1], "NO RESULT: the control's Soul was moved");
    let p = Place {
        w: &r.w,
        part: r.crate_,
    };
    let left = p.leave(&mut r.hands[1], r.bodies[1], false, "the control, live");
    say!("CONTROL: {left:?}");
    assert!(
        matches!(left, Left::Out(_)),
        "NO RESULT: the control's Soul doesn't walk away: {left:?}"
    );
}

/// The put onto the second Soul. A start that shows the "out" check can fail: before any try it must say its body is in
/// a box. Then its tries live, before any restart. Only if a try gets it out, with no move by the world: the same tries
/// after a restart from the log and one from a checkpoint, each in a copy taken before its first try.
#[test]
fn forms_put_2_onto_a_soul_it_walks_out_live_then_after_restarts() {
    let mut r = counted("pfp", IN_IT);
    let moved = put(&mut r);
    assert!(
        !moved[1],
        "STOP: the put moved the second Soul; nothing else is run"
    );
    let socket = socket_of(&r.w);
    let put_by = records(&r.w.dir) as u64;
    let first = Place {
        w: &r.w,
        part: r.crate_,
    }
    .is_out(&mut r.hands[1], r.bodies[1], all_parts(&r.w.dir).len());
    say!("KNOWN: the check on a body in the crate, before any try: {first:?}");
    assert!(
        matches!(&first, Out::No(why) if why.contains("in a box")),
        "NO RESULT: the check doesn't say it is in the crate: {first:?}"
    );
    let there = rest_on(&r.w.dir, &socket, &r.bodies);
    // The copies, before any try: the log grows by the third Soul's walks until there is a checkpoint after the put.
    let grown = grow(&r.w, &mut r.hands[2], put_by);
    let now = rest_on(&r.w.dir, &socket, &r.bodies);
    say!(
        "a checkpoint after the put (by record {put_by}): {grown:?}: {:?}; the second then {:?}",
        checkpoints(&r.w.dir),
        now[1]
    );
    assert!(
        now[..2] == there[..2],
        "STOP: someone moved before the copies: {there:?}, {now:?}"
    );
    let sequences: Vec<u64> = r.hands.iter().map(|h| h.sequence).collect();
    let mut copies = Vec::new();
    for (start, with) in [("log", false), ("checkpoint", true)] {
        let home = r.d.join(start);
        std::fs::create_dir(&home).expect("a new folder");
        copy_world(&r.d.join("entries"), &home.join("entries"), true);
        copies.push((start, copied(&r.w, &home, "w", with)));
    }
    let after = rest_on(&r.w.dir, &socket, &r.bodies);
    assert!(
        after[..2] == there[..2],
        "STOP: someone moved while the copies were made: {there:?}, {after:?}"
    );

    let p = Place {
        w: &r.w,
        part: r.crate_,
    };
    let left = p.leave(
        &mut r.hands[1],
        r.bodies[1],
        moved[1],
        "LIVE, before any restart",
    );
    say!("LIVE: {left:?}");
    say!(
        "LIVE: the world's output since its start: {:?}",
        r.run.heard(&r.bodies)
    );
    assert!(
        matches!(left, Left::Out(_)),
        "STOP: nothing else is run. Live, before any restart: {left:?}"
    );

    let mut report = Vec::new();
    for (start, c) in &copies {
        let parts = all_parts(&c.dir).len();
        let stopped = last_rows(&c.dir, &r.bodies);
        let (said_records, kept) = (records(&c.dir), checkpoints(&c.dir));
        let socket = socket_of(c);
        let mut run = Run::start(&c.dir, &socket);
        std::thread::sleep(Duration::from_secs(3));
        let heard = run.heard(&r.bodies);
        let line = (heard.iter().find(|l| l.starts_with("restart: checkpoint ")))
            .cloned()
            .expect("NO RESULT: the restart's line");
        let from = line
            .strip_prefix("restart: checkpoint Some(")
            .and_then(|l| l.split(')').next()?.parse::<u64>().ok());
        let meant = match *start {
            "log" => line.starts_with("restart: checkpoint None"),
            _ => from.is_some_and(|n| n >= put_by),
        };
        let what = format!("RESTARTED FROM THE {start} [{line}]");
        say!(
            "{what}: {said_records} records copied, the put by record {put_by}, checkpoints copied {kept:?}; it says {heard:?}"
        );
        if !meant {
            report.push(format!("{what}: DOES NOT COUNT: not the start meant"));
            continue;
        }
        let is = rest_on(&c.dir, &socket, &r.bodies);
        say!(
            "{what}: the second {:?} just before, {:?} just after, {} µm",
            stopped[1],
            is[1],
            plan(stopped[1], is[1])
        );
        say!(
            "{what}: written on or naming them since the stop: {:?}",
            acts_on(&c.dir, parts, &r.bodies)
        );
        say!(
            "{what}: THE WORLD'S MOVES since the stop: {:?}",
            moved_by_world(&c.dir, parts, &r.bodies)
        );
        let p = Place {
            w: c,
            part: r.crate_,
        };
        say!(
            "{what}: the second: {}; the crate in {:?}",
            p.says(is[1]),
            where_is(c, r.crate_)
        );
        let named = !moved_by_world(&c.dir, parts, &r.bodies[1..=1]).is_empty();
        let silent = shifted(&c.dir, parts, &r.bodies, (&stopped, &is), [true; 3], &what)[1];
        let mut h = Hand::new(&socket, c, c.souls[1]);
        h.sequence = sequences[1];
        if named {
            let out = p.is_out(&mut h, r.bodies[1], parts);
            say!("{what}: KNOWN, a Soul the world has moved: {out:?}");
            assert!(matches!(out, Out::Moved(_)), "THE CHECK MISSED A MOVE");
        }
        let left = p.leave(&mut h, r.bodies[1], moved[1] || named || silent, &what);
        say!("{what}: {left:?}");
        if !matches!(left, Left::Out(_)) {
            report.push(format!("{what}: {left:?}"));
        }
    }
    assert!(report.is_empty(), "{report:#?}");
}

// COPIED, unchanged, from #5623's `edit_served/set_down_onto.rs` at 0ce1b91d4.

/// A body's radius, µm.
const RADIUS: i64 = HUMAN_RADIUS * 1000;

/// The four directions, in the order they are tried, as (x, z) in µm of a metre: north is -z.
const WAYS: [(&str, i64, i64); 4] = [
    ("SW", -707_000, 707_000),
    ("SE", 707_000, 707_000),
    ("NW", -707_000, -707_000),
    ("NE", 707_000, -707_000),
];

/// How far across its bearing each point beside a refused one is, first to its left and then to its right, µm.
const ASIDE: i64 = 500_000;

fn plan(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

fn whole(v: i64) -> i64 {
    (v + 500).div_euclid(1000) * 1000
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

/// Says, as a move with no known reason, each of the first three Souls whose place changed at rest with no act or walk
/// of its own, and no named move by the world: whether each moved at all, whatever the reason.
fn shifted(
    dir: &Path,
    from: usize,
    bodies: &[Id],
    (was, is): (&[Vec3], &[Vec3]),
    still: [bool; 3],
    what: &str,
) -> [bool; 3] {
    let parts = all_parts(dir);
    for word in asked_in(effects_of(&parts, from), &bodies[..3]) {
        say!("{what}: {word}");
    }
    [0, 1, 2].map(|k| {
        let moved = still[k] && was[k] != is[k];
        if moved && moved_by_world(dir, from, &bodies[k..=k]).is_empty() {
            say!(
                "REPORT: MOVED, REASON NOT KNOWN: {what}: Soul {k}, {:?} to {:?}, {} µm, with no act or walk of its own",
                was[k],
                is[k],
                plan(was[k], is[k])
            );
        }
        moved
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
        if moved && !left && !undecided {
            say!("STOP-CLASS: {what}: the world moved it, and no try got it out");
        }
        match (moved, left, undecided) {
            (true, ..) => Left::Moved(format!("after it, a try got it out: {left}; {said}")),
            (_, true, _) => Left::Out(said),
            (_, _, true) => Left::Undecided(said),
            _ => Left::NoTryGotOut(said),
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
