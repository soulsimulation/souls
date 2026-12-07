//! #5436: state you can see, kept. The object-state test of record (`docs/testing.md`): a lamp, a door and a screen
//! changed by a Soul, each kept under the thing's own id, kept over a restart of the world from its log, and changed
//! back by the restarted world; then the lamp, lit, carried to another room and set down there, and kept there, lit,
//! over a second restart.
//!
//! N2's test world (`testworld::generate`), served by `worldd serve` from `worldd seed`, with three of the library's
//! entries as they are (`content/kinds`): a desk lamp (`lights/desk_lamp.json`) and a screen (`signage/screen.json`)
//! placed in the building's south room (`r0b`), and the door between that room and the east room (`r0d`), which
//! borrows the library's door (`doors/door.json`, the facts' `entry`). The screen is placed off (its entry's default
//! is on). A marker box stands in the east room, the point the Soul carries the lamp to. One Soul with a default body
//! (set-down for larger bodies is #6320) is born on the open ground west of the square and acts through the world's
//! socket, as the gateway would send its intents.
//!
//! - **A1**: the Soul switches the lamp on, opens the door and switches the screen on, each one receipt. Each thing's
//!   field, read from the world's log under its id, is on (open). The world is killed and served again from its log:
//!   the same fields, and the restarted world switches the lamp off, closes the door and switches the screen off, each
//!   of which its entry allows only from on (open): a world that lost the state would refuse it (`field_differs`).
//! - **A2**: the lamp switched on again, picked up (the body's `pick_up`), carried into the east room and set down
//!   there (`hands:set-down`, here): it stands on the building's ground floor (the surface the body stands on; a room
//!   is a place on its floor), inside the east room's outline, and it is on. The world is killed and served again:
//!   still there, still on, and the restarted world switches it off where it stands.
//!
//! No mechanism here is the lamp's, the door's or the screen's: each act is its entry's own form or the body's.
//! `cargo test -p worldd --test visible_state -- --nocapture` from `v2/`.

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
use replica::rules::json::{self, Value as Json};
use worldd::answers::{self, JOIN};

mod world_child;
use world_child::SpawnWorld;

/// The entries' state fields read here (their `n`): a lamp's and a screen's `on`, a door's `open`.
const ON: u64 = 28;
const OPEN: u64 = 6;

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

    /// The thing's entry form `form` (its namespace's verb), done.
    fn form(&mut self, form: &str, thing: Id) {
        let done = self.act(&format!("eden:{form}"), Some(thing), BTreeMap::new());
        assert!(done.is_ok(), "{form}: {done:?}");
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

/// The Soul on the world's socket in `dir`, its last sequence `seq`.
fn connect(dir: &Path, seq: u64, lineage: Scope) -> Client {
    let s = UnixStream::connect(dir.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
    Client(s, Id::new(Scope([0xc1; 16]), 1).unwrap(), seq, lineage)
}

/// The world killed and served again on its folder: the restarted world and the Soul on its socket again.
fn restart(served: Served, soul: Client, dir: &Path) -> (Served, Client) {
    let (seq, lineage) = (soul.2, soul.3);
    drop(soul);
    drop(served);
    let again = serve(dir);
    (again, connect(dir, seq, lineage))
}

/// N2's test world with the lamp, the screen and the marker in the building's rooms, the door between them borrowing
/// the library's door. Positions are in the room's frame (its centre), mm: the south room's centre is the building's
/// (500, -3000), the east room's (5500, 0), and their door stands at the building's (3000, -3000).
fn world() -> String {
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let kind = |r: &str, name: &str| {
        json::parse(&format!(
            r#"{{"ref": "{r}", "hash": "{}", "name": "{name}", "form": "point"}}"#,
            replica::encode::to_hex(&replica::ids::sha256(
                format!("souls/testworld/{r}").as_bytes()
            ))
        ))
        .unwrap()
    };
    let thing = |id: &str, r: &str, room: &str, (x, z): (i64, i64), more: &str| {
        json::parse(&format!(
            r#"{{"id": "{id}", "def": "{r}", "ref": "{r}", "parent": "building", "slot": {{"room": "{room}"}},
                "pose": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "{id}"{more}}}"#
        ))
        .unwrap()
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => {
                a.push(kind("core-desk-lamp@1", "core:desk_lamp"));
                a.push(kind("core-screen@1", "core:screen"));
            }
            ("things", Json::Arr(a)) => {
                for t in a.iter_mut() {
                    if t.get("id").and_then(Json::str) == Some("door-building-b-d")
                        && let Json::Obj(o) = t
                    {
                        o.push(("entry".into(), Json::Str("eden:door".into())));
                    }
                }
                a.push(thing(
                    "lamp",
                    "core-desk-lamp@1",
                    "r0b",
                    (-500, 1500),
                    r#", "state": {"on": false}"#,
                ));
                a.push(thing(
                    "screen",
                    "core-screen@1",
                    "r0b",
                    (0, -2300),
                    r#", "state": {"on": false}, "solids": [[0, 0, 1200, 250, 0, 0, 2288, 5, 0]]"#,
                ));
                a.push(thing(
                    "marker",
                    "testworld-box@1",
                    "r0d",
                    (500, -2000),
                    r#", "solids": [[0, 0, 150, 150, 0, 0, 300, 5, 0]]"#,
                ));
            }
            _ => {}
        }
    }
    f.to_json()
}

/// What the world's log says of `node` now: its parent, its place in its parent's frame (x, z mm) and each field it
/// holds, from its create through every change and move after it.
fn read(dir: &Path, node: Id) -> (Option<Id>, (i64, i64), BTreeMap<u64, Value>) {
    let (mut parent, mut at, mut fields) = (None, (0, 0), BTreeMap::new());
    let mm = |v: replica::pose::Vec3| (v.x / 1000, v.z / 1000);
    for r in sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        for e in Part::read(&r).unwrap().effects {
            match e.body {
                Body::Changes(cs) => {
                    for c in cs {
                        match c.change {
                            Change::Create {
                                node: n,
                                pose,
                                fields: f,
                                ..
                            } if n == node => {
                                parent = Some(pose.frame.node);
                                at = mm(pose.position);
                                fields = f;
                            }
                            Change::Set {
                                node: n, field, to, ..
                            } if n == node => {
                                fields.insert(field, to);
                            }
                            Change::Reparent { node: n, pose, .. } if n == node => {
                                parent = Some(pose.frame.node);
                                at = mm(pose.position);
                            }
                            _ => {}
                        }
                    }
                }
                Body::Transfer(TransferRec::Leave { node: n, pose, .. }) if n == node => {
                    parent = Some(pose.frame.node);
                    at = mm(pose.position);
                }
                _ => {}
            }
        }
    }
    (parent, at, fields)
}

/// Whether `node`'s bool field `field` is on, as the log has it (a field never written is its entry's default, off
/// for every field read here).
fn on(dir: &Path, node: Id, field: u64) -> bool {
    matches!(read(dir, node).2.get(&field), Some(Value::Uint(1)))
}

/// The Soul's body: the first body the log creates (the world is seeded with none).
fn body(dir: &Path) -> Id {
    for r in sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        for e in Part::read(&r).unwrap().effects {
            if let Body::Changes(cs) = e.body {
                for c in cs {
                    if let Change::Create { node, kind, .. } = c.change
                        && kind.as_str().contains("body")
                    {
                        return node;
                    }
                }
            }
        }
    }
    panic!("no body in the log")
}

#[test]
fn a_lamp_a_door_and_a_screen_keep_what_a_soul_set_over_a_restart_and_the_lamp_where_it_was_carried()
 {
    let text = world();
    let im = import_eden::load(&text).expect("the world loads");
    let lineage = im.nodes["world"].scope();
    let (lamp, door, screen, marker) = (
        im.nodes["lamp"],
        im.nodes["door-building-b-d"],
        im.nodes["screen"],
        im.nodes["marker"],
    );
    let floor = im.nodes["building/floor-0"];
    // The east room's outline in its floor's frame (the building's), mm: its walls' inner faces.
    let east = |(x, z): (i64, i64)| (3_100..=7_900).contains(&x) && (-5_900..=5_900).contains(&z);
    let base = std::env::var_os("VISIBLE_STATE_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let tmp = base.join(format!("visible-state-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("entries")).unwrap();
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    for e in [
        "body/humanoid.json",
        "lights/desk_lamp.json",
        "doors/door.json",
        "signage/screen.json",
    ] {
        let to = tmp.join("entries").join(Path::new(e).file_name().unwrap());
        std::fs::copy(kinds.join(e), to).unwrap();
    }
    let facts = tmp.join("facts.json");
    std::fs::write(&facts, &text).unwrap();
    let dir = tmp.join("w");
    let seeded = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .arg("--entries")
        .arg(tmp.join("entries"))
        .args(["--souls", "0", "--at", "-40,0"])
        .output()
        .unwrap();
    assert!(
        seeded.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&seeded.stderr)
    );
    // The screen's entry starts it on: the facts' captured state starts it off.
    assert_eq!(
        read(&dir, screen).2.get(&ON),
        Some(&Value::Uint(0)),
        "the screen starts off"
    );
    assert!(!on(&dir, lamp, ON), "the lamp starts off");
    assert!(!on(&dir, door, OPEN), "the door starts shut");

    let served = serve(&dir);
    let mut soul = connect(&dir, 0, lineage);
    soul.act(JOIN, None, BTreeMap::new())
        .expect("born by the entry");

    // A1: switched on, opened, switched on.
    soul.act("eden:walk", Some(lamp), BTreeMap::new())
        .expect("walks in to the lamp");
    soul.form("switch_on", lamp);
    soul.form("open", door);
    soul.form("switch_on", screen);
    let set = [(lamp, ON), (door, OPEN), (screen, ON)];
    let said = set.map(|(n, f)| on(&dir, n, f));
    println!("before the restart: lamp, door, screen {said:?}");
    assert_eq!(said, [true; 3], "each kept under its id");

    let (served, mut soul) = restart(served, soul, &dir);
    let said = set.map(|(n, f)| on(&dir, n, f));
    println!("after the restart: lamp, door, screen {said:?}");
    assert_eq!(said, [true; 3], "each kept over the restart");
    // Each of these needs the field on (open): the restarted world holds what the Soul set.
    soul.form("switch_off", lamp);
    soul.form("close", door);
    soul.form("switch_off", screen);
    let said = set.map(|(n, f)| on(&dir, n, f));
    println!("switched back: lamp, door, screen {said:?}");
    assert_eq!(said, [false; 3], "each changed back");

    // A2: the lamp, lit, carried to the east room and set down there.
    soul.form("switch_on", lamp);
    let me = body(&dir);
    let thing = Value::Array(vec![Value::Array(vec![
        Value::Bytes(b"thing".to_vec()),
        lamp.to_value(),
    ])]);
    soul.act("eden:pick_up", Some(me), BTreeMap::from([(1, thing)]))
        .expect("picked up");
    assert_eq!(read(&dir, lamp).0, Some(me), "in the body's hand");
    soul.act("eden:walk", Some(marker), BTreeMap::new())
        .expect("carried into the east room");
    let here = BTreeMap::from([(1, Value::Text(Name::new("place:here").unwrap()))]);
    soul.act("hands:set-down", Some(lamp), here)
        .expect("set down");
    let (parent, at, _) = read(&dir, lamp);
    println!(
        "set down on {parent:?} (the ground floor {floor:?}) at {at:?} mm; on {}",
        on(&dir, lamp, ON)
    );
    assert!(
        parent == Some(floor) && east(at),
        "set down in the east room: on {parent:?} at {at:?}"
    );
    assert!(on(&dir, lamp, ON), "still lit");

    let (served, mut soul) = restart(served, soul, &dir);
    let (parent, at2, _) = read(&dir, lamp);
    println!(
        "after the second restart: on {parent:?} at {at2:?} mm, on {}",
        on(&dir, lamp, ON)
    );
    assert!(
        parent == Some(floor) && at2 == at,
        "in the east room after the restart: on {parent:?} at {at2:?}"
    );
    assert!(on(&dir, lamp, ON), "lit in the east room after the restart");
    soul.form("switch_off", lamp);
    assert!(!on(&dir, lamp, ON), "switched off where it stands");
    drop(soul);
    drop(served);
    let _ = std::fs::remove_dir_all(&tmp);
}
