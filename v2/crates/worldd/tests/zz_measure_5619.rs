// Throwaway measurement for #5619 (not for merging): mars-camp point 1002 with three Souls, as #5592's served probe ran
// it, on a real `worldd`. Prints every tick's body rows of the three bodies up to the end of Soul 3's walk, and each
// walk's `souls:move-ended` word and fields 7 and 11. Keeps its world folder (nothing is deleted).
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
struct Client(UnixStream, Id, u64, Scope);
impl Client {
    fn act(&mut self, verb: &str, target: Option<Id>, parameters: BTreeMap<u64, Value>) -> Result<String, String> {
        self.2 += 1;
        let i = Intent { actor: Actor::Soul(self.1), verb: Name::new(verb).unwrap(), target: target.map(Target::Node), parameters, sequence: self.2,
            basis: Version { lineage: self.3, zone: Id::new(self.3, 0).unwrap(), epoch: 1, sequence: 0 }.to_value(),
            expiry: answers::now() + 170_000_000, resources: Vec::new(), fallbacks: Vec::new(), replaces: None, body: None, reflex: false };
        let bytes = encode(&i.to_value()).unwrap();
        self.0.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes()).unwrap();
        self.0.write_all(&bytes).unwrap();
        let a = loop {
            let mut len = [0u8; 4];
            self.0.read_exact(&mut len).expect("an answer");
            let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
            self.0.read_exact(&mut frame).unwrap();
            let Value::Map(mut m) = decode(&frame).unwrap().value else { panic!("a frame") };
            let Some(Value::Map(a)) = m.remove(&2) else { panic!("an answer") };
            if !matches!((a.get(&3), a.get(&answers::LEFT)), (Some(Value::Uint(3)), Some(Value::Uint(_)))) { break a }
        };
        let words = match a.get(&8) { Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(), _ => String::new() };
        let name = match a.get(&4) { Some(Value::Text(t)) => t.as_str().to_owned(), _ => String::new() };
        match a.get(&3) {
            Some(Value::Uint(1)) => Ok(format!("done{}", if name.is_empty() { String::new() } else { format!(" {name}") })),
            _ => Err(format!("{name}: {}", words.replace('\n', " ").chars().take(160).collect::<String>())),
        }
    }
    fn walk(&mut self, node: Id, p: [i64; 3]) -> Result<String, String> {
        let v = |m: i64| u64::try_from(m).map_or_else(|_| Value::Nint(m.unsigned_abs() - 1), Value::Uint);
        self.act("eden:walk", Some(node), BTreeMap::from([(1, Value::Array(p.iter().map(|x| v(*x)).collect()))]))
    }
}
/// The served world: stopped (killed and waited for) when dropped; its folder is kept.
struct Served(Child, PathBuf);
impl Drop for Served { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
fn serve(facts: &str, at: &str, dir: PathBuf) -> Served {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let s = Command::new(env!("CARGO_BIN_EXE_worldd")).args(["seed", "--facts", facts, "--dir"]).arg(&dir).args(["--entries", &format!("{root}/content/kinds")]).args(["--souls", "0", "--at", at]).output().unwrap();
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd")).args(["serve", "--dir"]).arg(&dir).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let mut line = String::new();
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") { line.clear(); }
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    Served(child, dir)
}
fn parts(dir: &Path) -> Vec<Part> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    sim::log::recover(&bytes).unwrap().records.into_iter().filter(|r| !sim::recorder::is_input(r)).filter_map(|r| Part::read(&r).ok()).collect()
}
fn last_rows(dir: &Path) -> BTreeMap<Id, Vec3> {
    let mut out = BTreeMap::new();
    for p in parts(dir) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) { out.insert(id, pose.position); }
        }
    }
    out
}
fn mm(a: [i64; 2], b: Vec3) -> f64 { (((a[0] - b.x) as f64).powi(2) + ((a[1] - b.z) as f64).powi(2)).sqrt() / 1e3 }
fn height(facts: &str, node: Id, p: [i64; 2]) -> i64 {
    let im = import_eden::load(&std::fs::read_to_string(facts).unwrap()).unwrap();
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let header = import_eden::header(root, &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let t = sim::walk::town::Town::new(im.tree, ground, sim::links::Doors::new(header, im.rules, next)).unwrap();
    t.map.spot(node, Vec3::new(p[0], 0, p[1])).expect("the point stands").at[1] * 1000
}
fn text(v: Option<&Value>) -> String {
    match v { Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(), Some(Value::Text(t)) => t.as_str().to_owned(), Some(v) => format!("{v:?}"), None => "-".into() }
}
#[test]
fn measure_1002_three() {
    let facts = std::env::var("MARS_CAMP_FACTS").expect("MARS_CAMP_FACTS");
    let out = PathBuf::from(std::env::var("PROBE_ROOT").expect("PROBE_ROOT"));
    let to2 = [-329000, -3999000];
    let from = [[-1656019, 3526901], [2909524, 2946037], [-2984158, -3386008]];
    let im = import_eden::load(&std::fs::read_to_string(&facts).unwrap()).unwrap();
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let node = Id::new(ground.scope(), 13).unwrap();
    let y = height(&facts, node, to2);
    let s = serve(&facts, "0,0", out.join("world"));
    println!("ZM world folder kept: {}", s.1.display());
    let mut souls = Vec::new();
    let mut body: Vec<Id> = Vec::new();
    for k in 0..3 {
        let st = UnixStream::connect(s.1.join("gateway.sock")).unwrap();
        st.set_read_timeout(Some(Duration::from_secs(180))).unwrap();
        let mut c = Client(st, Id::new(Scope([0xc1; 16]), k as u64 + 1).unwrap(), 0, lineage);
        let seen = last_rows(&s.1);
        let joined = c.act(JOIN, None, BTreeMap::new());
        println!("ZM soul {} join {joined:?}", k + 1);
        let mut mine = None;
        for _ in 0..80 { mine = last_rows(&s.1).keys().copied().find(|b| !seen.contains_key(b) && !body.contains(b)); if mine.is_some() { break } std::thread::sleep(Duration::from_millis(100)); }
        body.push(mine.expect("its body has a row"));
        souls.push(c);
    }
    for k in 0..3 { let a = souls[k].walk(node, [from[k][0], y, from[k][1]]); println!("ZM soul {} body {:?} to its start: {a:?}", k + 1, body[k]); }
    let start = last_rows(&s.1);
    println!("ZM starts, last row, mm off the recorded start: {:?}", (0..3).map(|k| (mm(from[k], start[&body[k]]) * 10.0).round() / 10.0).collect::<Vec<_>>());
    let ends_before = parts(&s.1).len();
    let to = [to2[0], y, to2[1]];
    let t0 = answers::now();
    let said: Vec<(Result<String, String>, i64)> = std::thread::scope(|sc| {
        let hs: Vec<_> = souls.iter_mut().map(|c| sc.spawn(move || { let a = c.walk(node, to); (a, answers::now()) })).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for k in 0..3 { println!("ZA soul {} answer {:?}, {} ms after sending", k + 1, said[k].0, (said[k].1 - t0) / 1000); }
    drop(souls);
    let all = parts(&s.1);
    let who = |v: Option<&Value>| match v.and_then(|v| replica::effects::read_id(v).ok()) {
        Some(b) => match body.iter().position(|x| *x == b) { Some(k) => format!("soul {} ({b:?})", k + 1), None => format!("another body {b:?}") },
        None => format!("{v:?}"),
    };
    // Each walk's end after the joint send: its tick, word, fields 7 and 11.
    let mut end3 = None;
    for p in &all[ends_before..] {
        let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) else { continue };
        for ev in p.effects.iter().flat_map(|e| e.events.iter().flatten()).filter(|ev| ev.name.as_str() == "souls:move-ended") {
            let Some(k) = body.iter().position(|b| ev.fields.get(&1) == Some(&b.to_value())) else { continue };
            println!("ZE tick {t} soul {} move-ended: word {:?}, field 7 {:?}, field 11 {}; all fields {:?}", k + 1, text(ev.fields.get(&2)), ev.fields.get(&7), who(ev.fields.get(&11)), ev.fields);
            if k == 2 { end3 = Some(*t); }
        }
    }
    let end3 = end3.expect("Soul 3's walk ended in the log");
    // Every tick's body rows of the three, from the joint send to Soul 3's end.
    let mut last: BTreeMap<Id, Vec3> = BTreeMap::new();
    for p in &all[ends_before..] {
        let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) else { continue };
        if *t > end3 { break }
        let mut row = Vec::new();
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                let Some(k) = body.iter().position(|b| *b == id) else { continue };
                let step = last.get(&id).map_or(-1.0, |q| mm([q.x, q.z], pose.position));
                row.push(format!("s{} ({:.3}, {:.3}) {:.1} mm from the point, step {:.1} mm, node ok {}", k + 1, pose.position.x as f64 / 1e6, pose.position.z as f64 / 1e6, mm(to2, pose.position), step, pose.frame.node == node));
                last.insert(id, pose.position);
            }
        }
        if !row.is_empty() || *t == end3 { println!("ZR tick {t}{}: {}", if *t == end3 { " (Soul 3's end)" } else { "" }, if row.is_empty() { "no body rows".into() } else { row.join(" | ") }); }
    }
    for (k, b) in body.iter().enumerate() {
        println!("ZL at Soul 3's end tick {end3}: soul {} last row {}", k + 1, last.get(b).map_or("none".into(), |p| format!("({:.3}, {:.3}), {:.1} mm from the point", p.x as f64 / 1e6, p.z as f64 / 1e6, mm(to2, *p))));
    }
}
