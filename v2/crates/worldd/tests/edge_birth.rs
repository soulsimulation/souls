//! #5594: on a served empty template (its ground ends on a 16 m line, at 128 m) with Souls arriving 8 m from that line,
//! births fill the nearer places and one is born exactly on it. Before, its walk was refused `spot-none-free` and it
//! stayed there. Now it walks away. The world's own make-way can also put a body on the line, and it walks away too.
//! `cargo test -p worldd --test edge_birth -- --nocapture` from `v2/`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use replica::bodies::{Class, Family, Resource};
use replica::effects::{Actor, Header, schema_hash};
use replica::encode::{Name, Value, decode, encode};
use replica::host::Progress;
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::{Frame, HandOff, Pose, Quat, Vec3};
use replica::sync::{self, Copy, wire};
use sim::life::{Ring, Standing};
use sim::links::Doors;
use sim::spots::Target as Spot;
use sim::walk::town::Town;
use skills::route::Route;
use worldd::answers::{self, JOIN};
use worldd::bodies::{Bodies, WALK};

/// The ground's +x edge, µm, and where Souls arrive, m.
const EDGE: i64 = 128_000_000;
const ENTRY: &str = "120,0";
/// Births asked at most: the rings' places out to the line and some.
const MOST: u64 = 110;

/// The world's end of the gateway's socket, as one Soul.
struct Client(UnixStream, Id, u64, Scope);

impl Client {
    fn act(
        &mut self,
        verb: &str,
        target: Option<Id>,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<(), String> {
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
            expiry: answers::now() + 120_000_000,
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
        loop {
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
            match (a.get(&3), a.get(&4)) {
                // A progress answer comes before the act's own: read past.
                (Some(Value::Uint(3)), _) if a.contains_key(&answers::LEFT) => {}
                (Some(Value::Uint(1)), _) => return Ok(()),
                (Some(Value::Uint(2)), Some(Value::Text(t))) => return Err(t.as_str().to_owned()),
                other => panic!("an answer: {other:?}"),
            }
        }
    }
}

struct Served(Child, PathBuf);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

/// Each body's last place in the world's log, by its id, µm, of every body row: a record with no effects counts too
/// (#5620). What it says counts only when [`rest`] agrees.
fn places(dir: &Path) -> BTreeMap<Id, Vec3> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    let mut out = BTreeMap::new();
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let Ok(Value::Map(m)) = decode(&r).map(|d| d.value) else {
            continue;
        };
        if let Some(Value::Array(rows)) = m.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                out.insert(id, pose.position);
            }
        }
    }
    out
}

/// `body` as the running world holds it now, by a whole sync over its socket and never from the log: where it is, and
/// whether it moves.
fn live(world: &Path, body: Id) -> Option<(Vec3, bool)> {
    let mut s = UnixStream::connect(world.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut ask = |m: BTreeMap<u64, Value>| -> BTreeMap<u64, Value> {
        let bytes = encode(&Value::Map(m)).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        loop {
            let mut len = [0u8; 4];
            s.read_exact(&mut len).expect("a sync answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut frame).unwrap();
            if let Value::Map(m) = decode(&frame).unwrap().value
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
            .expect("the records match their hashes");
    }
    copy.reach().expect("reached").into_iter().find_map(|h| {
        let Ok(Value::Map(m)) = decode(copy.record(&h)?).map(|d| d.value) else {
            return None;
        };
        if replica::effects::read_id(m.get(&1)?).ok()? != body {
            return None;
        }
        // Its last motion sample, which is where it is now; a body that has not moved has its own place alone.
        if let Some(h) = m.get(&8).and_then(|v| HandOff::from_value(v).ok()) {
            return Some((h.pose.position, h.linear != Vec3::ZERO));
        }
        let pose = Pose::from_value(m.get(&7)?).ok()?;
        Some((pose.position, false))
    })
}

/// Where `body` stands, at rest: the running world ([`live`]) and the body's last row in its log ([`places`]) say the
/// same, to the micrometre, it does not move, and two reads 0.6 s apart are the same. Never a moving body's row.
fn rest(world: &Path, body: Id) -> Vec3 {
    let mut last = None;
    let mut said = (None, None);
    for _ in 0..50 {
        let (seen, row) = (live(world, body), places(world).get(&body).copied());
        let good = row.filter(|&r| seen == Some((r, false)));
        if let Some(at) = good
            && last == good
        {
            return at;
        }
        (last, said) = (good, (seen, row));
        std::thread::sleep(Duration::from_millis(600));
    }
    panic!("not at rest, or the two differ, after 50 reads: live and last row {said:?}");
}

/// The empty template (E105), as it is committed.
fn empty() -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    import_eden::load(&text).expect("the empty template loads")
}

/// The empty template served, with Souls arriving at [`ENTRY`]: the world's folder, its ground and its lineage.
fn serve(name: &str) -> (Served, PathBuf, Id, Scope) {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("edge-birth-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = format!("{root}/worlds/templates/empty/facts.json");
    let im = empty();
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let world = dir.join("world");
    let worldd = env!("CARGO_BIN_EXE_worldd");
    let seeded = Command::new(worldd)
        .args(["seed", "--facts", &file, "--dir"])
        .arg(&world)
        .args(["--entries", &format!("{root}/content/kinds")])
        .args(["--souls", "0", "--at", ENTRY])
        .output()
        .unwrap();
    assert!(
        seeded.status.success(),
        "{}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    let mut child = Command::new(worldd)
        .args(["serve", "--dir"])
        .arg(&world)
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let served = Served(child, dir);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    // The world's stdout stays read: with the pipe closed, its next line would panic the thread that wrote it.
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    (served, world, ground, lineage)
}

/// Soul `n` of `world`, born.
fn join(world: &Path, lineage: Scope, n: u64) -> Client {
    let s = UnixStream::connect(world.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
    let mut soul = Client(s, Id::new(Scope([0xc1; 16]), n).unwrap(), 0, lineage);
    soul.act(JOIN, None, BTreeMap::new()).expect("born");
    soul
}

/// A walk to (`x`, `z`) µm, both 0 or more.
fn walk_to(soul: &mut Client, ground: Id, x: u64, z: u64) -> Result<(), String> {
    let to = Value::Array(vec![Value::Uint(x), Value::Uint(0), Value::Uint(z)]);
    soul.act("eden:walk", Some(ground), BTreeMap::from([(1, to)]))
}

/// The reader itself, on a case known without it, in a world of its own: the first Soul is born at the first place
/// births try, by their rule (`worldd`'s rings round where Souls arrive, 1 m apart from 1 m out), and after a walk of
/// about 9 m it is read where it walked to.
#[test]
fn the_reader_gives_a_known_birth_and_the_end_of_a_known_walk() {
    let (_served, world, ground, lineage) = serve("known");
    let mut soul = join(&world, lineage, 1);
    let bodies: Vec<Id> = places(&world).into_keys().collect();
    let [body] = bodies[..] else {
        panic!("one body: {bodies:?}")
    };
    let born = rest(&world, body);
    let first = {
        let (entry, at) = (id(1), Vec3::new(120_000_000, 0, 0));
        let ring = Ring {
            entries: BTreeMap::from([(entry, (ground, at))]),
            radius: 1_000_000,
            gap: 1_000_000,
            rings: 8,
        };
        ring.spot(entry, 0).expect("the first place").1
    };
    println!(
        "known case: born at {born:?}, the rule's first place {first:?}, Souls arrive at {ENTRY} m"
    );
    assert_eq!(
        (born.x, born.z),
        (first.x, first.z),
        "the first place births try"
    );
    assert_eq!(walk_to(&mut soul, ground, 114_000_000, 6_000_000), Ok(()));
    let end = rest(&world, body);
    println!("known case: walked to (114, 6) m, read at {end:?}");
    let (dx, dz) = (end.x - 114_000_000, end.z - 6_000_000);
    assert!((dx * dx + dz * dz).isqrt() <= 400_000, "at {end:?}");
}

#[test]
fn a_soul_born_on_the_grounds_edge_line_walks_away() {
    let (_served, world, ground, lineage) = serve("line");
    let mut souls = Vec::new();
    let mut on_line = None;
    for n in 1..=MOST {
        souls.push(join(&world, lineage, n));
        if let Some((body, at)) = places(&world).into_iter().find(|(_, p)| p.x >= EDGE - 500) {
            println!("birth {n}: {body:?} at {at:?}, the edge at {EDGE}");
            on_line = Some((souls.len() - 1, body, at));
            break;
        }
    }
    let (k, body, at) = on_line.unwrap_or_else(|| {
        panic!(
            "none born on the line; the log's bodies: {:?}",
            places(&world).len()
        )
    });
    // The log found it; the running world, at rest, says whether it counts.
    assert_eq!(rest(&world, body), at, "read again, at rest");
    assert_eq!(at.x, EDGE, "exactly on the line");
    let walked = walk_to(&mut souls[k], ground, 127_000_000, 12_000_000);
    let end = rest(&world, body);
    println!("its walk: {walked:?}, ended at {end:?}");
    assert_eq!(walked, Ok(()));
    let (dx, dz) = (end.x - 127_000_000, end.z - 12_000_000);
    assert!((dx * dx + dz * dz).isqrt() <= 400_000, "at {end:?}");
}

/// The empty template as a town.
fn town() -> Town {
    let im = empty();
    let root = im.nodes["world"];
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/edge-birth/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(Vec::new())),
        (7, Value::Array(Vec::new())),
    ]));
    let header = Header::read(&encode(&v).unwrap()).unwrap();
    let next = im.tree.to_state().next;
    let ground = im.nodes["ground"];
    Town::new(im.tree, ground, Doors::new(header, im.rules, next)).expect("the town")
}

fn humanoid() -> Family {
    let leg = |n: &str| Resource {
        name: Name::new(n).unwrap(),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![leg("souls:leg-left"), leg("souls:leg-right")],
    }
}

/// Steps `b` from world time `now`, a tick at a time, until `done` says so (at most `most` ticks): the time then.
fn step(b: &mut Bodies, mut now: i64, most: usize, done: &dyn Fn(&Bodies) -> bool) -> i64 {
    for _ in 0..most {
        if done(b) {
            return now;
        }
        now += TICK;
        b.step(now);
        // The planner answers on its own thread.
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!(done(b), "not done in {most} ticks");
    now
}

const TICK: i64 = 50_000;

fn id(n: u64) -> Id {
    Id::new(Scope([0x7e; 16]), n).unwrap()
}

/// A walker sent along the empty template's edge, `x` µm from the world's middle, and a still body in its way, 0.1 m
/// nearer the edge than its line, so that it steps aside towards the edge: as the walker has its line, the world makes
/// way. The bodies, the world time, and where the still body was sent, carried
/// there.
fn made_way(x: i64) -> (Bodies, i64, Vec3) {
    let town = town();
    let g = town.ground;
    let frame = Frame {
        node: g,
        slot: None,
    };
    let (walker, still) = (id(1), id(2));
    let place = |who, at| {
        town.surfaces[&g]
            .place(who, frame, at, Quat::IDENTITY)
            .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail))
    };
    let (w, s) = (
        place(walker, Vec3::new(x, 0, 0)),
        place(still, Vec3::new(x + 100_000, 0, 1_100_000)),
    );
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body(humanoid(), w).expect("the walker");
    b.add_body(humanoid(), s).expect("the still body");
    b.runner
        .send(
            walker,
            Box::new(Route::sent(WALK, TICK)),
            Spot::new(g, Vec3::new(x, 0, 6_000_000)),
            id(10),
        )
        .expect("sent");
    let now = step(&mut b, 0, 200, &|b| {
        b.town.next_corner_toward(walker).is_some()
    });
    let moved = b.make_way(walker);
    println!("a walker at {x}: make way {moved:?}");
    let to = moved
        .iter()
        .find(|m| m.0 == still)
        .expect("the still body is stepped aside")
        .2;
    let now = step(&mut b, now, 200, &|b| !b.runner.controller.carried(still));
    (b, now, to)
}

/// The world's make-way (`Bodies::make_way`, called here as the ladder calls it) steps a still body in a walker's way
/// aside onto the edge line, and the body walks off it.
#[test]
fn a_body_the_worlds_make_way_steps_onto_the_edge_line_walks_away() {
    let still = id(2);
    // The walker drifts a few millimetres off its straight line before it is made way for, so how far from the edge the
    // body is sent is not known before: each run starts as much nearer the edge as the last one's body was short of it.
    // Half a millimetre off the edge is on the line too.
    let mut x = EDGE - sim::unstick::CLEAR - 20_000;
    let (mut b, now, to) = (0..8)
        .map(|_| {
            let (b, now, to) = made_way(x);
            x += EDGE - 250 - to.x;
            (b, now, to)
        })
        .find(|(.., to)| (EDGE - 500..=EDGE).contains(&to.x))
        .expect("stepped aside onto the line");
    let at = b.runner.controller.body(still).unwrap().pose.position;
    println!("sent to {to:?}, carried to {at:?}, the edge at {EDGE}");
    assert!((EDGE - 500..=EDGE).contains(&at.x), "onto the line: {at:?}");

    let g = b.town.ground;
    let away = Vec3::new(EDGE - 5_000_000, 0, -5_000_000);
    b.runner
        .send(
            still,
            Box::new(Route::sent(WALK, TICK)),
            Spot::new(g, away),
            id(11),
        )
        .expect("sent");
    step(&mut b, now, 600, &|b| b.runner.ended.contains_key(&still));
    let at = b.runner.controller.body(still).unwrap().pose.position;
    let how = &b.runner.ended[&still].1;
    println!("then walked: {how:?} at {at:?}");
    assert!(matches!(how, Progress::Done), "{how:?}");
    let (dx, dz) = (at.x - away.x, at.z - away.z);
    assert!((dx * dx + dz * dz).isqrt() <= 400_000, "at {at:?}");
}
