//! A tennis court's play spots lie inside its lines (noted on #5689). Eden 2026 places its courts as areas with no
//! pose: each court's outline is in the world's frame and its node stands at the world's origin, so its entry's four
//! slots (`content/kinds/play/tennis_court.json`, x ±12.5 m and z ±2.5 m in the thing's frame) were laid about the
//! origin, about 100 m from the courts, and a Soul asked to play walked there. `import_eden::body_slots` now lays the
//! places of a thing drawn by its outline on that outline.
//!
//! Here, on N2's test world served by `worldd` (fake minds: no mind at all, one Soul on the world's socket), a court
//! 12 m by 18 m is placed in the square 15 m from the origin, as Eden's are exported (kind `core:tennis_court`, the
//! entry Eden's map names, its outline and its surface). A Soul born 4 m north of it asks to play. Its own walk ends at
//! rest inside the court, half a metre or more from its edge, at least 900 mm from where it was born, and it takes its
//! place in the court's slot. Before the fix its walk ended outside, by the origin.
//!
//! `cargo test -p worldd --test court_spots -- --nocapture` from `v2/` (`COURT_SPOTS_DIR` keeps the world's folder there).

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use replica::effects::{Actor, Part};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::Vec3;
use replica::rules::json;
use worldd::answers::{self, JOIN};

/// The court's outline, mm: x 8 to 20 m, z -24 to -6 m.
const COURT: [[i64; 2]; 4] = [
    [8000, -24000],
    [20000, -24000],
    [20000, -6000],
    [8000, -6000],
];

/// The world's end of the gateway's socket, as one Soul.
struct Client(UnixStream, Id, u64, Scope);

impl Client {
    fn act(&mut self, verb: &str, target: Option<Id>) -> Result<Vec<u64>, String> {
        self.2 += 1;
        let i = Intent {
            actor: Actor::Soul(self.1),
            verb: Name::new(verb).unwrap(),
            target: target.map(Target::Node),
            parameters: BTreeMap::new(),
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
        match (a.get(&3), a.get(&5), a.get(&4)) {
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
        }
    }
}

/// A served world. On drop it ends the world it started; its folder is kept.
struct Served(Child, PathBuf);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// N2's test world with a court in its square, as Eden 2026's are exported: an area at the world's root with no pose,
/// its outline and its surface in the world's frame, naming the entry Eden's map names.
fn with_court() -> String {
    let area = format!("{COURT:?}");
    let mut facts = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut facts else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref": "core-tennis-court@2", "hash": "{}", "name": "core:tennis_court", "form": "area",
                        "layer": "surface", "door": false, "mesh": false, "slots": 0}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-tennis-court@2"))
                ))
                .unwrap(),
            ),
            ("things", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"id": "test-court", "def": "core-tennis-court@2", "ref": "core-tennis-court@2", "parent": null,
                        "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "a court",
                        "entry": "eden:tennis_court", "worldShape": true, "shape": {{"area": {area}}},
                        "floors": [{{"level": 0, "y": 30, "polygon": {area}, "tag": "pitch:tennis"}}]}}"#
                ))
                .unwrap(),
            ),
            _ => {}
        }
    }
    facts.to_json()
}

/// `worldd seed` from the facts `text` with the kind library as entries and births at `at` (`x,z` m), then
/// `worldd serve`.
fn serve(text: &str, at: &str) -> Served {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let base = std::env::var_os("COURT_SPOTS_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("court-spots-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let facts = dir.join("facts.json");
    std::fs::write(&facts, text).unwrap();
    let world = dir.join("w");
    let worldd = env!("CARGO_BIN_EXE_worldd");
    let seeded = Command::new(worldd)
        .args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&world)
        .args(["--entries", &format!("{root}/content/kinds")])
        .args(["--souls", "0", "--at", at])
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
    let served = Served(child, world);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    // The world's stdout stays read: with the pipe closed, its next line would panic the thread that wrote it.
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    served
}

/// The first body's rows in the world's log, in order: the node of the frame it stood in and where in that frame. Not
/// `body_at`: that reads `logged`, which leaves out records with no effects (#5620).
fn rows(dir: &Path) -> Vec<(Id, Vec3)> {
    let mut first: Option<Id> = None;
    let mut out = Vec::new();
    for r in sim::log::recover(&std::fs::read(dir.join("log")).unwrap())
        .unwrap()
        .records
    {
        if sim::recorder::is_input(&r) {
            continue;
        }
        let p = Part::read(&r).unwrap();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if *first.get_or_insert(b) == b {
                    out.push((pose.frame.node, pose.position));
                }
            }
        }
    }
    out
}

/// The body's rows once at rest: two reads of the log a second apart that agree.
fn at_rest(dir: &Path) -> Vec<(Id, Vec3)> {
    for _ in 0..60 {
        let a = rows(dir);
        std::thread::sleep(Duration::from_secs(1));
        let b = rows(dir);
        if !a.is_empty() && a.last() == b.last() {
            return b;
        }
    }
    panic!("never at rest");
}

fn m(v: Vec3) -> (f64, f64) {
    (v.x as f64 / 1e6, v.z as f64 / 1e6)
}

/// Whether `(x, z)` m is inside the court, at least `margin` m from its edge.
fn in_court((x, z): (f64, f64), margin: f64) -> bool {
    (8.0 + margin..=20.0 - margin).contains(&x) && (-24.0 + margin..=-6.0 - margin).contains(&z)
}

#[test]
fn a_soul_asked_to_play_walks_onto_the_court_far_from_the_origin() {
    let text = with_court();
    let im = import_eden::load(&text).expect("the world loads");
    let (court, lineage) = (im.nodes["test-court"], im.nodes["world"].scope());
    let entries = vec![(
        "eden:tennis_court".to_owned(),
        replica::rules::json::parse(
            &std::fs::read_to_string(format!(
                "{}/../../../content/kinds/play/tennis_court.json",
                env!("CARGO_MANIFEST_DIR")
            ))
            .unwrap(),
        )
        .unwrap(),
    )];
    let spots: Vec<_> = import_eden::body_slots(&im.tree, &entries)
        .0
        .iter()
        .filter(|s| s.thing == court)
        .map(|s| (s.slot, m(s.at), m(s.stand)))
        .collect();
    println!("the court's play spots (slot, at, stand; m): {spots:?}");

    let served = serve(&text, "14,-2");
    let dir = served.1.clone();
    let s = UnixStream::connect(dir.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
    let mut soul = Client(s, Id::new(Scope([0xc1; 16]), 1).unwrap(), 0, lineage);
    soul.act(JOIN, None).expect("born by the entry");
    // A row's place in the world: its frame's (the ground, the square's or the court's floor, none turned) and its
    // place in it.
    let world = |(f, p): (Id, Vec3)| {
        let o = import_eden::world_of(&im, f).expect("a frame of the world");
        m(Vec3::new(o.x + p.x, 0, o.z + p.z))
    };
    let born = at_rest(&dir);
    let start = world(*born.last().unwrap());
    println!("born at {start:?}");
    assert!(
        !in_court(start, 0.0) && ((start.0 - 14.0).powi(2) + (start.1 + 2.0).powi(2)).sqrt() < 3.0,
        "the reader's known case: born where the world was seeded to give births, outside the court, at {start:?}"
    );

    let play = soul.act("eden:play", Some(court));
    let after = at_rest(&dir);
    // Where its own walk ended: its last row on a floor, before it took its place in the court's slot.
    let walked = world(*after.iter().rev().find(|(f, _)| *f != court).unwrap());
    let (last_frame, last_at) = *after.last().unwrap();
    let gone = ((walked.0 - start.0).powi(2) + (walked.1 - start.1).powi(2)).sqrt();
    println!(
        "play answered {play:?}; its walk ended at rest at {walked:?} ({gone:.3} m from its birth), in the court: {}; \
         then in the frame of the court: {}, at {:?}",
        in_court(walked, 0.5),
        last_frame == court,
        m(last_at)
    );
    assert!(play.is_ok(), "play answered {play:?}");
    assert!(
        in_court(walked, 0.5) && gone >= 0.9,
        "its walk ends inside the court, half a metre from its edge, and moved 900 mm or more: at {walked:?}, {gone:.3} m"
    );
    assert_eq!(last_frame, court, "it took its place in the court's slot");
    drop(served);
}
