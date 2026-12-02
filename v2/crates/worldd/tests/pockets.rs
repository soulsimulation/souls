//! #5628: walkers end in Eden's tennis courts, fenced on all four sides with no gate, and no walk gets them out. The
//! two courts (`sports-tennis-1`, x 93.5 to 105.5 m and z 94.5 to 112.5 m; `sports-tennis-2`, z 113.5 to 131.5 m) are
//! 1 m apart, a corridor 0.92 m wide between their fences (0.08 m thick, 3 m high). A Soul standing still in that
//! corridor, in another walker's way, is stepped aside by the world (`sim::unstick::aside`): across the walker's line
//! to [`CLEAR`] (0.66 m) from it, onto legal ground and clear of other bodies, carried there with collision off. Both
//! sides of the corridor are inside a court.
//!
//! Here, on a served Eden world (`worldd seed` from Eden's facts, `worldd serve`, Souls on the world's socket), Soul A
//! walks into the corridor and stands; Soul B walks along the corridor through it. Then A walks back to the entry: the
//! test asks that it gets out (at rest within 3 m of the entry, 115 m away).
//!
//! Needs the generated Eden 2026 facts file (`EDEN_FACTS`; `tests/eden.rs`) and a built `worldd`:
//! `cargo test -p worldd --test pockets -- --ignored --nocapture` from `v2/`.
//!
//! [`CLEAR`]: sim::unstick::CLEAR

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

/// A served world. On drop it ends the world it started; its folder is kept, the evidence (`POCKETS_DIR`, else the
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
    let base = std::env::var_os("POCKETS_DIR").map_or_else(std::env::temp_dir, PathBuf::from);
    let dir = base.join(format!("pockets-{tag}-{}", std::process::id()));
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

/// The `n`th body to appear in the world's body rows (from 0: the world is seeded with none, so the `n`th Soul
/// joined), where it last stood by every body row in the world's log, and the world's step-aside entries on it (from,
/// to). Not `body_at`: that reads `logged`, which leaves out records with no effects (#5620).
fn read_log(dir: &Path, n: usize) -> (Option<Vec3>, Vec<(Value, Value)>) {
    let mut order: Vec<Id> = Vec::new();
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut asides: Vec<(Value, Value, Value)> = Vec::new();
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
                if !order.contains(&b) {
                    order.push(b);
                }
                at.insert(b, pose.position);
            }
        }
        for e in &p.effects {
            for v in e.events.iter().flatten() {
                // Field 3 is the body moved, 4 where from and 5 where to (`worldd::unstick::stepped_aside`).
                if v.name.as_str() == "souls:step-aside" {
                    asides.push((
                        v.fields[&3].clone(),
                        v.fields[&4].clone(),
                        v.fields[&5].clone(),
                    ));
                }
            }
        }
    }
    let Some(&body) = order.get(n) else {
        return (None, Vec::new());
    };
    let mine = asides
        .into_iter()
        .filter(|a| a.0 == body.to_value())
        .map(|a| (a.1, a.2))
        .collect();
    (at.get(&body).copied(), mine)
}

/// Where `body` is at rest: two reads of the log in a row that agree.
fn at_rest(dir: &Path, body: usize) -> Vec3 {
    for _ in 0..20 {
        let a = read_log(dir, body).0.expect("a body row");
        std::thread::sleep(Duration::from_secs(1));
        let b = read_log(dir, body).0.expect("a body row");
        if a == b {
            return a;
        }
    }
    panic!("never at rest");
}

fn m(v: Vec3) -> (f64, f64) {
    (v.x as f64 / 1e6, v.z as f64 / 1e6)
}

fn in_a_court((x, z): (f64, f64)) -> bool {
    (93.5..=105.5).contains(&x) && ((94.5..=112.5).contains(&z) || (113.5..=131.5).contains(&z))
}

#[test]
#[ignore = "needs the generated Eden 2026 facts file (EDEN_FACTS; tests/eden.rs)"]
fn a_soul_stepped_aside_between_the_tennis_courts_can_walk_out() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let facts = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{root}/.local/import-eden/eden-2026.facts.json"));
    let im = import_eden::load(&std::fs::read_to_string(&facts).expect("the facts file"))
        .expect("the world loads");
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let served = serve(&facts, "74,-1", "courts");
    let dir = served.1.clone();
    let (gap, west, east, entry) = ((99.5, 113.0), (91.5, 113.0), (107.5, 113.0), (74.0, -1.0));

    // Soul A walks into the corridor between the courts and stands there. The reader's known case: where it ended.
    let mut a = join(&dir, 1, lineage);
    let a_id = 0;
    println!("A to the corridor {gap:?}: {:?}", a.walk(ground, gap));
    let stood = at_rest(&dir, a_id);
    println!("A at rest at {:?}", m(stood));
    assert!(
        (m(stood).0 - gap.0).abs() < 1.0 && (m(stood).1 - gap.1).abs() < 0.5,
        "A stands in the corridor: {:?}",
        m(stood)
    );

    // Soul B walks to the corridor's west end, then along it to the east end, through A.
    let mut b = join(&dir, 2, lineage);
    println!("B to the west end {west:?}: {:?}", b.walk(ground, west));
    println!(
        "B along the corridor to {east:?}: {:?}",
        b.walk(ground, east)
    );
    let moved = at_rest(&dir, a_id);
    let asides = read_log(&dir, a_id).1;
    println!(
        "A at rest at {:?} ({} in a court); stepped aside by the world: {asides:?}",
        m(moved),
        if in_a_court(m(moved)) { "" } else { "not" }
    );

    // A walks back to the entry, 115 m off. Out: at rest within 3 m of it. (A walk there may stop a little short of the
    // point itself, as B's did at the corridor's end: the nearest ground it can stand on. Trapped, it never left.)
    let back = a.walk(ground, entry);
    let end = at_rest(&dir, a_id);
    let gone =
        (((end.x - moved.x) as f64).powi(2) + ((end.z - moved.z) as f64).powi(2)).sqrt() / 1e3;
    let short = ((m(end).0 - entry.0).powi(2) + (m(end).1 - entry.1).powi(2)).sqrt();
    println!(
        "A back to the entry: {back:?}; at rest at {:?}, {gone:.0} mm from where it stood, {short:.2} m from the entry",
        m(end)
    );
    assert!(
        short <= 3.0,
        "A gets out of where the world put it ({:?}, stepped aside {asides:?}): {back:?}, at rest at {:?}",
        m(moved),
        m(end)
    );
}
