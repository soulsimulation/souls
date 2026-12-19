//! #8385: the places a thing offers follow it when ordinary acts move it. A chair carried from the open ground into
//! the hall and set down there, and a card table pushed in after it, are sat on, joined, left and risen from where
//! they now stand: no body changes place faster than a body moves.
//!
//! Before the fix the world kept each thing's places (seat, join point, the point a walk to it aims at) where the
//! thing stood when the world started: a sit on the carried chair walked back out to the old stand point and was
//! handed into the chair's frame from there, metres away and through the hall's wall, and rose back outside; every
//! receipt said done.
//!
//! N2's test world (`testworld::generate`), served by `worldd serve` from `worldd seed` with the library's entries as
//! they are (`content/kinds`): a chair (`seating/chair.json`) and a card table (`games/card_table.json`) on the square
//! in front of the hall, a bench (`seating/bench.json`) nobody moves, and two marker boxes in the hall's foyer. Two
//! Souls with default bodies act through the world's socket, as the gateway would send their intents. No mind runs.
//!
//! - **Carried**: the first Soul walks into the hall (its door opens), back out, picks the chair up (the body's
//!   `pick_up`), carries it in and asks to set it down by a word that needs an anchor it does not give: refused, the
//!   chair still in its hands (a failed placement). Then it sets it down (`hands:set-down`, here): on the hall's floor.
//!   It sits on it (the chair's own `sit`) and stands.
//! - **Another body**: the second Soul sits on the moved chair and stands where the chair is.
//! - **Pushed**: the first Soul takes hold of the card table (the body's `push`), pushes it into the hall, sets it
//!   down, joins it (`sit_in`) and leaves it (`leave`).
//! - **Not moved**: the first Soul sits on the bench and stands (the control for the check below).
//! - **Opened again**: the world is killed and served again from its log; the first Soul sits on the chair and stands,
//!   joins the table and leaves.
//!
//! **The check** ([`jumps`]): every row the world's log holds of each body, in order, each laid in the world's frame
//! (a body in a thing's place is at that thing). Two rows of one body more than [`FAR`] apart, at more than [`FAST`],
//! are a place changed without the way between. None is allowed, for either body, over the whole log.
//!
//! `cargo test -p worldd --test moved_places -- --nocapture` from `v2/` (one world, about four minutes).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use replica::effects::{Actor, Body, Change, Part, TransferRec};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::{Pose, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::tree::Tree;
use worldd::answers::{self, JOIN};

mod world_child;
use world_child::SpawnWorld;

/// Two rows of one body farther apart than this, µm, are looked at: a seat's own offset inside its thing, a step
/// onto it and a step off it are all under it (the card table's places are 0.62 m from its middle, their stand points
/// 0.81 m).
const FAR: i64 = 1_500_000;
/// And faster than this, µm a tick (8 m/s at 20 ticks a second), are a jump: a walk is 1.4 m/s.
const FAST: i64 = 400_000;

/// The world's end of the gateway's socket, as one Soul: its socket, id, last sequence and the world's lineage.
struct Client(UnixStream, Id, u64, Scope);

impl Client {
    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<Vec<u64>, String> {
        self.2 += 1;
        let i = Intent {
            actor: Actor::Soul(self.1),
            verb: Name::new(verb).unwrap(),
            target: target.map(Target::Node),
            parameters,
            sequence: self.2,
            basis: Version {
                lineage: self.3,
                zone: Id::new(self.3, 0).unwrap(),
                epoch: 1,
                sequence: 0,
            }
            .to_value(),
            expiry: answers::now() + 300_000_000,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        let bytes = encode(&i.to_value()).unwrap();
        self.0
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        self.0.write_all(&bytes).unwrap();
        // A progress answer (kind 3 with the µs left) comes before the act's own answer: read past.
        let a = loop {
            let mut len = [0u8; 4];
            self.0.read_exact(&mut len).expect("an answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            self.0.read_exact(&mut frame).unwrap();
            let Value::Map(mut m) = decode(&frame).unwrap().value else {
                panic!("a frame")
            };
            let Some(Value::Map(a)) = m.remove(&2) else {
                panic!("an answer")
            };
            if !matches!(
                (a.get(&3), a.get(&answers::LEFT)),
                (Some(Value::Uint(3)), Some(Value::Uint(_)))
            ) {
                break a;
            }
        };
        let answer = match (a.get(&3), a.get(&5), a.get(&4)) {
            (Some(Value::Uint(1)), Some(Value::Array(e)), _) => Ok(e
                .iter()
                .map(|v| if let Value::Uint(n) = v { *n } else { 0 })
                .collect()),
            (Some(Value::Uint(2)), _, Some(Value::Text(t))) => {
                let why = match a.get(&8) {
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    _ => "no words".to_owned(),
                };
                Err(format!("{}: {why}", t.as_str()))
            }
            other => panic!("an answer: {other:?}"),
        };
        println!("{verb}: {answer:?}");
        answer
    }

    /// `verb`, done.
    fn done(&mut self, verb: &str, target: Id, parameters: BTreeMap<u64, Value>) {
        let done = self.act(verb, Some(target), parameters);
        assert!(done.is_ok(), "{verb}: {done:?}");
    }

    /// The thing's entry form `form` (its namespace's verb), done.
    fn form(&mut self, form: &str, thing: Id) {
        self.done(&format!("eden:{form}"), thing, BTreeMap::new());
    }

    /// An ordinary walk to `thing`, done.
    fn walk(&mut self, thing: Id) {
        self.form("walk", thing);
    }
}

/// A form of the body's own that takes a thing: its one argument.
fn thing_arg(thing: Id) -> BTreeMap<u64, Value> {
    BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"thing".to_vec()),
            thing.to_value(),
        ])]),
    )])
}

/// A set-down's word.
fn word(w: &str) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, Value::Text(Name::new(&format!("place:{w}")).unwrap()))])
}

/// A served world; ended when dropped.
struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `worldd serve` on the world in `dir`, once it listens.
fn serve(dir: &Path) -> Served {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(dir)
        .stdout(Stdio::piped())
        .spawn_world()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let served = Served(child);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    print!("serve: {line}");
    // The world's stdout stays read: with the pipe closed, its next line would panic the thread that wrote it.
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    served
}

/// Soul `n` on the world's socket in `dir`, its last sequence `seq`.
fn connect(dir: &Path, n: u64, seq: u64, lineage: Scope) -> Client {
    let s = UnixStream::connect(dir.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
    Client(s, Id::new(Scope([0xc1; 16]), n).unwrap(), seq, lineage)
}

/// N2's test world with the chair, the card table and the bench on the square in front of the hall (the world's
/// frame, mm: the hall's front door is at x 0, z 42 000), and a marker box in each half of the hall's foyer (the
/// hall's frame, its middle: the door at z -20 000, the first row of seats at z -6 000).
fn world() -> String {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let kind = |name: &str| {
        json::parse(&format!(
            r#"{{"ref": "core-{name}@1", "hash": "{}", "name": "core:{name}", "form": "point"}}"#,
            replica::encode::to_hex(&replica::ids::sha256(
                format!("souls/testworld/core-{name}@1").as_bytes()
            ))
        ))
        .unwrap()
    };
    let on_ground = |id: &str, kind: &str, (x, z): (i64, i64), solids: &str| {
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "core-{kind}@1", "ref": "core-{kind}@1", "parent": null,
                "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{id}",
                "solids": {solids}}}"#
        ))
        .unwrap()
    };
    let marker = |id: &str, (x, z): (i64, i64)| {
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "testworld-box@1", "ref": "testworld-box@1", "parent": "hall",
                "slot": {{"room": "hall"}}, "pose": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{id}",
                "solids": [[0, 0, 150, 150, 0, 0, 300, 5, 0]]}}"#
        ))
        .unwrap()
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => {
                for name in ["chair", "card_table", "bench"] {
                    a.push(kind(name));
                }
            }
            ("things", Json::Arr(a)) => {
                a.push(on_ground(
                    "chair",
                    "chair",
                    (4_000, 31_000),
                    "[[0, -180, 200, 20, 0, 0, 900, 0, 0], [0, 0, 200, 200, 0, 400, 450, 0, 0]]",
                ));
                a.push(on_ground(
                    "table",
                    "card_table",
                    (-6_000, 31_000),
                    "[[0, 0, 400, 400, 0, 0, 740, 0, 0]]",
                ));
                // Eden 2026's bench, as its facts export it.
                a.push(on_ground(
                    "bench",
                    "bench",
                    (12_000, 24_000),
                    "[[-720,0,20,235,0,15,425,0,0],[720,0,20,235,0,15,425,0,0],[-720,-218,30,52,0,369,625,0,0],\
                     [-720,-262,30,52,0,615,871,0,0],[720,-218,30,52,0,369,625,0,0],[720,-262,30,52,0,615,871,0,0]]",
                ));
                a.push(marker("mark-chair", (6_000, -15_000)));
                a.push(marker("mark-table", (-6_000, -14_000)));
            }
            _ => {}
        }
    }
    f.to_json()
}

/// Every part of the world's log in `dir`, in order.
fn parts(dir: &Path) -> Vec<Part> {
    sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| Part::read(r).unwrap())
        .collect()
}

/// What the world's log says of `node` now: its parent and its place in its parent's frame, µm, from its create
/// through every move after it.
fn placed(dir: &Path, node: Id) -> (Id, Vec3) {
    let mut at = None;
    for p in parts(dir) {
        for e in p.effects {
            match e.body {
                Body::Changes(cs) => {
                    for c in cs {
                        match c.change {
                            Change::Create { node: n, pose, .. }
                            | Change::Reparent { node: n, pose, .. }
                                if n == node =>
                            {
                                at = Some((pose.frame.node, pose.position));
                            }
                            _ => {}
                        }
                    }
                }
                Body::Transfer(TransferRec::Leave { node: n, pose, .. }) if n == node => {
                    at = Some((pose.frame.node, pose.position));
                }
                _ => {}
            }
        }
    }
    at.expect("the node is in the log")
}

/// The bodies the log creates, in order (the world is seeded with none): each Soul's, in the order they joined.
fn bodies(dir: &Path) -> Vec<Id> {
    let mut out = Vec::new();
    for p in parts(dir) {
        for e in p.effects {
            if let Body::Changes(cs) = e.body {
                for c in cs {
                    if let Change::Create { node, kind, .. } = c.change
                        && kind.as_str().contains("body")
                    {
                        out.push(node);
                    }
                }
            }
        }
    }
    out
}

/// Point `at` of `node`'s frame in the world's frame, µm, by the seeded tree (floors, rooms and the things nobody
/// moves keep their places); none for a node the seeded tree does not hold.
fn in_world(tree: &Tree, mut node: Id, mut at: Vec3) -> Option<Vec3> {
    for _ in 0..64 {
        let n = tree.node(tree.handle(node)?)?;
        let (Some(p), Some(parent)) = (n.place(), n.parent()) else {
            return Some(at);
        };
        at = p.position.plus(p.orientation.rotate(at).ok()?).ok()?;
        node = parent;
    }
    None
}

/// One row of a body: its tick and where it is in the world's frame, µm; `seat` when it is in a thing's place.
struct Row {
    tick: u64,
    at: Vec3,
    seat: Option<Id>,
}

/// Every row the log holds of `body`, in order, each in the world's frame: on a floor, its own point; in a place of
/// one of `things` (each with where it stands now), that thing's point. A row in any other frame fails the test.
fn rows(dir: &Path, tree: &Tree, things: &BTreeMap<Id, Vec3>, body: Id) -> Vec<Row> {
    let mut out = Vec::new();
    for p in parts(dir) {
        let Some(Value::Uint(tick)) = p.rest.get(&answers::TICK) else {
            continue;
        };
        let Some(Value::Array(list)) = p.rest.get(&answers::BODIES) else {
            continue;
        };
        for v in list {
            let (id, pose, _): (Id, Pose, _) =
                worldd::bodies::read_row(v).expect("a body's row reads");
            if id != body {
                continue;
            }
            let (at, seat) = match things.get(&pose.frame.node) {
                Some(at) => (*at, Some(pose.frame.node)),
                None => (
                    in_world(tree, pose.frame.node, pose.position).unwrap_or_else(|| {
                        panic!("tick {tick}: a row in a frame the test does not know")
                    }),
                    None,
                ),
            };
            out.push(Row {
                tick: *tick,
                at,
                seat,
            });
        }
    }
    out
}

fn flat(a: Vec3, b: Vec3) -> i64 {
    let (x, z) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
    (x * x + z * z).isqrt() as i64
}

/// The jumps in `rows`: each pair of rows one after the other more than [`FAR`] apart at more than [`FAST`] a tick,
/// in words; and the longest step between two rows a tick apart, µm.
fn jumps(rows: &[Row]) -> (Vec<String>, i64) {
    let (mut out, mut longest) = (Vec::new(), 0);
    let m = |v: Vec3| format!("({:.2}, {:.2})", v.x as f64 / 1e6, v.z as f64 / 1e6);
    for w in rows.windows(2) {
        let (a, b) = (&w[0], &w[1]);
        let d = flat(a.at, b.at);
        // A restart numbers its ticks on; rows of one tick, or out of order, count as a tick apart.
        let ticks = i64::try_from(b.tick.saturating_sub(a.tick).max(1)).unwrap_or(i64::MAX);
        if ticks == 1 {
            longest = longest.max(d);
        }
        if d > FAR && d / ticks > FAST {
            out.push(format!(
                "tick {} to {}: {:.2} m at once, from {} to {}{}",
                a.tick,
                b.tick,
                d as f64 / 1e6,
                m(a.at),
                m(b.at),
                match (a.seat, b.seat) {
                    (None, Some(_)) => " (handed into a place)",
                    (Some(_), None) => " (handed out of a place)",
                    _ => "",
                }
            ));
        }
    }
    (out, longest)
}

/// How many of `rows` are in a place of `thing`.
fn seated_rows(rows: &[Row], thing: Id) -> usize {
    rows.iter().filter(|r| r.seat == Some(thing)).count()
}

#[test]
fn a_carried_chair_and_a_pushed_table_are_sat_on_and_left_where_they_now_stand() {
    let text = world();
    let im = import_eden::load(&text).expect("the world loads");
    let lineage = im.nodes["world"].scope();
    let (chair, table, bench) = (im.nodes["chair"], im.nodes["table"], im.nodes["bench"]);
    let (mark_chair, mark_table) = (im.nodes["mark-chair"], im.nodes["mark-table"]);
    let (ground, hall) = (im.nodes["ground"], im.nodes["hall/floor-0"]);
    // Inside the hall, in the world's frame: past its front wall (z 42 m), short of its seats.
    let in_hall = |p: Vec3| p.z > 42_500_000 && p.z < 56_000_000 && p.x.abs() < 15_000_000;
    let base = std::env::var_os("MOVED_PLACES_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let tmp = base.join(format!("moved-places-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let facts = tmp.join("facts.json");
    std::fs::write(&facts, &text).unwrap();
    let dir = tmp.join("w");
    let seeded = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .arg("--entries")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"))
        .args(["--souls", "0", "--at", "0,26"])
        .output()
        .unwrap();
    assert!(
        seeded.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    let start = |thing: Id| in_world(&im.tree, thing, Vec3::ZERO).expect("in the seeded tree");
    let now = |thing: Id| {
        let (parent, at) = placed(&dir, thing);
        (
            parent,
            in_world(&im.tree, parent, at).expect("on a node of the seeded tree"),
        )
    };
    assert_eq!(
        now(chair),
        (ground, start(chair)),
        "the chair starts outside"
    );
    assert_eq!(
        now(table),
        (ground, start(table)),
        "the table starts outside"
    );

    // The scenario, played to its end or to its first act that is not answered as it should be: the check below reads
    // the log either way, so a world that moves a body at once is told by its rows, whatever its receipts said.
    let souls = std::cell::Cell::new(None);
    let played = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let served = serve(&dir);
        let mut a = connect(&dir, 1, 0, lineage);
        a.act(JOIN, None, BTreeMap::new())
            .expect("born by the entry");
        let mut b = connect(&dir, 2, 0, lineage);
        b.act(JOIN, None, BTreeMap::new())
            .expect("born by the entry");
        let born = bodies(&dir);
        assert_eq!(born.len(), 2, "two bodies");
        let (me, other) = (born[0], born[1]);
        souls.set(Some((me, other)));

        // Carried: into the hall with free hands (its door opens), out, and in again with the chair.
        a.walk(mark_chair);
        a.walk(chair);
        a.done("eden:pick_up", me, thing_arg(chair));
        assert_eq!(placed(&dir, chair).0, me, "in the body's hands");
        a.walk(mark_chair);
        // A failed placement: `on` needs an anchor. Refused, the chair still held.
        let failed = a.act("hands:set-down", Some(chair), word("on"));
        assert!(failed.is_err(), "a set-down on nothing: {failed:?}");
        assert_eq!(placed(&dir, chair).0, me, "still in the body's hands");
        a.done("hands:set-down", chair, word("here"));
        let (parent, chair_at) = now(chair);
        println!("the chair: on {parent:?} (the hall's floor {hall:?}) at {chair_at:?}");
        assert!(
            parent != ground && in_hall(chair_at),
            "set down in the hall: on {parent:?} at {chair_at:?}"
        );
        assert!(
            flat(chair_at, start(chair)) > 10_000_000,
            "more than 10 m from where it stood"
        );
        a.form("sit", chair);
        a.form("stand", me);

        // Another body: the first Soul steps away from the chair's stand point; the second sits on the chair where it now
        // stands, and rises there.
        a.walk(mark_table);
        b.form("sit", chair);
        b.form("stand", other);
        assert_eq!(now(chair), (parent, chair_at), "left where it is");
        // Out of the first Soul's way: onto the square, west of everything the first Soul goes to.
        let int = |v: i64| {
            u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
        };
        let aside = Value::Array(vec![int(-14_000_000), int(0), int(24_000_000)]);
        b.done("eden:walk", ground, BTreeMap::from([(1, aside)]));

        // Pushed: the card table, into the other half of the foyer.
        a.walk(table);
        a.done("eden:push", me, thing_arg(table));
        assert_eq!(placed(&dir, table).0, me, "held to push");
        a.walk(mark_table);
        a.done("hands:set-down", table, word("here"));
        let (table_on, table_at) = now(table);
        println!("the table: on {table_on:?} at {table_at:?}");
        assert!(
            table_on != ground && in_hall(table_at),
            "set down in the hall: on {table_on:?} at {table_at:?}"
        );
        a.form("sit_in", table);
        a.form("leave", table);

        // Not moved: the bench on the square.
        a.form("sit", bench);
        a.form("stand", me);

        // Opened again: the same from the log.
        let (seq, lineage) = (a.2, a.3);
        drop(a);
        drop(b);
        drop(served);
        let served = serve(&dir);
        let mut a = connect(&dir, 1, seq, lineage);
        assert_eq!(now(chair), (parent, chair_at), "kept over the restart");
        assert_eq!(now(table), (table_on, table_at), "kept over the restart");
        a.form("sit", chair);
        a.form("stand", me);
        a.form("sit_in", table);
        a.form("leave", table);
        drop(a);
        drop(served);
    }));

    // The check: every row of both bodies, in the world's frame. A thing still in a body's hands has no place here.
    let (me, other) = souls.get().expect("both Souls were born");
    let mut things = BTreeMap::from([(bench, start(bench))]);
    for thing in [chair, table] {
        let (parent, at) = placed(&dir, thing);
        if let Some(at) = in_world(&im.tree, parent, at) {
            things.insert(thing, at);
        }
    }
    let mut all = Vec::new();
    let mut seated = Vec::new();
    for (who, body) in [("the first Soul", me), ("the second Soul", other)] {
        let rows = rows(&dir, &im.tree, &things, body);
        let (found, longest) = jumps(&rows);
        let sat = [chair, table, bench].map(|t| seated_rows(&rows, t));
        println!(
            "{who}: {} rows; in the chair {}, at the table {}, on the bench {}; longest step in one tick {:.3} m; \
             jumps {}",
            rows.len(),
            sat[0],
            sat[1],
            sat[2],
            longest as f64 / 1e6,
            found.len()
        );
        for j in &found {
            println!("  {who}: {j}");
        }
        seated.push(sat);
        all.extend(found.into_iter().map(|j| format!("{who}: {j}")));
    }
    assert!(
        all.is_empty(),
        "bodies changed place without the way between:\n{}",
        all.join("\n")
    );
    if let Err(stopped) = played {
        std::panic::resume_unwind(stopped);
    }
    // The check saw what it judges: the first body was in each place, the second in the chair.
    assert!(
        seated[0].iter().all(|n| *n > 0) && seated[1][0] > 0,
        "rows in each place: {seated:?}"
    );
    let _ = std::fs::remove_dir_all(&tmp);
}
