//! #6521: reach counts from a body's edge. Ten common acts, each by a body of each of four size classes (standard,
//! medium, large and giant), on N2's test world served by `worldd serve` with one thing of each sort placed in its
//! square as Eden 2026's facts place them (their solids and surfaces copied from the export). No mind runs: one Soul
//! per act on the world's socket, as the gateway speaks to it, walks to a start 4 to 5 m from its thing, puts on a body
//! of the class (`life:wear`, a catalogue of one preset per class) and asks for the act.
//!
//! An eleventh act, a sit on a seat whose kind has no sit form (a guitar stool), is the world's own bare sit, asked
//! from beside the seat: a seat is reached from the body's edge there too.
//!
//! The table printed is `class | act | done` or the refusal's name and words. Every act is done by every class.
//!
//! `cargo test -p worldd --test reach_by_size -- --nocapture` from `v2/` (four worlds at once, each Soul on its own
//! connection, about a minute: the weights' lift waits 30 s of its entry's).

// A real process on the real clock: the waits are real time.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::{Duration, Instant};

use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::rules::json::{self, Value as Json};
use worldd::answers;

mod world_child;
use world_child::SpawnWorld;

const M: i64 = 1_000;

/// A thing put in the facts: its id, its kind's plain name, where (mm, on the open ground unless it has a parent), its
/// turn (mdeg), and the rest of its facts as Eden 2026 exports them (solids, surfaces, a door's state, a parent's slot).
struct Thing {
    id: &'static str,
    kind: &'static str,
    at: [i64; 3],
    parent: Option<&'static str>,
    more: &'static str,
}

/// The things, two rows across the square: z -14 m and z 14 m.
const THINGS: [Thing; 14] = [
    Thing {
        id: "table",
        kind: "table",
        at: [-24 * M, 0, -14 * M],
        parent: None,
        more: r#""solids":[[-520,-320,30,30,0,0,700,0,0],[520,-320,30,30,0,0,700,0,0],[-520,320,30,30,0,0,700,0,0],[520,320,30,30,0,0,700,0,0]],"slots":[{"n":1,"id":"top","kind":"surface","at":[0,750,0],"yaw":0,"capacity":12}]"#,
    },
    Thing {
        id: "cup",
        kind: "cup",
        at: [0, 760, 0],
        parent: Some("table"),
        more: r#""slot":{"n":1,"id":"top"}"#,
    },
    Thing {
        id: "weights",
        kind: "dumbbell_rack",
        at: [-16 * M, 0, -14 * M],
        parent: None,
        more: r#""solids":[[0,0,450,25,0,0,300,0,0]]"#,
    },
    Thing {
        id: "bench",
        kind: "bench",
        at: [-8 * M, 0, -14 * M],
        parent: None,
        more: r#""solids":[[-720,0,20,235,0,15,425,0,0],[720,0,20,235,0,15,425,0,0],[-720,-218,30,52,0,369,625,0,0],[-720,-262,30,52,0,615,871,0,0],[720,-218,30,52,0,369,625,0,0],[720,-262,30,52,0,615,871,0,0]]"#,
    },
    Thing {
        id: "lamp",
        kind: "floor_lamp",
        at: [0, 0, -14 * M],
        parent: None,
        more: r#""solids":[[0,0,15,15,0,25,1475,0,0]]"#,
    },
    Thing {
        id: "door",
        kind: "door",
        at: [8 * M, 0, -14 * M],
        parent: None,
        more: r#""door":{"open":false},"solids":[[-711,0,25,60,0,28,2096,0,0],[711,0,25,60,0,28,2096,0,0]]"#,
    },
    Thing {
        id: "counter",
        kind: "counter",
        at: [16 * M, 0, -14 * M],
        parent: None,
        more: r#""solids":[[0,0,585,285,0,15,825,0,0],[-300,302,280,5,0,100,800,0,0],[300,302,280,5,0,100,800,0,0]],"slots":[{"n":1,"id":"top","kind":"surface","at":[0,900,0],"yaw":0,"capacity":8}]"#,
    },
    Thing {
        id: "kettle",
        kind: "kettle",
        at: [-200, 900, 0],
        parent: Some("counter"),
        more: r#""slot":{"n":1,"id":"top"}"#,
    },
    Thing {
        id: "sink",
        kind: "sink",
        at: [17_900, 0, -14 * M],
        parent: None,
        more: r#""solids":[[0,0,435,285,0,15,825,0,0],[-220,302,200,5,0,100,800,0,0],[220,302,200,5,0,100,800,0,0]]"#,
    },
    Thing {
        id: "shelf",
        kind: "bookshelf",
        at: [26 * M, 0, -14 * M],
        parent: None,
        more: r#""solids":[[0,-150,450,10,0,0,2000,0,0],[-440,0,15,160,0,0,2000,0,0],[440,0,15,160,0,0,2000,0,0]]"#,
    },
    Thing {
        id: "lectern",
        kind: "lectern",
        at: [-20 * M, 0, 14 * M],
        parent: None,
        more: r#""solids":[[0,0,40,40,0,80,1020,0,0]]"#,
    },
    Thing {
        id: "bed",
        kind: "bed",
        at: [-8 * M, 0, 14 * M],
        parent: None,
        more: r#""solids":[[0,-1030,735,20,0,240,960,0,0]]"#,
    },
    Thing {
        id: "stool",
        kind: "guitar_stool",
        at: [26 * M, 0, 14 * M],
        parent: None,
        more: r#""solids":[[0,0,150,150,0,0,650,0,0]]"#,
    },
    Thing {
        id: "dance",
        kind: "dance_floor",
        at: [14 * M, 0, 17 * M],
        parent: None,
        more: "",
    },
];

/// An act: what a person asks, the acts sent (verb and the thing, in order; the last is the one judged), and where
/// its Soul starts (mm), clear of every thing by a giant's width.
struct Act {
    ask: &'static str,
    acts: &'static [(&'static str, &'static str)],
    start: [i64; 2],
    /// Whether the start moves out (in z) by most of the class's extra reach: a bare sit is asked where the body
    /// stands, so it stands as near its seat's stand point as its class's width lets it.
    beside: bool,
}

const ACTS: [Act; 11] = [
    Act {
        ask: "take a cup from a table",
        acts: &[("eden:take", "cup")],
        start: [-24 * M, -9 * M],
        beside: false,
    },
    Act {
        ask: "take a weight from the ground",
        acts: &[("eden:lift_weights", "weights")],
        start: [-16 * M, -9 * M],
        beside: false,
    },
    Act {
        ask: "sit on a bench",
        acts: &[("eden:sit", "bench")],
        start: [-8 * M, -9 * M],
        beside: false,
    },
    Act {
        ask: "switch a lamp on",
        acts: &[("eden:switch_on", "lamp")],
        start: [0, -9 * M],
        beside: false,
    },
    Act {
        ask: "open a door",
        acts: &[("eden:open", "door")],
        start: [8 * M, -9 * M],
        beside: false,
    },
    Act {
        ask: "fill a kettle",
        acts: &[("eden:take", "kettle"), ("eden:fill", "kettle")],
        start: [17 * M, -9 * M],
        beside: false,
    },
    Act {
        ask: "take a book from a shelf",
        acts: &[("eden:take", "shelf")],
        start: [26 * M, -9 * M],
        beside: false,
    },
    Act {
        ask: "join a dance floor",
        acts: &[("eden:join_the_dance", "dance")],
        start: [14 * M, 5 * M],
        beside: false,
    },
    Act {
        ask: "stand at a lectern",
        acts: &[("eden:take_the_lectern", "lectern")],
        start: [-20 * M, 9 * M],
        beside: false,
    },
    Act {
        ask: "lie on a bed",
        acts: &[("eden:lie", "bed")],
        start: [-8 * M, 9 * M],
        beside: false,
    },
    Act {
        ask: "sit on a stool with no sit form of its own (the world's bare sit)",
        acts: &[("eden:sit", "stool")],
        start: [26 * M, 14_900],
        beside: true,
    },
];

/// The four classes and their presets' heights, mm.
const CLASSES: [(&str, i64); 4] = [
    ("standard", 1_750),
    ("medium", 2_000),
    ("large", 2_500),
    ("giant", 5_000),
];

/// N2's test world with [`THINGS`], as facts.
fn facts() -> String {
    let mut f = json::parse(&testworld::generate(1, 0).expect("the test world").text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let mut kinds: Vec<&str> = THINGS.iter().map(|t| t.kind).collect();
    kinds.sort_unstable();
    kinds.dedup();
    for (key, value) in top.iter_mut() {
        match (key.as_str(), value) {
            ("kinds", Json::Arr(a)) => {
                for (n, kind) in kinds.iter().enumerate() {
                    let hash = format!("{:064x}", 0x6521_0000 + n);
                    let door = *kind == "door";
                    a.push(
                        json::parse(&format!(
                            r#"{{"ref":"core-{kind}@1","hash":"{hash}","name":"core:{kind}","form":"point","layer":"solid","door":{door},"mesh":false,"slots":2}}"#
                        ))
                        .unwrap(),
                    );
                }
            }
            ("things", Json::Arr(a)) => {
                for t in &THINGS {
                    let (id, kind, [x, y, z]) = (t.id, t.kind, t.at);
                    let parent = t.parent.map_or("null".to_owned(), |p| format!("\"{p}\""));
                    let world = match t.parent {
                        Some(p) => {
                            let p = THINGS.iter().find(|q| q.id == p).unwrap().at;
                            [p[0] + x, p[1] + y, p[2] + z]
                        }
                        None => [x, y, z],
                    };
                    let more = if t.more.is_empty() {
                        String::new()
                    } else {
                        format!(",{}", t.more)
                    };
                    a.push(
                        json::parse(&format!(
                            r#"{{"id":"{id}","def":"core-{kind}@1","ref":"core-{kind}@1","parent":{parent},"pose":[{x},{y},{z},0],"world":[{},{},{},0],"scale_ppm":1000000,"name":"{id}"{more}}}"#,
                            world[0], world[1], world[2]
                        ))
                        .unwrap(),
                    );
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

struct Served(Child);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A seeded and served world of [`facts`] with one Soul per act, each of whose bodies may put on `class`: the server,
/// its socket's path, the Souls' bodies, the world's lineage and its things by id.
fn world(class: &str, height: i64) -> (Served, PathBuf, Vec<Id>, Scope, BTreeMap<String, Id>) {
    let text = facts();
    let im = import_eden::load(&text).expect("the world loads");
    let d = scratch(&format!("r6521{}", &class[..2]));
    let (served, socket, souls) = serve(&d, &text, ACTS.len() as u64, "0,0", class, height);
    let mut things: BTreeMap<String, Id> = THINGS
        .iter()
        .map(|t| (t.id.to_owned(), im.nodes[t.id]))
        .collect();
    things.insert("ground".to_owned(), im.nodes["ground"]);
    (served, socket, souls, im.nodes["world"].scope(), things)
}

/// `worldd seed` from the facts `text` with the kind library as entries, `souls` Souls born at `at` (`x,z` m), and a
/// catalogue of one preset of `class`, then `worldd serve`: the server, its socket's path and the Souls' bodies.
fn serve(
    d: &Path,
    text: &str,
    souls: u64,
    at: &str,
    class: &str,
    height: i64,
) -> (Served, PathBuf, Vec<Id>) {
    let path = d.join("facts.json");
    std::fs::write(&path, text).unwrap();
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let dir = d.join("w");
    let out = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["seed", "--facts"])
        .arg(&path)
        .arg("--dir")
        .arg(&dir)
        .args(["--entries", &format!("{root}/content/kinds")])
        .args(["--souls", &souls.to_string(), "--at", at])
        .output()
        .expect("seed runs");
    assert!(
        out.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    // A catalogue of the one preset (the world prepares its class's ground at its start).
    std::fs::write(
        dir.join("bodies.json"),
        format!(
            r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"{class}","hash":"{}","size":"{class}","height":{height},"hover":0}}]}}"#,
            "65".repeat(32)
        ),
    )
    .unwrap();
    let meta = json::parse(&std::fs::read_to_string(dir.join("world.json")).unwrap()).unwrap();
    let scope: [u8; 16] = from_hex(meta.get("souls_scope").and_then(Json::str).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let souls = (1..=souls)
        .map(|c| Id::new(Scope(scope), c).unwrap())
        .collect();
    let socket = d.join("s");
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(&dir)
        .arg("--socket")
        .arg(&socket)
        .args(["--machine", "test-machine"])
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .spawn_world()
        .expect("worldd serve starts");
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let served = Served(child);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    (served, socket, souls)
}

/// A connection to the world's socket, as one Soul's gateway.
fn connect(socket: &Path) -> UnixStream {
    let end = Instant::now() + Duration::from_secs(60);
    let s = loop {
        match UnixStream::connect(socket) {
            Ok(s) => break s,
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the socket: {e}"),
        }
    };
    s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
    s
}

fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

/// Sends one intent of `body`'s on the world's socket and reads its end: `Ok` done, or the refusal's name and words.
fn act(
    s: &mut UnixStream,
    lineage: Scope,
    body: Id,
    sequence: u64,
    verb: &str,
    target: Option<Id>,
    parameters: BTreeMap<u64, Value>,
) -> Result<(), String> {
    let i = Intent {
        actor: Actor::Soul(body),
        verb: Name::new(verb).unwrap(),
        target: target.map(Target::Node),
        parameters,
        sequence,
        basis: Version {
            lineage,
            zone: Id::new(lineage, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        expiry: answers::now() + 240_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
    loop {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).unwrap();
        let Value::Map(mut f) = decode(&frame).unwrap().value else {
            panic!("a frame")
        };
        // A frame that is not an act's answer is read past.
        let Some(Value::Map(a)) = f.remove(&2) else {
            continue;
        };
        match (a.get(&3), a.get(&4)) {
            (Some(Value::Uint(1)), _) => return Ok(()),
            (Some(Value::Uint(2)), Some(Value::Text(t))) => {
                let words = match a.get(&8) {
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    _ => String::new(),
                };
                return Err(format!("{} ({words})", t.as_str()));
            }
            _ => {}
        }
    }
}

/// One Soul's act of `a`: it walks to its start, puts on a body of `class` (a body still settling from its walk is
/// asked again), and asks for the act.
fn one(
    socket: &Path,
    lineage: Scope,
    body: Id,
    class: &str,
    a: &Act,
    things: &BTreeMap<String, Id>,
) -> Result<(), String> {
    let mut s = connect(socket);
    let [x, mut z] = a.start;
    if a.beside {
        let more = replica::kinds::sizes::Size::from_name(class).map_or(0, |c| c.reach_more_mm());
        z += more * 9 / 10;
    }
    let to = BTreeMap::from([(1, Value::Array(vec![int(x * 1000), int(0), int(z * 1000)]))]);
    act(
        &mut s,
        lineage,
        body,
        1,
        "eden:walk",
        Some(things["ground"]),
        to,
    )
    .map_err(|e| format!("never at its start: {e}"))?;
    if class != "standard" {
        let words = BTreeMap::from([(
            worldd::words::WORDS,
            Value::Bytes(class.as_bytes().to_vec()),
        )]);
        let mut worn = Err(String::new());
        for n in 0..10 {
            std::thread::sleep(Duration::from_secs(1));
            worn = act(
                &mut s,
                lineage,
                body,
                2 + n,
                skills::wear::VERB,
                None,
                BTreeMap::from([(1, Value::Map(words.clone()))]),
            );
            if !worn
                .as_ref()
                .is_err_and(|e| e.starts_with("body-change-stale"))
            {
                break;
            }
        }
        worn.map_err(|e| format!("never in its body: {e}"))?;
    }
    for (k, (verb, thing)) in a.acts.iter().enumerate() {
        act(
            &mut s,
            lineage,
            body,
            20 + k as u64,
            verb,
            Some(things[*thing]),
            BTreeMap::new(),
        )?;
    }
    Ok(())
}

/// One class's row of the table: each act's ending, in [`ACTS`]' order, every Soul at once on its own connection.
fn row(class: &str, height: i64) -> Vec<Result<(), String>> {
    let (served, socket, souls, lineage, things) = world(class, height);
    let out = std::thread::scope(|sc| {
        let runs: Vec<_> = ACTS
            .iter()
            .zip(&souls)
            .map(|(a, &body)| {
                let (socket, things) = (&socket, &things);
                sc.spawn(move || one(socket, lineage, body, class, a, things))
            })
            .collect();
        runs.into_iter()
            .map(|r| r.join().unwrap())
            .collect::<Vec<_>>()
    });
    drop(served);
    let _ = std::fs::remove_dir_all(socket.parent().unwrap());
    out
}

#[test]
fn ten_acts_by_four_body_classes() {
    let rows: Vec<Vec<Result<(), String>>> = std::thread::scope(|sc| {
        let runs: Vec<_> = CLASSES
            .iter()
            .map(|&(class, height)| sc.spawn(move || row(class, height)))
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut wrong = Vec::new();
    for (k, a) in ACTS.iter().enumerate() {
        for (&(class, _), row) in CLASSES.iter().zip(&rows) {
            let ending = match &row[k] {
                Ok(()) => "done".to_owned(),
                Err(e) => e.clone(),
            };
            println!("REACH {class} | {} | {ending}", a.ask);
            if row[k].is_err() {
                wrong.push(format!("{class} | {} | {ending}", a.ask));
            }
        }
    }
    // Every act is done by every class: the standard body's own row first (no slot here admits by size, so no
    // refusal is "not admitted").
    assert!(wrong.is_empty(), "acts not done:\n{}", wrong.join("\n"));
}

/// A4: on a seeded Eden (`EDEN_FACTS`, else `.local/import-eden/eden-2026.facts.json`), a Soul born by the exercise
/// yard puts on a giant body and lifts the yard's weights (the dumbbell rack named `gym-dumbbells`): done. Before
/// #6521 it was refused `souls:no-way`. `cargo test -p worldd --test reach_by_size -- --ignored --nocapture`.
#[test]
#[ignore = "needs the generated Eden 2026 facts file"]
fn a_giant_lifts_the_exercise_yards_weights_on_eden() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/eden-2026.facts.json"));
    let text = std::fs::read_to_string(&facts).expect("the Eden facts file");
    let im = import_eden::load(&text).expect("Eden loads");
    let named = |name: &str| {
        let f = json::parse(&text).unwrap();
        let id = f
            .get("things")
            .and_then(Json::arr)
            .unwrap_or(&[])
            .iter()
            .find(|t| t.get("name").and_then(Json::str) == Some(name))
            .and_then(|t| t.get("id").and_then(Json::str))
            .unwrap_or_else(|| panic!("no {name} on Eden"))
            .to_owned();
        im.nodes[&id]
    };
    let weights = named("gym-dumbbells");
    let d = scratch("r6521eden");
    let (served, socket, souls) = serve(&d, &text, 1, "3.0,80.0", "giant", 5_000);
    let things = BTreeMap::from([
        ("ground".to_owned(), im.nodes["ground"]),
        ("weights".to_owned(), weights),
    ]);
    let lift = Act {
        ask: "take a weight from the ground",
        acts: &[("eden:lift_weights", "weights")],
        start: [3 * M, 80 * M],
        beside: false,
    };
    let ended = one(
        &socket,
        im.nodes["world"].scope(),
        souls[0],
        "giant",
        &lift,
        &things,
    );
    println!("REACH giant | lift the exercise yard's weights on Eden | {ended:?}");
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
    ended.expect("a giant lifts the yard's weights");
}
