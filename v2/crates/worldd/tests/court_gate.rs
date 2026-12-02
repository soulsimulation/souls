//! #5628: Eden's tennis courts were fenced on all four sides with no opening, so a Soul inside one (the world's step
//! aside put Souls there) could never walk out. `core/tennis-court@2` has a gate 1.2 m wide in the middle of each end
//! of its fence (`pitch/1`'s `fenceRuns`), and Eden 2026's template places it. The two courts (`sports-tennis-1`,
//! x 93.5 to 105.5 m and z 94.5 to 112.5 m; `sports-tennis-2`, z 113.5 to 131.5 m) are 1 m apart, a corridor 0.92 m
//! wide between their facing ends.
//!
//! Here, on a served Eden world (`worldd seed` from Eden's facts, `worldd serve`, a Soul on the world's socket), a Soul
//! is born inside court 1, walks out of it to the corridor's west end, and then walks into court 2. Out: its own walk
//! answered done, at rest within 3 m of the point and at least 900 mm from where it started, and no move by the world
//! (no `souls:step-aside` on it). With the courts of `core/tennis-court@1` (no gate) its first walk is refused or
//! leaves it where it was, and the test fails. Last, it asks to play on court 2; the answer and where it ends are
//! printed, not judged: the court's play spots are its entry's slots, in the thing's own frame, which for an area thing
//! is the world's origin, not the court.
//!
//! Needs Eden 2026 facts made by the repository's own export (`EDEN_FACTS`; `tests/eden.rs`) and a built `worldd`:
//! `cargo test -p worldd --test court_gate -- --ignored --nocapture` from `v2/`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use import_eden::json::{self, Json};
use replica::effects::{Actor, Part};
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::pose::Vec3;
use worldd::answers::{self, JOIN};

/// The world's end of the gateway's socket, as one Soul.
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

    /// A walk to the point `(x, z)` m on `ground`.
    fn walk(&mut self, ground: Id, (x, z): (f64, f64)) -> Result<Vec<u64>, String> {
        let um = |m: f64| {
            let v = (m * 1e6) as i64;
            u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
        };
        let to = Value::Array(vec![um(x), um(0.0), um(z)]);
        self.act("eden:walk", Some(ground), BTreeMap::from([(1, to)]))
    }
}

/// A served world. On drop it ends the world it started; its folder is kept, the evidence (`COURT_GATE_DIR`, else the
/// system's temporary folder).
struct Served(Child, PathBuf);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// `worldd seed` from `facts` with the kind library as entries and births from `at` (`x,z` m), then `worldd serve`.
fn serve(facts: &str, at: &str, tag: &str) -> Served {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let base = std::env::var_os("COURT_GATE_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("court-gate-{tag}-{}", std::process::id()));
    let worldd = env!("CARGO_BIN_EXE_worldd");
    let seeded = Command::new(worldd)
        .args(["seed", "--facts", facts, "--dir"])
        .arg(&dir)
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
        .arg(&dir)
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
    served
}

/// Soul `n` joined on the world's socket in `dir`: born by the entry.
fn join(dir: &Path, n: u64, lineage: Scope) -> Client {
    let s = UnixStream::connect(dir.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(300))).unwrap();
    let mut soul = Client(s, Id::new(Scope([0xc1; 16]), n).unwrap(), 0, lineage);
    soul.act(JOIN, None, BTreeMap::new())
        .expect("born by the entry");
    soul
}

/// The first body to appear in the world's body rows (the world is seeded with none, so the Soul joined), where it
/// last stood by every body row in the world's log, and the count of the world's step-aside entries on it. Not
/// `body_at`: that reads `logged`, which leaves out records with no effects (#5620).
fn read_log(dir: &Path) -> (Option<Vec3>, usize) {
    let mut first: Option<Id> = None;
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut moved: Vec<Value> = Vec::new();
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
                first.get_or_insert(b);
                at.insert(b, pose.position);
            }
        }
        for e in &p.effects {
            for v in e.events.iter().flatten() {
                // Field 3 is the body moved (`worldd::unstick::stepped_aside`).
                if v.name.as_str() == "souls:step-aside" {
                    moved.push(v.fields[&3].clone());
                }
            }
        }
    }
    let Some(body) = first else {
        return (None, 0);
    };
    let asides = moved.iter().filter(|b| **b == body.to_value()).count();
    (at.get(&body).copied(), asides)
}

/// Where the Soul is at rest: two reads of the log in a row that agree.
fn at_rest(dir: &Path) -> Vec3 {
    for _ in 0..30 {
        let a = read_log(dir).0.expect("a body row");
        std::thread::sleep(Duration::from_secs(1));
        let b = read_log(dir).0.expect("a body row");
        if a == b {
            return a;
        }
    }
    panic!("never at rest");
}

fn m(v: Vec3) -> (f64, f64) {
    (v.x as f64 / 1e6, v.z as f64 / 1e6)
}

fn apart(a: (f64, f64), b: (f64, f64)) -> f64 {
    ((a.0 - b.0).powi(2) + (a.1 - b.1).powi(2)).sqrt()
}

/// Which court the point is inside, if any: 1 or 2.
fn court((x, z): (f64, f64)) -> Option<u8> {
    if !(93.5..=105.5).contains(&x) {
        None
    } else if (94.5..=112.5).contains(&z) {
        Some(1)
    } else if (113.5..=131.5).contains(&z) {
        Some(2)
    } else {
        None
    }
}

/// A walk the Soul asked for, judged by the rule above: done, at rest within 3 m of the point and at least 900 mm from
/// where it started, and no new step aside by the world.
fn walked(soul: &mut Client, dir: &Path, ground: Id, to: (f64, f64), what: &str) -> (f64, f64) {
    let (from, asides) = (at_rest(dir), read_log(dir).1);
    let answer = soul.walk(ground, to);
    let end = at_rest(dir);
    let (gone, short) = (apart(m(from), m(end)), apart(m(end), to));
    let asides_now = read_log(dir).1;
    println!(
        "{what}: walk to {to:?} answered {answer:?}; at rest at {:?} (court {:?}), {gone:.3} m from {:?}, {short:.3} m from the point; step asides on it {asides} -> {asides_now}",
        m(end),
        court(m(end)),
        m(from)
    );
    assert!(
        answer.is_ok() && short <= 3.0 && gone >= 0.9 && asides_now == asides,
        "{what}: not out by the rule (answer {answer:?}, at rest at {:?}, {gone:.3} m moved, {short:.3} m short, step asides {asides} -> {asides_now})",
        m(end)
    );
    m(end)
}

/// The facts' courts (things named `sports-tennis-…`): name, origin id, def and how many fence boxes (the boxes 3 m
/// high: a tennis court's fence).
fn courts(facts: &Json) -> Vec<(String, String, String, usize)> {
    facts
        .get("things")
        .map(Json::arr)
        .unwrap_or_default()
        .iter()
        .filter(|t| {
            t.get("name")
                .and_then(Json::str)
                .is_some_and(|n| n.starts_with("sports-tennis-"))
        })
        .map(|t| {
            let s = |k: &str| t.get(k).and_then(Json::str).unwrap_or("").to_owned();
            let fence = t
                .get("solids")
                .map(Json::arr)
                .unwrap_or_default()
                .iter()
                .filter(|b| b.arr().get(6).and_then(Json::int) == Some(3000))
                .count();
            (s("name"), s("id"), s("def"), fence)
        })
        .collect()
}

#[test]
#[ignore = "needs the generated Eden 2026 facts file (EDEN_FACTS; tests/eden.rs)"]
fn a_soul_inside_a_tennis_court_walks_out_through_its_gate() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/eden-2026.facts.json"));
    let text = std::fs::read_to_string(&facts).expect("the facts file");
    let found = courts(&json::parse(&text).expect("the facts parse"));
    println!("courts in the facts (name, id, def, fence boxes): {found:?}");
    assert_eq!(found.len(), 2, "Eden 2026 places two courts");
    let im = import_eden::load(&text).expect("the world loads");
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let born = (99.5, 100.0);
    let served = serve(&facts, "99.5,100.0", "in");
    let dir = served.1.clone();

    // Born inside court 1. The reader's known case: where it stands.
    let mut a = join(&dir, 1, lineage);
    let start = m(at_rest(&dir));
    println!("A born at {start:?} (court {:?})", court(start));
    assert!(
        court(start) == Some(1) && apart(start, born) < 3.0,
        "A is born inside court 1: {start:?}"
    );

    // Out through the gate in court 1's north end, into the corridor, to its west end.
    let out = walked(&mut a, &dir, ground, (91.5, 113.0), "out of court 1");
    assert_eq!(court(out), None, "A is outside both courts");
    // And in, through court 2's south gate.
    let into = walked(&mut a, &dir, ground, (99.5, 125.0), "into court 2");
    assert_eq!(court(into), Some(2), "A is inside court 2");

    // Play on court 2: printed, not judged (see the module doc).
    let court2 = found
        .iter()
        .find(|c| c.0 == "sports-tennis-2")
        .map(|c| im.nodes[c.1.as_str()])
        .expect("court 2's node");
    let play = a.act("eden:play", Some(court2), BTreeMap::new());
    let end = at_rest(&dir);
    println!(
        "A plays on court 2: {play:?}; at rest at {:?} (court {:?}); court 2's node at {:?}",
        m(end),
        court(m(end)),
        import_eden::world_of(&im, court2).map(m)
    );
}
