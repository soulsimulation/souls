//! #5647: a walk was refused `goal-unreachable` while its Soul was inside a loose stair flight's outline. Could that
//! Soul get out? These tests copy the kept world's log, open the copy, and send only that Soul's own walks. The rules
//! and the points are in #5647's plan (comment 7286334356), posted before any run.
//!
//! - `STAIR_OUT_LOG` is the copied log (read only, never served itself); `STAIR_OUT_DIR` a folder of this job's own.
//!   Each test makes a new folder in it (one that exists is an error) and deletes nothing.
//! - Everything else a world needs is seeded anew from this checkout, and the seed's first record must be the copied
//!   log's, byte for byte.
//! - Readers: `step_out`'s [`every_entry`] and [`world_said`], and the rows of every record. Never `logged` or
//!   `body_at`.

use super::*;
use replica::effects::Effect;
use replica::pose::Pose;

/// A body put back by an opening is within this of its last kept row, in x and in z, µm.
const MATCH: i64 = 1_000;
/// "Out" is at least this far from where the Soul started, µm.
const OUT: i64 = 900_000;
/// A walk has reached its point within this, µm (`skills::route::AT_GOAL`).
const REACHED: i64 = 300_000;
/// A turn back counts once the body has gone this far the other way, µm.
const TURN: i64 = 300_000;
/// The flight's outline: half its length and half its width, µm.
const HALF: (i64, i64) = (1_250_000, 450_000);
/// How long a walk may take to be finally answered.
const ANSWER: Duration = Duration::from_secs(90);
/// The hour after which the world walks a silent Soul away, put off to 10 days.
const NO_WIND_DOWN: [(&str, &str); 1] = [("WORLDD_WIND_DOWN", "864000,864000,864000,864000,864001")];

/// The point the Soul was refused.
fn refused_point() -> Vec3 {
    v3(-2_200_000, 0, 2_500_000)
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn folder(name: &str) -> PathBuf {
    let dir = PathBuf::from(std::env::var("STAIR_OUT_DIR").expect("STAIR_OUT_DIR"));
    let d = dir.join(name);
    std::fs::create_dir(&d).unwrap_or_else(|e| panic!("SETUP: a new folder {name}: {e}"));
    d
}

/// The copied log's bytes.
fn copied() -> Vec<u8> {
    let path = std::env::var("STAIR_OUT_LOG").expect("STAIR_OUT_LOG");
    std::fs::read(path).expect("the copied log")
}

/// A new world folder `name`/w, seeded from this checkout as the filmed run's was (`v2/tools/dev/run.sh`: the empty
/// template's facts, `content/kinds`, no Souls, at 0,0), holding the copied log. Its own seeded log is kept beside it,
/// and its first record must be the copied log's.
fn world_of_copy(name: &str) -> Seeded {
    let d = folder(name);
    let facts = repo().join("worlds/templates/empty/facts.json");
    let dir = d.join("w");
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .args(["--souls", "0", "--at", "0,0", "--entries"])
        .arg(repo().join("content/kinds"))
        .output()
        .expect("seed runs");
    assert!(
        out.status.success(),
        "SETUP: seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let log = copied();
    let seeded = std::fs::read(dir.join("log")).unwrap();
    let (a, b) = (
        sim::log::recover(&seeded).unwrap().records,
        sim::log::recover(&log).unwrap().records,
    );
    say!(
        "the seed's log has {} record; the first is {} bytes, the copied log's first is {} bytes",
        a.len(),
        a[0].len(),
        b[0].len()
    );
    assert!(
        a.len() == 1 && a[0] == b[0],
        "STOP: the copied log's first record is not this seed's, so the world needs the kept world's own files"
    );
    std::fs::rename(dir.join("log"), dir.join("log.seeded")).expect("the seed's log kept beside it");
    std::fs::write(dir.join("log"), &log).expect("the copied log in its place");
    let text = std::fs::read_to_string(&facts).unwrap();
    let im = import_eden::load(&text).expect("loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    Seeded {
        dir,
        souls: Vec::new(),
        root,
        zone: import_eden::header(root, &im.rules)
            .expect("a header")
            .zone,
        ground,
        wall: Name::new("unused:wall").unwrap(),
    }
}

/// Each body row of a log, in order: its record's number, the body and its pose. A row with no pose (a body on a link)
/// is counted, never read as a place.
fn rows(log: &[u8]) -> (Vec<(usize, Id, Pose)>, usize) {
    let (mut out, mut unread) = (Vec::new(), 0);
    for (n, r) in sim::log::recover(log).unwrap().records.iter().enumerate() {
        if sim::recorder::is_input(r) {
            continue;
        }
        let p = replica::effects::Part::read(r).unwrap();
        if let Some(Value::Array(all)) = p.rest.get(&answers::BODIES) {
            for v in all {
                match worldd::bodies::read_row(v) {
                    Some((b, pose, _)) => out.push((n, b, pose)),
                    None => unread += 1,
                }
            }
        }
    }
    (out, unread)
}

fn number(v: &Value) -> Option<i64> {
    match v {
        Value::Uint(n) => i64::try_from(*n).ok(),
        Value::Nint(n) => i64::try_from(*n).ok().map(|n| -1 - n),
        _ => None,
    }
}

fn point_of(v: Option<&Value>) -> Option<Vec3> {
    let Some(Value::Array(a)) = v else {
        return None;
    };
    match a.iter().map(number).collect::<Option<Vec<_>>>()?.as_slice() {
        [x, y, z] => Some(v3(*x, *y, *z)),
        _ => None,
    }
}

fn word(v: Option<&Value>) -> Option<String> {
    match v {
        Some(Value::Bytes(b)) => Some(String::from_utf8_lossy(b).into_owned()),
        Some(Value::Text(t)) => Some(t.as_str().to_owned()),
        _ => None,
    }
}

/// The events named `name` whose field 1 is `body`, of the entries numbered above `after`, in order.
fn events_of<'a>(
    entries: &'a [Effect],
    name: &'a str,
    body: Id,
    after: u64,
) -> impl Iterator<Item = &'a replica::effects::Event> {
    entries
        .iter()
        .filter(move |e| e.envelope.sequence > after)
        .flat_map(|e| e.events.iter().flatten())
        .filter(move |ev| {
            ev.name.as_str() == name && ev.fields.get(&1) == Some(&body.to_value())
        })
}

/// A flight where it lies: its middle, and its turn. In its own frame, `along` runs from its foot (negative) to its
/// top, and `across` is square to that.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Flight {
    at: Vec3,
    turn: Quat,
}

impl Flight {
    fn world(&self, along: i64, across: i64) -> Vec3 {
        let p = self.turn.rotate(v3(along, 0, across)).unwrap();
        let whole = |v: i64| (v + 500).div_euclid(1000) * 1000;
        v3(whole(self.at.x + p.x), 0, whole(self.at.z + p.z))
    }

    fn local(&self, p: Vec3) -> (i64, i64) {
        let dot = |axis: Vec3| {
            let u = self.turn.rotate(axis).unwrap();
            ((i128::from(p.x - self.at.x) * i128::from(u.x)
                + i128::from(p.z - self.at.z) * i128::from(u.z))
                / 1_000_000) as i64
        };
        (dot(v3(M, 0, 0)), dot(v3(0, 0, M)))
    }

    fn holds(&self, p: Vec3) -> bool {
        let (along, across) = self.local(p);
        along.abs() <= HALF.0 && across.abs() <= HALF.1
    }

    fn degrees(&self) -> f64 {
        let u = self.turn.rotate(v3(M, 0, 0)).unwrap();
        (-(u.z as f64)).atan2(u.x as f64).to_degrees()
    }
}

/// What the copied log says: its entries, its body rows, its tree, the refused Soul and its body, and the flight.
struct Kept {
    entries: Vec<Effect>,
    rows: Vec<(usize, Id, Pose)>,
    copy: replica::apply::Replica,
    ed: Id,
    soul: Id,
    stair: Id,
    stair_in: Id,
    flight: Flight,
}

impl Kept {
    /// The last row of each body still in the tree.
    fn last(&self) -> BTreeMap<Id, Pose> {
        let t = self.copy.tree();
        let all: BTreeMap<Id, Pose> = self.rows.iter().map(|(_, b, p)| (*b, *p)).collect();
        all.into_iter()
            .filter(|(b, _)| t.handle(*b).is_some())
            .collect()
    }

    fn start(&self) -> Vec3 {
        self.last()[&self.ed].position
    }
}

/// The Soul whose body is `body` (its `souls:body-of` link's other end).
fn soul_of(copy: &replica::apply::Replica, body: Id) -> Id {
    let t = copy.tree();
    t.links_at(body)
        .iter()
        .filter(|e| t.ty(e).as_str() == "souls:body-of")
        .find_map(|e| {
            let ends = t.link(e.link)?.1;
            ends.into_iter().find(|id| *id != body)
        })
        .expect("the body's Soul")
}

/// Reads the copied log, and checks every known answer the plan names before anything is made of it.
fn kept(w: &Seeded) -> Kept {
    let log = copied();
    let found = sim::log::recover(&log).expect("the copied log");
    let entries = every_entry(&log).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    let (rows, unread) = rows(&log);
    say!(
        "{} records, from record {}, torn {:?}; {} entries, {} to {}; {} body rows, {unread} without a pose",
        found.records.len(),
        found.first,
        found.torn.is_some(),
        entries.len(),
        entries[0].envelope.sequence,
        last_entry(&entries),
        rows.len()
    );
    assert_eq!(found.records.len(), 7_065, "known answer: the records");
    let events = || entries.iter().flat_map(|e| e.events.iter().flatten());
    let ends: Vec<_> = events()
        .filter(|ev| {
            ev.name.as_str() == answers::MOVE_ENDED
                && word(ev.fields.get(&2)).as_deref() == Some("goal-unreachable")
        })
        .collect();
    assert_eq!(ends.len(), 1, "known answer: one refused walk of that name");
    let ed = replica::effects::read_id(&ends[0].fields[&1]).unwrap();
    let said_at = point_of(ends[0].fields.get(&3)).expect("where it ended");
    let last_row = rows.iter().rev().find(|r| r.1 == ed).expect("a row").2;
    say!(
        "the refused body is {}; its end says {said_at:?}, and its last row is {:?} on {}",
        show(ed),
        last_row.position,
        show(last_row.frame.node)
    );
    assert_eq!(last_row.position, said_at, "known answer: the last row");
    let mm = |v: i64| v as f64 / 1000.0;
    let near = |v: i64, want: f64| (mm(v) - want).abs() < 0.0005;
    assert!(
        near(said_at.x, 32.390) && near(said_at.z, 6474.955),
        "known answer: the kept place"
    );
    let why: Vec<String> = events_of(&entries, "souls:order-ended", ed, 0)
        .filter_map(|ev| word(ev.fields.get(&4)))
        .collect();
    say!("its ended orders: {why:?}");
    assert!(
        why.iter()
            .any(|t| t.contains("4558928 um from its leg's end")),
        "known answer: how far it was from its leg's end"
    );
    let raw = |name: &str| {
        let mut raw = vec![0x60 + u8::try_from(name.len()).unwrap()];
        raw.extend_from_slice(name.as_bytes());
        log.windows(raw.len()).filter(|w| *w == raw).count()
    };
    for (name, want) in [
        ("souls:shoulder-turn", 1),
        ("souls:step-aside", 0),
        ("souls:make-way", 0),
        ("souls:walk-out", 0),
        ("souls:walked-out", 0),
        ("souls:restarted", 0),
    ] {
        let read = events().filter(|ev| ev.name.as_str() == name).count();
        say!(
            "{name}: {read} read, {} in the raw bytes, {want} expected",
            raw(name)
        );
        assert_eq!((read, raw(name)), (want, want), "known answer: {name}");
    }
    assert_eq!(every_entry(&log[..log.len() - 1]), Err(TORN.to_owned()));
    let mut changed = log.clone();
    changed[log.len() / 2] ^= 1;
    let damage = every_entry(&changed).expect_err("a byte changed in its middle");
    assert_ne!(damage, TORN, "damage, not a torn end");

    let header = replica::effects::Header::read(&std::fs::read(w.dir.join("header")).unwrap())
        .expect("the seeded header");
    let mut copy = replica::apply::Replica::start(header.stored()).unwrap();
    for record in &found.records {
        if sim::recorder::is_input(record) {
            continue;
        }
        let part = replica::effects::Part::read(record).unwrap();
        assert_eq!(
            part.header,
            header.hash().to_bytes().to_vec(),
            "each part names the seeded header"
        );
        if !part.effects.is_empty() {
            copy.apply(&part).unwrap();
        }
    }
    let t = copy.tree();
    let (mut stack, mut flights) = (vec![t.root()], Vec::new());
    while let Some(h) = stack.pop() {
        let n = t.node(h).unwrap();
        if replica::world_model::plain(n.kind().as_str()) == "mars:stair_flight" {
            flights.push((n.id(), n.parent().unwrap(), n.slot(), n.place().unwrap()));
        }
        stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
    }
    assert_eq!(flights.len(), 1, "one flight");
    let (stair, stair_in, slot, place) = flights.remove(0);
    let flight = Flight {
        at: place.position,
        turn: place.orientation,
    };
    say!(
        "the flight {} is in {} (slot {slot:?}) at {:?}, turned {:.3} degrees; the body is {:?} µm along and across \
         it, inside its outline: {}",
        show(stair),
        show(stair_in),
        flight.at,
        flight.degrees(),
        flight.local(said_at),
        flight.holds(said_at)
    );
    let whole = |v: i64| (v + 500).div_euclid(1000);
    assert_eq!(
        (stair_in, slot, whole(flight.at.x), whole(flight.at.z)),
        (w.ground, None, 287, 5716),
        "known answer: where the flight lies"
    );
    assert_eq!(
        (flight.degrees() * 10.0).round() as i64,
        691,
        "known answer: the flight's turn"
    );
    let soul = soul_of(&copy, ed);
    Kept {
        entries,
        rows,
        ed,
        soul,
        stair,
        stair_in,
        flight,
        copy,
    }
}

/// The engine's own ground, cut from the copied log's tree.
fn town(w: &Seeded, k: &Kept) -> sim::walk::town::Town {
    let text = std::fs::read_to_string(w.dir.join("facts.json")).unwrap();
    let rules = import_eden::load(&text).expect("loads").rules;
    committed_town(&k.copy, rules, w.ground)
}

fn on_ground_at(
    town: &sim::walk::town::Town,
    w: &Seeded,
    who: Id,
    at: Vec3,
) -> Result<sim::mover::Body, replica::effects::Refusal> {
    let frame = Frame {
        node: w.ground,
        slot: None,
    };
    town.surfaces[&w.ground].place(who, frame, at, Quat::IDENTITY)
}

/// The points of the engine's line from `body` towards `to` (its own printed form: its fields are private).
fn line_points(
    town: &mut sim::walk::town::Town,
    body: &sim::mover::Body,
    to: Vec3,
) -> Result<Vec<Vec3>, String> {
    let line = town
        .line(body, to)
        .map_err(|e| format!("{}: {}", e.name, e.detail))?;
    let text = format!("{line:?}");
    let from = text.find("points: ").expect("its points") + "points: ".len();
    let end = from + text[from..].find(", next:").expect("the field after them");
    let n: Vec<i64> = text[from..end]
        .split(|c: char| c != '-' && !c.is_ascii_digit())
        .filter(|t| !t.is_empty())
        .map(|t| t.parse().unwrap())
        .collect();
    assert!(n.len() >= 4 && n.len() % 2 == 0, "its points: {text}");
    Ok(n.chunks(2).map(|p| v3(p[0], 0, p[1])).collect())
}

/// The plan's points F, W and T, each moved 250 mm further out, up to 4 times, until the engine's ground holds a body
/// there; `None` for one it never does.
fn points(
    w: &Seeded,
    k: &Kept,
    town: &sim::walk::town::Town,
) -> BTreeMap<&'static str, Option<Vec3>> {
    let side = k.flight.local(refused_point()).1.signum();
    let at = |name: &str, more: i64| match name {
        "F" => k.flight.world(-(2_250_000 + more), 0),
        "W" => k.flight.world(-2_250_000, side * (1_450_000 + more)),
        _ => k.flight.world(2_250_000 + more, 0),
    };
    let mut out = BTreeMap::new();
    for name in ["F", "W", "T"] {
        let tried = (0..=4).map(|n| (n, at(name, n * 250_000)));
        let found = tried
            .into_iter()
            .find(|(_, p)| on_ground_at(town, w, k.ed, *p).is_ok());
        say!("point {name}: (times moved, place) {found:?}");
        out.insert(name, found.map(|f| f.1));
    }
    let g = on_ground_at(town, w, k.ed, refused_point());
    say!(
        "point G: {:?}, ground there: {}",
        refused_point(),
        g.is_ok()
    );
    out.insert("G", g.is_ok().then(refused_point));
    out
}

/// The point of the segment `a`-`b` nearest `p` (x and z), µm.
fn nearest_on(p: Vec3, a: Vec3, b: Vec3) -> (f64, f64) {
    let (ex, ez) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
    let (px, pz) = ((p.x - a.x) as f64, (p.z - a.z) as f64);
    let l2 = ex * ex + ez * ez;
    let t = if l2 > 0.0 {
        ((px * ex + pz * ez) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    (a.x as f64 + t * ex, a.z as f64 + t * ez)
}

fn to_segment(p: Vec3, a: Vec3, b: Vec3) -> i64 {
    let (x, z) = nearest_on(p, a, b);
    (p.x as f64 - x).hypot(p.z as f64 - z) as i64
}

/// Where a run of distances turns back, µm: at each turn, the furthest it got. A turn counts only once it has gone
/// [`TURN`] the other way.
fn turns(along: impl Iterator<Item = i64>) -> Vec<i64> {
    let (mut out, mut first, mut way, mut far) = (Vec::new(), None, 0, 0);
    for a in along {
        let first = *first.get_or_insert(a);
        if way == 0 {
            if (a - first).abs() >= TURN {
                (way, far) = ((a - first).signum(), a);
            }
        } else if (a - far) * way > 0 {
            far = a;
        } else if (far - a) * way >= TURN {
            out.push(far);
            (way, far) = (-way, a);
        }
    }
    out
}

/// How many of `turns` are in the plan's two ranges: 750 to 900 mm towards the foot, and 0 to 250 mm on that side.
fn in_ranges(turns: &[i64]) -> (usize, usize) {
    let of = |from: i64, to: i64| turns.iter().filter(|t| (from..=to).contains(*t)).count();
    (of(-900_000, -750_000), of(-250_000, 0))
}

/// Each place along the flight of the Soul's rows on the ground from record `from` on.
fn along_rows(all: &[(usize, Id, Pose)], k: &Kept, ground: Id, from: usize) -> Vec<i64> {
    all.iter()
        .filter(|(n, b, p)| *n >= from && *b == k.ed && p.frame.node == ground)
        .map(|(_, _, p)| k.flight.local(p.position).0)
        .collect()
}

/// Known answers for this file's own arithmetic, with nothing read from any log.
#[test]
fn stair_out_its_own_arithmetic_has_known_answers() {
    let f = Flight {
        at: v3(M, 0, 2 * M),
        turn: Quat::from_yaw_mdeg(90_000).unwrap(),
    };
    // A turn of 90 degrees takes +x to -z (and so +z to +x).
    assert_eq!(f.world(M, 0), v3(M, 0, M));
    assert_eq!(f.world(0, M), v3(2 * M, 0, 2 * M));
    let close = |a: (i64, i64), b: (i64, i64)| (a.0 - b.0).abs() <= 2 && (a.1 - b.1).abs() <= 2;
    assert!(close(f.local(v3(M, 0, M)), (M, 0)));
    assert!(close(f.local(v3(2 * M, 0, 2 * M)), (0, M)));
    assert!((f.degrees() - 90.0).abs() < 0.001);
    assert!(f.holds(v3(M, 0, 2 * M + 1_200_000)) && !f.holds(v3(M, 0, 2 * M + 1_300_000)));
    assert!(f.holds(v3(M + 440_000, 0, 2 * M)) && !f.holds(v3(M + 460_000, 0, 2 * M)));
    let (a, b) = (v3(0, 0, 0), v3(10 * M, 0, 0));
    assert_eq!(to_segment(v3(5 * M, 0, 700_000), a, b), 700_000);
    assert_eq!(to_segment(v3(-3 * M, 0, 4 * M), a, b), 5 * M);
    assert_eq!(nearest_on(v3(5 * M, 0, M), a, b), (5.0 * M as f64, 0.0));
    let there_and_back = [0, 400, 1000, 800, 650, 900, 1300, 1200, 600];
    let found = turns(there_and_back.into_iter().map(|mm: i64| mm * 1000));
    assert_eq!(found, [1_000_000, 650_000, 1_300_000]);
    let wobble = [0, 1000, 800, 1100, 900].map(|mm: i64| mm * 1000);
    assert_eq!(turns(wobble.into_iter()), [0i64; 0], "under 300 mm is no turn");
    assert_eq!(in_ranges(&[-800_000, -100_000, -750_000, -751, 5]), (2, 2));
    let array = Value::Array(vec![int(-5), int(0), int(7)]);
    assert_eq!(point_of(Some(&array)), Some(v3(-5, 0, 7)));
}

/// The record in which the Soul's last walk in the copied log starts.
fn last_walk_started(k: &Kept) -> usize {
    sim::log::recover(&copied())
        .unwrap()
        .records
        .iter()
        .rposition(|r| {
            !sim::recorder::is_input(r) && {
                let part = replica::effects::Part::read(r).unwrap();
                events_of(&part.effects, answers::MOVE_STARTED, k.ed, 0).count() > 0
            }
        })
        .expect("its last walk's start")
}

/// No world runs: the reader's known answers, the engine's ground at each point, its line to the refused point from
/// each of the Soul's kept rows inside the outline, and who is in the way.
#[test]
#[ignore = "reads a kept world's copied log: STAIR_OUT_LOG, STAIR_OUT_DIR"]
fn stair_out_the_ground_and_the_lines() {
    let w = world_of_copy("ground");
    let k = kept(&w);
    let mut town = town(&w, &k);
    let start = k.start();
    let here = on_ground_at(&town, &w, k.ed, start);
    say!(
        "the engine's ground holds a body at its start {start:?}: {}; sealed off: {}",
        here.is_ok(),
        town.view().sealed(w.ground, start)
    );
    for across in (-100..=100).step_by(10) {
        let (along, _) = k.flight.local(start);
        let p = k.flight.world(along, across * 1000);
        let held = on_ground_at(&town, &w, k.ed, p).is_ok();
        say!("across the flight, level with the start, {across} mm: ground {held}");
    }
    for along in (-1_800..=1_800).step_by(100) {
        let p = k.flight.world(along * 1000, 0);
        let held = on_ground_at(&town, &w, k.ed, p).is_ok();
        say!("along the flight's middle line, {along} mm: {p:?}, ground {held}");
    }
    points(&w, &k, &town);

    // The line from each kept row of the last walk that is inside the outline, on the ground.
    let started = last_walk_started(&k);
    let walked: Vec<&(usize, Id, Pose)> = k
        .rows
        .iter()
        .filter(|(n, b, p)| *n >= started && *b == k.ed && p.frame.node == w.ground)
        .filter(|(_, _, p)| k.flight.holds(p.position))
        .collect();
    say!(
        "its last walk starts in record {started}; rows inside the outline: {} (#5435 found 313)",
        walked.len()
    );
    let (mut text, mut off, mut turns) = (String::new(), 0, 0);
    let (mut sides, mut was) = (BTreeMap::<String, usize>::new(), String::new());
    for (n, _, pose) in &walked {
        let at = pose.position;
        let (along, across) = k.flight.local(at);
        let side = match on_ground_at(&town, &w, k.ed, at) {
            Err(e) => {
                off += 1;
                format!("no ground: {}", e.name)
            }
            Ok(body) => match line_points(&mut town, &body, refused_point()) {
                Err(e) => format!("no line: {e}"),
                Ok(line) => {
                    let mm = |p: &Vec3| {
                        let (a, c) = k.flight.local(*p);
                        (a / 1000, c / 1000)
                    };
                    let shown: Vec<_> = line[1..].iter().map(mm).collect();
                    let aim = k.flight.local(line[1]).0 - along;
                    let way = if aim < 0 { "to the foot" } else { "to the top" };
                    text.push_str(&format!("{n}: its line (mm along, across): {shown:?}\n"));
                    way.to_owned()
                }
            },
        };
        text.push_str(&format!(
            "{n}: at {at:?}, {} mm along and {} across: {side}\n",
            along / 1000,
            across / 1000
        ));
        if side != was {
            if turns < 40 {
                say!(
                    "record {n}, {} mm along and {} across: {side}",
                    along / 1000,
                    across / 1000
                );
            }
            turns += 1;
            was.clone_from(&side);
        }
        *sides.entry(side).or_default() += 1;
    }
    std::fs::write(w.dir.parent().unwrap().join("lines.txt"), text).unwrap();
    say!("rows by what their line aims at: {sides:?}; {turns} times it differs; {off} rows with no ground");

    in_the_way(&w, &k, &mut town);
}

/// The engine's line from the Soul's start to the refused point, and the bodies in its way: on its floor, and within
/// 1.2 m of it or 700 mm of that line. Every body is printed.
fn in_the_way(w: &Seeded, k: &Kept, town: &mut sim::walk::town::Town) -> (Vec<Vec3>, Vec<Id>) {
    let start = k.start();
    // Who is in the way: the engine's line all the way to the refused point, worked out again from each line's end.
    let (mut at, mut route) = (start, vec![start]);
    for _ in 0..12 {
        let Ok(body) = on_ground_at(town, w, k.ed, at) else {
            say!("the line can't go on from {at:?}: no ground there");
            break;
        };
        match line_points(town, &body, refused_point()) {
            Ok(line) => {
                say!("the line from {at:?}: {:?}", &line[1..]);
                route.extend(&line[1..]);
                let end = *line.last().unwrap();
                if end == at || plan(end, refused_point()) < 1_000 {
                    break;
                }
                at = end;
            }
            Err(e) => {
                say!("no line from {at:?}: {e}");
                break;
            }
        }
    }
    let end = *route.last().unwrap();
    say!(
        "the line ends {} mm from the refused point",
        plan(end, refused_point()) / 1000
    );
    let mut there = Vec::new();
    for (b, p) in k.last() {
        if b == k.ed {
            continue;
        }
        let same = p.frame.node == k.last()[&k.ed].frame.node;
        let from = plan(p.position, start);
        let line = route
            .windows(2)
            .map(|s| to_segment(p.position, s[0], s[1]))
            .min()
            .unwrap();
        say!(
            "body {}: last row {:?} on {} (the same floor: {same}); {} mm from the start, {} mm from the line; in \
             the way: {}",
            show(b),
            p.position,
            show(p.frame.node),
            from / 1000,
            line / 1000,
            same && (from < 1_200_000 || line < 700_000)
        );
        if same && (from < 1_200_000 || line < 700_000) {
            there.push(b);
        }
    }
    (route, there)
}

/// Each of `nodes` as the running world has it now, by a whole sync over its socket ([`live`], with its whole pose): its
/// last motion sample if it has one, else its own place, and whether it moves.
fn live_poses(w: &Seeded, nodes: &[Id]) -> BTreeMap<Id, (Pose, bool)> {
    use replica::sync::{self, Copy, wire};
    let mut s = connect_socket(&w.dir.parent().unwrap().join("s"));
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
        let id = m.get(&1).and_then(|v| replica::effects::read_id(v).ok());
        let Some(id) = id.filter(|i| nodes.contains(i)) else {
            continue;
        };
        if let Some(p) = m.get(&7).and_then(|v| Pose::from_value(v).ok()) {
            out.insert(id, (p, false));
        }
        if let Some(h) = m
            .get(&8)
            .and_then(|v| replica::pose::HandOff::from_value(v).ok())
        {
            out.insert(id, (h.pose, h.linear != Vec3::ZERO));
        }
    }
    out
}

/// A copied world, running, whose opening matched: nobody moved, and the flight is as the log had it.
struct Case {
    w: Seeded,
    s: Served,
    hand: Hand,
    k: Kept,
    /// The kept log's last entry.
    from: u64,
    bodies: BTreeMap<Id, Pose>,
    start: Vec3,
    points: BTreeMap<&'static str, Option<Vec3>>,
}

/// Every one of `bodies` at rest: two live reads 0.6 s apart agree, none moves, and each is the last row in the log.
fn at_rest(w: &Seeded, bodies: &BTreeMap<Id, Pose>) -> Result<BTreeMap<Id, Pose>, String> {
    let ids: Vec<Id> = bodies.keys().copied().collect();
    let (t0, mut last) = (Instant::now(), None);
    loop {
        let seen = live_poses(w, &ids);
        let log = std::fs::read(w.dir.join("log")).unwrap();
        let (all, _) = rows(&log);
        let logged: BTreeMap<Id, Pose> = all
            .into_iter()
            .filter(|(_, b, _)| bodies.contains_key(b))
            .map(|(_, b, p)| (b, p))
            .collect();
        let same = |id: &Id| {
            let (now, row) = (seen.get(id), logged.get(id));
            now.zip(row).is_some_and(|((p, moves), r)| {
                !moves && p.position == r.position && p.frame.node == r.frame.node
            })
        };
        let good = ids.iter().all(same);
        if good && last.as_ref() == Some(&logged) {
            return Ok(logged);
        }
        if t0.elapsed() > Duration::from_secs(30) {
            let differ: Vec<_> = ids.iter().filter(|id| !same(id)).collect();
            return Err(format!(
                "not at rest after 30 s: {differ:?}; live {:?}; last rows {:?}",
                differ.iter().map(|id| seen.get(id)).collect::<Vec<_>>(),
                differ.iter().map(|id| logged.get(id)).collect::<Vec<_>>()
            ));
        }
        last = good.then_some(logged);
        std::thread::sleep(Duration::from_millis(600));
    }
}

impl Case {
    /// Every world move since the opening, on any Soul's body, as the log's entries say it: the ladder's and a
    /// restart's moves, and the wind-down's; what moves nobody is only printed.
    fn world_moves(&self) -> Vec<String> {
        let entries = entries_now(&self.w);
        assert!(
            entries[0].envelope.sequence <= self.from + 1,
            "NO RESULT: the log no longer goes back to the opening"
        );
        let bodies: Vec<Id> = self.bodies.keys().copied().collect();
        let new: Vec<&Effect> = entries
            .iter()
            .filter(|e| e.envelope.sequence > self.from)
            .collect();
        let said = world_said(new.iter().copied(), &bodies).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
        let mut out = Vec::new();
        for s in said {
            if s.moves {
                out.push(s.text());
            } else {
                say!("the world said, not a move: {}", s.text());
            }
        }
        for e in new {
            for ev in e.events.iter().flatten() {
                if matches!(
                    ev.name.as_str(),
                    "souls:idle" | "souls:zombie" | "souls:asleep"
                ) {
                    out.push(format!("{} on {}", ev.name.as_str(), show(e.envelope.node)));
                }
            }
        }
        let lines = self.s.lines.try_iter();
        out.extend(lines.filter(|l| l.contains("could not walk out") || l.contains("restart: ")));
        out
    }

    /// The bodies, other than the Soul's own, that are not where the kept log left them (a move with no act by them).
    fn others_moved(&self, now: &BTreeMap<Id, Pose>) -> Vec<String> {
        let mut out = Vec::new();
        for (b, was) in &self.bodies {
            let is = &now[b];
            if *b != self.k.ed && !same_place(was, is) {
                out.push(format!(
                    "{}: {:?} to {:?}, reason not known",
                    show(*b),
                    was.position,
                    is.position
                ));
            }
        }
        out
    }
}

fn same_place(a: &Pose, b: &Pose) -> bool {
    a.frame.node == b.frame.node
        && (a.position.x - b.position.x).abs() <= MATCH
        && (a.position.z - b.position.z).abs() <= MATCH
}

/// Opens a new copy of the kept world and checks that the opening moved nobody, before anything is sent.
fn open(name: &str) -> Case {
    let w = world_of_copy(name);
    let k = kept(&w);
    let points = points(&w, &k, &town(&w, &k));
    let (from, bodies, start) = (last_entry(&k.entries), k.last(), k.start());
    let socket = w.dir.parent().unwrap().join("s");
    let s = serve_env(&w, &socket, None, &NO_WIND_DOWN);
    s.line("listening ", 180);
    let mut hand = Hand::new(&socket, &w, k.soul);
    // Above any number this Soul's own client used (the world keeps the last one).
    hand.sequence = u64::try_from(answers::now()).unwrap();
    let c = Case {
        w,
        s,
        hand,
        k,
        from,
        bodies,
        start,
        points,
    };
    let now = at_rest(&c.w, &c.bodies).unwrap_or_else(|e| panic!("NOT TESTED: the opening: {e}"));
    for (b, was) in &c.bodies {
        let is = &now[b];
        say!(
            "opening: body {}{}: kept {:?} on {}, now {:?} on {}, within 1 mm: {}",
            show(*b),
            if *b == c.k.ed { " (refused)" } else { "" },
            was.position,
            show(was.frame.node),
            is.position,
            show(is.frame.node),
            same_place(was, is)
        );
    }
    let moves = c.world_moves();
    say!("opening: world moves: {moves:?}");
    let stair = live_poses(&c.w, &[c.k.stair]);
    let lies = stair.get(&c.k.stair).map(|(p, _)| {
        let flight = Flight {
            at: p.position,
            turn: p.orientation,
        };
        (flight, p.frame.node)
    });
    say!(
        "opening: the flight is now {lies:?}; the log had {:?}",
        c.k.flight
    );
    let held = c.bodies.iter().all(|(b, was)| same_place(was, &now[b]));
    assert!(
        moves.is_empty() && held && lies == Some((c.k.flight, c.k.stair_in)),
        "NOT TESTED: opening this copy does not give the refused state"
    );
    c
}

/// How one walk ended, by the plan's rule.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ended {
    Out,
    NotOut,
    NotAnswered,
    WorldMoved,
}

/// The final answer to what `hand` last sent, by `end`; every answer is printed. `None` when there is none.
fn final_answer(hand: &mut Hand, what: &str, end: Instant) -> Option<Got> {
    loop {
        let Some(left) = end.checked_duration_since(Instant::now()) else {
            break None;
        };
        let s = &mut hand.s;
        s.set_read_timeout(Some(left.max(Duration::from_millis(1))))
            .unwrap();
        let mut len = [0u8; 4];
        if s.read_exact(&mut len).is_err() {
            break None;
        }
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        if s.read_exact(&mut frame).is_err() {
            break None;
        }
        let got = read_answer(&decode(&frame).expect("a frame").value);
        say!("{what}: answered {got:?}");
        if got.kind != 3 {
            break Some(got);
        }
    }
}

/// Sends the Soul's own walk to `to`, waits for its final answer, and reads where it really is at rest. Whether it was
/// answered `done`, and how the walk counts.
fn walk_own(c: &mut Case, what: &str, to: Vec3) -> (bool, Ended, i64) {
    let before = last_entry(&entries_now(&c.w));
    say!("{what}: sent to {to:?}");
    let ground = c.w.ground;
    c.hand.walk_to(ground, to);
    let end = Instant::now() + ANSWER;
    let got = final_answer(&mut c.hand, what, end);
    let rest = at_rest(&c.w, &c.bodies);
    let entries = entries_now(&c.w);
    let ends: Vec<_> = events_of(&entries, answers::MOVE_ENDED, c.k.ed, before).collect();
    for ev in &ends {
        say!(
            "{what}: its end: word {:?}, at {:?}, field 7 {:?}, field 11 {:?}",
            word(ev.fields.get(&2)),
            point_of(ev.fields.get(&3)),
            ev.fields.get(&7),
            ev.fields.get(&11)
        );
    }
    for ev in events_of(&entries, "souls:order-ended", c.k.ed, before) {
        say!(
            "{what}: its order ended: {:?}, {:?}",
            word(ev.fields.get(&3)),
            word(ev.fields.get(&4))
        );
    }
    for name in ["souls:reroute", "souls:shoulder-turn"] {
        let n = events_of(&entries, name, c.k.ed, before).count();
        say!("{what}: {name}: {n}");
    }
    let moves = c.world_moves();
    say!("{what}: world moves since the opening: {moves:?}");
    let rest = match rest {
        Ok(rest) => rest,
        Err(e) => {
            say!("{what}: URGENT, not at rest: {e}");
            return (false, Ended::NotAnswered, i64::MAX);
        }
    };
    let others = c.others_moved(&rest);
    say!("{what}: others not where they were: {others:?}");
    let at = rest[&c.k.ed];
    let (gone, off) = (plan(at.position, c.start), plan(at.position, to));
    let same_floor = at.frame.node == c.w.ground;
    let (along, across) = c.k.flight.local(at.position);
    say!(
        "{what}: at rest at {:?} on {} (the ground: {same_floor}); {} µm from its start, {off} µm from the point; \
         {along} µm along and {across} across the flight, inside its outline: {}",
        at.position,
        show(at.frame.node),
        gone,
        c.k.flight.holds(at.position)
    );
    let ended_done =
        ends.len() == 1 && word(ends[0].fields.get(&2)).as_deref() == Some("done");
    let done = got.as_ref().is_some_and(|g| g.kind == 1) && ended_done;
    let ended = if !moves.is_empty() || !others.is_empty() {
        Ended::WorldMoved
    } else if got.is_none() {
        Ended::NotAnswered
    } else if done && gone >= OUT && same_floor {
        Ended::Out
    } else {
        Ended::NotOut
    };
    say!("{what}: answered done {done}; {ended:?}");
    (done, ended, off)
}

/// Case (b): out past the foot end, then round the outside to the refused point.
#[test]
#[ignore = "opens a copy of a kept world: STAIR_OUT_LOG, STAIR_OUT_DIR"]
fn stair_out_b_by_another_way() {
    let mut c = open("b");
    let of = |name: &str| c.points[name].unwrap_or_else(|| panic!("NOT TESTED: no ground at {name}"));
    let (f, w, g) = (of("F"), of("W"), of("G"));
    let (_, ended, _) = walk_own(&mut c, "b, to F", f);
    say!("RESULT b, the first walk: {ended:?}");
    assert_eq!(ended, Ended::Out, "case b stops here; nothing else is sent");
    let (done, ended, _) = walk_own(&mut c, "b, to W", w);
    assert!(
        done && ended != Ended::WorldMoved,
        "RESULT b: out, but W was not reached ({ended:?}): case b stops here"
    );
    let (done, ended, off) = walk_own(&mut c, "b, to G", g);
    let reached = done && ended != Ended::WorldMoved && off <= REACHED;
    say!("RESULT b: out; the refused point reached another way: {reached}");
    assert!(reached, "RESULT b: out, but G was not reached");
}

/// Case (c): one plain walk to open ground past the top end.
#[test]
#[ignore = "opens a copy of a kept world: STAIR_OUT_LOG, STAIR_OUT_DIR"]
fn stair_out_c_one_plain_walk() {
    let mut c = open("c");
    let t = c.points["T"].unwrap_or_else(|| panic!("NOT TESTED: no ground at T"));
    let (_, ended, _) = walk_own(&mut c, "c, to T", t);
    say!("RESULT c: {ended:?}");
    assert_eq!(ended, Ended::Out, "case c stops here");
}

/// Case (a) (comment 7286618112): the Soul asks those in the way to make way, each of them makes its own one walk out
/// from the line, and the Soul makes one walk again to the refused point.
#[test]
#[ignore = "opens a copy of a kept world: STAIR_OUT_LOG, STAIR_OUT_DIR"]
fn stair_out_a_make_way_then_again() {
    let mut c = open("a");
    let mut ground = town(&c.w, &c.k);
    let (route, there) = in_the_way(&c.w, &c.k, &mut ground);
    assert_eq!(there.len(), 2, "NOT TESTED: the two found by the ground test");
    let line = |p: Vec3| route.windows(2).map(|s| to_segment(p, s[0], s[1])).min().unwrap();
    let mut asks = Vec::new();
    for b in &there {
        let p = c.bodies[b].position;
        let s = route
            .windows(2)
            .min_by_key(|s| to_segment(p, s[0], s[1]))
            .unwrap();
        let (x, z) = nearest_on(p, s[0], s[1]);
        let (dx, dz) = (p.x as f64 - x, p.z as f64 - z);
        let off = dx.hypot(dz);
        assert!(off > 1_000.0, "NOT TESTED: it stands on the line, on neither side");
        let whole = |v: f64| (v / 1000.0).round() as i64 * 1000;
        let to = v3(
            whole(x + dx / off * 1_500_000.0),
            0,
            whole(z + dz / off * 1_500_000.0),
        );
        let held = on_ground_at(&ground, &c.w, *b, to).is_ok();
        say!("a: {} is to go to {to:?}, {} µm from the line; ground there: {held}", show(*b), line(to));
        assert!(held, "NOT TESTED: no ground where one in the way is to go");
        asks.push((*b, to));
    }

    let words = "Please make way: I'm walking to -2.2, 2.5.";
    let said = Value::Map([(worldd::words::WORDS, Value::Bytes(words.as_bytes().to_vec()))].into());
    c.hand.send_to("eden:say", None, BTreeMap::from([(1, said)]));
    let got = final_answer(&mut c.hand, "a, the words", Instant::now() + ANSWER);
    assert!(got.is_some_and(|g| g.kind == 1), "NOT TESTED: nobody was asked");

    let socket = c.w.dir.parent().unwrap().join("s");
    for (b, to) in asks {
        let what = format!("a, {} makes way", show(b));
        let before = last_entry(&entries_now(&c.w));
        let mut hand = Hand::new(&socket, &c.w, soul_of(&c.k.copy, b));
        hand.sequence = u64::try_from(answers::now()).unwrap();
        say!("{what}: sent to {to:?}");
        hand.walk_to(c.w.ground, to);
        let got = final_answer(&mut hand, &what, Instant::now() + ANSWER);
        let entries = entries_now(&c.w);
        let ends: Vec<_> = events_of(&entries, answers::MOVE_ENDED, b, before)
            .map(|ev| (word(ev.fields.get(&2)), ev.fields.get(&7).cloned()))
            .collect();
        let now = at_rest(&c.w, &c.bodies).unwrap_or_else(|e| panic!("NOT TESTED: {what}: {e}"));
        let at = now[&b].position;
        say!(
            "{what}: its ends (word, field 7): {ends:?}; at rest at {at:?}, {} µm from its point and {} from the line",
            plan(at, to),
            line(at)
        );
        let moves = c.world_moves();
        c.bodies.insert(b, now[&b]);
        let others = c.others_moved(&now);
        say!("{what}: world moves {moves:?}; others not where they were: {others:?}");
        let done = got.is_some_and(|g| g.kind == 1)
            && ends.len() == 1
            && ends[0].0.as_deref() == Some("done");
        assert!(
            done && line(at) >= 700_000 && moves.is_empty() && others.is_empty(),
            "NOT TESTED: {what}: it did not clear the line by its own walk"
        );
        assert!(
            same_place(&now[&c.k.ed], &Pose { position: c.start, ..now[&c.k.ed] }),
            "NOT TESTED: {what}: the refused Soul moved"
        );
    }

    let sent_at = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .len();
    let g = c.points["G"].expect("ground at G");
    let (done, ended, off) = walk_own(&mut c, "a, again to G", g);
    let (all, _) = rows(&std::fs::read(c.w.dir.join("log")).unwrap());
    let found = turns(along_rows(&all, &c.k, c.w.ground, sent_at).into_iter());
    say!("a: the walk again turns back at (µm along the flight) {found:?}; in the two ranges: {:?}", in_ranges(&found));
    say!("RESULT a: {ended:?}; the refused point reached: {}", done && off <= REACHED);
    assert_eq!(ended, Ended::Out, "case a stops here; nothing else is sent");
}

/// No world runs (comment 7286618112): one body, nobody else and no walk skill. At each step it is given the engine's
/// own next point ([`sim::walk::town::View::corner`]) and takes the engine's own step, at walking speed. Printed by the
/// rule posted before this ran; only the controls and the counter's known answer can fail.
#[test]
#[ignore = "reads a kept world's copied log: STAIR_OUT_LOG, STAIR_OUT_DIR"]
fn stair_out_the_line_alone() {
    const TICK: i64 = 50_000;
    const SECONDS: i64 = 30;
    let w = world_of_copy("line");
    let k = kept(&w);
    let found = turns(along_rows(&k.rows, &k, w.ground, last_walk_started(&k)).into_iter());
    say!("the kept rows' turns from its last walk's start on: {found:?}; in the two ranges: {:?}", in_ranges(&found));
    assert_eq!(in_ranges(&found), (10, 10), "known answer: the kept rows' turns");
    let mut ground = town(&w, &k);
    let points = points(&w, &k, &ground);
    let point = |name: &str| points[name].unwrap_or_else(|| panic!("no ground at {name}"));
    let mut text = String::new();
    let mut stepped = |what: &str, from: Vec3, to: Vec3| -> (bool, Vec3, Vec<i64>) {
        let mut body = on_ground_at(&ground, &w, k.ed, from).expect("ground at its start");
        let (mut along, mut now, mut reached) = (vec![k.flight.local(from).0], 0, false);
        while now < SECONDS * M && !reached {
            let aim = ground
                .view_for(k.ed)
                .expect("its view")
                .corner(&body, to)
                .unwrap_or_else(|e| panic!("{what}: no next point: {}: {}", e.name, e.detail));
            let p = body.pose.position;
            let (dx, dz) = (aim[0] - p.x, aim[1] - p.z);
            let off = (dx as f64).hypot(dz as f64);
            let speed = (worldd::bodies::WALK as f64).min(off * M as f64 / TICK as f64);
            let v = |d: i64| if off > 0.0 { (d as f64 / off * speed) as i64 } else { 0 };
            let input = replica::pose::ControllerInput {
                velocity: v3(v(dx), 0, v(dz)),
                mode: replica::pose::Mode::Surface,
            };
            now += TICK;
            let surface = &ground.surfaces[&w.ground];
            body = sim::controller::Controller::probe(surface, &body, input, TICK, now).expect("a step");
            let at = body.pose.position;
            let (a, c) = k.flight.local(at);
            let (aim_a, aim_c) = k.flight.local(v3(aim[0], 0, aim[1]));
            text.push_str(&format!(
                "{what} {} ms: {} along {} across; aimed at {} along {} across (mm)\n",
                now / 1000,
                a / 1000,
                c / 1000,
                aim_a / 1000,
                aim_c / 1000
            ));
            along.push(a);
            reached = plan(at, to) <= REACHED;
        }
        let found = turns(along.into_iter());
        let end = body.pose.position;
        say!(
            "{what}: reached {reached} after {} ms, at {end:?}, {} mm from its goal; turns at (µm along) {found:?}",
            now / 1000,
            plan(end, to) / 1000
        );
        (reached, end, found)
    };
    let start = k.start();
    let (reached, end, found) = stepped("to G", start, point("G"));
    let f = stepped("control, to F", start, point("F"));
    let t = stepped("control, to T", start, point("T"));
    let on = stepped("control, F to W", f.1, point("W"));
    let g = stepped("control, W to G", on.1, point("G"));
    std::fs::write(w.dir.parent().unwrap().join("steps.txt"), text).unwrap();
    let controls = f.0 && t.0 && on.0 && g.0;
    let after = found.get(1..).unwrap_or(&[]);
    let (foot, middle) = in_ranges(after);
    let repeats = !reached && found.len() >= 6 && foot + middle == after.len();
    say!(
        "RESULT the line alone: controls pass {controls}; to G: reached {reached}, {} turns, all after the first in \
         the two ranges {}, ended {} mm from G; repeats it by the posted rule: {}",
        found.len(),
        foot + middle == after.len(),
        plan(end, point("G")) / 1000,
        controls && repeats
    );
    assert!(controls, "a control failed: this check says nothing");
}
