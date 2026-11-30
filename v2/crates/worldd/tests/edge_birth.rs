//! #5594: on a served world whose ground ends on a 16 m line, 8 m from where Souls arrive, births fill the nearer
//! places and one is born exactly on the line. Before, every walk it was sent was refused `spot-none-free`: it could
//! never leave. Now it walks away as any other does. `cargo test -p worldd --test edge_birth -- --nocapture` from `v2/`.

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
use replica::pose::Vec3;
use worldd::answers::{self, JOIN};

/// The ground's +x edge, µm, and where Souls arrive, m.
const EDGE: i64 = 128_000_000;
const ENTRY: &str = "120,0";
/// Births asked at most: the rings' places out to the line and some.
const MOST: u64 = 110;

/// Flat open ground from -16 m to 128 m in x and 32 m either way in z: a park's outline, 1 mm inside.
fn facts() -> String {
    format!(
        r#"{{"format": "souls/import-eden/1", "kinds": [], "things": [], "doors": [],
        "places": [{{"id": "park", "of": "area", "kind": "park", "name": "park",
          "polygon": [[-16000, -32000], [127999, -32000], [127999, 31999], [-16000, 31999]]}}],
        "bake": {{}}, "byRef": {{}},
        "ground": {{"tileM": 2, "tiles": [{{"tx": 0, "tz": 0, "heights": "{}", "classes": "AAAAAA=="}}]}}}}"#,
        "A".repeat(48)
    )
}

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

/// Each body's last place in the world's log, by its id, µm.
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

#[test]
fn a_soul_born_on_the_grounds_edge_line_walks_away() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let dir = std::env::temp_dir().join(format!("edge-birth-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("facts.json");
    std::fs::write(&file, facts()).unwrap();
    let im = import_eden::load(&facts()).expect("the facts load");
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let world = dir.join("world");
    let worldd = env!("CARGO_BIN_EXE_worldd");
    let seeded = Command::new(worldd)
        .args(["seed", "--facts"])
        .arg(&file)
        .arg("--dir")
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
    let _served = Served(child, dir);
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        line.clear();
    }
    // The world's stdout stays read: with the pipe closed, its next line would panic the thread that wrote it.
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});

    let mut souls = Vec::new();
    let mut on_line = None;
    for n in 1..=MOST {
        let s = UnixStream::connect(world.join("gateway.sock")).unwrap();
        s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
        let mut soul = Client(s, Id::new(Scope([0xc1; 16]), n).unwrap(), 0, lineage);
        soul.act(JOIN, None, BTreeMap::new()).expect("born");
        souls.push(soul);
        if let Some((body, at)) = places(&world).into_iter().find(|(_, p)| p.x >= EDGE - 500) {
            println!("birth {n}: {body:?} at {at:?}, the edge at {EDGE}");
            on_line = Some((souls.len() - 1, body, at));
            break;
        }
    }
    let (k, body, at) = on_line.unwrap_or_else(|| {
        panic!("none born on the line; the log's bodies: {:?}", places(&world).len())
    });
    assert_eq!(at.x, EDGE, "exactly on the line");
    let um = |v: i64| u64::try_from(v).map_or(Value::Nint(v.unsigned_abs() - 1), Value::Uint);
    let to = Value::Array(vec![um(EDGE - 1_000_000), um(0), um(12_000_000)]);
    let walked = souls[k].act("eden:walk", Some(ground), BTreeMap::from([(1, to)]));
    let end = places(&world)[&body];
    println!("its walk: {walked:?}, ended at {end:?}");
    assert_eq!(walked, Ok(()));
    let (dx, dz) = (end.x - (EDGE - 1_000_000), end.z - 12_000_000);
    assert!((dx * dx + dz * dz).isqrt() <= 400_000, "at {end:?}");
}
