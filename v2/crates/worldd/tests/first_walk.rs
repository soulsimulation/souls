//! #5582: the first Soul born in a world walks. On the empty template (E105) the first Soul born was refused every
//! walk `spot-none-free` and stood by the entry; Souls born after it walked. Here, on a served world fresh from its
//! facts, the first three Souls born each walk to three points on the open ground, in turn.
//!
//! The empty template's facts are in the repository: `cargo test -p worldd --test first_walk -- --nocapture` from
//! `v2/`. Eden, the Mars camp and the Mars campus need their generated facts files (`EDEN_FACTS`,
//! `MARS_CAMP_FACTS`, `MARS_FACTS`; see `tests/eden.rs`, `sim`'s `tests/loading_yard.rs` and `tests/mars.rs`) and run
//! with `-- --ignored`.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use worldd::answers::{self, JOIN};

mod world_child;
use world_child::SpawnWorld;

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
                // The refusal's words (field 8), what blocks and what to do next.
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

struct Served(Child, PathBuf);

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

/// `worldd seed` from `facts` with the kind library as entries and births from `at` (`x,z` m), then `worldd serve`.
fn serve(facts: &str, at: &str, tag: &str) -> Served {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("first-walk-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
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
        .spawn_world()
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
    s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
    let mut soul = Client(s, Id::new(Scope([0xc1; 16]), n).unwrap(), 0, lineage);
    soul.act(JOIN, None, BTreeMap::new())
        .expect("born by the entry");
    soul
}

/// The first three Souls born in the world from `facts`, births from `at` (`x,z` m, the entry), each walk in turn to
/// three points `d` m from the entry: every walk ends done. Returns what failed.
fn three_born_walk(facts: &str, (ex, ez): (f64, f64), d: f64, tag: &str) -> Vec<String> {
    let im = import_eden::load(&std::fs::read_to_string(facts).expect("the facts file"))
        .expect("the world loads");
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let served = serve(facts, &format!("{ex},{ez}"), tag);
    let points = [(ex + d, ez + d), (ex - d, ez + d / 2.0), (ex, ez - d)];
    let mut failed = Vec::new();
    for n in 1..=3 {
        let mut soul = join(&served.1, n, lineage);
        for &p in &points {
            let walked = soul.walk(ground, p);
            println!("{tag}: Soul {n} (born {n}th) to {p:?}: {walked:?}");
            if let Err(e) = walked {
                failed.push(format!("Soul {n} to {p:?}: {e}"));
            }
        }
    }
    failed
}

#[test]
fn the_first_soul_born_on_the_empty_template_walks() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = format!("{root}/worlds/templates/empty/facts.json");
    let failed = three_born_walk(&facts, (0.0, 0.0), 4.0, "empty");
    assert!(failed.is_empty(), "{failed:#?}");
}

/// Fails at its point (78, 3), for all three Souls alike (6 of 9 walks): #5592, a walk granted a place across a
/// bench from its point. Not a first-arrival fault.
#[test]
#[ignore = "needs the generated Eden 2026 facts file (EDEN_FACTS; tests/eden.rs)"]
fn the_first_soul_born_in_eden_walks() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/eden-2026.facts.json"));
    let failed = three_born_walk(&facts, (74.0, -1.0), 4.0, "eden");
    assert!(failed.is_empty(), "{failed:#?}");
}

/// The Mars camp is the `mars-camp` template, the one New world makes a Mars camp from.
#[test]
#[ignore = "needs the Mars camp's facts file (MARS_CAMP_FACTS; sim's tests/loading_yard.rs)"]
fn the_first_soul_born_in_the_mars_camp_walks() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("MARS_CAMP_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/mars-camp.facts.json"));
    let failed = three_born_walk(&facts, (0.0, 0.0), 4.0, "mars-camp");
    assert!(failed.is_empty(), "{failed:#?}");
}

#[test]
#[ignore = "needs the Mars campus's facts file (MARS_FACTS; tests/mars.rs)"]
fn the_first_soul_born_on_the_mars_campus_walks() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("MARS_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/mars-two.facts.json"));
    let failed = three_born_walk(&facts, (-6.0, -30.0), 4.0, "mars-campus");
    assert!(failed.is_empty(), "{failed:#?}");
}
