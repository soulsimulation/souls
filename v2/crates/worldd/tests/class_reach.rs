//! #6607: a Soul of each body class, on a served world through the world's socket, walks to an open point on the open
//! ground and stops within a standard body's reach of it. The Souls stand side by side as a world's Souls are born,
//! then each but the first wears a larger class (`life:wear`), as #6419 found them: a giant stopped 2.1 m short and a
//! large body 1.4 m short.

use std::collections::BTreeMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{Receiver, channel};
use std::time::{Duration, Instant};

use replica::effects::Actor;
use replica::encode::{Name, Value, decode, encode, from_hex};
use replica::ids::{Id, Scope, Version};
use replica::intents::{Intent, Target};
use replica::rules::json;
use worldd::answers;

mod world_child;
use world_child::SpawnWorld;

const M: i64 = 1_000_000;

fn scratch(tag: &str) -> PathBuf {
    // Short: a Unix socket's path is at most 104 bytes on macOS.
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("a scratch folder");
    d
}

/// A running `worldd serve`, its output lines on a channel.
struct Served {
    child: Child,
    lines: Receiver<String>,
}

impl Served {
    fn line(&self, prefix: &str, secs: u64) -> String {
        let end = Instant::now() + Duration::from_secs(secs);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(l) if l.starts_with(prefix) => return l,
                Ok(_) => {}
                Err(_) => break,
            }
        }
        panic!("no line {prefix:?}");
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// N2's test world seeded with `souls` Souls 2 m apart along x from (x m, z m), with a catalogue of one body per
/// class; served on `socket`. The world's root, its ground, the Souls and the process.
fn serve(d: &Path, souls: u64, at: (i64, i64), socket: &Path) -> (Id, Id, Vec<Id>, Served) {
    let text = match std::env::var_os("F6607") {
        Some(f) => std::fs::read_to_string(f).expect("the facts"),
        None => testworld::generate(1, 0).expect("the test world").text,
    };
    let facts = d.join("facts.json");
    std::fs::write(&facts, &text).expect("facts");
    let im = import_eden::load(&text).expect("loads");
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let dir = d.join("w");
    let mut seed = Command::new(env!("CARGO_BIN_EXE_worldd"));
    seed.args(["seed", "--facts"])
        .arg(&facts)
        .arg("--dir")
        .arg(&dir)
        .args([
            "--souls",
            &souls.to_string(),
            "--at",
            &format!("{},{}", at.0, at.1),
        ]);
    if std::env::var_os("F6607").is_some() {
        seed.arg("--entries").arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"));
    }
    let out = seed.output().expect("seed runs");
    assert!(
        out.status.success(),
        "seed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    let preset = |size: &str, n: u8| {
        format!(
            r#"{{"preset":"{size}","hash":"{}","size":"{size}","height":1800,"hover":0}}"#,
            format!("{n:02x}").repeat(32)
        )
    };
    let catalogue = format!(
        r#"{{"format":"souls/bodies/1","bodies":[{},{},{}]}}"#,
        preset("medium", 1),
        preset("large", 2),
        preset("giant", 3)
    );
    std::fs::write(dir.join("bodies.json"), catalogue).expect("the catalogue");
    let meta = json::parse(&std::fs::read_to_string(dir.join("world.json")).unwrap()).unwrap();
    let scope: [u8; 16] = from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let souls = (1..=souls)
        .map(|c| Id::new(Scope(scope), c).unwrap())
        .collect();
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(&dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"])
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn_world()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let out = child.stdout.take().expect("stdout");
    let err = child.stderr.take().expect("stderr");
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                if std::env::var_os("SERVED_ECHO").is_some() {
                    eprintln!("{l}");
                }
                let _ = tx.send(l);
            }
        });
    }
    (root, ground, souls, Served { child, lines })
}

fn int(v: i64) -> Value {
    u64::try_from(v).map_or_else(|_| Value::Nint(v.unsigned_abs() - 1), Value::Uint)
}

fn intent(root: Id, body: Id, sequence: u64, verb: &str, target: Option<Target>) -> Intent {
    Intent {
        actor: Actor::Soul(body),
        verb: Name::new(verb).unwrap(),
        target,
        parameters: BTreeMap::new(),
        sequence,
        basis: Version {
            lineage: root.scope(),
            zone: Id::new(root.scope(), 0).unwrap(),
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
    }
}

fn put(s: &mut UnixStream, i: &Intent) {
    let bytes = encode(&i.to_value()).unwrap();
    s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    s.write_all(&bytes).unwrap();
}

/// The next answer that ends an intent (a long walk is first answered accepted, kind 3): its kind (1 a receipt, 2 a
/// refusal), its reason and its detail.
fn end(s: &mut UnixStream) -> (u64, String, String) {
    loop {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).expect("an answer");
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).expect("an answer");
        let Value::Map(f) = decode(&frame).expect("a frame").value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = f.get(&2) else {
            panic!("an answer")
        };
        let kind = match a.get(&3) {
            Some(Value::Uint(n)) => *n,
            _ => panic!("a kind"),
        };
        if kind == 3 {
            continue;
        }
        let text = |k| match a.get(&k) {
            Some(Value::Text(t)) => t.as_str().to_owned(),
            Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
            _ => String::new(),
        };
        return (kind, text(4), text(8));
    }
}

fn connect(socket: &Path) -> UnixStream {
    let end = Instant::now() + Duration::from_secs(60);
    loop {
        match UnixStream::connect(socket) {
            Ok(s) => {
                s.set_read_timeout(Some(Duration::from_secs(120))).unwrap();
                return s;
            }
            Err(_) if Instant::now() < end => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => panic!("the socket: {e}"),
        }
    }
}

fn walk(s: &mut UnixStream, root: Id, ground: Id, body: Id, sequence: u64, x: i64, z: i64) -> (u64, String, String) {
    let mut i = intent(root, body, sequence, "eden:walk", Some(Target::Node(ground)));
    i.parameters
        .insert(1, Value::Array(vec![int(x), int(0), int(z)]));
    put(s, &i);
    end(s)
}

/// #6607 A1: four Souls stand 2 m apart on N2's open ground; three put on a medium, a large and a giant body. Each
/// then walks 6 m north to an open point and arrives (a receipt): none ends `walk.stopped-short`.
#[test]
fn every_class_walks_to_an_open_point_and_arrives() {
    let d = scratch("c6607");
    let socket = d.join("s");
    let (x0, z0) = std::env::var("A6607")
        .ok()
        .and_then(|t| {
            let (x, z) = t.split_once(',')?;
            Some((x.parse().ok()?, z.parse().ok()?))
        })
        .unwrap_or((-46, 30));
    let (root, ground, souls, served) = serve(&d, 4, (x0, z0), &socket);
    served.line("listening ", 600);
    let mut s = connect(&socket);
    let mut sequence = 0;
    // Each stands where it was born (no Soul stands until it acts, C3).
    for (k, &body) in souls.iter().enumerate() {
        sequence += 1;
        let got = walk(&mut s, root, ground, body, sequence, (x0 + 2 * k as i64) * M, z0 * M);
        assert_eq!(got.0, 1, "Soul {k} stands: {got:?}");
    }
    for (&body, preset) in souls[1..].iter().zip(["medium", "large", "giant"]) {
        sequence += 1;
        let mut i = intent(root, body, sequence, skills::wear::VERB, None);
        i.parameters.insert(
            1,
            Value::Map(BTreeMap::from([(
                worldd::words::WORDS,
                Value::Bytes(preset.as_bytes().to_vec()),
            )])),
        );
        put(&mut s, &i);
        let got = end(&mut s);
        assert_eq!(got.0, 1, "wears the {preset} body: {got:?}");
    }
    let mut failed = Vec::new();
    let origins: Vec<(i64, i64)> = std::env::var("O6607")
        .ok()
        .map(|t| {
            t.split(';')
                .filter_map(|p| p.split_once(','))
                .map(|(x, z)| (x.parse().unwrap(), z.parse().unwrap()))
                .collect()
        })
        .unwrap_or_else(|| vec![(x0, z0)]);
    for (ox, oz) in origins {
        for (k, &body) in souls.iter().enumerate() {
            if (ox, oz) == (x0, z0) {
                break;
            }
            sequence += 1;
            let got = walk(&mut s, root, ground, body, sequence, (ox + 3 * k as i64) * M, oz * M);
            println!("#6607 to the start ({ox}, {oz}) soul {k}: {got:?}");
        }
        let step = if (ox, oz) == (x0, z0) { 2 } else { 3 };
        for (k, (&body, class)) in souls
            .iter()
            .zip(["standard", "medium", "large", "giant"])
            .enumerate()
        {
            sequence += 1;
            let got = walk(&mut s, root, ground, body, sequence, (ox + step * k as i64) * M, (oz + 6) * M);
            println!("#6607 from ({ox}, {oz}) the {class} body walks 6 m north: {got:?}");
            if got.0 != 1 {
                failed.push((class, got));
            }
        }
    }
    assert!(failed.is_empty(), "every class arrives: {failed:?}");
    drop(served);
    let _ = std::fs::remove_dir_all(&d);
}
