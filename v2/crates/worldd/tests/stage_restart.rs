//! #6995 and #6821, served: Souls standing in a raised place step down from it after the world restarts, as they do
//! before. A stage (the shipped entry `content/kinds/floors/stage.json`, its spots 0.94 m up, their stand points at its
//! steps) on N2's test world, `worldd seed` with that entry, `worldd serve`, and Souls on the world's socket (I1's
//! framing, as the gateway speaks to it; the client helpers are copied from `tests/eden.rs`). Three Souls step up, the
//! world is stopped and served again on the same folder, and each steps down and stands on the ground.
//!
//! What a restart did before: it added each of the three standing at its spot's stand point (the steps), handed it
//! back into its spot and left its mark among the near at the steps (#6995), so every rise from the stage found its
//! landing taken; and the stage's own boxes were read with the bodies held in its spots, which its rows give no point
//! for, so it had none and no step off its deck was a way out (#6821). The step down was refused `off-surface`.
//! A second test (#8827) sets a thing down from such a spot.
//! Needs no Eden facts: `cargo test -p worldd --test stage_restart`.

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
use replica::pose::{Quat, Vec3};
use replica::rules::json::{self, Value as Json};
use sim::controller::Stance;
use worldd::answers::{self, JOIN};

mod world_child;
use world_child::SpawnWorld;

/// Where the stage stands on the test world's open ground, mm, and where Souls are born, m (`slot_exits`' own).
const AT: [i64; 2] = [0, -6_000];
const BORN: &str = "-4,14";
/// Where a piste lies, mm: bare ground with nothing in its middle, its places 4 m and more from there.
const PISTE: [i64; 2] = [-9_000, 14_000];
/// Where the piste's entry has its place `side_a_3`, mm, from the piste.
const SIDE: [i64; 2] = [-800, -4_200];
/// How far a spot `next_to` a bowl is from the bowl's middle, mm: half a bowl and the words' own gap.
const BESIDE: i64 = 680;
/// Where a second stage stands, mm, turned a quarter round.
const TURNED: [i64; 2] = [12_000, 8_000];
/// Where the balloon is moored, mm.
const BALLOON: [i64; 2] = [2_000, 19_000];
/// The things of this world: each one's name, its kind, where it stands, mm, and its turn, mdeg. Two bowls mark a spot
/// each, the one where the piste's place is and the one at the piste's own origin, for a Soul north of it.
const THINGS: [(&str, &str, [i64; 2], i64); 10] = [
    ("stage", "stage", AT, 0),
    ("stage_turned", "stage", TURNED, 90_000),
    ("bowl", "bowl", [-2_500, 13_000], 0),
    ("bowl_2", "bowl", [-2_500, 12_000], 0),
    ("bowl_3", "bowl", [-2_500, 11_000], 0),
    ("piste", "petanque_piste", PISTE, 0),
    (
        "by_side",
        "bowl",
        [PISTE[0] + SIDE[0], PISTE[1] + SIDE[1] - BESIDE],
        0,
    ),
    ("by_middle", "bowl", [PISTE[0], PISTE[1] - BESIDE], 0),
    ("balloon", "balloon", BALLOON, 0),
    ("carousel", "carousel", [14_000, 22_000], 0),
];
/// How many Souls step up.
const UP: u64 = 3;
/// The stage's deck as a box, mm: half its width and depth, and its height (Eden's festival stage's, as its facts
/// give it: 7.94 by 4.94 m, 0.94 m up). Its spots are on it; its steps' stand points are 0.83 m off its front.
const DECK_X: i64 = 3_970;
const DECK_Z: i64 = 2_470;
const DECK_Y: i64 = 940;

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

/// The world's end of the gateway's socket, as one Soul.
struct Client(UnixStream, Id, u64, Scope, i64);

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
            verb: name(verb),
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
            expiry: answers::now() + self.4 + 120_000_000,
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
        // A progress answer (C20) comes before the act's own answer: read past.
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
            match (a.get(&3), a.get(&answers::LEFT)) {
                (Some(Value::Uint(3)), Some(Value::Uint(_))) => {}
                _ => break a,
            }
        };
        match (a.get(&3), a.get(&5), a.get(&4)) {
            (Some(Value::Uint(1)), Some(Value::Array(e)), _) => Ok(e
                .iter()
                .map(|v| if let Value::Uint(n) = v { *n } else { 0 })
                .collect()),
            (Some(Value::Uint(2)), _, Some(Value::Text(t))) => Err(t.as_str().to_owned()),
            other => panic!("an answer: {other:?}"),
        }
    }
}

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// How far the clock of the world in `dir` is stepped, µs: what the file `step` beside it says, else not at all.
fn step(dir: &Path) -> i64 {
    let said = std::fs::read_to_string(dir.with_file_name("step"));
    said.map_or(0, |s| s.parse().expect("a step"))
}

/// Soul `n` on the world's socket in `dir`, its last sequence `seq`.
fn connect(dir: &Path, n: u64, seq: u64, lineage: Scope) -> Client {
    let s = UnixStream::connect(dir.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(90))).unwrap();
    let soul = Id::new(Scope([0xc1; 16]), n).unwrap();
    Client(s, soul, seq, lineage, step(dir))
}

/// N2's test world with the stage at [`AT`], as facts; the stage's and the body's entries copied, as shipped, to
/// `entries`.
fn facts(entries: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::create_dir_all(entries).unwrap();
    for (from, to) in [
        ("body/humanoid.json", "humanoid.json"),
        ("floors/stage.json", "stage.json"),
        ("kitchen/bowl.json", "bowl.json"),
        ("play/petanque_piste.json", "petanque_piste.json"),
        ("rides/balloon.json", "balloon.json"),
        ("rides/carousel.json", "carousel.json"),
    ] {
        std::fs::copy(root.join(from), entries.join(to)).expect("a shipped entry");
    }
    let mut f = json::parse(&testworld::generate(1, 0).expect("the test world").text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    for (key, value) in top.iter_mut() {
        match (key.as_str(), value) {
            ("kinds", Json::Arr(a)) => {
                a.extend(["stage", "bowl", "petanque_piste", "balloon", "carousel"].iter().zip(0..).map(|(k, n)| {
                    json::parse(&format!(
                        r#"{{"ref":"core-{k}@1","hash":"{:064x}","name":"core:{k}","form":"point","layer":"solid","door":false,"mesh":false,"slots":1}}"#,
                        0x6995_0000 + n
                    ))
                    .unwrap()
                }))
            }
            ("things", Json::Arr(a)) => {
                let deck = format!("[[0,0,{DECK_X},{DECK_Z},0,0,{DECK_Y},0,0]]");
                a.extend(THINGS.iter().map(|(id, k, [x, z], yaw)| {
                    let solids = match *k {
                        "stage" => deck.as_str(),
                        "bowl" => "[[0,0,80,80,0,0,60,0,0]]",
                        _ => "[]",
                    };
                    json::parse(&format!(
                        r#"{{"id":"{id}","def":"core-{k}@1","ref":"core-{k}@1","parent":null,"pose":[{x},0,{z},{yaw}],"world":[{x},0,{z},{yaw}],"scale_ppm":1000000,"name":"{id}","solids":{solids}}}"#
                    ))
                    .unwrap()
                }));
            }
            _ => {}
        }
    }
    f.to_json()
}

/// `worldd serve` on `dir`, once it listens.
fn serve(dir: &Path) -> Served {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(dir)
        .env("WORLDD_TEST_CLOCK_STEP", dir.with_file_name("step"))
        .stdout(Stdio::piped())
        .spawn_world()
        .unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let served = Served(child);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    assert!(line.contains("listening "), "the world listens");
    // Its stdout stays read (#3825).
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    served
}

/// Each body's last logged frame (node and slot), height and stance in the world's log in `dir`.
fn last_rows(dir: &Path) -> BTreeMap<Id, (Id, Option<u64>, i64, Option<Stance>)> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    let mut out = BTreeMap::new();
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        if let Some(Value::Array(rows)) = Part::read(&r).unwrap().rest.get(&answers::BODIES) {
            for row in rows {
                if let Some((id, pose, stance)) = worldd::bodies::read_row(row) {
                    out.insert(
                        id,
                        (pose.frame.node, pose.frame.slot, pose.position.y, stance),
                    );
                }
            }
        }
    }
    out
}

fn scratch(name: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("stage-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

/// The test world seeded in `d`: its folder, its lineage and its things by name.
fn seeded(d: &Path) -> (PathBuf, Scope, BTreeMap<String, Id>) {
    let text = facts(&d.join("entries"));
    let path = d.join("facts.json");
    std::fs::write(&path, &text).unwrap();
    let im = import_eden::load(&text).expect("the facts load");
    let dir = d.join("w");
    let seeded = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&path)
        .arg("--dir")
        .arg(&dir)
        .arg("--entries")
        .arg(d.join("entries"))
        .args(["--souls", "0", "--at", BORN])
        .output()
        .unwrap();
    assert!(
        seeded.status.success(),
        "{}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    let names = THINGS.iter().map(|t| t.0).chain(["ground"]);
    let things = names.map(|k| (k.to_owned(), im.nodes[k])).collect();
    (dir, im.nodes["world"].scope(), things)
}

/// Where the log in `dir` last put `node`: what it is in or on, and its place there.
fn last_put(dir: &Path, node: Id) -> Option<(Id, Vec3)> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    let mut out = None;
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        for e in Part::read(&r).unwrap().effects {
            match e.body {
                Body::Changes(cs) => {
                    for c in cs {
                        match c.change {
                            Change::Reparent { node: n, pose, .. } if n == node => {
                                out = Some((pose.frame.node, pose.position));
                            }
                            _ => {}
                        }
                    }
                }
                Body::Transfer(TransferRec::Leave { node: n, pose, .. }) if n == node => {
                    out = Some((pose.frame.node, pose.position));
                }
                _ => {}
            }
        }
    }
    out
}

/// `bowl` as the one thing a pick-up names.
fn item(bowl: Id) -> BTreeMap<u64, Value> {
    let thing = Value::Array(vec![Value::Bytes(b"thing".to_vec()), bowl.to_value()]);
    BTreeMap::from([(1, Value::Array(vec![thing]))])
}

/// A set-down's `here`.
fn here() -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, Value::Text(name("place:here")))])
}

/// Soul `n` born in the world in `dir`, with its body.
fn born(dir: &Path, n: u64, lineage: Scope) -> (Client, Id) {
    let had: Vec<Id> = last_rows(dir).into_keys().collect();
    let mut s = connect(dir, n, 0, lineage);
    s.act(JOIN, None, BTreeMap::new()).expect("born");
    let rows = last_rows(dir);
    let body = rows.keys().find(|b| !had.contains(b)).expect("its body");
    (s, *body)
}

/// #8827: a Soul standing in a spot of a stage puts down what it holds right in front of where it stands. The stage
/// lists no point for its spots, so the Soul's place is its entry's: the spot is 3.6 m from the stage's own origin,
/// further than a body reaches. So on a stage turned a quarter round. Before, every set-down there was refused
/// `setdown.frame`.
#[test]
fn i8827_a_soul_in_a_place_its_thing_lists_no_point_for_sets_a_thing_down() {
    let d = scratch("i8827");
    let (dir, lineage, things) = seeded(&d);
    let served = serve(&dir);
    let entry = std::fs::read_to_string(d.join("entries/stage.json")).unwrap();
    let entry = json::parse(&entry).unwrap();
    for (n, stage, at, yaw, bowl) in [
        (1, "stage", AT, 0, "bowl"),
        (2, "stage_turned", TURNED, 90_000, "bowl_2"),
    ] {
        let (stage, bowl) = (things[stage], things[bowl]);
        let (mut soul, body) = born(&dir, n, lineage);
        soul.act("eden:pick_up", Some(body), item(bowl))
            .expect("the bowl in hand");
        soul.act("eden:step_up", Some(stage), BTreeMap::new())
            .expect("up on the stage");
        let (node, slot, ..) = last_rows(&dir)[&body];
        assert_eq!(node, stage);
        let slot = usize::try_from(slot.expect("in a spot")).unwrap();
        let down = soul.act("hands:set-down", Some(bowl), here());
        println!("#8827 turned {yaw}, in spot {slot}: {down:?}");
        down.expect("put down from the spot");
        let (on, p) = last_put(&dir, bowl).expect("it was put somewhere");
        assert_eq!(on, things["ground"], "on the ground in front");
        // How far the bowl is from each spot, mm, nearest first.
        let turn = Quat::from_yaw_mdeg(yaw).unwrap();
        let mut off: Vec<(i64, usize)> = (1..)
            .zip(entry.get("slots").and_then(Json::obj).expect("its spots"))
            .map(|(k, (_, spot))| {
                let Some([Json::Int(x), _, Json::Int(z)]) = spot.get("at_mm").and_then(Json::arr)
                else {
                    panic!("the spot's point")
                };
                let spot = Vec3::new(*x as i64 * 1000, 0, *z as i64 * 1000);
                let s = turn.rotate(spot).unwrap();
                let [dx, dz] = [
                    p.x / 1000 - at[0] - s.x / 1000,
                    p.z / 1000 - at[1] - s.z / 1000,
                ];
                ((dx * dx + dz * dz).isqrt(), k)
            })
            .collect();
        off.sort_unstable();
        println!("#8827 at {p:?}, from the spots {:?}", &off[..3]);
        assert_eq!(off[0].1, slot, "in front of the Soul and of nobody else");
        assert!(off[0].0 < 1_200, "{} mm from the Soul", off[0].0);
        assert!(off[1].0 > 1_300, "a next spot would be told apart: {off:?}");
    }
    // What one holds as it leaves is put at the same point, on the stage (#8813).
    let (stage, bowl) = (things["stage_turned"], things["bowl_3"]);
    let (mut soul, body) = born(&dir, 3, lineage);
    soul.act("eden:pick_up", Some(body), item(bowl))
        .expect("the bowl in hand");
    soul.act("eden:step_up", Some(stage), BTreeMap::new())
        .expect("up on the stage");
    let slot = last_rows(&dir)[&body].1.expect("in a spot");
    soul.act(answers::LEAVE, None, BTreeMap::new())
        .expect("it leaves");
    let spots = entry.get("slots").and_then(Json::obj).expect("its spots");
    let spot = spots[usize::try_from(slot).unwrap() - 1].1.get("at_mm");
    let Some([Json::Int(x), _, Json::Int(z)]) = spot.and_then(Json::arr) else {
        panic!("the spot's point")
    };
    let (on, p) = last_put(&dir, bowl).expect("it was put somewhere");
    println!("#8827 left from spot {slot} at ({x}, {z}) mm: {p:?}");
    assert_eq!(on, stage);
    let off = [p.x / 1000 - *x as i64, p.z / 1000 - *z as i64];
    assert!(off.iter().all(|o| o.abs() < 50), "in its spot: {off:?}");
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
}

/// What the log in `dir` last set field `f` of `node` to.
fn last_set(dir: &Path, node: Id, f: u64) -> Option<Value> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    let mut out = None;
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) {
            continue;
        }
        for e in Part::read(&r).unwrap().effects {
            let Body::Changes(cs) = e.body else { continue };
            for c in cs {
                match c.change {
                    Change::Set {
                        node: n, field, to, ..
                    } if (n, field) == (node, f) => out = Some(to),
                    Change::Create {
                        node: n, fields, ..
                    } if n == node => out = fields.get(&f).cloned(),
                    _ => {}
                }
            }
        }
    }
    out
}

/// #8827: a Soul is never taken to be where what it rides was placed. Aloft in a balloon, and while a carousel turns,
/// a set-down is refused and the thing stays in the hand. While the balloon waits at its stop, where it was placed, and
/// when the carousel stands at its next stop, 4 m from where the rider got on, a thing is put down by the rider.
#[test]
fn i8827_a_rider_under_way_sets_nothing_down_where_the_ride_was_placed() {
    use replica::schedule::course::Course;
    use replica::schedule::{F_COURSE, F_SEAT_COURSES};
    const S: i64 = 1_000_000;
    let d = scratch("i8827-rides");
    let (dir, _, things) = seeded(&d);
    let (balloon, carousel) = (things["balloon"], things["carousel"]);
    // The rides' courses as a world writes them. Then a new world of the same facts, its clock stepped from its first
    // tick to just after the balloon has come to its stop and a minute before the carousel next turns (a restarted one
    // would first catch up every tick it missed).
    let served = serve(&dir);
    let from = answers::now();
    let seats = loop {
        if let Some(Value::Map(seats)) = last_set(&dir, carousel, F_SEAT_COURSES) {
            break seats;
        }
        assert!(answers::now() - from < 30 * S, "written");
        std::thread::sleep(Duration::from_millis(100));
    };
    drop(served);
    let table = |v: &Value| Course::read(v).expect("a course").load().expect("it loads");
    let flight = table(&last_set(&dir, balloon, F_COURSE).expect("the balloon's course"));
    let turn = table(&seats[&1]);
    let left = |t: &sim::courses::Table, at: i64| {
        let stop = t.stopped(at).ok().flatten();
        stop.map_or(0, |s| s.left / S)
    };
    let step = (0..200_000)
        .map(|s| s * S)
        .find(|s| {
            let at = answers::now() + s;
            (53..59).contains(&left(&flight, at)) && (62..80).contains(&left(&turn, at))
        })
        .expect("a moment when both wait");
    let _ = std::fs::remove_dir_all(&d);
    let d = scratch("i8827-rides-stepped");
    let (dir, lineage, things) = seeded(&d);
    std::fs::write(dir.with_file_name("step"), step.to_string()).unwrap();
    let now = || answers::now() + step;
    let tell = |what: &str| {
        let (b, c) = (left(&flight, now()), left(&turn, now()));
        println!("#8827 {what}: the balloon stays {b} s, the carousel {c} s");
    };
    tell("stepped");

    let served = serve(&dir);
    // Born in turn, then aboard side by side: the balloon waits a minute at its stop.
    let riders = [
        (1, "balloon", "bowl"),
        (2, "carousel", "bowl_2"),
        (3, "balloon", "bowl_3"),
    ]
    .map(|(n, ride, bowl)| (born(&dir, n, lineage), ride, things[ride], things[bowl]));
    tell("born");
    let aboard = riders.map(|((mut soul, body), name, ride, bowl)| {
        std::thread::spawn(move || {
            soul.act("eden:pick_up", Some(body), item(bowl))
                .expect("a bowl in hand");
            println!("#8827 {name}: bowl in hand at {}", answers::now() + step);
            soul.act("eden:board", Some(ride), BTreeMap::new())
                .unwrap_or_else(|r| panic!("aboard the {name}: {r}"));
            (soul, body, ride, bowl)
        })
    });
    let aboard = aboard.map(|t| t.join());
    tell("boarding done");
    let [mut aloft, mut turning, mut moored] = aboard.map(|t| t.expect("aboard"));
    let put = |(soul, body, ride, bowl): &mut (Client, Id, Id, Id)| {
        assert_eq!(last_rows(&dir)[body].0, *ride, "aboard");
        let held = last_put(&dir, *bowl);
        let down = soul.act("hands:set-down", Some(*bowl), here());
        let now = last_put(&dir, *bowl);
        assert_eq!(down.is_err(), now == held, "in the hand only when refused");
        down.map(|_| now.expect("it was put somewhere").1)
    };
    let off = |p: Vec3, [x, z]: [i64; 2]| {
        let [dx, dz] = [p.x / 1000 - x, p.z / 1000 - z];
        (dx * dx + dz * dz).isqrt()
    };
    let p = put(&mut moored).expect("put down beside the balloon at its stop");
    println!("#8827 at the stop: {} mm from the balloon", off(p, BALLOON));
    assert!(off(p, BALLOON) < 2_200, "by the rider: {p:?}");

    // Waits until `when` is so of the world's clock.
    let until = |when: &dyn Fn(i64) -> bool| {
        let from = answers::now();
        while !when(now()) {
            assert!(answers::now() - from < 120 * S, "it comes");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    let seat = last_rows(&dir)[&turning.1].1.expect("in a seat");
    let turn = table(&seats[&seat]);
    let speed = |t: &sim::courses::Table, at: i64| t.at(at).expect("on its course").1;
    until(&|at| speed(&turn, at) != Vec3::ZERO);
    let down = put(&mut turning);
    println!("#8827 as the carousel turns: {down:?}");
    assert_eq!(down, Err("setdown.frame".to_owned()));
    until(&|at| speed(&turn, at) == Vec3::ZERO);
    let down = put(&mut turning).expect("put down when it stands");
    let at = turn.at(now()).expect("at its stop").0;
    let by = [0, 1].map(|k| things_at("carousel")[k] + [at.x, at.z][k] / 1000);
    println!(
        "#8827 at its next stop: {} mm from the rider",
        off(down, by)
    );
    assert!(off(down, by) < 1_600, "by the rider: {down:?}, {by:?}");

    until(&|at| flight.at(at).expect("on its course").0.y > 10_000_000);
    let down = put(&mut aloft);
    println!("#8827 aloft: {down:?}");
    assert_eq!(down, Err("setdown.frame".to_owned()));
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
}

/// Where the thing of that name stands, mm.
fn things_at(name: &str) -> [i64; 2] {
    let t = THINGS.iter().find(|t| t.0 == name);
    t.expect("a thing of this world").2
}

/// #8827: a thing put down is kept clear of where a Soul in a place is, and of nowhere else, whether or not its thing
/// lists a point for the place. Ada stands in a place of the piste, 4.3 m from the piste's origin. Bo asks to put a bowl
/// right where she stands: it is put beside her. He asks to put one on the bare ground at the piste's origin, where
/// nobody is: it is put right there. Before, she was taken to be at that origin, so each went the other way.
#[test]
fn i8827_a_thing_is_kept_clear_of_a_soul_in_a_place_not_of_its_things_origin() {
    let d = scratch("i8827-clear");
    let (dir, lineage, things) = seeded(&d);
    let served = serve(&dir);
    let mut ada = connect(&dir, 1, 0, lineage);
    ada.act(JOIN, None, BTreeMap::new()).expect("Ada is born");
    let first = *last_rows(&dir).keys().next().expect("Ada's body");
    ada.act("eden:join_side_a", Some(things["piste"]), BTreeMap::new())
        .expect("Ada takes a place");
    let (node, slot, ..) = last_rows(&dir)[&first];
    assert_eq!((node, slot), (things["piste"], Some(3)), "side_a_3's");
    let mut bo = connect(&dir, 2, 0, lineage);
    bo.act(JOIN, None, BTreeMap::new()).expect("Bo is born");
    let body = *last_rows(&dir).keys().find(|b| **b != first).expect("Bo's");
    // Bo puts `bowl` `next_to` `mark`, from 800 mm north of the spot `at` (mm): how far from it the bowl lies, mm.
    let mut put = |bowl: &str, mark: &str, at: [i64; 2]| -> f64 {
        let int = |v: i64| {
            u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
        };
        let thing = Value::Array(vec![
            Value::Bytes(b"thing".to_vec()),
            things[bowl].to_value(),
        ]);
        let item = BTreeMap::from([(1, Value::Array(vec![thing]))]);
        bo.act("eden:pick_up", Some(body), item)
            .expect("a bowl in hand");
        let to = Value::Array(vec![int(at[0] * 1000), int(0), int((at[1] + 800) * 1000)]);
        let ground = things["ground"];
        bo.act("eden:walk", Some(ground), BTreeMap::from([(1, to)]))
            .expect("Bo walks there");
        let word = BTreeMap::from([
            (1, Value::Text(name("place:next_to"))),
            (2, things[mark].to_value()),
        ]);
        let down = bo.act("hands:set-down", Some(things[bowl]), word);
        println!("#8827 {bowl} next_to {mark}: {down:?}");
        down.expect("put down");
        let (on, p) = last_put(&dir, things[bowl]).expect("it was put somewhere");
        assert_ne!(on, body, "out of the hand");
        let [dx, dz] = [p.x / 1000 - at[0], p.z / 1000 - at[1]];
        let off = ((dx * dx + dz * dz) as f64).sqrt();
        println!("#8827 {bowl} is {off:.0} mm from {at:?}, on {on:?}");
        off
    };
    let from_ada = put("bowl", "by_side", [PISTE[0] + SIDE[0], PISTE[1] + SIDE[1]]);
    let from_origin = put("bowl_2", "by_middle", PISTE);
    // A standing body's radius and half a bowl, mm: nothing is put nearer to somebody than this.
    let clear = 280.0 + 80.0;
    assert!(from_ada >= clear, "beside Ada, not at her feet: {from_ada}");
    assert!(from_origin < clear, "where nobody is: {from_origin}");
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn souls_on_a_stage_step_down_after_a_restart() {
    let d = scratch("restart");
    let (dir, lineage, things) = seeded(&d);
    let stage = things["stage"];
    let served = serve(&dir);
    let mut souls: Vec<Client> = (1..=UP).map(|n| connect(&dir, n, 0, lineage)).collect();
    for s in &mut souls {
        s.act(JOIN, None, BTreeMap::new()).expect("born");
    }
    for (i, s) in souls.iter_mut().enumerate() {
        let up = s.act("eden:step_up", Some(stage), BTreeMap::new());
        println!("Soul {}: step up {up:?}", i + 1);
        up.expect("stepped up onto a free spot");
    }
    let on = |dir: &Path| -> Vec<(Id, Option<u64>, Option<Stance>)> {
        last_rows(dir)
            .into_iter()
            .filter(|(_, r)| r.0 == stage)
            .map(|(b, r)| (b, r.1, r.3))
            .collect()
    };
    let before = on(&dir);
    assert_eq!(before.len(), UP as usize, "all on the stage: {before:?}");
    assert!(
        before
            .iter()
            .all(|r| r.1.is_some() && r.2 == Some(Stance::Stand)),
        "each standing in a spot: {before:?}"
    );

    // Stopped and served again on the same folder (K18c): the three come back standing in their spots.
    drop(served);
    let served = serve(&dir);
    let mut souls: Vec<Client> = souls
        .iter()
        .enumerate()
        .map(|(i, s)| connect(&dir, i as u64 + 1, s.2, lineage))
        .collect();
    let after = on(&dir);
    assert_eq!(after, before, "the same spots after the restart");
    // Each steps down, in turn, onto the ground (the floor under the stage), standing.
    for (i, s) in souls.iter_mut().enumerate() {
        let down = s.act("eden:step_down", Some(stage), BTreeMap::new());
        println!("after the restart, Soul {}: step down {down:?}", i + 1);
        down.expect("stepped down");
    }
    let rows = last_rows(&dir);
    let off: Vec<_> = before
        .iter()
        .map(|(b, ..)| rows[b])
        .filter(|r| r.0 != stage && r.1.is_none())
        .collect();
    assert_eq!(off.len(), UP as usize, "all off the stage: {rows:?}");
    // On the ground in front of the steps, not on or in the deck.
    assert!(
        off.iter().all(|r| r.2.abs() < 50_000),
        "standing on the ground: {off:?}"
    );
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
}
