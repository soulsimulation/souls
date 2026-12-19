//! #8513: a walk to a thing by its identity goes to where the thing is now, and its end says how far from there it is.
//!
//! N2's test world, served by `worldd serve` from `worldd seed` with the library's entries: two tables 24 m apart on the
//! open square, a cup on the first, and a second cup on a third table that nobody moves (the control). Two Souls act
//! through the world's socket. Every reading is from the world's log: the cup's parent and pose, where the body stood
//! as its walk ended (`souls:move-ended`, fields 3 and 4), and the distance the Soul is told (field 7). No mind runs.
//!
//! `cargo test -p worldd --test walk_to_moved_thing -- --nocapture` from `v2/`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use replica::effects::{Actor, Body, Change, TransferRec, read_id};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::Vec3;
use replica::rules::json::{self, Value as Json};
use worldd::answers::{self, JOIN, MOVE_ENDED};

mod body_steps;
use body_steps::{flat, in_world, parts};
mod world_child;
use world_child::SpawnWorld;

/// How near a thing on a table a done walk to it ends, µm: half the table (0.385 m), a body's room and the spot
/// table's pitch, with another body's room beside.
const NEAR: i64 = 1_600_000;

/// How near the thing's support a done walk ends, µm: [`NEAR`] less half the fixture's table (a body's room and the
/// spot table's pitch).
const BESIDE: i64 = NEAR - 385_000;

/// The world's end of the gateway's socket, as one Soul: its socket, id, last sequence and the world's lineage.
struct Client(UnixStream, Id, u64, Scope);

impl Client {
    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<Vec<u64>, String> {
        self.send(verb, target, parameters);
        self.answer(verb)
    }

    fn send(&mut self, verb: &str, target: Option<Id>, parameters: BTreeMap<u64, Value>) {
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
    }

    fn answer(&mut self, verb: &str) -> Result<Vec<u64>, String> {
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

/// A point on the open ground, the world's frame, mm, as a walk's argument.
fn ground_point(x: i64, z: i64) -> BTreeMap<u64, Value> {
    let int =
        |v: i64| u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint);
    BTreeMap::from([(
        1,
        Value::Array(vec![int(x * 1_000), int(0), int(z * 1_000)]),
    )])
}

/// The tables' middles and the cups, the world's frame, mm: the cup starts on `FIRST`; the control stays on `STILL`.
const FIRST: (i64, i64) = (-8_000, 31_000);
const SECOND: (i64, i64) = (16_000, 31_000);
const STILL: (i64, i64) = (4_000, 18_000);
/// A box of its own, 84 mm high, for a thing as low as the cup: its take is written through the walkers' map (it has a
/// box), its set-down is not (it is walked over).
const LOW_BOX: &str = r#", "solids": [[0, 0, 45, 42, 0, 0, 84, 0, 0]]"#;
/// A chair on the square: a thing that offers a place, unlike the cup.
const CHAIR: (i64, i64) = (-12_000, 24_000);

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
    let table = |id: &str, (x, z): (i64, i64)| {
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "core-table@1", "ref": "core-table@1", "parent": null,
                "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{id}",
                "solids": [[0, 0, 585, 385, 0, 0, 735, 0, 0]]}}"#
        ))
        .unwrap()
    };
    let cup = |id: &str, on: &str, x: i64, solids: &str| {
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "core-cup@1", "ref": "core-cup@1", "parent": "{on}",
                "pose": [{x}, 735, 0, 0], "scale_ppm": 1000000, "name": "{id}"{solids}}}"#
        ))
        .unwrap()
    };
    let (x, z) = CHAIR;
    let chair = json::parse(&format!(
        r#"{{"id": "chair", "def": "core-chair@1", "ref": "core-chair@1", "parent": null,
            "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "chair",
            "solids": [[0, -180, 200, 20, 0, 0, 900, 0, 0], [0, 0, 200, 200, 0, 400, 450, 0, 0]]}}"#
    ))
    .unwrap();
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.extend(["table", "cup", "chair"].map(kind)),
            ("things", Json::Arr(a)) => {
                a.push(table("first", FIRST));
                a.push(table("second", SECOND));
                a.push(table("still", STILL));
                a.push(cup("cup", "first", 0, ""));
                a.push(cup("boxed", "first", 300, LOW_BOX));
                a.push(cup("control", "still", 0, ""));
                a.push(chair.clone());
            }
            _ => {}
        }
    }
    f.to_json()
}

/// A walk's end as the world recorded it for `body`: how, where the body stood (the world's frame) and how far from
/// its target the Soul is told it is, mm.
#[derive(Debug)]
struct End {
    how: String,
    at: Vec3,
    told: Option<u64>,
}

/// The last `souls:move-ended` of `body` in the log.
fn last_end(dir: &Path, tree: &replica::tree::Tree, body: Id) -> End {
    let int = |v: &Value| match v {
        Value::Uint(n) => *n as i64,
        Value::Nint(n) => -1 - *n as i64,
        _ => panic!("a whole number"),
    };
    let mut last = None;
    for p in parts(dir) {
        for e in p.effects {
            for n in e.events.iter().flatten() {
                if n.name.as_str() != MOVE_ENDED
                    || n.fields.get(&1).and_then(|v| read_id(v).ok()) != Some(body)
                {
                    continue;
                }
                let (Some(Value::Array(at)), Some(node)) = (n.fields.get(&3), n.fields.get(&4))
                else {
                    panic!("where the body stood")
                };
                let at = Vec3::new(int(&at[0]), int(&at[1]), int(&at[2]));
                last = Some(End {
                    how: match n.fields.get(&2) {
                        Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                        _ => String::new(),
                    },
                    at: in_world(tree, read_id(node).unwrap(), at).expect("on the ground"),
                    told: match n.fields.get(&7) {
                        Some(Value::Uint(mm)) => Some(*mm),
                        _ => None,
                    },
                });
            }
        }
    }
    last.expect("a walk's end in the log")
}

/// One served world, its two Souls joined, and the seeded tree.
struct Run {
    dir: PathBuf,
    im: import_eden::Import,
    a: Client,
    b: Client,
    me: Id,
    other: Id,
    _served: Served,
}

impl Run {
    fn open(name: &str) -> Run {
        Run::of(name, &world(), "0,26")
    }

    /// The world of facts `text`, its Souls born at `born` (m).
    fn of(name: &str, text: &str, born: &str) -> Run {
        let im = import_eden::load(text).expect("the world loads");
        let lineage = im.nodes["world"].scope();
        let base =
            std::env::var_os("MOVED_PLACES_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
        let tmp = base.join(format!("walk-moved-{name}-{}", std::process::id()));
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
            .args(["--souls", "0", "--at", born])
            .output()
            .unwrap();
        assert!(
            seeded.status.success(),
            "seed: {}",
            String::from_utf8_lossy(&seeded.stderr)
        );
        let served = serve(&dir);
        let mut a = connect(&dir, 1, 0, lineage);
        a.act(JOIN, None, BTreeMap::new())
            .expect("born by the entry");
        let mut b = connect(&dir, 2, 0, lineage);
        b.act(JOIN, None, BTreeMap::new())
            .expect("born by the entry");
        let born = bodies(&dir);
        assert_eq!(born.len(), 2, "two bodies");
        Run {
            dir,
            im,
            a,
            b,
            me: born[0],
            other: born[1],
            _served: served,
        }
    }

    fn id(&self, name: &str) -> Id {
        self.im.nodes[name]
    }

    /// Where the log has `thing` now: its parent and its place in the world's frame.
    fn now(&self, thing: Id) -> (Id, Vec3) {
        let (parent, at) = placed(&self.dir, thing);
        let at = in_world(&self.im.tree, parent, at).expect("on a node of the seeded tree");
        (parent, at)
    }

    /// The last walk of `body`, to `thing`, ended done beside where the log has the thing now, and said so truly.
    fn arrived(&self, what: &str, body: Id, thing: Id) {
        let (parent, at) = self.now(thing);
        let end = last_end(&self.dir, &self.im.tree, body);
        let off = flat(end.at, at);
        println!("{what}: the thing on {parent:?} at {at:?}; {end:?}; {off} um from it");
        assert!(end.how.starts_with("done"), "{what}: {end:?}");
        assert!(off < NEAR, "{what}: done {off} um from the thing");
        let told = end.told.expect("a distance is told") as i64;
        assert!(
            (told * 1_000 - off).abs() < 100_000,
            "{what}: told {told} mm, stood {off} um away"
        );
    }

    /// The first Soul takes `thing` and puts it on the second table, by ordinary acts.
    fn carry_to_second(&mut self, thing: &str) {
        let (cup, second) = (self.id(thing), self.id("second"));
        self.a.done("eden:walk", cup, BTreeMap::new());
        self.a.done("eden:take", cup, BTreeMap::new());
        assert_eq!(placed(&self.dir, cup).0, self.me, "in the body's hand");
        self.a.done("eden:walk", second, BTreeMap::new());
        let on = BTreeMap::from([
            (1, Value::Text(Name::new("place:on").unwrap())),
            (2, second.to_value()),
        ]);
        self.a.done("hands:set-down", cup, on);
        assert_eq!(self.now(cup).0, second, "on the second table");
    }
}

/// The case of the issue: a walk to the cup before and after it is carried 24 m to another table, with a cup nobody
/// moves as the control, walked to before and after as well.
#[test]
fn a_walk_to_a_carried_thing_ends_where_it_now_stands() {
    let mut r = Run::open("carried");
    let (cup, control, ground) = (r.id("cup"), r.id("control"), r.id("ground"));
    r.b.done("eden:walk", cup, BTreeMap::new());
    r.arrived("before", r.other, cup);
    r.b.done("eden:walk", control, BTreeMap::new());
    r.arrived("the control, before", r.other, control);
    r.carry_to_second("cup");
    r.a.done("eden:walk", ground, ground_point(16_000, 22_000));
    r.b.done("eden:walk", control, BTreeMap::new());
    r.arrived("the control, after", r.other, control);
    r.b.done("eden:walk", cup, BTreeMap::new());
    r.arrived("after", r.other, cup);
}

/// The same for a low thing with a box of its own: the walkers' map hears of its take and never of its set-down.
#[test]
fn a_walk_to_a_carried_low_thing_with_a_box_ends_where_it_now_stands() {
    let mut r = Run::open("boxed");
    let (boxed, ground) = (r.id("boxed"), r.id("ground"));
    r.b.done("eden:walk", boxed, BTreeMap::new());
    r.arrived("boxed, before", r.other, boxed);
    r.carry_to_second("boxed");
    r.a.done("eden:walk", ground, ground_point(16_000, 22_000));
    r.b.done("eden:walk", ground, ground_point(0, 22_000));
    r.b.done("eden:walk", boxed, BTreeMap::new());
    r.arrived("boxed, after", r.other, boxed);
}

/// An occupied approach: the first Soul stays where it put the cup down, at the table; the second's walk to the cup
/// ends beside the cup all the same, and says how far from it it stands.
#[test]
fn a_walk_to_a_carried_thing_with_its_approach_occupied_ends_beside_it() {
    let mut r = Run::open("occupied");
    let cup = r.id("cup");
    r.carry_to_second("cup");
    r.b.done("eden:walk", cup, BTreeMap::new());
    r.arrived("occupied", r.other, cup);
}

/// Moved after the walk was planned: the second Soul is on its way to the cup when the first takes it and carries it
/// off. Its walk is never answered done away from the cup.
#[test]
fn a_walk_to_a_thing_taken_while_it_walks_is_not_done_where_the_thing_was() {
    let mut r = Run::open("taken");
    let (cup, second, ground) = (r.id("cup"), r.id("second"), r.id("ground"));
    r.a.done("eden:walk", cup, BTreeMap::new());
    r.b.done("eden:walk", ground, ground_point(14_000, 22_000));
    r.b.send("eden:walk", Some(cup), BTreeMap::new());
    r.a.done("eden:take", cup, BTreeMap::new());
    r.a.done("eden:walk", second, BTreeMap::new());
    let on = BTreeMap::from([
        (1, Value::Text(Name::new("place:on").unwrap())),
        (2, second.to_value()),
    ]);
    r.a.done("hands:set-down", cup, on);
    let answer = r.b.answer("eden:walk");
    let (_, at) = r.now(cup);
    let end = last_end(&r.dir, &r.im.tree, r.other);
    let off = flat(end.at, at);
    println!("taken on the way: {answer:?}; {end:?}; {off} um from the thing");
    assert!(
        answer.is_err() || off < NEAR,
        "done {off} um from the thing: {end:?}"
    );
}

/// Held: the first Soul took `thing` by `take` and stands with it at the second table, more than 20 m from where it
/// was. The second's walk to the thing is never answered done away from the body that holds it.
fn held(name: &str, thing: &str, take: impl FnOnce(&mut Client, Id, Id)) {
    let mut r = Run::open(name);
    let (thing, second, ground) = (r.id(thing), r.id("second"), r.id("ground"));
    r.a.done("eden:walk", thing, BTreeMap::new());
    take(&mut r.a, r.me, thing);
    assert_eq!(placed(&r.dir, thing).0, r.me, "in the body's hands");
    r.a.done("eden:walk", second, BTreeMap::new());
    let holder = last_end(&r.dir, &r.im.tree, r.me).at;
    r.b.done("eden:walk", ground, ground_point(0, 22_000));
    let answer = r.b.act("eden:walk", Some(thing), BTreeMap::new());
    let end = last_end(&r.dir, &r.im.tree, r.other);
    let off = flat(end.at, holder);
    println!("{name}: {answer:?}; {end:?}; {off} um from the body that holds it");
    assert!(
        answer.is_err() || off < NEAR,
        "done {off} um from the body that holds the thing: {end:?}"
    );
}

/// A thing with no place of its own, in a hand.
#[test]
fn a_walk_to_a_thing_in_a_hand_is_not_done_where_the_thing_was() {
    held("held", "cup", |a, _, cup| {
        a.done("eden:take", cup, BTreeMap::new())
    });
}

/// A thing that offers a place (a seat), in two hands: its place is taken back while it is carried (#8726), so a walk
/// to it never goes to that place's old stand point.
#[test]
fn a_walk_to_a_thing_with_a_place_in_the_hands_is_not_done_where_the_thing_was() {
    held("held-place", "chair", |a, me, chair| {
        let thing = Value::Array(vec![Value::Array(vec![
            Value::Bytes(b"thing".to_vec()),
            chair.to_value(),
        ])]);
        a.done("eden:pick_up", me, BTreeMap::from([(1, thing)]));
    });
}

/// Moved twice: carried to the second table, then on to the third. A walk to it ends at the third.
#[test]
fn a_walk_to_a_thing_carried_twice_ends_where_it_now_stands() {
    let mut r = Run::open("twice");
    let (cup, still, ground) = (r.id("cup"), r.id("still"), r.id("ground"));
    r.carry_to_second("cup");
    r.a.done("eden:walk", ground, ground_point(16_000, 24_000));
    r.a.done("eden:walk", cup, BTreeMap::new());
    r.arrived("the carrier, at the second table", r.me, cup);
    r.a.done("eden:take", cup, BTreeMap::new());
    r.a.done("eden:walk", still, BTreeMap::new());
    let on = BTreeMap::from([
        (1, Value::Text(Name::new("place:on").unwrap())),
        (2, still.to_value()),
    ]);
    r.a.done("hands:set-down", cup, on);
    assert_eq!(r.now(cup).0, still, "on the third table");
    r.a.done("eden:walk", ground, ground_point(10_000, 24_000));
    r.b.done("eden:walk", cup, BTreeMap::new());
    r.arrived("moved twice", r.other, cup);
}

/// A thing with a collision box, carried in two hands and set down on the open ground (its set-down is the one the
/// walking map may not hear of): a walk to it ends beside it, never inside its box, and says truly how far it is.
#[test]
fn a_walk_to_a_boxed_thing_set_down_on_open_ground_ends_beside_it() {
    let mut r = Run::open("boxed-ground");
    let (chair, ground, me) = (r.id("chair"), r.id("ground"), r.me);
    r.a.done("eden:walk", chair, BTreeMap::new());
    let thing = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"thing".to_vec()),
        chair.to_value(),
    ])]);
    r.a.done("eden:pick_up", me, BTreeMap::from([(1, thing)]));
    assert_eq!(placed(&r.dir, chair).0, me, "in the body's hands");
    r.a.done("eden:walk", ground, ground_point(10_000, 30_000));
    let on = BTreeMap::from([
        (1, Value::Text(Name::new("place:on").unwrap())),
        (2, ground.to_value()),
    ]);
    r.a.done("hands:set-down", chair, on);
    let (parent, at) = r.now(chair);
    assert_eq!(parent, ground, "on the ground");
    r.a.done("eden:walk", ground, ground_point(10_000, 22_000));
    r.b.done("eden:walk", chair, BTreeMap::new());
    let end = last_end(&r.dir, &r.im.tree, r.other);
    let off = flat(end.at, at);
    println!("boxed, on the ground: the thing at {at:?}; {end:?}; {off} um from its origin");
    assert!(end.how.starts_with("done"), "{end:?}");
    // Its box is 200 mm each way from its origin, and a body is 280 mm wide: nearer than both, it stands in it.
    assert!(
        off >= 480_000,
        "inside the thing's box: {off} um from its origin"
    );
    assert!(off < NEAR, "done {off} um from the thing");
    let told = end.told.expect("a distance is told") as i64;
    assert!(
        (off - told * 1_000).abs() <= 300_000,
        "told {told} mm, stood {off} um from its origin (its shape is up to 283 mm nearer)"
    );
}

/// What the fix leaves as it was: a walk to a thing nobody moved, to a fixed place by a point, and to a body.
#[test]
fn a_walk_to_a_body_a_point_or_a_thing_nobody_moved_ends_as_before() {
    let mut r = Run::open("unchanged");
    let (control, ground) = (r.id("control"), r.id("ground"));
    r.b.done("eden:walk", control, BTreeMap::new());
    r.arrived("the control", r.other, control);
    r.a.done("eden:walk", ground, ground_point(8_000, 26_000));
    let stood = last_end(&r.dir, &r.im.tree, r.me);
    assert!(stood.how.starts_with("done"), "to a point: {stood:?}");
    let to = Vec3::new(8_000_000, 0, 26_000_000);
    assert!(flat(stood.at, to) < 100_000, "to a point: {stood:?}");
    let me = r.me;
    r.b.done("eden:walk", me, BTreeMap::new());
    let end = last_end(&r.dir, &r.im.tree, r.other);
    let off = flat(end.at, stood.at);
    println!("to a body: {end:?}; {off} um from it");
    assert!(
        end.how.starts_with("done") && off < NEAR,
        "to a body: {end:?}"
    );
    let told = end.told.expect("a distance is told") as i64;
    assert!(
        (told * 1_000 - off).abs() < 100_000,
        "told {told} mm, stood {off} um away"
    );
}

/// A restart in the middle of a walk to a carried thing: the world served again from its log, a walk to the thing
/// ends where the thing stands, and is never recorded done away from it.
#[test]
fn a_walk_to_a_carried_thing_across_a_restart_ends_where_it_now_stands() {
    let mut r = Run::open("restart");
    let (cup, ground) = (r.id("cup"), r.id("ground"));
    r.carry_to_second("cup");
    r.a.done("eden:walk", ground, ground_point(16_000, 22_000));
    r.b.done("eden:walk", ground, ground_point(-20_000, 22_000));
    // Where the walk to the thing starts from: the last end written before it.
    let from = last_end(&r.dir, &r.im.tree, r.other).at;
    r.b.send("eden:walk", Some(cup), BTreeMap::new());
    std::thread::sleep(Duration::from_secs(3));
    let Run {
        dir,
        im,
        a,
        b,
        me,
        other,
        _served,
    } = r;
    let (first, second, lineage) = (a.2, b.2, a.3);
    drop(a);
    drop(b);
    drop(_served);
    let served = serve(&dir);
    let mut r = Run {
        a: connect(&dir, 1, first, lineage),
        b: connect(&dir, 2, second, lineage),
        dir,
        im,
        me,
        other,
        _served: served,
    };
    let (_, at) = r.now(cup);
    let cut = last_end(&r.dir, &r.im.tree, r.other);
    println!("the last end in the log after the restart: {cut:?}");
    // The end of the walk before it, when the cut walk wrote none; an end of the cut walk is not `done` away from it.
    assert!(
        cut.at == from || !cut.how.starts_with("done") || flat(cut.at, at) < NEAR,
        "done away from the thing: {cut:?}"
    );
    r.b.done("eden:walk", cup, BTreeMap::new());
    r.arrived("after the restart", r.other, cup);
}

/// The cup on the coffee table in Mimos and the projector table in the dojo, today's ids on the Mars template.
const COFFEE_CUP: &str = "e_503a2c3b";
const PROJECTOR_TABLE: &str = "e_d79f8ab5";

/// The case as it was first seen, on the served Mars template, its layout as it is: a cup carried from the coffee
/// table to the projector table, and a walk to it before and after. A walk answered done says truly how far from the
/// cup it stands and stands beside the table the cup is on ([`BESIDE`] of its shape: this table is not the fixture's,
/// so the gap is to the support, not to the cup); one that cannot come near says so by name (the way up to that table
/// is #8412's).
#[test]
#[ignore = "needs the Mars template's facts file and a built worldd (see tests/mars.rs)"]
fn a_walk_to_the_cup_carried_to_the_projector_table_is_done_only_beside_it() {
    let facts = std::env::var("MARS_FACTS").unwrap_or_else(|_| {
        format!(
            "{}/../../../.local/import-eden/mars-two.facts.json",
            env!("CARGO_MANIFEST_DIR")
        )
    });
    let text = std::fs::read_to_string(&facts).expect("the Mars facts file");
    let mut r = Run::of("mars", &text, "-6.0,-30.0");
    let (cup, table) = (r.id(COFFEE_CUP), r.id(PROJECTOR_TABLE));
    // Its place in the world's frame, from the facts (`world`, mm): it starts in a slot of the coffee table.
    let home = json::parse(&text)
        .unwrap()
        .get("things")
        .map(Json::arr)
        .unwrap()
        .unwrap()
        .iter()
        .find(|t| t.get("id").and_then(Json::str) == Some(COFFEE_CUP))
        .and_then(|t| t.get("world")?.arr().map(<[Json]>::to_vec))
        .map(|w| {
            let um = |k: usize| match &w[k] {
                Json::Int(n) => i64::try_from(*n).unwrap() * 1_000,
                _ => panic!("whole mm"),
            };
            Vec3::new(um(0), um(1), um(2))
        })
        .expect("the cup's place in the facts");
    let before = r.b.act("eden:walk", Some(cup), BTreeMap::new());
    let end = last_end(&r.dir, &r.im.tree, r.other);
    println!(
        "Mars, before: {before:?}; {end:?}; {} um from the cup at {home:?}",
        flat(end.at, home)
    );
    r.a.done("eden:walk", cup, BTreeMap::new());
    r.a.done("eden:take", cup, BTreeMap::new());
    let there = r.a.act("eden:walk", Some(table), BTreeMap::new());
    println!(
        "Mars, the carrier at the projector table: {there:?}; {:?}",
        last_end(&r.dir, &r.im.tree, r.me)
    );
    let on = BTreeMap::from([
        (1, Value::Text(Name::new("place:on").unwrap())),
        (2, table.to_value()),
    ]);
    r.a.done("hands:set-down", cup, on);
    let (parent, at) = r.now(cup);
    assert_eq!(parent, table, "on the projector table");
    let after = r.b.act("eden:walk", Some(cup), BTreeMap::new());
    let end = last_end(&r.dir, &r.im.tree, r.other);
    let off = flat(end.at, at);
    println!(
        "Mars, after: {after:?}; {end:?}; {off} um from the cup at {at:?}, {} um from its old home",
        flat(end.at, home)
    );
    if after.is_ok() {
        assert!(end.how.starts_with("done"), "{end:?}");
        let told = end.told.expect("a distance is told") as i64;
        assert!(
            (told * 1_000 - off).abs() < 100_000,
            "told {told} mm, stood {off} um from the cup"
        );
        let beside = replica::select::gap(&r.im.tree, table, r.id("world"), end.at)
            .expect("the gap to the table's shape");
        println!("Mars, after: {beside} um from the table's shape");
        assert!(
            beside <= BESIDE,
            "done {beside} um from the table the cup is on: {end:?}"
        );
    }
}
