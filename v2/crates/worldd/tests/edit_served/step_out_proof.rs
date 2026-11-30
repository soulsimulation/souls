//! #5612's proof lane: a put that steps its own carriers clear of its part's cut, on a served world by Souls' intents,
//! in the cases its own tests (`step_out.rs`) leave out: a body that comes in during the set-in, a restart in the
//! middle of one, a turned crew, a side carrier, two carriers whose steps differ, and a part that is not a rack's.
//!
//! `STEP_ARM=main` says the world under test is main's (no step): a put that needs the step must then be refused, with
//! the place this file worked out, and a put that takes #5528's walk must still go in.
//!
//! Every position that decides anything is read at rest by a live sync of the running world and by the log's last body
//! row of every record, which must agree twice ([`rest`]). Rows of a moving body ([`film`]) only describe what
//! happened while a set-in ran. The running ground is read by sending another Soul to the exact point and to a control
//! beside it ([`stands_on`]): a ground built again from the log ([`committed_town`]) is printed, and named as that.
use super::*;
use replica::pose::Frame;
use replica::world_model::show;
use sim::activity::carry::GRIP_REACH;
use sim::activity::carry::grips::{self, Holds};
use sim::ground::HUMAN_RADIUS;
use sim::ground::scene::{cut_at, slot_points, xform_to};

/// The farthest beyond its place a carrier is stepped, µm (`worldd::assembly`'s cap).
const CAP: i64 = 100_000;
/// A body's radius, and two, µm.
const RADIUS: i64 = HUMAN_RADIUS * 1000;
const WIDTH: i64 = 2 * RADIUS;
/// Where the part is set down to be taken again, and the open ground it is then put on, 3 m east of it, µm.
const YARD: (i64, i64) = (56_000_000, -26_000_000);
const GOAL: (i64, i64) = (59_000_000, -26_000_000);
/// The frame's two posts in its own frame (middle x, half x, half z), µm.
const FRAME_POSTS: &[(i64, i64, i64)] = &[(-572_000, 38_000, 38_000), (572_000, 38_000, 38_000)];
/// The timber bent's.
const BENT_POSTS: &[(i64, i64, i64)] = &[(-850_000, 50_000, 50_000), (850_000, 50_000, 50_000)];
/// East, as a direction (1 m long, µm).
const EAST: (i64, i64) = (M, 0);

/// A holder whose one place is in its middle, a kind of this test's own: it has no walk boxes.
const CRADLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:cradle", "owner": "thing",
  "slots": {"frame": {"admits": "thing", "kinds": ["mars:rack_upright"], "most": 1, "at_mm": [0, 100, 0]}},
  "geometry": {"under": "open", "bounds_mm": [1419, 300, 600]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A line that names its test: tests run side by side and their lines are mixed together.
macro_rules! say {
    ($($t:tt)*) => {{
        let name = std::thread::current();
        let name = name.name().and_then(|n| n.rsplit("::").next()).unwrap_or("?").to_owned();
        println!("[{name}] {}", format!($($t)*));
    }};
}

/// Whether the world under test is main's: it has no step.
fn on_main() -> bool {
    std::env::var("STEP_ARM").is_ok_and(|v| v == "main")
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

fn socket_of(w: &Seeded) -> PathBuf {
    w.dir.parent().unwrap().join("s")
}

fn rest(w: &Seeded, bodies: &[Id]) -> Vec<Vec3> {
    rest_on(&w.dir, &socket_of(w), bodies)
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

/// A part in a served world and the crew that carries it: the first Souls its front, back and sides, the others not of
/// it.
struct Crew {
    w: Seeded,
    s: Option<Served>,
    hands: Vec<Hand>,
    bodies: Vec<Id>,
    part: Id,
    posts: &'static [(i64, i64, i64)],
    crew: Id,
    carriers: usize,
    /// The front's and the back's distance at the take, and each side's place by the crew's node, µm.
    span: i64,
}

/// What [`Crew::make`] places with a creator's batches: given the batch (the names it gave), the world and its rules.
type Build<'a> = dyn Fn(&mut PlaceEdit<'_>, &Seeded, &replica::tree::Rules) -> Option<Id> + 'a;

/// A creator's place of a thing of kind `kind` on the ground at (x, z) µm, turned `yaw` mdeg, the batch's name `name`.
fn put_on(
    w: &Seeded,
    rules: &replica::tree::Rules,
    name: u64,
    kind: &str,
    (x, z): (i64, i64),
    yaw: i64,
) -> Op {
    Op::Place {
        name,
        kind: full_kind(rules, kind),
        parent: Ref::Node(w.ground),
        at: Spot {
            slot: None,
            position: Vec3::new(x, 0, z),
            orientation: Quat::from_yaw_mdeg(yaw).unwrap(),
            support: Support::Surface {
                surface: w.ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    }
}

/// How a [`Crew`] is made.
struct Make<'a> {
    tag: &'a str,
    souls: u64,
    /// What is carried, instead of frame A off a stand: its kind, which stands on the ground, and its posts.
    load: Option<(&'a str, &'static [(i64, i64, i64)])>,
    /// How far from the part's middle its front and its back stand to take it, on its line, µm (whole millimetres).
    half: i64,
    /// Where each side carrier stands to take it, from the part's middle, µm.
    sides: &'a [(i64, i64)],
    /// Where the part is set down to be taken again.
    yard: (i64, i64),
    /// More entries (file name, text), and what a creator places before the crew is made: the holder, if one is made.
    entries: &'a [(&'a str, &'a str)],
    build: &'a Build<'a>,
    serve: &'a [&'a str],
}

impl Default for Make<'_> {
    fn default() -> Self {
        Make {
            tag: "",
            souls: 2,
            load: None,
            half: 935_000,
            sides: &[],
            yard: YARD,
            entries: &[],
            build: &|_, _, _| None,
            serve: &[],
        }
    }
}

fn full_kind(rules: &replica::tree::Rules, kind: &str) -> Name {
    let k = rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"));
    Name::new(k).unwrap()
}

impl Crew {
    /// A world with the part standing at [`YARD`], taken by a crew of exact places. Gives the holder made, if any.
    fn make(m: &Make) -> (Crew, Option<Id>) {
        let d = scratch(m.tag);
        let (facts, _) = yard_world(&d);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
        if m.load.is_some_and(|(kind, _)| kind == "mars:timber_bent") {
            // A kind is a part only where another kind's link names it (the bent's is its rail's): the whole family.
            for f in std::fs::read_dir(root.join("carpentry")).unwrap() {
                let f = f.unwrap().path();
                let to = d.join("entries").join(f.file_name().unwrap());
                std::fs::copy(&f, to).unwrap();
            }
        }
        for (file, text) in m.entries {
            std::fs::write(d.join("entries").join(file), text).unwrap();
        }
        let w = seed_entries(&d, &facts, m.souls, (52, -20), Some(&d.join("entries")));
        let (creator_id, actor) = creator(0xa8);
        static_creator(&w, creator_id);
        let socket = d.join("s");
        let s = serve_dir(&w.dir, &socket, m.serve);
        s.line("listening ", 120);
        let (_, rules) = served_copy(&w);
        let mut world = connect_socket(&socket);
        world
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let (mut edits, mut planned) = (0, 0);
        let mut place = |ops: Vec<Op>| loop {
            edits += 1;
            let bytes = edit_batch_intent(&w, actor, edits, planned, ops.clone());
            world
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            world.write_all(&bytes).unwrap();
            let got = socket_answer(&mut world);
            planned = planned.max(got.version);
            if got.reason != "edit.stale" {
                assert_eq!(got.kind, 1, "SETUP: placed: {got:?}");
                return got.names;
            }
        };
        // The part stands in the yard 6 m south of where the crew sets it down, so the ground cut round it there is
        // nowhere near what follows (#5583).
        let first = (m.yard.0, m.yard.1 - 6 * M);
        let (part, posts) = if let Some((kind, posts)) = m.load {
            let op = put_on(&w, &rules, 1, kind, first, 0);
            (place(vec![op])[&1], posts)
        } else {
            let op = put_on(&w, &rules, 1, "mars:frame_stand", first, 0);
            let stand = place(vec![op])[&1];
            let op = upright(&w, &rules, Some((stand, 1)), 0, 0);
            (place(vec![op])[&1], FRAME_POSTS)
        };
        let holder = (m.build)(&mut place, &w, &rules);
        let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let g = w.ground;
        let carriers = 2 + m.sides.len();
        let mid = where_is(&w, part).2;
        let reach = if posts == BENT_POSTS {
            1_350_000
        } else {
            1_000_000
        };
        if plan(v3(m.yard.0, 0, m.yard.1), v3(YARD.0, 0, YARD.1)) > M {
            // From the west the straight way to its east edge runs into it: round its north side first.
            let north = |d: i64| v3(mid.x + d, 0, mid.z + 3 * M);
            go(
                &mut hands,
                g,
                &[(0, north(2 * M)), (1, north(-2 * M))],
                "north of the part",
            );
        }
        go(
            &mut hands,
            g,
            &[(0, on(mid, EAST, reach)), (1, on(mid, EAST, -reach))],
            "to the part's edges",
        );
        // A Soul has no body until its first intent (C3): each of the others walks once, well north of the crew's way.
        for k in 2..hands.len() {
            let to = v3((50 + 2 * k as i64) * M, 0, -17 * M);
            go(&mut hands, g, &[(k, to)], "its first walk");
        }
        let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
        let take = BTreeMap::from([(1, part.to_value())]);
        let crew = crew_of(&w, &mut hands[..2], &bodies);
        let got = hands[0].act("part:take", crew, take.clone());
        assert_eq!(got.kind, 1, "SETUP: taken: {got:?}");
        let mut c = Crew {
            s: Some(s),
            hands,
            bodies,
            part,
            posts,
            crew,
            carriers,
            span: 0,
            w,
        };
        // Carried to the yard by its crew of two, set down and left; then taken by the crew asked for, from exactly
        // where it is asked to stand.
        let at = c.rest();
        c.span = plan(at[0], at[1]);
        let out = at[0].z - FRAME_OUT;
        let half = c.span / 2;
        for to in [
            v3(at[0].x, 0, out),
            v3(m.yard.0 + 4 * M, 0, out),
            v3(m.yard.0 + 4 * M, 0, m.yard.1),
            v3(m.yard.0 + half, 0, m.yard.1),
        ] {
            let end = c.led(to, EAST);
            assert_eq!(end.kind, 1, "SETUP: to the yard: {end:?}");
        }
        c.rest();
        let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "SETUP: set down in the yard: {got:?}");
        c.rest();
        let mid = where_is(&c.w, part).2;
        let mid = v3(whole(mid.x), 0, whole(mid.z));
        if carriers > 2 {
            for h in &mut c.hands[..2] {
                let got = h.act("activity:leave", crew, BTreeMap::new());
                assert_eq!(got.kind, 1, "SETUP: left: {got:?}");
            }
        }
        let far = 1_500_000;
        go(
            &mut c.hands,
            g,
            &[(0, on(mid, EAST, far)), (1, on(mid, EAST, -far))],
            "off its edges",
        );
        for (k, (x, z)) in m.sides.iter().enumerate() {
            let way = v3(mid.x + x, 0, mid.z + z.signum() * 2 * M);
            go(&mut c.hands, g, &[(2 + k, way)], "beside the part");
        }
        if carriers > 2 {
            c.crew = crew_of(&c.w, &mut c.hands[..carriers], &c.bodies);
        }
        c.exactly(0, v3(mid.x + m.half, 0, mid.z));
        c.exactly(1, v3(mid.x - m.half, 0, mid.z));
        for (k, (x, z)) in m.sides.iter().enumerate() {
            c.exactly(2 + k, v3(mid.x + x, 0, mid.z + z));
        }
        let at = c.rest();
        c.span = plan(at[0], at[1]);
        assert!(
            (c.span - 2 * m.half).abs() <= 4,
            "SETUP: the span {}",
            c.span
        );
        let crew = c.crew;
        let got = c.hands[0].act("part:take", crew, take);
        assert_eq!(got.kind, 1, "SETUP: taken again: {got:?}");
        let now = c.rest();
        say!(
            "taken with the two {} µm apart; carriers at {:?}",
            c.span,
            &now[..carriers]
        );
        (c, holder)
    }

    /// Every Soul's body at rest.
    fn rest(&self) -> Vec<Vec3> {
        rest(&self.w, &self.bodies)
    }

    /// The front's crew walk to `to`, the load's heading `dir`, its back the span behind: its end.
    fn led(&mut self, to: Vec3, dir: (i64, i64)) -> Got {
        let back = on(to, dir, -self.span);
        self.hands[0].send("eden:walk", self.w.ground, heading_walk(to, back));
        socket_end(&mut self.hands[0].s)
    }

    /// Soul `k` walks to exactly `to` (whole millimetres), or fails the setup. A walk goes about 70 mm a tick and ends
    /// within 50 mm of its point; a leg of more than 50 and less than 70 mm is one tick's step, which ends on it.
    fn exactly(&mut self, k: usize, to: Vec3) {
        let to = v3(whole(to.x), 0, whole(to.z));
        let g = self.w.ground;
        let from = self.rest()[k];
        let far = plan(from, to);
        if far > 320_000 {
            let near = v3(
                to.x + ((from.x - to.x) as i128 * 300_000 / far as i128) as i64,
                0,
                to.z + ((from.z - to.z) as i128 * 300_000 / far as i128) as i64,
            );
            go(&mut self.hands, g, &[(k, near)], "0.3 m off its point");
        }
        let from = self.rest()[k];
        let legs = plan(from, to) / 65_000 + 1;
        for n in 1..=legs {
            let at = |a: i64, b: i64| whole(a + (b - a) * n / legs);
            go(
                &mut self.hands,
                g,
                &[(k, v3(at(from.x, to.x), 0, at(from.z, to.z)))],
                "a leg to its point",
            );
            self.rest();
        }
        let there = self.rest()[k];
        assert!(
            plan(there, to) <= 2,
            "SETUP: Soul {k}, sent to {to:?}, is at {there:?}"
        );
    }

    /// Whether the running ground holds a body at `p`, by a real walk: Soul `k` is sent there by legs from `from` and
    /// to a control 0.6 m back toward `from`. A point is rounded to the millimetre a walk ends on, toward `near` (the
    /// part), so never to easier ground. `Err` says why there is no reading; the Soul goes back to `from` after.
    fn stands_on(&mut self, k: usize, p: Vec3, near: Vec3, from: Vec3) -> Result<bool, String> {
        let toward = |v: i64, n: i64| {
            if n >= v {
                v.div_euclid(1000) * 1000 + if v.rem_euclid(1000) > 0 { 1000 } else { 0 }
            } else {
                v.div_euclid(1000) * 1000
            }
        };
        let to = v3(toward(p.x, near.x), 0, toward(p.z, near.z));
        let g = self.w.ground;
        let far = plan(from, to).max(1);
        let back = |d: i64| {
            let k = |a: i64, b: i64| whole(a + ((b - a) as i128 * d as i128 / far as i128) as i64);
            v3(k(to.x, from.x), 0, k(to.z, from.z))
        };
        self.hands[k].walk_to(g, from);
        let got = socket_end(&mut self.hands[k].s);
        if got.kind != 1 {
            return Err(format!("not at its start: {got:?}"));
        }
        self.hands[k].walk_to(g, back(600_000));
        let got = socket_end(&mut self.hands[k].s);
        if got.kind != 1 {
            return Err(format!("the control does not hold: {got:?}"));
        }
        let mut at = self.rest()[k];
        let legs = plan(at, to) / 65_000 + 1;
        let first = at;
        for n in 1..=legs {
            let leg = |a: i64, b: i64| whole(a + (b - a) * n / legs);
            self.hands[k].walk_to(g, v3(leg(first.x, to.x), 0, leg(first.z, to.z)));
            let got = socket_end(&mut self.hands[k].s);
            at = self.rest()[k];
            if got.kind != 1 {
                say!(
                    "the running ground by Soul {k}'s walk: {to:?} NOT reached, {} µm short: {got:?}",
                    plan(at, to)
                );
                break;
            }
        }
        let holds = plan(at, to) <= 2;
        self.hands[k].walk_to(g, from);
        let got = socket_end(&mut self.hands[k].s);
        if got.kind != 1 {
            return Err(format!("Soul {k} could not go back: {got:?}"));
        }
        Ok(holds)
    }

    /// The crew's node where its set-in ends: its place and turn, as [`worldd::assembly::Assembly::put`] works them
    /// out, so that the part lands as it is held.
    fn end_node(&self, goes: &Goes) -> (Vec3, Quat) {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let h = t.handle(self.part).unwrap();
        let n = t.node(h).unwrap();
        assert_eq!(n.parent(), Some(self.crew), "SETUP: the crew holds it");
        let held = n.place().unwrap();
        let x = xform_to(
            t,
            t.handle(goes.node).unwrap(),
            t.handle(self.w.ground).unwrap(),
        )
        .unwrap();
        let q = x.rot.then(conj(held.orientation)).unwrap();
        let o = q.rotate(held.position).unwrap();
        (v3(goes.at.x - o.x, 0, goes.at.z - o.z), q)
    }

    /// The front's and the back's places where the part goes; no result when the part is held tilted ([`two_places`]).
    fn places(&self, goes: &Goes) -> [Vec3; 2] {
        let (p, q) = self.end_node(goes);
        two_places(p, q, self.span).unwrap_or_else(|| {
            panic!(
                "NO RESULT: the places of the two, {} µm apart at the take, are not that far apart on the plan: the \
                 part is held tilted ({q:?})",
                self.span
            )
        })
    }

    /// Where each carrier holds the part, in the part's frame, as the world says it now.
    fn grips(&self) -> BTreeMap<Id, Vec3> {
        let (copy, _) = served_copy(&self.w);
        worldd::engine::holds_on(copy.tree(), self.crew)
            .expect("the crew's holds")
            .holds
            .iter()
            .map(|h| (h.body, h.middle()))
            .collect()
    }
}

/// How far off its length a place's offset may come out on the plan, µm: past it, the part is held tilted.
const TILT: i64 = 5;

/// A place's offset (x, z) from the crew's node, turned by `q`, on the plan: none when it is not as long there as it
/// was, as with a part held tilted, whose offset has gone partly into its height.
fn flat(q: Quat, (x, z): (i64, i64)) -> Option<Vec3> {
    let o = q.rotate(Vec3::new(x, 0, z)).ok()?;
    let long = |x: i64, z: i64| plan(v3(x, 0, z), v3(0, 0, 0));
    ((long(o.x, o.z) - long(x, z)).abs() <= TILT).then(|| v3(o.x, 0, o.z))
}

/// The front's and the back's places by the crew's node at `p`, turned `q`, `span` apart at their take: none when they
/// are not that far apart on the plan. A part tilted about the line between the two is not seen here, and moves neither
/// place; a side carrier's own offset is asked the same ([`flat`]).
fn two_places(p: Vec3, q: Quat, span: i64) -> Option<[Vec3; 2]> {
    let (a, b) = (flat(q, (span / 2, 0))?, flat(q, (-(span / 2), 0))?);
    let two = [a, b].map(|o| v3(p.x + o.x, 0, p.z + o.z));
    ((plan(two[0], two[1]) - span).abs() <= TILT).then_some(two)
}

/// The place helper's known answer: a part turned on the ground has its places the span apart; one held lying, or a
/// degree off upright, has no result.
#[test]
fn step_known_tilted_part_has_no_places() {
    let node = v3(59_000_000, 0, -26_000_000);
    let span = 1_870_000;
    for yaw in [0, 30_000, 90_000, 271_000] {
        let q = Quat::from_yaw_mdeg(yaw).unwrap();
        let two = two_places(node, q, span).expect("upright");
        assert!(
            (plan(two[0], two[1]) - span).abs() <= TILT,
            "{yaw}: {two:?}"
        );
        assert!(flat(q, (400_000, 345_000)).is_some(), "upright: {yaw}");
    }
    for mdeg in [1_000, 10_000, 90_000] {
        // The same turn about z (its front goes up or down) and about x (the line between the two).
        let [w, _, turn, _] = Quat::from_yaw_mdeg(mdeg).unwrap().parts();
        let about_z = Quat::new(w, 0, 0, turn).unwrap();
        assert_eq!(two_places(node, about_z, span), None, "{mdeg} about z");
        let about_x = Quat::new(w, turn, 0, 0).unwrap();
        assert!(
            two_places(node, about_x, span).is_some(),
            "{mdeg} about their line moves neither place"
        );
        assert_eq!(
            flat(about_x, (400_000, 345_000)),
            None,
            "{mdeg} about x: a side's"
        );
    }
    say!(
        "KNOWN TILT: upright has places; tilted about z has none; tilted about x keeps both places, and a side's \
         offset has none"
    );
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

/// A put's place: the node and slot (or the point on the ground), and the point itself on the ground.
#[derive(Clone, Copy, Debug)]
struct Goes {
    node: Id,
    slot: Option<u64>,
    at: Vec3,
}

impl Goes {
    fn params(&self) -> BTreeMap<u64, Value> {
        match self.slot {
            Some(k) => into_slot(self.node, k),
            None => BTreeMap::from([
                (1, self.node.to_value()),
                (
                    3,
                    Value::Array(vec![int(self.at.x), int(0), int(self.at.z)]),
                ),
            ]),
        }
    }

    /// Whether a body at `p` is inside the ground `part` is cut round where it goes, by the engine's own check.
    fn cuts(&self, w: &Seeded, part: Id, p: Vec3) -> bool {
        let (copy, _) = served_copy(w);
        let to = Frame {
            node: self.node,
            slot: self.slot,
        };
        let place = if self.slot.is_some() {
            Vec3::ZERO
        } else {
            self.at
        };
        let turn = Quat::IDENTITY;
        cut_at(
            copy.tree(),
            w.ground,
            part,
            to,
            place,
            turn,
            HUMAN_RADIUS,
            p,
        )
        .unwrap()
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

/// What the world's own entries say of `bodies`: the moves (each event whose moved body is one of them, with the entry's
/// node, time and every field), and what is recorded but is no move (make-way and a shoulder turn, whoever they name).
/// A step aside's moved body is its field 3, not its field 1 (the walker it made way for), and its entry is on that
/// body: one that is not is refused, whoever it names (`worldd::unstick::entry`). The others' moved body is field 1.
fn world_moves<'a>(
    effects: impl Iterator<Item = &'a replica::effects::Effect>,
    bodies: &[Id],
) -> Result<(Vec<String>, Vec<String>), String> {
    let (mut moves, mut noted) = (Vec::new(), Vec::new());
    for e in effects {
        for ev in e.events.iter().flatten() {
            let id = |k: u64| {
                let v = ev.fields.get(&k);
                v.and_then(|v| replica::effects::read_id(v).ok())
            };
            let said = format!(
                "{} on {} at {} µs: {:?}",
                ev.name.as_str(),
                show(e.envelope.node),
                e.envelope.at,
                ev.fields
            );
            let moved = match ev.name.as_str() {
                "souls:step-aside" => {
                    let moved = id(3);
                    if moved != Some(e.envelope.node) {
                        return Err(format!(
                            "a step aside whose field 3 is not its node: {said}"
                        ));
                    }
                    moved
                }
                "souls:walk-out" | "souls:walked-out" | worldd::unstick::RESTARTED => id(1),
                "souls:make-way" | "souls:shoulder-turn" => {
                    noted.push(said);
                    continue;
                }
                _ => continue,
            };
            let moved = moved.ok_or_else(|| format!("a move that names no body: {said}"))?;
            if bodies.contains(&moved) {
                moves.push(format!("{} moved: {said}", show(moved)));
            }
        }
    }
    Ok((moves, noted))
}

/// Each move by the world ([`world_moves`]) of one of `bodies` from part `from` of `dir`'s log on. What is recorded and
/// is no move is said.
fn moved_by_world(dir: &Path, from: usize, bodies: &[Id]) -> Vec<String> {
    let parts = all_parts(dir);
    let effects = parts[from.min(parts.len())..]
        .iter()
        .flat_map(|p| p.effects.iter());
    let (moves, noted) = world_moves(effects, bodies).unwrap_or_else(|e| panic!("NO RESULT: {e}"));
    if !noted.is_empty() {
        say!("recorded, not moves: {noted:?}");
    }
    moves
}

/// The reader's known answer, on entries the engine's own functions make, and one made wrong by hand.
#[test]
fn step_known_reader_of_the_worlds_moves() {
    use sim::unstick::{Record, Rung};
    let [walker, body, ground] = [0x11, 0x12, 0x13].map(|n| creator(n).0);
    let (a, b) = (v3(1, 0, 2), v3(3, 0, 4));
    let rung = |who: Id, rung: Rung| {
        worldd::unstick::entry(&Record {
            at: 7,
            who,
            order: who,
            rung,
        })
    };
    let read = |e: &replica::effects::Effect, of: Id| {
        world_moves([e].into_iter(), &[of]).map(|(m, n)| (m.len(), n.len()))
    };
    let aside = worldd::unstick::stepped_aside(7, walker, body, ground, a, b);
    // The body moved, whose walker is not in the list; and the walker, who did not move.
    assert_eq!(read(&aside, body), Ok((1, 0)), "its moved body is field 3");
    assert_eq!(read(&aside, walker), Ok((0, 0)), "its walker did not move");
    let mut wrong = aside.clone();
    wrong.envelope.node = walker;
    for of in [walker, body, ground] {
        assert!(read(&wrong, of).is_err(), "its node is not its field 3");
    }
    let mut wrong = aside.clone();
    wrong.events.as_mut().unwrap()[0].fields.remove(&3);
    assert!(read(&wrong, body).is_err(), "it names no moved body");
    for (e, noted) in [
        (rung(walker, Rung::MakeWay { to: body }), 1),
        (rung(walker, Rung::Shoulder), 1),
        (rung(walker, Rung::Reroute), 0),
    ] {
        assert_eq!(read(&e, walker), Ok((0, noted)), "no move: {e:?}");
        assert_eq!(read(&e, body), Ok((0, noted)), "no move: {e:?}");
    }
    let out = Rung::WalkOut {
        node: ground,
        from: a,
        to: b,
    };
    for e in [
        rung(body, out),
        rung(body, Rung::WalkedOut { at: b }),
        worldd::unstick::restarted(7, body, "resume-placed", ground, a, b),
    ] {
        assert_eq!(read(&e, body), Ok((1, 0)), "a move of field 1: {e:?}");
        assert_eq!(read(&e, walker), Ok((0, 0)), "of nobody else: {e:?}");
    }
    say!("KNOWN READER: every made-up entry was read as it should be");
}

/// A set-in's own words (`souls:carry-track`): its track begins; its part is seated.
const FIT: &str = "souls:fit";
const FITTED: &str = "souls:fitted";

/// Crew `crew`'s phases from part `from` of the log on, as its tracks (`souls:carry-track`) and its holds
/// (`souls:carry-grips`) say them: which part said each.
fn phases(dir: &Path, crew: Id, from: usize) -> Vec<(usize, String)> {
    all_parts(dir)
        .iter()
        .enumerate()
        .skip(from)
        .flat_map(|(n, p)| {
            p.effects
                .iter()
                .flat_map(|e| e.events.iter().flatten())
                .filter(|ev| ev.fields.get(&1) == Some(&crew.to_value()))
                .filter_map(|ev| match (ev.name.as_str(), ev.fields.get(&3)) {
                    ("souls:carry-track", Some(Value::Text(t))) => Some(t.as_str().to_owned()),
                    (grips::GRIPS, _) => {
                        Holds::read(&Value::Map(ev.fields.clone())).map(|h| h.phase)
                    }
                    _ => None,
                })
                .map(|phase| (n, phase))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// What the log's every record says of `bodies` part by part, from part `from` on: each one's place after it. Rows of
/// moving bodies: only ever printed, or compared between the two products.
fn film(dir: &Path, from: usize, bodies: &[Id]) -> Vec<(usize, Vec<Vec3>)> {
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut out = Vec::new();
    for (n, p) in all_parts(dir).iter().enumerate() {
        at.extend(rows_of(p));
        if n + 1 >= from
            && let Some(all) = bodies
                .iter()
                .map(|b| at.get(b).copied())
                .collect::<Option<Vec<Vec3>>>()
        {
            out.push((n, all));
        }
    }
    out
}

/// How a put ended: refused before anyone moved, seated, or refused at its commit and the part brought back.
#[derive(Debug, PartialEq, Eq)]
enum End {
    Refused,
    Seated,
    Back,
}

/// After a put: everyone stands clear of every post of the part and of each other, can be stood beside, and walks 1 m.
/// The running ground is read last, by Soul `prober`'s walks to where each stood and to a control. Says what it read;
/// the faults it found.
fn everyone_is_free(c: &mut Crew, goes: &Goes, who: &[usize], prober: usize) -> Vec<String> {
    let mut faults = Vec::new();
    let all = c.rest();
    let g = c.w.ground;
    let (copy, rules) = served_copy(&c.w);
    let town = committed_town(&copy, rules, g);
    let held = where_is(&c.w, c.part).0 == Some(c.crew);
    for &k in who {
        let posts = off_posts(&c.w, c.part, c.posts, all[k]);
        let near = who
            .iter()
            .filter(|o| **o != k)
            .map(|o| plan(all[k], all[*o]))
            .min();
        let rebuilt = town.surfaces[&g].holds([all[k].x, all[k].z]);
        say!(
            "Soul {k} at rest {:?}: {} µm from the put's middle, {posts:?} µm from its posts, {near:?} µm from the \
             nearest other; ground built again from the log (not the running one) holds it: {rebuilt}",
            all[k],
            plan(all[k], goes.at)
        );
        if !held && posts.is_some_and(|d| d < RADIUS) {
            faults.push(format!("Soul {k} is in a post: {posts:?} µm from it"));
        }
    }
    // Each walks 1 m, away from the middle, unless it still holds the part.
    let mut off = all.clone();
    if held {
        let crew = c.crew;
        let got = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
        say!("the part is still held: the front sets it down: {got:?}");
        if got.kind != 1 {
            faults.push(format!("the part could not be set down: {got:?}"));
        }
        c.rest();
    }
    for &k in who {
        if k < c.carriers {
            let crew = c.crew;
            let got = c.hands[k].act("activity:leave", crew, BTreeMap::new());
            say!("Soul {k} leaves its crew: {} {}", got.kind, got.reason);
        }
    }
    for &k in who {
        let here = c.rest()[k];
        let d = plan(here, goes.at).max(1);
        let m = |a: i64, b: i64| a + ((a - b) as i128 * M as i128 / d as i128) as i64;
        let to = v3(m(here.x, goes.at.x), 0, m(here.z, goes.at.z));
        c.hands[k].walk_to(g, to);
        let got = socket_end(&mut c.hands[k].s);
        off[k] = c.rest()[k];
        let went = plan(here, off[k]);
        say!(
            "Soul {k} walks 1 m: {} {} {}; {went} µm",
            got.kind,
            got.reason,
            got.detail
        );
        if got.kind != 1 || went < 900_000 {
            faults.push(format!("Soul {k} went {went} µm of 1 m: {got:?}"));
        }
    }
    // Out of the prober's way, then it stands where each of them stood.
    for &k in who {
        let d = plan(off[k], goes.at).max(1);
        let m = |a: i64, b: i64| a + ((a - b) as i128 * 2 * M as i128 / d as i128) as i64;
        let to = v3(m(off[k].x, goes.at.x), 0, m(off[k].z, goes.at.z));
        c.hands[k].walk_to(g, to);
        socket_end(&mut c.hands[k].s);
    }
    for &k in who {
        let p = all[k];
        let d = plan(p, goes.at).max(1);
        let m = |a: i64, b: i64| a + ((a - b) as i128 * 1_400_000 / d as i128) as i64;
        let from = v3(whole(m(p.x, goes.at.x)), 0, whole(m(p.z, goes.at.z)));
        match c.stands_on(prober, p, goes.at, from) {
            Ok(true) => say!("RUNNING GROUND holds where Soul {k} stood, and the control"),
            Ok(false) => {
                say!("RUNNING GROUND does not hold where Soul {k} stood; the control holds");
                faults.push(format!("where Soul {k} stood is not running ground"));
            }
            Err(e) => say!("NO READING of where Soul {k} stood: {e}"),
        }
    }
    // The frame seated or set down, a point inside its cut is not ground, if the running ground was cut again.
    let inside = v3(whole(goes.at.x + c.posts[1].0), 0, whole(goes.at.z));
    let from = v3(inside.x, 0, inside.z + 2 * M);
    match c.stands_on(prober, inside, goes.at, from) {
        Ok(h) => say!("RUNNING GROUND holds the middle of the part's east post: {h}"),
        Err(e) => say!("NO READING of the part's east post: {e}"),
    }
    faults
}

/// The crew carries its part so that its front stands exactly `feet` µm from where it goes, on the line `dir`: the
/// place, each carrier at rest, and the places the engine will give the front and the back.
fn at_the_point(c: &mut Crew, feet: i64) -> (Goes, Vec<Vec3>, [Vec3; 2]) {
    let end = c.led(v3(GOAL.0 + c.span / 2, 0, GOAL.1), EAST);
    assert_eq!(end.kind, 1, "SETUP: carried to where it goes: {end:?}");
    let at = c.rest();
    let goes = Goes {
        node: c.w.ground,
        slot: None,
        at: v3(at[0].x - feet, 0, at[0].z),
    };
    let places = c.places(&goes);
    (goes, at, places)
}

/// Every carrier stands on the world's open ground, where alone a step is taken: its kind, and each body's last row.
fn on_open_ground(c: &Crew) {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let ground = t.node(t.handle(c.w.ground).unwrap()).unwrap();
    let plain = replica::world_model::plain(ground.kind().as_str());
    assert_eq!(plain, sim::ground::scene::GROUND, "SETUP: the open ground");
    let mut on = BTreeMap::new();
    for part in all_parts(&c.w.dir) {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                on.insert(b, (pose.frame.node, pose.frame.slot));
            }
        }
    }
    let carriers: Vec<_> = c.bodies[..c.carriers].iter().map(|b| on.get(b)).collect();
    say!(
        "the carriers stand on {carriers:?}; the open ground is {:?} ({plain})",
        c.w.ground
    );
    assert!(
        carriers.iter().all(|f| *f == Some(&(c.w.ground, None))),
        "SETUP: a carrier is not on the open ground: {carriers:?}"
    );
}

/// Says how the front and the back stand to the put; whether one's feet and place are both inside (it needs a step),
/// and whether one's feet are inside and its place clear (it takes #5528's walk).
fn needs(c: &Crew, goes: &Goes, at: &[Vec3], places: &[Vec3; 2]) -> (bool, bool) {
    on_open_ground(c);
    let (mut step, mut walk) = (false, false);
    for k in 0..2 {
        let (f, p) = (
            goes.cuts(&c.w, c.part, at[k]),
            goes.cuts(&c.w, c.part, places[k]),
        );
        say!(
            "carrier {k}: feet {:?}, {} µm out, in the cut: {f}; its place {:?}, {} µm out, in the cut: {p}",
            at[k],
            plan(at[k], goes.at),
            places[k],
            plan(places[k], goes.at)
        );
        step |= f && p;
        walk |= f && !p;
    }
    (step, walk)
}

/// A refusal that names a carrier's place names the one worked out here, to the millimetre it is printed to.
fn place_as_said(c: &Crew, got: &Got, places: &[Vec3]) {
    let Some((_, said)) = got.detail.split_once("its place ") else {
        panic!("the refusal names no place: {got:?}");
    };
    let k = (0..places.len())
        .find(|k| got.detail.starts_with(&format!("{} ", show(c.bodies[*k]))))
        .expect("names a carrier");
    let mm = |v: i64| {
        format!(
            "{}{}.{:03}",
            if v < 0 { "-" } else { "" },
            v.abs() / M,
            v.abs() % M / 1000
        )
    };
    let mine = format!("{},{} m", mm(places[k].x), mm(places[k].z));
    say!(
        "PLACE carrier {k}: worked out {:?}, printed as {mine}; the engine says {said}",
        places[k]
    );
    assert!(
        said.starts_with(&mine),
        "NO RESULT: the engine's place is {said}, not {mine}"
    );
}

/// On main a put that needs the step is refused three times over, moves nobody, and names the place worked out here.
fn main_refuses(c: &mut Crew, goes: &Goes, at: &[Vec3], places: &[Vec3]) {
    for round in 0..3 {
        let crew = c.crew;
        let got = c.hands[0].act("part:put", crew, goes.params());
        say!("MAIN round {round}: {got:?}");
        no_next(c, goes, &got);
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, "site.occupied"),
            "main: {got:?}"
        );
        place_as_said(c, &got, places);
        assert_eq!(
            &c.rest()[..c.carriers],
            &at[..c.carriers],
            "main moves nobody"
        );
    }
}

/// Whether `got` is a put refused `edit.would-bury` that names no next (a fault, whatever follows): then the answer,
/// where everyone is, and what one more put and one set-down are answered are said. Neither is a way out that the
/// refusal names.
fn no_next(c: &mut Crew, goes: &Goes, got: &Got) -> bool {
    if got.kind == 1 || got.reason != "edit.would-bury" || got.detail.contains("next:") {
        return false;
    }
    let product = if on_main() { "main's" } else { "the branch's" };
    let held = where_is(&c.w, c.part).0 == Some(c.crew);
    say!(
        "NO NEXT on {product} product: {got:?}; its crew holds the part: {held}; bodies {:?} at {:?}",
        c.bodies,
        c.rest()
    );
    let crew = c.crew;
    let again = c.hands[0].act("part:put", crew, goes.params());
    say!(
        "NO NEXT, the same put once more: {again:?}; everyone at {:?}",
        c.rest()
    );
    let down = c.hands[0].act("carry:set-down", crew, BTreeMap::new());
    say!(
        "NO NEXT, a set-down once: {down:?}; everyone at {:?}",
        c.rest()
    );
    true
}

/// On the branch the put goes in: each carrier clear of the cut, in reach of its hold, at most [`CAP`] from its place,
/// two radii from the others; whoever needed the step moved. Gives how far each walked.
fn steps_in(c: &mut Crew, goes: &Goes, at: &[Vec3], places: &[Vec3]) -> Vec<i64> {
    let held = c.grips();
    let middle = c.end_node(goes).0;
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, goes.params());
    say!("the put: {got:?}");
    no_next(c, goes, &got);
    assert_eq!(got.kind, 1, "put: {got:?}");
    let after = c.rest();
    assert_eq!(where_is(&c.w, c.part).0, Some(goes.node), "in its place");
    let (copy, rules) = served_copy(&c.w);
    let t = copy.tree();
    let x = xform_to(t, t.handle(c.part).unwrap(), t.handle(c.w.ground).unwrap()).unwrap();
    let town = committed_town(&copy, rules, c.w.ground);
    let mut walked = Vec::new();
    for k in 0..c.carriers {
        let p = after[k];
        let hold = held
            .get(&c.bodies[k])
            .map(|h| plan(p, x.point(*h).unwrap()));
        say!(
            "carrier {k}: from {:?} to {p:?}, {} µm; {} µm from the middle, {:?} µm from its place, {hold:?} µm from \
             its hold; ground built again from the log holds it: {}",
            at[k],
            plan(at[k], p),
            plan(p, goes.at),
            places.get(k).map(|q| plan(*q, p)),
            town.surfaces[&c.w.ground].holds([p.x, p.z])
        );
        walked.push(plan(at[k], p));
        assert!(!goes.cuts(&c.w, c.part, p), "carrier {k} is clear: {p:?}");
        assert!(
            hold.is_some_and(|h| h <= GRIP_REACH),
            "carrier {k} reaches its hold: {hold:?}"
        );
        let stepped = goes.cuts(&c.w, c.part, at[k])
            && places.get(k).is_some_and(|q| goes.cuts(&c.w, c.part, *q));
        if stepped {
            assert!(p != at[k], "carrier {k} moved");
            // The rule tries every 10 mm out from its place first, and from where it would stand only when none of
            // those will do: its end point is on one base's line, and the cap counts from that base only.
            let bases = [
                ("its place", places[k]),
                ("its feet, as no point out from its place would do", at[k]),
            ];
            let used: Vec<_> = bases
                .iter()
                .filter_map(|(name, base)| {
                    let far = plan(*base, middle).max(1);
                    let n = (1..=CAP / 10_000).find(|n| {
                        let out = |v: i64| {
                            (i128::from(v) * i128::from(n * 10_000) / i128::from(far)) as i64
                        };
                        let q = v3(
                            base.x + out(base.x - middle.x),
                            0,
                            base.z + out(base.z - middle.z),
                        );
                        plan(q, p) <= 5
                    })?;
                    Some((*name, *base, n))
                })
                .collect();
            say!(
                "BASE carrier {k}, worked out by this test (the engine does not say it): {used:?}; {} µm from its \
                 place, {} µm from its feet",
                plan(p, places[k]),
                plan(p, at[k])
            );
            let [(_, base, _)] = used[..] else {
                panic!(
                    "NO RESULT: carrier {k} ends at {p:?}, a step out from {} of its bases: {used:?}",
                    used.len()
                );
            };
            assert!(plan(p, base) <= CAP, "carrier {k} within the cap");
        }
        for o in 0..k {
            assert!(
                plan(p, after[o]) >= WIDTH,
                "carriers {o} and {k} are apart: {}",
                plan(p, after[o])
            );
        }
    }
    let said = moved_by_world(&c.w.dir, mark, &c.bodies);
    say!("rescues seen since the put (none is not proof of ground): {said:?}");
    assert!(said.is_empty(), "the world moved someone: {said:?}");
    walked
}

// ---- 3. Turned crews, side carriers, steps of different lengths, and a part that is not a rack's. ----

/// A crew turned by `yaw` mdeg (its line `dir`) into a holder's middle place turned as much.
fn turned(tag: &str, yaw: i64, dir: (i64, i64)) {
    let (mut c, holder) = Crew::make(&Make {
        tag,
        souls: 3,
        half: 935_000,
        entries: &[("yard_cradle.json", CRADLE)],
        build: &|place, w, rules| {
            Some(place(vec![put_on(w, rules, 1, "yard:cradle", GOAL, yaw)])[&1])
        },
        ..Make::default()
    });
    let holder = holder.unwrap();
    let (slot, p) = {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        slot_points(t, t.handle(holder).unwrap(), t.handle(c.w.ground).unwrap()).unwrap()[0]
    };
    let goes = Goes {
        node: holder,
        slot: Some(slot),
        at: v3(p.x, 0, p.z),
    };
    // 3 mm on from its place, so that its feet and its place are two bases, not one.
    let end = c.led(on(goes.at, dir, c.span / 2 + 3_000), dir);
    assert_eq!(end.kind, 1, "SETUP: carried to the holder: {end:?}");
    let at = c.rest();
    let places = c.places(&goes);
    let (step, _) = needs(&c, &goes, &at, &places);
    assert!(step, "SETUP: it needs a step");
    if on_main() {
        return main_refuses(&mut c, &goes, &at, &places);
    }
    steps_in(&mut c, &goes, &at, &places);
    let faults = everyone_is_free(&mut c, &goes, &[0, 1], 2);
    assert!(faults.is_empty(), "{faults:?}");
}

#[test]
fn step_proof_a_crew_turned_30_degrees() {
    // The world's x axis turned by +30 degrees about y: (cos, -sin).
    turned("p12t30", 30_000, (866_025, -500_000));
}

#[test]
fn step_proof_a_crew_turned_90_degrees() {
    turned("p12t90", 90_000, (0, -M));
}

/// Both carriers need a step and their steps differ: the point is 15 mm off their middle.
#[test]
fn step_proof_two_steps_of_different_lengths() {
    let (mut c, _) = Crew::make(&Make {
        tag: "p12diff",
        souls: 3,
        half: 922_000,
        ..Make::default()
    });
    let (goes, at, places) = at_the_point(&mut c, 907_000);
    let (step, _) = needs(&c, &goes, &at, &places);
    assert!(step, "SETUP: it needs a step");
    for k in 0..2 {
        assert!(
            goes.cuts(&c.w, c.part, at[k]) && goes.cuts(&c.w, c.part, places[k]),
            "SETUP: carrier {k} needs a step"
        );
    }
    if on_main() {
        return main_refuses(&mut c, &goes, &at, &places);
    }
    let walked = steps_in(&mut c, &goes, &at, &places);
    assert!(
        (walked[0] - walked[1]).abs() >= 10_000,
        "their steps differ: {walked:?}"
    );
    let faults = everyone_is_free(&mut c, &goes, &[0, 1], 2);
    assert!(faults.is_empty(), "{faults:?}");
}

/// A standing panel, a kind of this test's own: the library frame's entry with a third grip. A frame has two grips, so
/// a crew of three is refused its take (`carry-crew-too-large`).
fn panel() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let text = std::fs::read_to_string(root.join("construction/rack_upright.json")).unwrap();
    let mut e = json::parse(&text).unwrap();
    *field(&mut e, "kind") = json::Value::s("yard:panel");
    let json::Value::Obj(points) = field(&mut e, "points") else {
        panic!("the frame's points")
    };
    let grip = r#"{"role": "grip", "at_mm": [0, 1219, 0]}"#;
    points.push(("grip_mid".into(), json::parse(grip).unwrap()));
    e.to_json()
}

/// The library beam's entry as a kind of this test's own whose link names the panel, so that the panel is a part.
/// Nothing places one.
fn panel_beam() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let text = std::fs::read_to_string(root.join("construction/rack_beam.json")).unwrap();
    let mut e = json::parse(&text).unwrap();
    *field(&mut e, "kind") = json::Value::s("yard:panel_beam");
    let joint = field(field(&mut e, "links"), "joint");
    *field(joint, "from") = json::Value::s("yard:panel");
    e.to_json()
}

/// A crew of three, only its side carrier inside the cut: the front and the back stand 1 m out, the side by a post.
#[test]
fn step_proof_a_side_carrier() {
    let side = (400_000, 345_000);
    let (panel, beam) = (panel(), panel_beam());
    let (mut c, _) = Crew::make(&Make {
        tag: "p12side",
        souls: 4,
        load: Some(("yard:panel", FRAME_POSTS)),
        entries: &[("yard_panel.json", &panel), ("yard_panel_beam.json", &beam)],
        half: 1_000_000,
        sides: &[side],
        ..Make::default()
    });
    let (goes, at, places) = at_the_point(&mut c, 1_003_000);
    // A side's place is where it stood at the take, by the crew's node.
    let (p, q) = c.end_node(&goes);
    let o = flat(q, side).expect("NO RESULT: the part is held tilted");
    let its = v3(p.x + o.x, 0, p.z + o.z);
    let (step, _) = needs(&c, &goes, &at, &places);
    assert!(!step, "SETUP: the front and the back need no step");
    let (f, s) = (goes.cuts(&c.w, c.part, at[2]), goes.cuts(&c.w, c.part, its));
    say!(
        "the side: feet {:?}, in the cut: {f}; its place {its:?}, in the cut: {s}",
        at[2]
    );
    assert!(f && s, "SETUP: the side needs a step");
    let all = [places[0], places[1], its];
    if on_main() {
        return main_refuses(&mut c, &goes, &at, &all);
    }
    steps_in(&mut c, &goes, &at, &all);
    let faults = everyone_is_free(&mut c, &goes, &[0, 1, 2], 3);
    assert!(faults.is_empty(), "{faults:?}");
}

/// A timber bent, which is not a rack's part, its posts 1.8 m apart over their outsides, at a point.
#[test]
fn step_proof_a_timber_bent() {
    let (mut c, _) = Crew::make(&Make {
        tag: "p12bent",
        souls: 3,
        load: Some(("mars:timber_bent", BENT_POSTS)),
        half: 1_225_000,
        ..Make::default()
    });
    let (goes, at, places) = at_the_point(&mut c, 1_228_000);
    let (step, _) = needs(&c, &goes, &at, &places);
    assert!(step, "SETUP: it needs a step");
    if on_main() {
        return main_refuses(&mut c, &goes, &at, &places);
    }
    steps_in(&mut c, &goes, &at, &places);
    let faults = everyone_is_free(&mut c, &goes, &[0, 1], 2);
    assert!(faults.is_empty(), "{faults:?}");
}

// ---- 4. What a put that tries points costs. ----

/// A trestle and its rail, not a rack's (as `step_out.rs` has them): the rail, 0.7 m up, has no walk boxes.
const TRESTLE: &str = r#"{"format": "souls-entry/1", "kind": "yard:trestle", "owner": "thing",
  "slots": {"rail": {"admits": "thing", "kinds": ["yard:rail"], "most": 1, "at_mm": [0, 700, 0]}},
  "geometry": {"under": "open", "bounds_mm": [120, 900, 2620],
               "solids_mm": [[0, -1250, 60, 60, 0, 0, 900], [0, 1250, 60, 60, 0, 0, 900]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;
const RAIL: &str = r#"{"format": "souls-entry/1", "kind": "yard:rail", "owner": "thing",
  "points": {"grip_l": {"role": "grip", "at_mm": [0, 30, -1000]}, "grip_r": {"role": "grip", "at_mm": [0, 30, 1000]}},
  "geometry": {"bounds_mm": [60, 60, 2400]},
  "motion": {"how": "two_hands"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;
const BLOCK: &str = r#"{"format": "souls-entry/1", "kind": "yard:block", "owner": "thing",
  "geometry": {"bounds_mm": [200, 1000, 1000], "solids_mm": [[0, 0, 100, 500, 0, 0, 1000]]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// The put asked 20 times where the front finds its point and the back finds none: a rail with no walk boxes, seated
/// across its way out, is the last thing every one of its points is judged by, from both its bases. 120 blocks stand
/// in rows from 6 m north. Refused each time, so each put is of the same world. Its time is printed by the engine only
/// in a farm checkout with the timing print; this test fails if a put goes in or a refusal is not of the back.
#[test]
fn step_proof_cost_of_the_most_points() {
    let near = 1_230_000;
    let (mut c, rail) = Crew::make(&Make {
        tag: "p12cost",
        half: 935_000,
        // East of the point, so the crew never carries past the rail west of it.
        yard: (GOAL.0 + 4 * M, GOAL.1),
        entries: &[
            ("yard_trestle.json", TRESTLE),
            ("yard_rail.json", RAIL),
            ("yard_block.json", BLOCK),
        ],
        build: &|place, w, rules| {
            let at = (GOAL.0 - near - 30_000, GOAL.1);
            let trestle = place(vec![put_on(w, rules, 1, "yard:trestle", at, 0)])[&1];
            let slot = {
                let (copy, _) = served_copy(w);
                let t = copy.tree();
                let g = t.handle(w.ground).unwrap();
                slot_points(t, t.handle(trestle).unwrap(), g).unwrap()[0].0
            };
            let rail = place(vec![Op::Place {
                name: 1,
                kind: full_kind(rules, "yard:rail"),
                parent: Ref::Node(trestle),
                at: Spot {
                    slot: Some(slot),
                    position: Vec3::ZERO,
                    orientation: Quat::IDENTITY,
                    support: Support::Slot,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            }])[&1];
            for row in 0..6 {
                let op = |k: i64| {
                    let at = (GOAL.0 - 10 * M + k * M, GOAL.1 + 6 * M + row * 2 * M);
                    put_on(w, rules, k as u64 + 1, "yard:block", at, 0)
                };
                place((0..20).map(op).collect());
            }
            Some(rail)
        },
        ..Make::default()
    });
    let (goes, at, places) = at_the_point(&mut c, 937_000);
    let (step, _) = needs(&c, &goes, &at, &places);
    assert!(step, "SETUP: it needs a step");
    for k in 0..2 {
        let (f, p) = (
            goes.cuts(&c.w, c.part, at[k]),
            goes.cuts(&c.w, c.part, places[k]),
        );
        assert!(
            f && p && at[k] != places[k],
            "SETUP: carrier {k} has two bases in the cut"
        );
    }
    let s = c.s.as_ref().unwrap();
    for _ in s.lines.try_iter() {}
    for n in 0..20 {
        let crew = c.crew;
        let got = c.hands[0].act("part:put", crew, goes.params());
        if got.kind == 1 {
            // Only a step that nothing asked of the boxes ends here: the rail's box is 60 mm by 2.4 m, 0.7 m up.
            let after = c.rest();
            let r = where_is(&c.w, rail.unwrap()).2;
            let dx = ((after[1].x - r.x).abs() - 30_000).max(0);
            let dz = ((after[1].z - r.z).abs() - 1_200_000).max(0);
            let off = plan(v3(dx, 0, dz), Vec3::ZERO);
            panic!(
                "put {n} WENT IN ({got:?}; the part is in its place: {}): the back ends at {:?}, {off} µm from the \
                 rail's box (its node at {r:?}), a body's radius being {RADIUS}: it is in the rail: {}",
                where_is(&c.w, c.part).0 == Some(goes.node),
                after[1],
                off < RADIUS
            );
        }
        no_next(&mut c, &goes, &got);
        assert_eq!(
            (got.kind, got.reason.as_str()),
            (2, "site.occupied"),
            "{got:?}"
        );
        let first = if on_main() { c.bodies[0] } else { c.bodies[1] };
        assert!(got.detail.starts_with(&show(first)), "put {n}: {got:?}");
    }
    assert_eq!(&c.rest()[..2], &at[..2], "nobody moved");
    let took: Vec<String> =
        c.s.as_ref()
            .unwrap()
            .lines
            .try_iter()
            .filter(|l| l.contains("PROOF put took"))
            .collect();
    say!("COST of 20 puts, by the engine's timing print: {took:?}");
}

// ---- 1. A body that comes in during the set-in. ----

/// Which of the crew's walks a start takes: the new step (places in the cut) or #5528's walk (feet in it, place clear).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Step,
    Walk,
}

/// A crew whose front stands exactly 935 mm out, and takes `kind` of walk; a third Soul who comes in, a fourth to read
/// the ground.
fn ready(tag: &str, kind: Kind, serve: &[&str]) -> (Crew, Goes, Vec<Vec3>, [Vec3; 2]) {
    let half = match kind {
        Kind::Step => 935_000,
        Kind::Walk => 960_000,
    };
    let (mut c, _) = Crew::make(&Make {
        tag,
        souls: 4,
        half,
        serve,
        ..Make::default()
    });
    let (goes, at, places) = at_the_point(&mut c, 935_000);
    let got = needs(&c, &goes, &at, &places);
    match kind {
        Kind::Step => assert!(got.0, "SETUP: it needs a step"),
        Kind::Walk => assert!(got == (false, true), "SETUP: it takes #5528's walk"),
    }
    (c, goes, at, places)
}

/// A Soul sets off from `from` (by the put's middle) to `to` `lead` ms before the put is sent.
#[derive(Clone, Copy, Debug)]
struct Comes {
    from: (i64, i64),
    to: (i64, i64),
    lead: u64,
}

/// The readers on a known case, before any start that counts: the same put with the third Soul standing still at a
/// known point. The set-in's two words are said in order, the rows start where everyone stood and end where the rest
/// reading has them, and only the front moves.
fn known_case(tag: &str, kind: Kind) {
    let (mut c, goes, at, _) = ready(&format!("{tag}k"), kind, &[]);
    let g = c.w.ground;
    let wide = v3(goes.at.x + 4 * M, 0, goes.at.z + 4 * M);
    go(&mut c.hands, g, &[(2, wide)], "the third Soul round");
    let stands = v3(whole(goes.at.x + 2_600_000), 0, whole(goes.at.z));
    c.exactly(2, stands);
    let before = c.rest();
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, goes.params());
    no_next(&mut c, &goes, &got);
    assert_eq!(got.kind, 1, "KNOWN: the put: {got:?}");
    let after = c.rest();
    let said = phases(&c.w.dir, crew, mark);
    let words: Vec<_> = said
        .iter()
        .filter(|(_, p)| [FIT, FITTED, grips::RETURN].contains(&p.as_str()))
        .collect();
    assert!(
        words.len() == 2 && words[0].1 == FIT && words[1].1 == FITTED,
        "KNOWN: NO RESULT: the set-in's words: {said:?}"
    );
    let (first, last) = (words[0].0, words[1].0);
    let rows = film(&c.w.dir, mark, &c.bodies[..3]);
    let row = |n: usize| &rows[rows.iter().rposition(|(m, _)| *m <= n).unwrap()].1[..];
    say!(
        "KNOWN {kind:?}: set-in from part {first} to {last}; before it {:?}; as it ends {:?}; at rest {:?}; the third \
         was sent to {stands:?}",
        row(first - 1),
        row(last),
        &after[..3]
    );
    assert_eq!(
        row(first - 1),
        &before[..3],
        "KNOWN: NO RESULT: the rows before"
    );
    assert_eq!(
        row(last),
        &after[..3],
        "KNOWN: NO RESULT: the rows as it ends"
    );
    assert_eq!(&before[..2], &at[..2], "KNOWN: the carriers have not moved");
    assert!(after[0] != before[0], "KNOWN: the front walked");
    assert_eq!(after[2], before[2], "KNOWN: the third stood still");
    assert!(plan(after[2], stands) <= 2, "KNOWN: where it was sent");
}

/// What a start's third Soul walks into: the front's way, or the place of the part's front post.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Into {
    Path,
    Site,
}

fn comes_in(tag: &str, kind: Kind, into: Into, by: &[Comes]) {
    known_case(tag, kind);
    let mut occupied = 0;
    let mut faults = Vec::new();
    let mut counted = 0;
    for (n, how) in by.iter().enumerate() {
        let (mut c, goes, at, places) = ready(&format!("{tag}{n}"), kind, &[]);
        let g = c.w.ground;
        let point = |(x, z): (i64, i64)| v3(whole(goes.at.x + x), 0, whole(goes.at.z + z));
        let wide = v3(goes.at.x + 4 * M, 0, goes.at.z + 4 * M);
        go(&mut c.hands, g, &[(2, wide)], "the third Soul round");
        c.exactly(2, point(how.from));
        let mark = all_parts(&c.w.dir).len();
        c.hands[2].walk_to(g, point(how.to));
        std::thread::sleep(Duration::from_millis(how.lead));
        let crew = c.crew;
        let got = c.hands[0].act("part:put", crew, goes.params());
        let came = socket_end(&mut c.hands[2].s);
        let after = c.rest();
        let said = phases(&c.w.dir, crew, mark);
        let first = said.iter().find(|(_, p)| p == FIT).map(|p| p.0);
        let back = said.iter().find(|(_, p)| p == grips::RETURN).map(|p| p.0);
        let seated = where_is(&c.w, c.part).0 == Some(goes.node);
        let end = match (first, seated) {
            (None, false) => End::Refused,
            (_, true) => End::Seated,
            _ => End::Back,
        };
        say!("{kind:?} start {n} {how:?}: {end:?}; the put {got:?}; the third Soul {came:?}");
        say!("  phases by part: {said:?}; set-in from part {first:?}, way back from {back:?}");
        let rows = film(&c.w.dir, mark, &c.bodies[..3]);
        // The set-in, and the way back when there is one: it ends as the part is seated, or the carry goes on.
        let last = said
            .iter()
            .filter(|(m, _)| *m > back.or(first).unwrap_or(0))
            .find(|(_, p)| p == FITTED || (back.is_some() && p == grips::CARRY))
            .map_or(usize::MAX, |p| p.0);
        let (mut near_at_put, mut near) = (None, (i64::MAX, i64::MAX));
        for (m, p) in &rows {
            let Some(first) = first else { break };
            let d = (plan(p[0], p[2]), plan(p[1], p[2]));
            if *m <= first {
                near_at_put = Some((d, p[2]));
            }
            if *m >= first && *m <= last {
                say!(
                    "  part {m}: front {:?}, back {:?}, the third {:?}: {} and {} µm from it (rows as they move)",
                    (p[0].x - goes.at.x, p[0].z - goes.at.z),
                    (p[1].x - goes.at.x, p[1].z - goes.at.z),
                    (p[2].x - goes.at.x, p[2].z - goes.at.z),
                    d.0,
                    d.1
                );
            }
            if *m > first && *m <= last {
                near = (near.0.min(d.0), near.1.min(d.1));
            }
        }
        if let Some(first) = first {
            let ends = back.or_else(|| said.iter().find(|(_, p)| p == FITTED).map(|p| p.0));
            let nearest = rows
                .iter()
                .filter(|(m, _)| *m > first && *m <= ends.unwrap_or(last))
                .min_by_key(|(_, p)| plan(p[0], p[2]))
                .map(|r| r.0);
            for (what, part) in [
                ("just before the set-in", first.checked_sub(1)),
                ("nearest during the set-in", nearest),
                ("as the set-in ends", ends),
                ("as its way back ends", back.map(|_| last)),
            ] {
                let Some(k) = part.and_then(|n| rows.iter().rposition(|(m, _)| *m <= n)) else {
                    say!("MOMENT {kind:?} start {n}, {what}: none");
                    continue;
                };
                let (now, before) = (&rows[k].1, &rows[k.saturating_sub(3)].1);
                let by = |a: usize, b: usize| plan(now[a], now[b]);
                say!(
                    "MOMENT {kind:?} start {n}, {what} (part {}): front {:?}, back {:?}, the third {:?}; the third is \
                     {} and {} µm from them; moved over the last 3 parts: {} {} {} µm (rows as they move)",
                    rows[k].0,
                    now[0],
                    now[1],
                    now[2],
                    by(0, 2),
                    by(1, 2),
                    plan(before[0], now[0]),
                    plan(before[1], now[1]),
                    plan(before[2], now[2])
                );
            }
        }
        say!(
            "MOMENT {kind:?} start {n}, at rest after (read by the live sync and every row): front {:?}, back {:?}, the \
             third {:?}; the third is {} and {} µm from them; under two radii ({WIDTH}): {}",
            after[0],
            after[1],
            after[2],
            plan(after[0], after[2]),
            plan(after[1], after[2]),
            plan(after[0], after[2]).min(plan(after[1], after[2])) < WIDTH
        );
        if let Some(((f, b), p)) = near_at_put {
            // It counts when it was two radii clear of both as the set-in began and, before the set-in or its way
            // back was over, came nearer the front than that (rows a tick apart), or stood where the part goes, so
            // that the part came back.
            let came_in = f >= WIDTH
                && b >= WIDTH
                && match into {
                    Into::Path => near.0 < WIDTH,
                    Into::Site => end == End::Back,
                };
            counted += usize::from(came_in);
            say!(
                "COMES IN {kind:?} start {n}: {end:?}; at the put the third Soul was at {p:?}, {f} µm from the front \
                 and {b} from the back; nearest from then to part {last} (its end): {near:?} µm; counts: {came_in}"
            );
        } else {
            say!("COMES IN {kind:?} start {n}: {end:?}; no set-in, so it does not count");
        }
        for k in 0..2 {
            say!(
                "  carrier {k}: from {:?} to {:?}, {} µm; {} µm from its place",
                at[k],
                after[k],
                plan(at[k], after[k]),
                plan(after[k], places[k])
            );
        }
        let moved = moved_by_world(&c.w.dir, mark, &c.bodies);
        say!("  the world's own moves: {moved:?}");
        if end == End::Back {
            say!(
                "CAME BACK {kind:?} start {n}: refused {} \"{}\"; the part is in {:?} (its crew: {}); each carrier from \
                 where the put found it: {} and {} µm",
                got.reason,
                got.detail,
                where_is(&c.w, c.part).0.map(show),
                where_is(&c.w, c.part).0 == Some(c.crew),
                plan(at[0], after[0]),
                plan(at[1], after[1])
            );
        }
        if end == End::Back {
            let third = show(c.bodies[2]);
            let why = ["site.occupied", "edit.would-bury"].contains(&got.reason.as_str());
            occupied += usize::from(got.reason == "site.occupied");
            if !why || !got.detail.starts_with(&format!("{third} ")) {
                faults.push(format!(
                    "{kind:?} start {n}: came back, and not for the third Soul ({third}): {got:?}"
                ));
            }
        }
        // The refusal's next is the same put, once the named body has stepped out: followed as written, with nothing
        // set down first. The other starts read where everyone stands as the part comes back.
        if no_next(&mut c, &goes, &got) {
            faults.push(format!("{kind:?} start {n}: refused with no next: {got:?}"));
        } else if end == End::Back && n % 2 == 1 {
            c.hands[2].walk_to(g, wide);
            let gone = socket_end(&mut c.hands[2].s);
            c.rest();
            let Goes { at: p, .. } = goes;
            let next = format!(
                "part put {} {}.{:03},{}{}.{:03}",
                show(crew),
                p.x / M,
                p.x % M / 1000,
                if p.z < 0 { "-" } else { "" },
                p.z.abs() / M,
                p.z.abs() % M / 1000
            );
            let named = got.detail.contains(&next);
            // As it is printed, to the millimetre: not the first put's own point.
            let to = Goes {
                at: v3(p.x / 1000 * 1000, 0, p.z / 1000 * 1000),
                ..goes
            };
            let again = c.hands[0].act("part:put", crew, to.params());
            c.rest();
            say!(
                "NEXT {kind:?} start {n}: the third Soul steps out: {} {}; the refusal names \"{next}\": {named}; that \
                 put: {again:?}; the part is in its place: {}",
                gone.kind,
                gone.reason,
                where_is(&c.w, c.part).0 == Some(goes.node)
            );
            if !named || again.kind != 1 {
                faults.push(format!(
                    "{kind:?} start {n}: the next (named: {named}) did not work: {again:?}"
                ));
            }
        }
        for f in everyone_is_free(&mut c, &goes, &[0, 1, 2], 3) {
            say!("FAULT {kind:?} start {n}: {f}");
            faults.push(format!("{kind:?} start {n} ({end:?}): {f}"));
        }
    }
    say!(
        "COMES IN {kind:?}: {} starts, {counted} count, faults: {faults:?}",
        by.len()
    );
    say!("{kind:?}: {occupied} starts came back site.occupied");
    assert!(
        into == Into::Path || occupied > 0,
        "the commit's own check of who stands where the part goes refused no start"
    );
    assert!(faults.is_empty(), "{faults:?}");
    assert!(counted > 0, "NO RESULT: no start had a body come in");
}

/// Into the front's way out: from the east, straight at where it steps to, from nearer and farther.
fn path() -> [Comes; 4] {
    [1_700_000, 1_900_000, 2_100_000, 2_300_000].map(|d| Comes {
        from: (955_000 + d, 0),
        to: (955_000, 0),
        lead: 650,
    })
}

/// Onto the part's place by its front post: from the north, so the seating is refused and the part comes back.
fn site() -> [Comes; 4] {
    [1_300_000, 1_500_000, 1_700_000, 1_900_000].map(|d| Comes {
        from: (500_000, d),
        to: (500_000, 60_000),
        lead: 650,
    })
}

#[test]
fn step_proof_a_body_comes_into_a_new_steps_path() {
    if on_main() {
        say!("main has no step: not run");
        return;
    }
    comes_in("p12sp", Kind::Step, Into::Path, &path());
}

#[test]
fn step_proof_a_body_comes_into_a_5528_walks_path() {
    comes_in("p12wp", Kind::Walk, Into::Path, &path());
}

#[test]
fn step_proof_a_body_comes_onto_the_site_of_a_new_step() {
    if on_main() {
        say!("main has no step: not run");
        return;
    }
    comes_in("p12ss", Kind::Step, Into::Site, &site());
}

#[test]
fn step_proof_a_body_comes_onto_the_site_of_a_5528_walk() {
    comes_in("p12ws", Kind::Walk, Into::Site, &site());
}

// ---- 1b. A #5528 walk with the step's own start, end and put point, which main can take too. ----

/// By the put point, µm: where the front's feet are at the put, in both arms; the step's base, its place; and where
/// the front ends, in both arms (the walk's place; the step's first point out from its own). These are the commonest
/// of the few angles a frame is set down at in the yard, as the step's own starts had them. A world at another angle
/// is not this start, and is told before anyone else moves.
const MATCH_FEET: (i64, i64) = (935_000, 0);
const MATCH_BASE: (i64, i64) = (934_826, -18_048);
const MATCH_END: (i64, i64) = (954_822, -18_434);
/// A restart test's world writes a checkpoint about every 2 KiB of log.
const RESTART_SERVE: &[&str] = &["--checkpoint-every", "2048"];
/// How many worlds may be made for one that matches.
const MATCH_TRIES: usize = 12;

fn by(p: Vec3, goes: &Goes) -> (i64, i64) {
    (p.x - goes.at.x, p.z - goes.at.z)
}

/// Whether the two agree to 1 µm along each axis.
fn agree(a: (i64, i64), b: (i64, i64)) -> bool {
    (a.0 - b.0).abs() <= 1 && (a.1 - b.1).abs() <= 1
}

/// How far a matched world's place and its front's real end may be from the posted ones on each axis, µm. That moves a
/// distance from the front by at most about 142 µm; the stop rule's smallest limit is 1 mm. Feet agree to 1 µm.
const MATCH_WITHIN: i64 = 100;

/// Whether the two are within [`MATCH_WITHIN`] along each axis.
fn near(a: (i64, i64), b: (i64, i64)) -> bool {
    (a.0 - b.0).abs() <= MATCH_WITHIN && (a.1 - b.1).abs() <= MATCH_WITHIN
}

/// How far `a` is from `b`: along each axis, and in a straight line, µm.
fn apart(a: (i64, i64), b: (i64, i64)) -> String {
    let d = plan(v3(a.0, 0, a.1), v3(b.0, 0, b.1));
    format!("({}, {}), {d} µm in a straight line", a.0 - b.0, a.1 - b.1)
}

/// A world at the matched start, checked to 1 µm before anyone but its crew has moved: the put point, the front's feet
/// at rest, its place as this test works it out, and the cut by the engine's own check. The engine's own place is read
/// from where its put really ends ([`matched_known`], and after every start). `None` when its frame is at another
/// angle: it is said, and is not a start.
fn match_world(tag: &str, kind: Kind, serve: &[&str]) -> Option<(Crew, Goes, Vec<Vec3>)> {
    // The walk's yard is 20 mm west, so that both arms' last crew walk is as long (3.005 m).
    let (half, yard) = match kind {
        Kind::Step => (935_000, YARD),
        Kind::Walk => (955_000, (55_980_000, YARD.1)),
    };
    let (mut c, _) = Crew::make(&Make {
        tag,
        souls: 4,
        half,
        yard,
        serve,
        ..Make::default()
    });
    // Both arms' fronts stand at the same point of the world, and the put goes to the same point.
    let end = c.led(v3(GOAL.0 + MATCH_FEET.0, 0, GOAL.1), EAST);
    assert_eq!(end.kind, 1, "SETUP: carried to where it goes: {end:?}");
    let at = c.rest();
    let goes = Goes {
        node: c.w.ground,
        slot: None,
        at: v3(GOAL.0, 0, GOAL.1),
    };
    let places = c.places(&goes);
    let got = needs(&c, &goes, &at, &places);
    let want = match kind {
        Kind::Step => MATCH_BASE,
        Kind::Walk => MATCH_END,
    };
    let (feet, place) = (by(at[0], &goes), by(places[0], &goes));
    let same = agree(feet, MATCH_FEET) && near(place, want);
    say!(
        "MATCH {kind:?} world {tag}: span {} µm, feet {feet:?} (wanted {MATCH_FEET:?}), place {place:?} (wanted \
         {want:?}, off by {}); matches (feet to 1 µm, place to {MATCH_WITHIN} µm on each axis): {same}",
        c.span,
        apart(place, want)
    );
    if !same {
        return None;
    }
    match kind {
        Kind::Step => assert!(got.0, "SETUP: it needs a step"),
        Kind::Walk => assert!(got == (false, true), "SETUP: it takes #5528's walk"),
    }
    Some((c, goes, at))
}

/// Before any start that counts: the same put in a world that matches, the third Soul standing still 2.6 m off. Where
/// the engine really took the front must be where both arms must end, to 1 µm, by the resting reads and by the row of
/// the set-in's end. Otherwise nothing after it is run.
fn matched_known(tag: &str, kind: Kind) {
    let product = if on_main() { "main" } else { "branch" };
    let (mut c, goes, _) = (1..=MATCH_TRIES)
        .find_map(|t| match_world(&format!("{tag}k{t}"), kind, &[]))
        .unwrap_or_else(|| panic!("NO RESULT: none of {MATCH_TRIES} worlds matched"));
    let g = c.w.ground;
    let wide = v3(goes.at.x + 4 * M, 0, goes.at.z + 4 * M);
    go(&mut c.hands, g, &[(2, wide)], "the third Soul round");
    c.exactly(2, v3(goes.at.x + 2_600_000, 0, goes.at.z));
    let before = c.rest();
    let own = by(c.places(&goes)[0], &goes);
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, goes.params());
    let after = c.rest();
    let said = phases(&c.w.dir, crew, mark);
    no_next(&mut c, &goes, &got);
    let moved = moved_by_world(&c.w.dir, mark, &c.bodies);
    say!("KNOWN MATCH {product} {kind:?}: the world's own moves {moved:?}");
    let ends = said.iter().find(|(_, p)| p == FITTED).map(|p| p.0);
    let row = ends.and_then(|e| {
        let rows = film(&c.w.dir, mark, &c.bodies[..1]);
        rows.iter().rev().find(|(m, _)| *m <= e).map(|r| r.1[0])
    });
    let (rest, row) = (by(after[0], &goes), row.map(|p| by(p, &goes)));
    say!(
        "KNOWN MATCH {product} {kind:?}: {got:?}; phases {said:?}; the front from {:?} (wanted {MATCH_FEET:?}) to \
         {rest:?} at rest and {row:?} by the row of the set-in's end (wanted {MATCH_END:?}); the third {:?} to {:?}",
        by(before[0], &goes),
        before[2],
        after[2]
    );
    say!(
        "KNOWN MATCH {product} {kind:?}: its real end at rest is off the step's posted one by {}; its own place worked \
         out before the put is {own:?}, off its real end by {}",
        apart(rest, MATCH_END),
        apart(own, rest)
    );
    assert_eq!(got.kind, 1, "NO RESULT: the known put: {got:?}");
    assert!(moved.is_empty(), "STOP: the world moved someone: {moved:?}");
    assert!(
        agree(by(before[0], &goes), MATCH_FEET)
            && near(rest, MATCH_END)
            && row.is_some_and(|r| near(r, MATCH_END))
            && before[2] == after[2],
        "STOP: the feet (to 1 µm) or the end (to {MATCH_WITHIN} µm on each axis) do not agree, or the third moved"
    );
    assert!(
        kind == Kind::Step || (agree(own, rest) && row.is_some_and(|r| agree(own, r))),
        "STOP: a walk's own place does not match its real end to 1 µm: nothing after this is run"
    );
}

/// Each start of `by_start` in two worlds that match: every tick's rows from just before the set-in to its end (and its
/// way back), by the tick's own number, and everyone at rest, before anything else is sent. Nothing is judged here but
/// that the start is the matched one, that the front ended where both arms must, and that nobody is inside the part:
/// the distances are compared between the two products' logs, as the ruling says.
fn matched(tag: &str, kind: Kind, into: Into, by_start: &[Comes]) {
    let product = if on_main() { "main" } else { "branch" };
    matched_known(tag, kind);
    let (mut faults, mut missing) = (Vec::new(), Vec::new());
    for (n, how) in by_start.iter().enumerate() {
        for world in 1..=2 {
            let id = format!("{product} {kind:?} {into:?} start {n} world {world}");
            let made = (1..=MATCH_TRIES)
                .find_map(|t| match_world(&format!("{tag}{n}{world}{t}"), kind, &[]));
            let Some((mut c, goes, at)) = made else {
                missing.push(format!("{id}: none of {MATCH_TRIES} worlds matched"));
                continue;
            };
            let g = c.w.ground;
            let point = |(x, z): (i64, i64)| v3(whole(goes.at.x + x), 0, whole(goes.at.z + z));
            let wide = v3(goes.at.x + 4 * M, 0, goes.at.z + 4 * M);
            go(&mut c.hands, g, &[(2, wide)], "the third Soul round");
            c.exactly(2, point(how.from));
            let before = c.rest();
            assert_eq!(&before[..2], &at[..2], "SETUP: the carriers have not moved");
            let own = by(c.places(&goes)[0], &goes);
            let mark = all_parts(&c.w.dir).len();
            c.hands[2].walk_to(g, point(how.to));
            std::thread::sleep(Duration::from_millis(how.lead));
            let crew = c.crew;
            let got = c.hands[0].act("part:put", crew, goes.params());
            let came = socket_end(&mut c.hands[2].s);
            let after = c.rest();
            let seated = where_is(&c.w, c.part).0 == Some(goes.node);
            say!("ANSWER {id}: {got:?}; the third Soul {came:?}; seated: {seated}");
            let said = phases(&c.w.dir, crew, mark);
            let first = said.iter().find(|(_, p)| p == FIT).map(|p| p.0);
            let over = said
                .iter()
                .find(|(m, p)| Some(*m) > first && (p == FITTED || p == grips::RETURN))
                .map(|p| p.0);
            say!("PHASES {id}: {said:?}");
            let moved = moved_by_world(&c.w.dir, mark, &c.bodies);
            say!("MOVED {id}: {moved:?}");
            if !moved.is_empty() {
                missing.push(format!("{id}: the world moved someone: {moved:?}"));
            }
            let rest_of = |a: usize, b: usize| plan(after[a], after[b]);
            say!(
                "REST {id}: front {:?} back {:?} third {:?} (by the put point); third-front {} third-back {} \
                 front-back {} µm; the third's distance from a post: {:?}",
                by(after[0], &goes),
                by(after[1], &goes),
                by(after[2], &goes),
                rest_of(0, 2),
                rest_of(1, 2),
                rest_of(0, 1),
                off_posts(&c.w, c.part, c.posts, after[2])
            );
            if seated {
                for k in 0..3 {
                    if off_posts(&c.w, c.part, c.posts, after[k]).is_some_and(|d| d < RADIUS) {
                        faults.push(format!(
                            "{id}: Soul {k} is in a post at rest, before any set-down"
                        ));
                    }
                }
            }
            let (Some(first), Some(over)) = (first, over) else {
                no_next(&mut c, &goes, &got);
                missing.push(format!("{id}: no set-in that began and ended: {said:?}"));
                continue;
            };
            // Each tick's rows, by its own number, from the tick before the set-in's first.
            let parts = all_parts(&c.w.dir);
            let tick = |p: &replica::effects::Part| match p.rest.get(&answers::TICK) {
                Some(Value::Uint(t)) => Some(*t),
                _ => None,
            };
            let t0 = tick(&parts[first]).expect("a set-in's first part has its tick");
            let last = said
                .iter()
                .filter(|(m, _)| *m > over)
                .find(|(_, p)| p == grips::CARRY)
                .map_or(over, |p| p.0);
            let mut pos: BTreeMap<Id, Vec3> = BTreeMap::new();
            let mut third = None;
            let mut front_at_end = None;
            let mut began = Vec::new();
            for (m, p) in parts.iter().enumerate().take(last + 1) {
                pos.extend(rows_of(p));
                if m + 1 < first {
                    continue;
                }
                let all: Vec<Vec3> = c.bodies[..3].iter().map(|b| pos[b]).collect();
                let moved = third.map_or(0, |q| plan(q, all[2]));
                third = Some(all[2]);
                if m == over {
                    front_at_end = Some(all[0]);
                }
                if m == first {
                    began = c.bodies.iter().map(|b| pos[b]).collect();
                }
                say!(
                    "ROW {id}: tick {:?} ({} ticks of 50 ms from the set-in's first), part {m}: front {:?} back {:?} \
                     third {:?}; third-front {} third-back {} µm; the third moved {moved} µm since the row before{}",
                    tick(p),
                    tick(p).map_or(0, |t| t as i64 - t0 as i64),
                    by(all[0], &goes),
                    by(all[1], &goes),
                    by(all[2], &goes),
                    plan(all[0], all[2]),
                    plan(all[1], all[2]),
                    if m == first {
                        " [the set-in begins]"
                    } else if m == over {
                        " [it ends]"
                    } else {
                        ""
                    }
                );
            }
            // Every pair of the four: which came under two radii, having been farther as the set-in began.
            for a in 0..c.bodies.len() {
                for b in a + 1..c.bodies.len() {
                    let (then, now) = (plan(began[a], began[b]), rest_of(a, b));
                    say!(
                        "PAIR {id}: Souls {a} and {b}: {then} µm as the set-in began (rows as they move), {now} µm at \
                         rest; came under two radii ({WIDTH}): {}",
                        then >= WIDTH && now < WIDTH
                    );
                }
            }
            let ended = front_at_end.map(|p| by(p, &goes));
            let same = ended.is_some_and(|e| near(e, MATCH_END));
            let own_ok = kind == Kind::Step || ended.is_some_and(|e| agree(own, e));
            let counts = same && own_ok && moved.is_empty();
            say!(
                "END {id}: the front ended its set-in at {ended:?}, off the step's posted real end {MATCH_END:?} by \
                 {}; within {MATCH_WITHIN} µm on each axis: {same}; its own place {own:?} matches it to 1 µm, or it is \
                 a step: {own_ok}; no move by the world: {}; counts: {counts}",
                ended.map_or("nothing read".into(), |e| apart(e, MATCH_END)),
                moved.is_empty()
            );
            if !same || !own_ok {
                missing.push(format!(
                    "{id}: the front ended at {ended:?}, its own place is {own:?}, the posted end is {MATCH_END:?}"
                ));
            }
            if no_next(&mut c, &goes, &got) {
                faults.push(format!("{id}: refused with no next: {got:?}"));
            }
        }
    }
    say!("MATCHED {product} {kind:?} {into:?}: faults {faults:?}; not counted: {missing:?}");
    assert!(faults.is_empty(), "{faults:?}");
    assert!(missing.is_empty(), "NO RESULT for: {missing:?}");
}

/// The known case alone, with no start that counts: run on both products before any that does.
#[test]
fn step_known_walk() {
    matched_known("p12kw", Kind::Walk);
}

#[test]
fn step_known_step() {
    if on_main() {
        say!("main has no step: not run");
        return;
    }
    matched_known("p12ks", Kind::Step);
}

/// On main, the step's own start from the posted points: its put is refused `site.occupied`, naming the front, and the
/// place it prints is the one worked out here, to the millimetre printed, on each axis. That finds a place wrong by a
/// whole step (10 mm); it does not find one wrong by less than a millimetre.
#[test]
fn step_known_printed_place() {
    if !on_main() {
        say!("the branch steps here, and refuses nothing: not run");
        return;
    }
    let (mut c, goes, at) = (1..=MATCH_TRIES)
        .find_map(|t| match_world(&format!("p12kp{t}"), Kind::Step, &[]))
        .unwrap_or_else(|| panic!("NO RESULT: none of {MATCH_TRIES} worlds matched"));
    let g = c.w.ground;
    let wide = v3(goes.at.x + 4 * M, 0, goes.at.z + 4 * M);
    go(&mut c.hands, g, &[(2, wide)], "the third Soul round");
    c.exactly(2, v3(goes.at.x + 2_600_000, 0, goes.at.z));
    let before = c.rest();
    assert_eq!(&before[..2], &at[..2], "SETUP: the carriers have not moved");
    let places = c.places(&goes);
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, goes.params());
    let after = c.rest();
    let moved = moved_by_world(&c.w.dir, mark, &c.bodies);
    assert!(moved.is_empty(), "STOP: the world moved someone: {moved:?}");
    say!(
        "PRINTED on main: {got:?}; the front {} is at {:?}, its place worked out here {:?}",
        show(c.bodies[0]),
        before[0],
        places[0]
    );
    no_next(&mut c, &goes, &got);
    assert_eq!(
        (got.kind, got.reason.as_str()),
        (2, "site.occupied"),
        "STOP: {got:?}"
    );
    assert!(
        got.detail.starts_with(&format!("{} ", show(c.bodies[0]))),
        "STOP: it does not name the front: {got:?}"
    );
    place_as_said(&c, &got, &places);
    assert_eq!(before, after, "nobody moved");
}

/// A world that is not killed, at the posted start, of the kind the restart tests kill: the front's real start and end
/// and each tick of its own walk, from the log's rows. The kill tests' moments are shares of this walk.
fn recorded(tag: &str, kind: Kind) {
    let product = if on_main() { "main" } else { "branch" };
    let (mut c, goes, at) = (1..=MATCH_TRIES)
        .find_map(|t| match_world(&format!("{tag}{t}"), kind, RESTART_SERVE))
        .unwrap_or_else(|| panic!("NO RESULT: none of {MATCH_TRIES} worlds matched"));
    let places = c.places(&goes);
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, goes.params());
    let after = c.rest();
    let said = phases(&c.w.dir, crew, mark);
    no_next(&mut c, &goes, &got);
    let first = said.iter().find(|(_, p)| p == FIT).map(|p| p.0);
    let over = said.iter().find(|(_, p)| p == FITTED).map(|p| p.0);
    let moved = moved_by_world(&c.w.dir, mark, &c.bodies);
    say!("RECORD {product} {kind:?}: {got:?}; phases {said:?}; the world's own moves {moved:?}");
    assert!(moved.is_empty(), "STOP: the world moved someone: {moved:?}");
    let (Some(first), Some(over)) = (first, over) else {
        panic!("NO RESULT: no set-in that began and was seated: {said:?}");
    };
    let parts = all_parts(&c.w.dir);
    let mut pos: BTreeMap<Id, Vec3> = BTreeMap::new();
    let (mut from, mut t0, mut walk) = (None, None, Vec::new());
    for (m, p) in parts.iter().enumerate().take(over + 1) {
        pos.extend(rows_of(p));
        if m + 1 < first {
            continue;
        }
        let tick = match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => *t,
            _ => panic!("NO RESULT: part {m} has no tick"),
        };
        let front = pos[&c.bodies[0]];
        let start = *from.get_or_insert(front);
        if m == first {
            t0 = Some(tick);
        }
        let far = plan(start, front);
        say!(
            "RECORD {product} {kind:?}: tick {tick} ({:?} from the set-in's first), part {m}: the front {:?}, {far} µm \
             along",
            t0.map(|t| tick as i64 - t as i64),
            by(front, &goes)
        );
        walk.push((tick, far));
    }
    let whole_walk = walk.last().expect("rows").1;
    say!(
        "RECORDED {product} {kind:?}: the front's feet at rest {:?}, its place worked out here {:?}, its first row \
         {:?}, its last row {:?}, at rest after {:?} (all by the put point); its own walk is {whole_walk} µm; it is at \
         its end from tick {:?}; the set-in is ticks {:?} to {:?}",
        by(at[0], &goes),
        by(places[0], &goes),
        from.map(|p| by(p, &goes)),
        by(pos[&c.bodies[0]], &goes),
        by(after[0], &goes),
        walk.iter().find(|w| w.1 == whole_walk).map(|w| w.0),
        t0,
        walk.last().map(|w| w.0)
    );
    assert_eq!(got.kind, 1, "NO RESULT: the put: {got:?}");
    assert_eq!(
        from,
        Some(at[0]),
        "NO RESULT: its first row is not its rest"
    );
    assert_eq!(
        pos[&c.bodies[0]], after[0],
        "NO RESULT: its last row is not its rest"
    );
    let (own, end) = (by(places[0], &goes), by(after[0], &goes));
    say!(
        "RECORDED {product} {kind:?}: its real end is off the step's posted one by {}; its own place is off it by {}",
        apart(end, MATCH_END),
        apart(own, end)
    );
    assert!(near(end, MATCH_END), "STOP: not the posted end");
    assert!(
        kind == Kind::Step || agree(own, end),
        "STOP: a walk's own place does not match its real end to 1 µm"
    );
}

#[test]
fn step_record_walk() {
    recorded("p12rw", Kind::Walk);
}

#[test]
fn step_record_step() {
    if on_main() {
        say!("main has no step: not run");
        return;
    }
    recorded("p12rs", Kind::Step);
}

#[test]
fn step_matched_walk_path() {
    matched("p12mwp", Kind::Walk, Into::Path, &path());
}

#[test]
fn step_matched_walk_site() {
    matched("p12mws", Kind::Walk, Into::Site, &site());
}

#[test]
fn step_matched_step_path() {
    if on_main() {
        say!("main has no step: not run");
        return;
    }
    matched("p12msp", Kind::Step, Into::Path, &path());
}

#[test]
fn step_matched_step_site() {
    if on_main() {
        say!("main has no step: not run");
        return;
    }
    matched("p12mss", Kind::Step, Into::Site, &site());
}

// ---- 2. A restart during the set-in. ----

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

/// The parts a running world's log gains, each read once: a set-in is 0.6 s, too short to read the whole log again.
struct Tail {
    log: std::fs::File,
    header: Vec<u8>,
    at: sim::log::At,
}

impl Tail {
    /// From the log's end now.
    fn new(dir: &Path) -> Tail {
        let mut log = std::fs::File::open(dir.join("log")).unwrap();
        let mut b = Vec::new();
        log.read_to_end(&mut b).unwrap();
        let r = sim::log::recover(&b).unwrap();
        let at = sim::log::At {
            record: r.records.len() as u64,
            offset: r.end as u64,
            crc: r.last_crc,
        };
        b.truncate(sim::log::HEADER_LEN);
        Tail { log, header: b, at }
    }

    /// The whole parts written since the last read.
    fn next(&mut self) -> Vec<replica::effects::Part> {
        use std::io::{Seek, SeekFrom};
        self.log.seek(SeekFrom::Start(self.at.offset)).unwrap();
        let mut b = Vec::new();
        self.log.read_to_end(&mut b).unwrap();
        let r = sim::log::recover_from(&self.header, &b, self.at)
            .unwrap()
            .expect("the log goes on");
        self.at = sim::log::At {
            record: self.at.record + r.records.len() as u64,
            offset: r.end as u64,
            crc: r.last_crc,
        };
        r.records
            .iter()
            .filter(|r| !sim::recorder::is_input(r))
            .map(|r| replica::effects::Part::read(r).unwrap())
            .collect()
    }
}

/// What of crew `crew`'s tracks and holds `p` says ([`phases`], of one part).
fn says(p: &replica::effects::Part, crew: Id) -> Vec<String> {
    p.effects
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.fields.get(&1) == Some(&crew.to_value()))
        .filter_map(|ev| match (ev.name.as_str(), ev.fields.get(&3)) {
            ("souls:carry-track", Some(Value::Text(t))) => Some(t.as_str().to_owned()),
            (grips::GRIPS, _) => Holds::read(&Value::Map(ev.fields.clone())).map(|h| h.phase),
            _ => None,
        })
        .collect()
}

/// Up to three tries of [`restart_try`], each in a world of its own: the first whose kill fell inside its set-in is
/// the one that counts. With none, there is no result.
fn restarted_in(tag: &str, kind: Kind, percent: i64) {
    for n in 1..=3 {
        match restart_try(&format!("{tag}{n}"), kind, percent) {
            Ok(faults) => {
                say!(
                    "TRY {n} at {percent}% counts: its kill fell inside the set-in; faults: {faults:?}"
                );
                assert!(faults.is_empty(), "{faults:?}");
                return;
            }
            Err(why) => say!("TRY {n} at {percent}% does not count: {why}"),
        }
    }
    panic!("NO RESULT: none of 3 kills at {percent}% fell inside the set-in");
}

/// The world is killed when its front is `percent` of the way along its walk in a set-in of `kind` (by its own rows),
/// its folder copied twice, and each copy started: one from
/// its log alone, one from its newest checkpoint. What became of the part, the crew and everyone is said; nobody may
/// be left stuck, off the running ground or inside the part: the faults found. `Err` when its kill fell outside the
/// set-in, so the try does not count.
fn restart_try(tag: &str, kind: Kind, percent: i64) -> Result<Vec<String>, String> {
    let (mut c, goes, at, places) = ready(tag, kind, &["--checkpoint-every", "2048"]);
    // Where the front's walk ends: its place (#5528), or the first clear point out from it on its line (the step).
    let middle = c.end_node(&goes).0;
    let far = plan(places[0], middle).max(1);
    let out = |d: i64| {
        let k = |v: i64| (i128::from(v) * i128::from(d) / i128::from(far)) as i64;
        let (dx, dz) = (places[0].x - middle.x, places[0].z - middle.z);
        v3(places[0].x + k(dx), 0, places[0].z + k(dz))
    };
    let ends = (0..=10)
        .map(|n| out(n * 10_000))
        .find(|p| !goes.cuts(&c.w, c.part, *p))
        .expect("SETUP: the front's walk ends clear within its cap");
    let whole_walk = plan(at[0], ends);
    say!("{kind:?}: the front's walk is {whole_walk} µm, to {ends:?}");
    let mark = all_parts(&c.w.dir).len();
    let crew = c.crew;
    let mut tail = Tail::new(&c.w.dir);
    c.hands[0].send("part:put", crew, goes.params());
    let t0 = Instant::now();
    let far = (whole_walk * percent / 100).max(1);
    let (mut begun, mut went, mut reads, mut over) = (None, 0, 0, false);
    while (begun.is_none() || went < far) && !over {
        assert!(
            t0.elapsed() < Duration::from_secs(20),
            "NO RESULT: the set-in {}",
            if begun.is_some() {
                "stopped"
            } else {
                "never began"
            }
        );
        for p in tail.next() {
            for word in says(&p, crew) {
                over |= begun.is_some() && word != FIT;
                if word == FIT {
                    begun = Some(Instant::now());
                }
            }
            for (b, at_now) in rows_of(&p) {
                if b == c.bodies[0] {
                    went = plan(at[0], at_now);
                }
            }
        }
        reads += 1;
        std::thread::sleep(Duration::from_millis(1));
    }
    let after_fit = begun.map(|t| t.elapsed());
    c.s = None;
    say!(
        "{kind:?}: {went} µm of its {whole_walk} walked (asked for {far}) by the last row read; killed {after_fit:?} \
         after the set-in's word was read, in {reads} reads; its end was read first: {over}"
    );
    let parts = all_parts(&c.w.dir).len();
    let records = sim::log::recover(&std::fs::read(c.w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .len();
    let was = last_rows(&c.w.dir, &c.bodies);
    let said = phases(&c.w.dir, crew, mark);
    let Some(first) = said.iter().find(|(_, p)| p == FIT).map(|p| p.0) else {
        return Err(format!("no set-in in the log: {said:?}"));
    };
    let walked = plan(at[0], was[0]);
    say!(
        "{kind:?}: the log's last row has the front {walked} µm of {whole_walk} along ({}%)",
        walked * 100 / whole_walk.max(1)
    );
    let cks = checkpoints(&c.w.dir);
    say!(
        "{kind:?}: killed at {percent}% or just after, {} parts after its set-in's first (part {first}); phases {said:?}; {records} records, \
         checkpoints up to {:?}",
        parts - 1 - first,
        cks.last()
    );
    for k in 0..2 {
        say!(
            "  carrier {k} when killed (its last row, moving): {:?}, {} µm from where it stood at {:?}; in the cut: {}",
            was[k],
            plan(at[k], was[k]),
            at[k],
            goes.cuts(&c.w, c.part, was[k])
        );
    }
    if said.last().map(|p| p.1.as_str()) != Some(FIT) {
        return Err(format!("killed after its set-in ended: {said:?}"));
    }
    // Each moment's own range: from its share of the walk up to the next moment's, the last to the set-in's end.
    let up_to = match percent {
        1 => Some(50),
        50 => Some(99),
        99 => None,
        _ => panic!("SETUP: no range for {percent}%"),
    };
    let (along, whole_is) = (walked * 100, whole_walk);
    if along < whole_is * percent || up_to.is_some_and(|u| along >= whole_is * u) {
        return Err(format!(
            "the log ends with the front {walked} µm of {whole_walk} along, outside {percent}% to under {up_to:?}%"
        ));
    }
    let root = c.w.dir.parent().unwrap().to_owned();
    let dir = c.w.dir.clone();
    let seq: Vec<u64> = c.hands.iter().map(|h| h.sequence).collect();
    let mut faults = Vec::new();
    for mode in ["log", "ckpt"] {
        let to = root.join(format!("from-{mode}"));
        copy_world(&dir, &to, mode == "ckpt");
        let used = checkpoints(&to);
        if mode == "ckpt" {
            assert!(
                used.last().is_some_and(|n| *n <= records as u64),
                "NO RESULT: checkpoints {used:?} of {records} records"
            );
        }
        c.w.dir = to.clone();
        let socket = root.join("s");
        let s = serve_dir(&to, &socket, &[]);
        // The world's own words from its start: which checkpoint it started from, and how much of the log after it.
        let (mut up, end) = (Vec::new(), Instant::now() + Duration::from_secs(120));
        loop {
            let left = end.saturating_duration_since(Instant::now());
            let l = s
                .lines
                .recv_timeout(left)
                .expect("the copy starts within 120 s");
            let listening = l.starts_with("listening ");
            if listening || l.contains("restart: checkpoint") {
                up.push(l);
            }
            if listening {
                break;
            }
        }
        c.s = Some(s);
        std::thread::sleep(Duration::from_secs(2));
        c.hands =
            c.w.souls
                .iter()
                .zip(&seq)
                .map(|(soul, n)| {
                    let mut h = Hand::new(&socket, &c.w, *soul);
                    h.sequence = n + 100;
                    h
                })
                .collect();
        let now = c.rest();
        let (parent, slot, part_at) = where_is(&c.w, c.part);
        let crew_is = {
            let (copy, _) = served_copy(&c.w);
            copy.tree().handle(crew).is_some()
        };
        say!(
            "RESTART {kind:?} from the {mode} ({up:?}; checkpoints copied {used:?}): the part is in {} slot \
             {slot:?} at {part_at:?}, {} µm from where it was going; its crew is still there: {crew_is}",
            parent.map_or("nothing".into(), show),
            plan(part_at, goes.at)
        );
        for ev in moved_by_world(&to, parts, &c.bodies) {
            say!("  the world says: {ev}");
        }
        for k in 0..2 {
            say!(
                "  carrier {k}: {:?} when killed, {:?} now: {} µm",
                was[k],
                now[k],
                plan(was[k], now[k])
            );
        }
        let held = parent == Some(crew);
        let mut there = goes;
        if !held {
            there.at = v3(part_at.x, 0, part_at.z);
        }
        for f in everyone_is_free(&mut c, &there, &[0, 1], 3) {
            say!("FAULT {kind:?} from the {mode}: {f}");
            faults.push(format!("{kind:?} from the {mode}: {f}"));
        }
        c.s = None;
        let left = checkpoints(&to);
        say!(
            "CHECKPOINTS {kind:?} from the {mode}: copied {used:?}, after the copy ran {left:?}; it wrote {:?} and \
             deleted {:?}; the killed world's own folder still has {:?}",
            left.iter()
                .filter(|n| !used.contains(n))
                .collect::<Vec<_>>(),
            used.iter()
                .filter(|n| !left.contains(n))
                .collect::<Vec<_>>(),
            checkpoints(&dir)
        );
    }
    Ok(faults)
}

#[test]
fn step_proof_restart_at_the_start_of_a_step() {
    if !on_main() {
        restarted_in("p12r1", Kind::Step, 1);
    }
}

#[test]
fn step_proof_restart_in_the_middle_of_a_step() {
    if !on_main() {
        restarted_in("p12r2", Kind::Step, 50);
    }
}

#[test]
fn step_proof_restart_at_the_end_of_a_step() {
    if !on_main() {
        restarted_in("p12r3", Kind::Step, 99);
    }
}

#[test]
fn step_proof_restart_at_the_start_of_a_5528_walk() {
    restarted_in("p12r4", Kind::Walk, 1);
}

#[test]
fn step_proof_restart_in_the_middle_of_a_5528_walk() {
    restarted_in("p12r5", Kind::Walk, 50);
}

#[test]
fn step_proof_restart_at_the_end_of_a_5528_walk() {
    restarted_in("p12r6", Kind::Walk, 99);
}

// ---- 6. What `a4` reads round its put of the east bay's frame B home. Only said: nothing here can fail it. ----

/// Says what stands where when crew `crew` of the Souls `two` (front, back) takes frame `part` home to slot `k` of
/// `stand`: both the stand's places, every Soul's body at rest, and, with the `span` read at the take, each carrier's
/// place and every point a step could try by the checks a test can make. `when` is `taken` (gives the span), `before`
/// or `after` the put.
#[allow(dead_code)]
pub(super) fn a4_reads(
    w: &Seeded,
    when: &str,
    two: [Id; 2],
    crew: Id,
    part: Id,
    slot: (Id, u64),
    span: Option<i64>,
) -> Option<i64> {
    let t0 = Instant::now();
    let read = || a4_reading(w, when, two, crew, part, slot, span);
    let got = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
    println!(
        "A4READ {when}: this reading took {:?}{}",
        t0.elapsed(),
        if got.is_err() {
            " and PANICKED: no reading"
        } else {
            ""
        }
    );
    got.unwrap_or(None)
}

#[allow(dead_code)]
fn a4_reading(
    w: &Seeded,
    when: &str,
    two: [Id; 2],
    crew: Id,
    part: Id,
    (stand, k): (Id, u64),
    span: Option<i64>,
) -> Option<i64> {
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(w, *s)).collect();
    let pair = two.map(|s| body_of(w, s));
    let socket = socket_of(w);
    let at = match try_rest(&w.dir, &socket, &pair, 20) {
        Ok(at) => at,
        Err(e) => {
            println!("A4READ {when}: NO READING of the two carriers: {e}");
            return None;
        }
    };
    let apart = plan(at[0], at[1]);
    println!(
        "A4READ {when}: the front {} at {:?}, the back {} at {:?}, {apart} µm apart",
        show(pair[0]),
        at[0],
        show(pair[1]),
        at[1]
    );
    if when == "taken" {
        return Some(apart);
    }
    let mut others = Vec::new();
    for b in bodies.iter().filter(|b| !pair.contains(b)) {
        match try_rest(&w.dir, &socket, &[*b], 3) {
            Ok(p) => {
                println!("A4READ {when}: {} at {:?}", show(*b), p[0]);
                others.push(p[0]);
            }
            Err(e) => println!("A4READ {when}: NO READING of {}: {e}", show(*b)),
        }
    }
    let (copy, rules) = served_copy(w);
    let t = copy.tree();
    let (Some(sh), Some(gh), Some(ph)) = (t.handle(stand), t.handle(w.ground), t.handle(part))
    else {
        println!("A4READ {when}: NO READING of the stand");
        return span;
    };
    let mut goes = None;
    for (slot, p) in slot_points(t, sh, gh).unwrap_or_default() {
        let here: Vec<String> = t
            .children(sh)
            .unwrap_or(&[])
            .iter()
            .filter_map(|h| t.node(*h))
            .filter(|n| n.slot() == Some(slot))
            .map(|n| format!("{} {}", show(n.id()), n.kind().as_str()))
            .collect();
        println!(
            "A4READ {when}: the stand's slot {slot} at {p:?} holds {here:?} (the tree by the log)"
        );
        if slot == k {
            goes = Some(Goes {
                node: stand,
                slot: Some(k),
                at: v3(p.x, 0, p.z),
            });
        }
    }
    let Some(goes) = goes else {
        println!("A4READ {when}: the stand has no slot {k}");
        return span;
    };
    for (j, p) in at.iter().enumerate() {
        println!(
            "A4READ {when}: carrier {j} is {} µm from its slot's middle (x {}, z {})",
            plan(*p, goes.at),
            p.x - goes.at.x,
            p.z - goes.at.z
        );
    }
    let n = t.node(ph).unwrap();
    let (Some(span), true) = (span, when == "before" && n.parent() == Some(crew)) else {
        println!(
            "A4READ {when}: the part is in {}; no places worked out",
            n.parent().map_or("nothing".into(), show)
        );
        return span;
    };
    let (Some(held), Ok(x)) = (n.place(), xform_to(t, sh, gh)) else {
        println!("A4READ {when}: NO READING of how the part is held");
        return Some(span);
    };
    // The frame is the same turned a half turn, seated the nearer way: the one its front's place is nearer by.
    let half = Quat::from_yaw_mdeg(180_000).unwrap();
    let places = |seat: Quat| -> Option<[Vec3; 2]> {
        let q = x.rot.then(seat).ok()?.then(conj(held.orientation)).ok()?;
        let o = q.rotate(held.position).ok()?;
        let of = |d: i64| {
            // None of a part held tilted: no reading.
            let p = flat(q, (d, 0))?;
            Some(v3(goes.at.x - o.x + p.x, 0, goes.at.z - o.z + p.z))
        };
        Some([of(span / 2)?, of(-(span / 2))?])
    };
    let Some(places) = [Quat::IDENTITY, half]
        .into_iter()
        .filter_map(places)
        .min_by_key(|p| plan(p[0], at[0]))
    else {
        println!("A4READ before: NO READING of the places");
        return Some(span);
    };
    let town = committed_town(&copy, rules, w.ground);
    let holds = |p: Vec3| town.surfaces[&w.ground].holds([p.x, p.z]);
    let middle = v3(
        (places[0].x + places[1].x) / 2,
        0,
        (places[0].z + places[1].z) / 2,
    );
    println!(
        "A4READ before: the span read at the take is {span} µm, the node would end at {middle:?}"
    );
    for (j, (feet, place)) in at.iter().zip(&places).enumerate() {
        let (f, p) = (goes.cuts(w, part, *feet), goes.cuts(w, part, *place));
        println!(
            "A4READ before: carrier {j}: feet in the cut: {f}; its place {place:?}, {} µm from the middle, in the \
             cut: {p}; needs a step if its place cannot be taken: {f}",
            plan(*place, goes.at)
        );
        if !f {
            continue;
        }
        for (name, base) in [("place", *place), ("feet", *feet)] {
            if !goes.cuts(w, part, base) {
                println!("A4READ before: carrier {j}, the {name} base is clear of the cut");
                continue;
            }
            let far = plan(base, middle).max(1);
            for step in 1..=10_i64 {
                let d = step * 10_000;
                let out = |v: i64| (i128::from(v) * i128::from(d) / i128::from(far)) as i64;
                let q = v3(
                    base.x + out(base.x - middle.x),
                    0,
                    base.z + out(base.z - middle.z),
                );
                let steps = plan(*feet, q) / 5_000 + 1;
                let way = (0..=steps).all(|s| {
                    let m = |a: i64, b: i64| a + (b - a) * s / steps;
                    holds(v3(m(feet.x, q.x), 0, m(feet.z, q.z)))
                });
                println!(
                    "A4READ before: carrier {j}, {name} + {} mm {q:?}: in the cut: {}; ground built again from the \
                     log (NOT the running ground: an old cut of it may be missing here) holds the way: {way}; the \
                     nearest other body {:?} µm",
                    d / 1000,
                    goes.cuts(w, part, q),
                    others.iter().map(|o| plan(*o, q)).min()
                );
            }
        }
    }
    Some(span)
}
