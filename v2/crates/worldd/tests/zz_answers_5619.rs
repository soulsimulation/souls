// Throwaway (#5592): a real `worldd` from a facts file; Souls born, walked to their starts, then sent together to one
// clear point. Where each body ends is read from the world's own log. Run the same on main and on the branch.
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
use replica::pose::{HandOff, Pose, Vec3};
use replica::sync::{self, Copy as SyncCopy, wire};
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
struct Served(Child, PathBuf);
impl Drop for Served { fn drop(&mut self) { let _ = self.0.kill(); let _ = self.0.wait(); } }
/// `worldd serve` on `dir`, and what its `restart:` line says.
fn start(dir: &Path) -> (Child, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd")).args(["serve", "--dir"]).arg(dir).stdout(Stdio::piped()).spawn().unwrap();
    let mut out = BufReader::new(child.stdout.take().unwrap());
    let (mut line, mut said) = (String::new(), String::from("(no restart line)"));
    while out.read_line(&mut line).unwrap() > 0 && !line.contains("listening ") {
        if line.starts_with("restart:") { said = line.trim().to_owned(); }
        line.clear();
    }
    std::thread::spawn(move || for _ in out.lines().map_while(Result::ok) {});
    (child, said)
}
impl Served {
    /// Killed, then started again: from its log alone (its checkpoints taken away), or from its newest checkpoint.
    fn again(&mut self, log_only: bool) -> String {
        let _ = self.0.kill();
        let _ = self.0.wait();
        if log_only { let _ = std::fs::rename(self.1.join("checkpoints"), self.1.join(format!("checkpoints-set-aside-{}", answers::now()))); }
        let (child, said) = start(&self.1);
        self.0 = child;
        said
    }
}
fn serve(facts: &str, at: &str, tag: &str) -> Served {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let dir = PathBuf::from(std::env::var("PROBE_ROOT").expect("PROBE_ROOT")).join(tag);
    let s = Command::new(env!("CARGO_BIN_EXE_worldd")).args(["seed", "--facts", facts, "--dir"]).arg(&dir).args(["--entries", &format!("{root}/content/kinds")]).args(["--souls", "0", "--at", at]).output().unwrap();
    assert!(s.status.success(), "{}", String::from_utf8_lossy(&s.stderr));
    let (child, _) = start(&dir);
    Served(child, dir)
}
/// Each body's pose as the running world holds it now, by a whole sync over its socket (its live copy of the tree):
/// the node, the position, and whether the node is moving. Read until two reads a seal apart agree.
fn live(dir: &Path, bodies: &[Id]) -> BTreeMap<Id, (Id, Vec3, bool)> {
    let once = || {
        let mut st = UnixStream::connect(dir.join("gateway.sock")).unwrap();
        st.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
        let mut ask = |m: BTreeMap<u64, Value>| -> BTreeMap<u64, Value> {
            let bytes = encode(&Value::Map(m)).unwrap();
            st.write_all(&(bytes.len() as u32).to_be_bytes()).unwrap();
            st.write_all(&bytes).unwrap();
            loop {
                let mut len = [0u8; 4];
                st.read_exact(&mut len).unwrap();
                let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
                st.read_exact(&mut out).unwrap();
                if let Value::Map(m) = decode(&out).unwrap().value && m.contains_key(&wire::ASK) { return m }
            }
        };
        let a = ask(BTreeMap::from([(wire::ASK, Value::Uint(1)), (wire::IDS, Value::Array(vec![]))]));
        let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
        let mut copy = SyncCopy::default();
        let mut d = copy.compare(&ids, hashes);
        loop {
            let asked = copy.ask(&mut d, wire::RECORDS_MOST);
            if asked.is_empty() { copy.finish(d).expect("finished"); break }
            let hs = asked.iter().cloned().map(Value::Bytes).collect();
            let a = ask(BTreeMap::from([(wire::ASK, Value::Uint(2)), (wire::RECORDS, Value::Array(hs))]));
            copy.take(&mut d, &asked, sync::read_records(&a).expect("records")).expect("taken");
        }
        let mut out = BTreeMap::new();
        for h in copy.reach().expect("reached") {
            let Some(Value::Map(m)) = copy.record(&h).and_then(|b| decode(b).ok()).map(|d| d.value) else { continue };
            let Some(id) = m.get(&1).and_then(|v| replica::effects::read_id(v).ok()).filter(|i| bodies.contains(i)) else { continue };
            if let Some(p) = m.get(&7).and_then(|v| Pose::from_value(v).ok()) { out.insert(id, (p.frame.node, p.position, false)); }
            if let Some(h) = m.get(&8).and_then(|v| HandOff::from_value(v).ok()) { out.insert(id, (h.pose.frame.node, h.pose.position, h.linear != Vec3::ZERO)); }
        }
        out
    };
    let mut was = once();
    for _ in 0..40 {
        std::thread::sleep(Duration::from_millis(400));
        let now = once();
        if now == was && now.len() == bodies.len() && now.values().all(|v| !v.2) { return now }
        was = now;
    }
    was
}
fn last_rows(dir: &Path) -> BTreeMap<Id, (Id, Vec3)> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    let mut out = BTreeMap::new();
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) { continue }
        let Ok(Value::Map(m)) = decode(&r).map(|d| d.value) else { continue };
        if let Some(Value::Array(rows)) = m.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) { out.insert(id, (pose.frame.node, pose.position)); }
        }
    }
    out
}
fn fl(a: [i64; 2], b: Vec3) -> f64 { (((a[0] - b.x) as f64).powi(2) + ((a[1] - b.z) as f64).powi(2)).sqrt() / 1e3 }
#[derive(Clone, Copy)]
struct Case { tag: &'static str, node: Option<u64>, y: i64, to: [i64; 2], from: [[i64; 2]; 4] }
// The height (µm) of `node`'s ground at `(x, z)`, as the engine cuts it.
fn height(facts: &str, node: Option<u64>, p: [i64; 2]) -> i64 {
    let im = import_eden::load(&std::fs::read_to_string(facts).unwrap()).unwrap();
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let header = import_eden::header(root, &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let t = sim::walk::town::Town::new(im.tree, ground, sim::links::Doors::new(header, im.rules, next)).unwrap();
    let n = node.map_or(ground, |c| Id::new(ground.scope(), c).unwrap());
    t.map.spot(n, Vec3::new(p[0], 0, p[1])).expect("the point stands").at[1] * 1000
}
/// Every body's position from both sources, against `to`.
fn report(tag: &str, when: &str, dir: &Path, body: &[Id], node: Id, to: [i64; 2]) -> Vec<(Id, Vec3, bool)> {
    let now = live(dir, body);
    let log = last_rows(dir);
    let mut out = Vec::new();
    let mut close = f64::MAX;
    for (k, b) in body.iter().enumerate() {
        let (ln, lp) = log[b];
        match now.get(b) {
            Some(&(n, p, moving)) => {
                println!("ZH {tag} {when} soul {} body {b:?}: LIVE ({:.6}, {:.6}) on its node {}, moving {moving}, {:.3} mm from the point | LAST LOG ROW ({:.6}, {:.6}), {:.3} mm from the point, {:.3} mm from live", k + 1, p.x as f64 / 1e6, p.z as f64 / 1e6, n == node, fl(to, p), lp.x as f64 / 1e6, lp.z as f64 / 1e6, fl(to, lp), if n == ln { fl([p.x, p.z], lp) } else { -1.0 });
                out.push((n, p, moving));
            }
            None => { println!("ZH {tag} {when} soul {}: NOT IN THE LIVE COPY; last log row {:.3} mm from the point", k + 1, fl(to, lp)); out.push((ln, lp, false)); }
        }
    }
    for i in 0..out.len() { for j in i + 1..out.len() { if out[i].0 == out[j].0 { close = close.min(fl([out[i].1.x, out[i].1.z], out[j].1)); } } }
    println!("ZJ {tag} {when} closest pair {} mm", if out.len() > 1 { format!("{close:.1}") } else { "-".into() });
    // #5619: each body's last walk end, its word and fields 7 and 11 (who, by soul number), and who stands at rest
    // within 560 mm of the point (two standard bodies' radii) after it.
    let mut ended: BTreeMap<Id, (u64, BTreeMap<u64, Value>)> = BTreeMap::new();
    let bytes = std::fs::read(dir.join("log")).unwrap();
    for r in sim::log::recover(&bytes).unwrap().records {
        if sim::recorder::is_input(&r) { continue }
        let Ok(p) = replica::effects::Part::read(&r) else { continue };
        let Some(Value::Uint(t)) = p.rest.get(&answers::TICK) else { continue };
        for ev in p.effects.iter().flat_map(|e| e.events.iter().flatten()).filter(|ev| ev.name.as_str() == "souls:move-ended") {
            if let Some(b) = body.iter().find(|b| ev.fields.get(&1) == Some(&b.to_value())) { ended.insert(*b, (*t, ev.fields.clone())); }
        }
    }
    let soul = |v: Option<&Value>| match v.and_then(|v| replica::effects::read_id(v).ok()) {
        Some(b) => body.iter().position(|x| *x == b).map_or(format!("another {b:?}"), |k| format!("soul {}", k + 1)),
        None => "-".into(),
    };
    let word = |v: Option<&Value>| match v { Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(), Some(Value::Text(t)) => t.as_str().to_owned(), _ => "-".into() };
    let holders: Vec<String> = (0..out.len()).filter(|k| out[*k].0 == node && fl(to, out[*k].1) < 0.560).map(|k| format!("soul {}", k + 1)).collect();
    for (k, b) in body.iter().enumerate() {
        match ended.get(b) {
            Some((t, f)) => println!("ZW {tag} {when} soul {}: last end tick {t} word {} field 7 {:?} field 11 {} | at rest within 560 mm of the point: {:?}", k + 1, word(f.get(&2)), f.get(&7), soul(f.get(&11)), holders),
            None => println!("ZW {tag} {when} soul {}: no end", k + 1),
        }
    }
    out
}
fn one(map: &str, facts: &str, at: &str, case: &Case, n: usize, restarts: bool) {
    let im = import_eden::load(&std::fs::read_to_string(facts).unwrap()).unwrap();
    let (ground, lineage) = (im.nodes["ground"], im.nodes["world"].scope());
    let tag = format!("{map} {} n{n}{}", case.tag, if restarts { " restarts" } else { "" });
    let mut s = serve(facts, at, &format!("{map}-{}-{n}-{restarts}", case.tag));
    let node = case.node.map_or(ground, |c| Id::new(ground.scope(), c).unwrap());
    let connect = |dir: &Path, k: usize, seq: u64| {
        let st = UnixStream::connect(dir.join("gateway.sock")).unwrap();
        st.set_read_timeout(Some(Duration::from_secs(180))).unwrap();
        Client(st, Id::new(Scope([0xc1; 16]), k as u64 + 1).unwrap(), seq, lineage)
    };
    let (mut souls, mut body): (Vec<Client>, Vec<Id>) = (Vec::new(), Vec::new());
    for k in 0..n {
        let mut c = connect(&s.1, k, 0);
        let seen = last_rows(&s.1);
        let joined = c.act(JOIN, None, BTreeMap::new());
        if joined.is_err() { println!("ZG {tag} soul {} join {joined:?}", k + 1); }
        let mut mine = None;
        for _ in 0..80 { mine = last_rows(&s.1).keys().copied().find(|b| !seen.contains_key(b) && !body.contains(b)); if mine.is_some() { break } std::thread::sleep(Duration::from_millis(100)); }
        body.push(mine.expect("its body has a row"));
        souls.push(c);
    }
    for k in 0..n {
        let f = case.from[k];
        let a = souls[k].walk(node, [f[0], case.y, f[1]]);
        println!("ZG {tag} soul {} to its start: {a:?}", k + 1);
    }
    let at_start = live(&s.1, &body);
    println!("ZG {tag} starts, LIVE, mm off the recorded start: {:?}", (0..n).map(|k| at_start.get(&body[k]).map(|v| (fl(case.from[k], v.1) * 10.0).round() / 10.0)).collect::<Vec<_>>());
    let to = [case.to[0], case.y, case.to[1]];
    let t0 = answers::now();
    let said: Vec<(Result<String, String>, i64)> = std::thread::scope(|sc| {
        let hs: Vec<_> = souls.iter_mut().map(|c| sc.spawn(move || { let a = c.walk(node, to); (a, answers::now()) })).collect();
        hs.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for k in 0..n { println!("ZA {tag} soul {} answer {:?}, {} ms after sending", k + 1, said[k].0, (said[k].1 - t0) / 1000); }
    let got = report(&tag, "after the walk", &s.1, &body, node, case.to);
    let nearest = (0..n).min_by_key(|k| (fl(case.to, got[*k].1) * 1e3) as i64).unwrap();
    println!("ZP {tag} nearest the point: soul {}", nearest + 1);
    if restarts {
        for (what, log_only) in [("after a restart from the log alone", true), ("after a restart from a checkpoint", false)] {
            let line = s.again(log_only);
            println!("ZR5 {tag} {what}: {line}");
            report(&tag, what, &s.1, &body, node, case.to);
            let seq: Vec<u64> = souls.iter().map(|c| c.2).collect();
            souls = (0..n).map(|k| connect(&s.1, k, seq[k] + 100)).collect();
        }
        let k = if n > 1 { (nearest + 1) % n } else { 0 };
        let a = souls[k].walk(node, to);
        println!("ZK {tag} after both restarts, soul {} sent to the point again: {a:?}", k + 1);
        report(&tag, "after that walk", &s.1, &body, node, case.to);
    } else if n >= 2 {
        let other = (nearest + 1) % n;
        let a = souls[other].walk(node, to);
        println!("ZK {tag} soul {} stands nearest; soul {} sent to the point again: {a:?}", nearest + 1, other + 1);
        report(&tag, "blocked, sent again", &s.1, &body, node, case.to);
        let f = case.from[nearest];
        let left = souls[nearest].walk(node, [f[0], case.y, f[1]]);
        let then = souls[other].walk(node, to);
        println!("ZK {tag} soul {} walks back to its start: {left:?}; then soul {} is sent to the point: {then:?}", nearest + 1, other + 1);
        report(&tag, "nearest one left, then sent", &s.1, &body, node, case.to);
    }
}
fn run(map: &str, facts: &str, at: &str, cases: &[Case]) {
    let cases: Vec<Case> = cases.iter().map(|c| Case { y: height(facts, c.node, c.to), ..*c }).collect();
    for c in &cases { println!("ZG {map} {}: the point's height {} um", c.tag, c.y); }
    let mut jobs: Vec<(Case, usize, bool)> = Vec::new();
    for c in &cases { for n in 1..=4 { jobs.push((*c, n, false)); } for n in [1, 4] { jobs.push((*c, n, true)); } }
    let jobs = std::sync::Mutex::new(jobs);
    let failed = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|sc| { for _ in 0..4 { sc.spawn(|| loop {
        let Some((c, n, r)) = jobs.lock().unwrap().pop() else { return };
        if std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| one(map, facts, at, &c, n, r))).is_err() {
            failed.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            println!("ZF {map} {} n{n} restarts {r}: FAILED TO RUN", c.tag);
        }
    }); } });
    assert_eq!(failed.load(std::sync::atomic::Ordering::Relaxed), 0, "cases that did not run");
}
#[test]
fn pond() {
    let w = testworld::generate(1, 0).unwrap();
    let pond = "{\"id\":\"pond\",\"kind\":\"pond\",\"level\":0,\"name\":\"a pond\",\"of\":\"water\",\"polygon\":[[3000,-6000],[7000,-6000],[7000,-5000],[3000,-5000]]},";
    let path = PathBuf::from(std::env::var("PROBE_ROOT").expect("PROBE_ROOT")).join("pond.facts.json");
    std::fs::write(&path, w.text.replacen("\"places\":[", &format!("\"places\":[{pond}"), 1)).unwrap();
    let m = |x: i64, z: i64| [x * 1000, z * 1000];
    run("pond", path.to_str().unwrap(), "0,8", &[
        Case { tag: "north", node: None, y: 0, to: m(5000, -4000), from: [m(7000, -7000), m(9000, -10000), m(5000, 0), m(3000, -8000)] },
        Case { tag: "south", node: None, y: 0, to: m(5000, -7000), from: [m(8000, -3000), m(5000, -2000), m(2000, -3000), m(9000, -9000)] },
    ]);
}
#[test]
fn mars() {
    let Ok(facts) = std::env::var("MARS_CAMP_FACTS") else { println!("ZG mars: no facts"); return };
    run("mars-camp", &facts, "0,0", &[
        Case { tag: "752", node: None, y: 0, to: [22172000, -13113000], from: [[24595337, -18555904], [24204628, -21265425], [24338670, -13150819], [24520222, -16466608]] },
        Case { tag: "885", node: None, y: 0, to: [-23007000, -1184000], from: [[-18226670, 2971478], [-18513383, -4954592], [-25676125, -8517361], [-25521471, -2880032]] },
        Case { tag: "1002", node: Some(13), y: 0, to: [-329000, -3999000], from: [[-1656019, 3526901], [2909524, 2946037], [-2984158, -3386008], [-4139863, -4809024]] },
    ]);
}
