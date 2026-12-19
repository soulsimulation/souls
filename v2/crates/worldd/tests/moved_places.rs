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
//! (a body in a thing's place is at that thing). Two rows of one body in a row more than [`STEP`] apart are a place
//! changed without the way between (#8726: however many ticks apart, as a body's rows are written only when it moves).
//! None is allowed, for either body, over the whole log.
//!
//! `cargo test -p worldd --test moved_places -- --nocapture` from `v2/` (one world, about four minutes).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use replica::effects::{Actor, Body, Change, TransferRec};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::Vec3;
use replica::rules::json::{self, Value as Json};
use worldd::answers::{self, JOIN};

mod body_steps;
use body_steps::{Row, STEP, flat, in_world, jumps, jumps_over, parts, rows};
mod world_child;
use world_child::SpawnWorld;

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
                for name in ["chair", "card_table", "bench", "bicycle", "bike_rack"] {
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
                a.push(on_ground("bicycle", "bicycle", (20_000, 22_000), "[]"));
                a.push(on_ground("rack", "bike_rack", (20_000, 31_000), "[]"));
                a.push(marker("mark-chair", (6_000, -15_000)));
                a.push(marker("mark-table", (-6_000, -14_000)));
            }
            _ => {}
        }
    }
    f.to_json()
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

/// #8726: the check finds a body handed 5 m at once after it stood still for 100 ticks (its rows 100 ticks apart),
/// and passes a walk of 0.07 m a tick and a step of 0.62 m onto a place. The check before judged distance over ticks
/// and passed the first.
#[test]
fn the_check_finds_a_jump_after_a_body_stood_still() {
    let row = |tick: u64, x: i64| Row {
        tick,
        at: Vec3::new(x, 0, 0),
        seat: None,
    };
    let walk: Vec<Row> = (0..20).map(|t| row(t, 70_000 * t as i64)).collect();
    let (found, longest) = jumps(&walk);
    assert!(found.is_empty() && longest == 70_000, "{found:?} {longest}");
    let onto = [row(0, 0), row(1, 620_000)];
    assert!(jumps(&onto).0.is_empty(), "a step onto a place");
    let still_then_handed = [row(0, 0), row(1, 0), row(101, 5_000_000)];
    let (found, longest) = jumps(&still_then_handed);
    assert_eq!(found.len(), 1, "{found:?}");
    assert_eq!(longest, 5_000_000);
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

    // The check: every row of both bodies, in the world's frame.
    let (me, other) = souls.get().expect("both Souls were born");
    let things = [chair, table, bench];
    let mut all = Vec::new();
    let mut seated = Vec::new();
    for (who, body) in [("the first Soul", me), ("the second Soul", other)] {
        let rows = rows(&dir, &im.tree, &things, body);
        let (found, longest) = jumps(&rows);
        let sat = [chair, table, bench].map(|t| seated_rows(&rows, t));
        println!(
            "{who}: {} rows; in the chair {}, at the table {}, on the bench {}; longest step {:.3} m; \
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

/// One served world of [`world`] for a scenario of #8725 or #8726: seeded in its own folder, its two Souls joined, the
/// scenario played to its end or its first unexpected answer, then judged by [`jumps`] over every row of both bodies.
fn scenario(
    name: &str,
    play: impl FnOnce(&mut Client, &mut Client, Id, Id, &import_eden::Import, &Path),
) {
    reopened(
        name,
        play,
        None::<fn(&mut Client, &mut Client, Id, Id, &import_eden::Import, &Path)>,
    );
}

/// [`scenario`], the world killed after `play` and, with `again`, served again from its log for it.
fn reopened(
    name: &str,
    play: impl FnOnce(&mut Client, &mut Client, Id, Id, &import_eden::Import, &Path),
    again: Option<impl FnOnce(&mut Client, &mut Client, Id, Id, &import_eden::Import, &Path)>,
) {
    reopened_in(
        (&world(), &["chair", "table", "bench", "bicycle"], STEP),
        name,
        play,
        again,
    );
}

/// [`reopened`], in the world of the facts `text`, its bodies in the places of the things `used`, and no step of one
/// longer than `most`, µm.
fn reopened_in(
    (text, used, most): (&str, &[&str], i64),
    name: &str,
    play: impl FnOnce(&mut Client, &mut Client, Id, Id, &import_eden::Import, &Path),
    again: Option<impl FnOnce(&mut Client, &mut Client, Id, Id, &import_eden::Import, &Path)>,
) {
    let im = import_eden::load(text).expect("the world loads");
    let lineage = im.nodes["world"].scope();
    let base = std::env::var_os("MOVED_PLACES_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let tmp = base.join(format!("moved-places-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(&tmp).unwrap();
    let facts = tmp.join("facts.json");
    std::fs::write(&facts, text).unwrap();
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
        souls.set(Some((born[0], born[1])));
        play(&mut a, &mut b, born[0], born[1], &im, &dir);
        let (first, second) = (a.2, b.2);
        drop(a);
        drop(b);
        drop(served);
        if let Some(again) = again {
            let served = serve(&dir);
            let mut a = connect(&dir, 1, first, lineage);
            let mut b = connect(&dir, 2, second, lineage);
            again(&mut a, &mut b, born[0], born[1], &im, &dir);
            drop(a);
            drop(b);
            drop(served);
        }
    }));
    let (me, other) = souls.get().expect("both Souls were born");
    let things: Vec<Id> = used.iter().map(|n| im.nodes[*n]).collect();
    let mut all = Vec::new();
    for (who, body) in [("the first Soul", me), ("the second Soul", other)] {
        let rows = rows(&dir, &im.tree, &things, body);
        let (found, longest) = jumps_over(&rows, most);
        println!(
            "{name}: {who}: {} rows; longest step {:.3} m (bound {:.1} m); jumps {}",
            rows.len(),
            longest as f64 / 1e6,
            most as f64 / 1e6,
            found.len()
        );
        for j in &found {
            println!("  {who}: {j}");
        }
        all.extend(found.into_iter().map(|j| format!("{who}: {j}")));
    }
    assert!(
        all.is_empty(),
        "{name}: bodies changed place without the way between:\n{}",
        all.join("\n")
    );
    if let Err(stopped) = played {
        std::panic::resume_unwind(stopped);
    }
    let _ = std::fs::remove_dir_all(&tmp);
}

/// A point on the open ground, the world's frame, mm, as a walk's argument.
fn ground_point(x: i64, z: i64) -> BTreeMap<u64, Value> {
    let int =
        |v: i64| u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint);
    BTreeMap::from([(
        1,
        Value::Array(vec![int(x * 1_000), int(0), int(z * 1_000)]),
    )])
}

/// `refused` is the world's `thing-in-use`, naming the way out.
fn in_use(what: &str, refused: &Result<Vec<u64>, String>) {
    let why = refused.as_ref().expect_err(what);
    assert!(
        why.starts_with("thing-in-use") && why.contains("next: ask") && why.contains("to leave it"),
        "{what}: {why}"
    );
}

/// #8725 (and #8726 case 1): a chair a Soul sits in is not picked up from under it. The second Soul's `pick_up` is
/// refused `thing-in-use`, naming the sitter and the way out; once the sitter has stood, the pick-up is done, the chair
/// is carried 9 m and set down, and the first Soul sits on it there and stands. Every step of both bodies stays under
/// [`STEP`].
///
/// Main before this: the pick-up is done with the sitter in the chair; the chair is carried and set down; the sitter's
/// rise stands it at the stand point the chair had before it was moved, metres away in one step.
#[test]
fn a_seat_in_use_is_not_picked_up_from_under_its_sitter() {
    scenario("seat-in-use", |a, b, me, other, im, dir| {
        let (chair, ground) = (im.nodes["chair"], im.nodes["ground"]);
        a.walk(chair);
        a.form("sit", chair);
        b.walk(chair);
        let taken = b.act("eden:pick_up", Some(other), thing_arg(chair));
        if taken.is_ok() {
            // As main does: carried away with its sitter, set down, and the sitter stands. Each answer is printed and
            // the scenario goes on, so the check below reads what the world did.
            let _ = b.act("eden:walk", Some(ground), ground_point(4_000, 22_000));
            let _ = b.act("hands:set-down", Some(chair), word("here"));
            let _ = a.act("eden:stand", Some(me), BTreeMap::new());
        }
        in_use("a pick-up from under a sitter", &taken);
        assert_eq!(placed(dir, chair).0, ground, "the chair stays where it is");
        a.form("stand", me);
        b.done("eden:pick_up", other, thing_arg(chair));
        b.done("eden:walk", ground, ground_point(4_000, 22_000));
        b.done("hands:set-down", chair, word("here"));
        b.done("eden:walk", ground, ground_point(-4_000, 18_000));
        a.form("sit", chair);
        a.form("stand", me);
    });
}

/// #8725 on a thing that is not a seat: a card table a Soul is joined at (`sit_in`) is not pushed from under it. The
/// second Soul's `push` is refused `thing-in-use` with the way out; once the first has left, the push is done, the
/// table moved 9 m and set down, and the first Soul joins it there and leaves. Every step stays under [`STEP`].
#[test]
fn a_join_point_in_use_is_not_pushed_from_under_its_member() {
    scenario("join-in-use", |a, b, _, other, im, dir| {
        let (table, ground) = (im.nodes["table"], im.nodes["ground"]);
        a.walk(table);
        a.form("sit_in", table);
        b.walk(table);
        let taken = b.act("eden:push", Some(other), thing_arg(table));
        if taken.is_ok() {
            let _ = b.act("eden:walk", Some(ground), ground_point(-6_000, 22_000));
            let _ = b.act("hands:set-down", Some(table), word("here"));
            let _ = a.act("eden:leave", Some(table), BTreeMap::new());
        }
        in_use("a push from under a member", &taken);
        assert_eq!(placed(dir, table).0, ground, "the table stays where it is");
        a.form("leave", table);
        b.done("eden:push", other, thing_arg(table));
        b.done("eden:walk", ground, ground_point(-6_000, 22_000));
        b.done("hands:set-down", table, word("here"));
        b.done("eden:walk", ground, ground_point(-14_000, 18_000));
        a.form("sit_in", table);
        a.form("leave", table);
    });
}

/// #8726 case 2: a chair held in a Soul's hands offers no place. The second Soul's sit on it is refused
/// `thing-not-at-rest` with the way out; once it is carried 9 m and set down, the second Soul sits on it there and
/// stands. Every step stays under [`STEP`].
///
/// Main before this: the sit reads the place the chair had where it was picked up, and hands the body into the chair
/// in the other Soul's hands.
#[test]
fn a_held_seat_offers_no_place_until_it_is_set_down() {
    scenario("held-seat", |a, b, me, other, im, _| {
        let (chair, ground) = (im.nodes["chair"], im.nodes["ground"]);
        a.walk(chair);
        a.done("eden:pick_up", me, thing_arg(chair));
        let sat = b.act("eden:sit", Some(chair), BTreeMap::new());
        if sat.is_ok() {
            // As main does: the sitter is in the held chair; it is carried, set down, and the sitter stands.
            let _ = a.act("eden:walk", Some(ground), ground_point(4_000, 22_000));
            let _ = a.act("hands:set-down", Some(chair), word("here"));
            let _ = b.act("eden:stand", Some(other), BTreeMap::new());
        }
        let why = sat.as_ref().expect_err("a sit on a held chair");
        assert!(
            why.starts_with("thing-not-at-rest")
                && why.contains("next: ask again once it is set down"),
            "{why}"
        );
        a.done("eden:walk", ground, ground_point(4_000, 22_000));
        a.done("hands:set-down", chair, word("here"));
        a.done("eden:walk", ground, ground_point(-4_000, 18_000));
        b.form("sit", chair);
        b.form("stand", other);
    });
}

/// #8726 case 4: a bicycle pushed 9 m and parked in a slot of a rack (a thing at rest, its slot at a point) is mounted
/// where it is parked. Every step stays under [`STEP`].
///
/// Main before this: a thing in any slot counted as held, so its saddle stayed registered where the bicycle had stood,
/// and the rider was handed from there into the rack.
#[test]
fn a_thing_parked_in_a_resting_slot_is_used_where_it_is_parked() {
    scenario("parked", |a, b, me, other, im, dir| {
        let (bicycle, rack) = (im.nodes["bicycle"], im.nodes["rack"]);
        a.walk(bicycle);
        a.done("eden:push", me, thing_arg(bicycle));
        a.walk(rack);
        a.form("park", rack);
        assert_eq!(placed(dir, bicycle).0, rack, "in the rack");
        a.done(
            "eden:walk",
            im.nodes["ground"],
            ground_point(10_000, 18_000),
        );
        b.form("ride", bicycle);
        b.form("stand", other);
    });
}

/// #8725, #8726 over a restart: a world killed with a chair in one Soul's hands and the other joined at a card table
/// opens with the same of it. The chair offers no place and the table is in use, each said in the same words as before;
/// both things are where they were. Then the chair is set down and sat on, the table is still not pushed from under
/// its member, and the member leaves it. Every step stays under [`STEP`].
#[test]
fn a_thing_held_and_a_body_seated_are_the_same_when_the_world_is_opened_again() {
    let before = std::cell::RefCell::new(None);
    let asked = |a: &mut Client, me: Id, im: &import_eden::Import, dir: &Path| {
        let (chair, table) = (im.nodes["chair"], im.nodes["table"]);
        let sat = a.act("eden:sit", Some(chair), BTreeMap::new());
        let pushed = a.act("eden:push", Some(me), thing_arg(table));
        let why = sat.as_ref().expect_err("a sit on the held chair");
        assert!(why.starts_with("thing-not-at-rest"), "{why}");
        assert!(pushed.is_err(), "a push from under the member");
        assert_eq!(placed(dir, chair).0, me, "in the first Soul's hands");
        (sat, pushed, placed(dir, chair), placed(dir, table))
    };
    reopened(
        "opened-again",
        |a, b, me, _, im, dir| {
            a.walk(im.nodes["chair"]);
            a.done("eden:pick_up", me, thing_arg(im.nodes["chair"]));
            b.walk(im.nodes["table"]);
            b.form("sit_in", im.nodes["table"]);
            *before.borrow_mut() = Some(asked(a, me, im, dir));
        },
        Some(
            |a: &mut Client, b: &mut Client, me, _, im: &import_eden::Import, dir: &Path| {
                let (chair, table) = (im.nodes["chair"], im.nodes["table"]);
                let now = asked(a, me, im, dir);
                assert_eq!(Some(now), before.take(), "the same after the restart");
                a.done("hands:set-down", chair, word("here"));
                a.form("sit", chair);
                a.form("stand", me);
                a.walk(table);
                let pushed = a.act("eden:push", Some(me), thing_arg(table));
                in_use("a push from under a member", &pushed);
                b.form("leave", table);
            },
        ),
    );
}

/// [`world`] with a second card table on the far side of the square, pushed into an alcove of a thick block: 150 mm from
/// its back and 350 mm from each side, so nobody fits behind it, and open ground before it.
fn against_a_wall() -> String {
    let mut f = json::parse(&world()).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let on_ground = |id: &str, kind: &str, (x, z): (i64, i64), solids: &str| {
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "{kind}@1", "ref": "{kind}@1", "parent": null,
                "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{id}",
                "solids": [{solids}]}}"#
        ))
        .unwrap()
    };
    for (k, v) in top.iter_mut() {
        if let ("things", Json::Arr(a)) = (k.as_str(), v) {
            for (id, at, half) in [
                ("behind", (-20_000, -1_500), [4_000, 1_500]),
                ("beside", (-21_800, 525), [1_000, 525]),
                ("beyond", (-18_200, 525), [1_000, 525]),
            ] {
                let solid = format!("[0, 0, {}, {}, 0, 0, 2000, 5, 0]", half[0], half[1]);
                a.push(on_ground(id, "testworld-box", at, &solid));
            }
            let table = "[0, 0, 450, 450, 0, 0, 740, 0, 0]";
            a.push(on_ground(
                "walled",
                "core-card_table",
                (-20_000, 600),
                table,
            ));
        }
    }
    f.to_json()
}

/// The place named `seat`, as the argument of a form that takes one.
fn seat(seat: &str) -> BTreeMap<u64, Value> {
    BTreeMap::from([(
        1,
        Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"seat".to_vec()),
            Value::Bytes(seat.as_bytes().to_vec()),
        ])]),
    )])
}

/// #8794 in a served world: a card table with one side against a wall. Asked for by name, that side's place is refused
/// at once with the way out; a join that names none is given another. The same after the world was killed and opened
/// again. Then the table is pushed into the open, and that place is taken by name and left.
///
/// Main before this: the named join is refused `souls:no-way`, as a way that was not found.
#[test]
fn a_place_nobody_can_stand_at_is_refused_by_name_until_the_table_is_moved_away() {
    let refused = |a: &mut Client, im: &import_eden::Import| {
        let named = a.act("eden:sit_in", Some(im.nodes["walled"]), seat("north"));
        let why = named.expect_err("nobody can stand at the wall's side");
        assert!(
            why.starts_with("place-no-ground") && why.contains("next: move the thing away"),
            "{why}"
        );
        a.form("sit_in", im.nodes["walled"]);
        a.form("leave", im.nodes["walled"]);
        why
    };
    let before = std::cell::RefCell::new(None);
    // A body at the table is put at its middle, up to 1.46 m from where this one's places are taken from.
    reopened_in(
        (&against_a_wall(), &["walled"], 1_500_000),
        "against-a-wall",
        |a, _, _, _, im, _| *before.borrow_mut() = Some(refused(a, im)),
        Some(
            |a: &mut Client, _: &mut Client, me, _, im: &import_eden::Import, _: &Path| {
                assert_eq!(Some(refused(a, im)), before.take(), "the same again");
                let (table, ground) = (im.nodes["walled"], im.nodes["ground"]);
                a.walk(table);
                a.done("eden:push", me, thing_arg(table));
                a.done("eden:walk", ground, ground_point(-20_000, 10_000));
                a.done("hands:set-down", table, word("here"));
                a.done("eden:sit_in", table, seat("north"));
                a.form("leave", table);
            },
        ),
    );
}
