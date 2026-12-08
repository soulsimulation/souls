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
//! Needs no Eden facts: `cargo test -p worldd --test stage_restart`.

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
use replica::rules::json::{self, Value as Json};
use sim::controller::Stance;
use worldd::answers::{self, JOIN};

mod world_child;
use world_child::SpawnWorld;

/// Where the stage stands on the test world's open ground, mm, and where Souls are born, m (`slot_exits`' own).
const AT: [i64; 2] = [0, -6_000];
const BORN: &str = "-4,14";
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

/// Soul `n` on the world's socket in `dir`, its last sequence `seq`.
fn connect(dir: &Path, n: u64, seq: u64, lineage: Scope) -> Client {
    let s = UnixStream::connect(dir.join("gateway.sock")).unwrap();
    s.set_read_timeout(Some(Duration::from_secs(90))).unwrap();
    Client(s, Id::new(Scope([0xc1; 16]), n).unwrap(), seq, lineage)
}

/// N2's test world with the stage at [`AT`], as facts; the stage's and the body's entries copied, as shipped, to
/// `entries`.
fn facts(entries: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::create_dir_all(entries).unwrap();
    for (from, to) in [
        ("body/humanoid.json", "humanoid.json"),
        ("floors/stage.json", "stage.json"),
    ] {
        std::fs::copy(root.join(from), entries.join(to)).expect("a shipped entry");
    }
    let mut f = json::parse(&testworld::generate(1, 0).expect("the test world").text).unwrap();
    let Json::Obj(top) = &mut f else {
        panic!("facts")
    };
    let [x, z] = AT;
    for (key, value) in top.iter_mut() {
        match (key.as_str(), value) {
            ("kinds", Json::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref":"core-stage@1","hash":"{:064x}","name":"core:stage","form":"point","layer":"solid","door":false,"mesh":false,"slots":1}}"#,
                    0x6995_0000
                ))
                .unwrap(),
            ),
            ("things", Json::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"id":"stage","def":"core-stage@1","ref":"core-stage@1","parent":null,"pose":[{x},0,{z},0],"world":[{x},0,{z},0],"scale_ppm":1000000,"name":"stage","solids":[[0,0,{DECK_X},{DECK_Z},0,0,{DECK_Y},0,0]]}}"#
                ))
                .unwrap(),
            ),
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

fn scratch() -> PathBuf {
    let d = std::env::temp_dir().join(format!("stage-restart-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).unwrap();
    d
}

#[test]
fn souls_on_a_stage_step_down_after_a_restart() {
    let d = scratch();
    let text = facts(&d.join("entries"));
    let path = d.join("facts.json");
    std::fs::write(&path, &text).unwrap();
    let im = import_eden::load(&text).expect("the facts load");
    let (stage, lineage) = (im.nodes["stage"], im.nodes["world"].scope());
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
