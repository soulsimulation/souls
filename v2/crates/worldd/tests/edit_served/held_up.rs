//! #5625 (diagnosis only; nothing in the engine is changed): a crew held up about 0.5 m off its place in `a4`'s
//! take-down, "nothing in its way". A pass here isn't proof of a fix.
//!
//! **Positions count only at rest, by a checked reader:** [`last_row`], [`live`], [`at_rest`], [`rows_of`],
//! [`all_parts`], the Prober, `approach`, `beam_place`, `bodies_now`, `copied`, `start`, `restarted_events`,
//! `client_walks` and `carry_to` are copied from #5583's test files at 6062ebd8c (its PR #5610) and changed only where
//! said beside each. No position or result here is read by `body_at` or through `logged()`, which leave log rows out
//! (#5620): the shared `created_by` uses `logged()`, but only to find the id of a node just made. `a4`'s own steps do
//! use such readers to choose their setup walks.
use super::*;
use replica::tree::Tree;
use replica::world_model::{plain, show};
use sim::ground::scene::{Scene, Solid, solids_under, within, xform_to};
use sim::walk::town::Town;
use std::fmt::Write as _;

/// The running test's own name: tests run side by side and their lines are mixed together.
fn test_name() -> String {
    let t = std::thread::current();
    let n = t.name().and_then(|n| n.rsplit("::").next()).unwrap_or("?");
    n.to_owned()
}

/// A line that names its test.
macro_rules! say {
    ($($t:tt)*) => {{
        println!("[{}] {}", test_name(), format!($($t)*));
    }};
}

/// Each of `bodies`' last row in the log, by one read of it.
fn last_rows(w: &Seeded, bodies: &[Id]) -> Vec<Vec3> {
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    for p in all_parts(w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                at.insert(b, pose.position);
            }
        }
    }
    bodies.iter().map(|b| at[b]).collect()
}

/// The kind of the thing the client calls `id`, with its name in the world's log.
fn named(w: &Seeded, id: &str) -> String {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let mut stack = vec![t.handle(w.root).unwrap()];
    while let Some(h) = stack.pop() {
        let n = t.node(h).unwrap();
        if full(n.id()) == id {
            return format!("{} ({})", show(n.id()), plain(n.kind().as_str()));
        }
        stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
    }
    "nothing in the tree".to_owned()
}

/// A value of an event as short text: an id as the world shows it, bytes as text.
fn said(v: &Value) -> String {
    if let Ok(id) = replica::effects::read_id(v) {
        return show(id);
    }
    match v {
        Value::Uint(n) => n.to_string(),
        Value::Nint(n) => format!("-{}", n + 1),
        Value::Text(t) => t.as_str().to_owned(),
        Value::Bytes(b) => match std::str::from_utf8(b) {
            Ok(s) if s.chars().all(|c| !c.is_control()) => format!("'{s}'"),
            _ => format!("{} bytes", b.len()),
        },
        Value::Array(a) => format!("[{}]", a.iter().map(said).collect::<Vec<_>>().join(", ")),
        Value::Map(m) => {
            let all = m.iter().map(|(k, v)| format!("{k}: {}", said(v)));
            format!("{{{}}}", all.collect::<Vec<_>>().join(", "))
        }
        other => format!("{other:?}"),
    }
}

/// A crew of two holding a part in a served world: its front (0) and its back (1), each with its own hand.
struct Crew {
    w: Seeded,
    socket: PathBuf,
    /// Kept so that its world runs on; none where something else keeps it.
    _s: Option<Served>,
    hands: Vec<Hand>,
    bodies: [Id; 2],
    g: Id,
    crew: Id,
    part: Id,
}

const WHO: [&str; 2] = ["front", "back"];

impl Crew {
    /// Both carriers at rest ([`at_rest`]), printed.
    fn stop(&self, what: &str) -> [Vec3; 2] {
        let r = at_rest(&self.w, &self.socket, &self.bodies);
        say!(
            "{what}: at rest: front {} {:?}, back {} {:?}, {} mm apart; the part is in {:?}",
            show(self.bodies[0]),
            r[0],
            show(self.bodies[1]),
            r[1],
            apart_mm(r[0], r[1]),
            where_is(&self.w, self.part).0.map(show)
        );
        [r[0], r[1]]
    }

    /// Every event from part `mark` on that names either carrier or the crew (but each tick's order input), and which
    /// carrier's walk started: who led, by the log.
    fn events(&self, mark: usize, what: &str) -> Vec<usize> {
        let ours = [self.bodies[0], self.bodies[1], self.crew];
        let mut led = Vec::new();
        for (k, p) in all_parts(&self.w).iter().enumerate().skip(mark) {
            let tick = p.rest.get(&answers::TICK).map(said);
            for e in &p.effects {
                for ev in e.events.iter().flatten() {
                    let name = ev.name.as_str();
                    let about = ours.contains(&e.envelope.node)
                        || ours
                            .iter()
                            .any(|b| ev.fields.values().any(|v| *v == b.to_value()));
                    if !about || name == "souls:order-input" {
                        continue;
                    }
                    if name == answers::MOVE_STARTED
                        && let Some(n) =
                            (0..2).find(|n| ev.fields.get(&1) == Some(&self.bodies[*n].to_value()))
                    {
                        led.push(n);
                    }
                    let fields: Vec<String> = (ev.fields.iter())
                        .map(|(k, v)| format!("{k}: {}", said(v)))
                        .collect();
                    say!(
                        "  EVENT {what}: part {k}, tick {tick:?}, by {:?}: {name} on {} {{{}}}",
                        match e.envelope.actor {
                            Actor::Soul(s) => show(s),
                            Actor::Creator(s) => format!("a creator {}", show(s)),
                            Actor::World => "the world".to_owned(),
                        },
                        show(e.envelope.node),
                        fields.join(", ")
                    );
                }
            }
        }
        say!(
            "  LED {what}: by the log, the walks that started are of {:?}",
            led.iter().map(|n| WHO[*n]).collect::<Vec<_>>()
        );
        led
    }

    /// Both carriers' rows from part `mark` on (mm), and how many are at their last x.
    fn ways(&self, mark: usize, what: &str) {
        for (k, b) in self.bodies.iter().enumerate() {
            let rows = way(&self.w, *b, mark);
            let last = rows.last().map(|p| p.x);
            say!(
                "  WAY of the {}, {what}: {} rows, {} mm long, {} rows at its last x {last:?} µm; all of it (mm): {:?}",
                WHO[k],
                rows.len(),
                rows.windows(2).map(|p| apart_mm(p[0], p[1])).sum::<i64>(),
                rows.iter().filter(|p| Some(p.x) == last).count(),
                rows.iter()
                    .map(|p| [p.x / 1000, p.z / 1000])
                    .collect::<Vec<_>>()
            );
        }
    }

    /// What a hold-up refusal says, beside each carrier's place worked out as the engine does (`engine::off_place`:
    /// from the leader along the line the two stand on, the span at the take), where every Soul is by the live sync,
    /// and the boxes in the world's tree near the one off its place and near its place.
    fn held(&self, got: &Got, lead: usize, span: i64) -> [Vec3; 2] {
        say!("HELD UP, led by the {}: {}", WHO[lead], got.detail);
        let at = self.stop("held up");
        let (l, o) = (at[lead], at[1 - lead]);
        let d = [(o.x - l.x) as f64, (o.z - l.z) as f64];
        let n = d[0].hypot(d[1]).max(1.0);
        let place = v3(
            l.x + (d[0] / n * span as f64) as i64,
            0,
            l.z + (d[1] / n * span as f64) as i64,
        );
        say!(
            "  the {}'s place, worked out: {place:?} (span {span} µm); it is {} mm off; off as the engine counts it: {} mm",
            WHO[1 - lead],
            apart_mm(o, place),
            (apart_mm(o, l) - span / 1000).abs()
        );
        say!(
            "  every Soul, by the live sync: {:?}",
            bodies_now(&self.w, &self.socket, o)
        );
        let (copy, rules) = served_copy(&self.w);
        let mut whole = committed_town(&copy, rules, self.g);
        for (what, p) in [("where it is", o), ("its place", place)] {
            say!(
                "  {what} {p:?}: boxes within 0.5 m in the world's tree: {:?}; built whole, the ground holds a body there: {}",
                solids_near(copy.tree(), self.g, p),
                holds(&mut whole, self.g, p)
            );
        }
        let t = copy.tree();
        let gh = t.handle(self.g).unwrap();
        let near: Vec<String> = (t.children(gh).unwrap().iter())
            .filter_map(|h| {
                let m = t.node(*h)?;
                let x = xform_to(t, *h, gh).ok()?;
                (apart_mm(x.pos, o) < 4_000).then(|| {
                    format!(
                        "{} {} at {:?} holding {:?}",
                        show(m.id()),
                        plain(m.kind().as_str()),
                        x.pos,
                        (t.children(*h).unwrap_or(&[]).iter())
                            .filter_map(|c| Some(show(t.node(*c)?.id())))
                            .collect::<Vec<_>>()
                    )
                })
            })
            .collect();
        say!("  what is on the ground within 4 m of it: {near:?}");
        at
    }

    /// `carry to <crew> <where_>` sent by carrier `k` as the client sends it (its aside step, if it has one, then the
    /// rest): the last answer. Copied from 6062ebd8c, with who led printed.
    fn carry_to(&mut self, k: usize, where_: &str) -> Got {
        let req = format!(
            r#"{{"kind":"carry","do":"to","crew":"{}","where":"{where_}"}}"#,
            full(self.crew)
        );
        let (front, back) = (self.bodies[0], self.bodies[1]);
        let mut clear = true;
        loop {
            let (walks, then) = client_walks(
                &self.w,
                self.crew,
                (front, back),
                self.bodies[k],
                self.part,
                &req,
                clear,
            );
            assert!(!walks.is_empty(), "the client sends a walk for `{req}`");
            say!(
                "  the client's walk{}: {walks:?}",
                if then { ", its aside step first" } else { "" }
            );
            let mut last = None;
            for p in walks {
                let what = format!("carry to {where_} by the {}", WHO[k]);
                let got = self.walk(k, p, &what);
                let done = got.kind == 1;
                last = Some(got);
                if !done {
                    break;
                }
            }
            let got = last.unwrap();
            if got.kind != 1 || !then || !clear {
                return got;
            }
            clear = false;
        }
    }

    /// Carrier `k`'s crew walk with parameters `p`: its answer, with who led by the log and both ways.
    fn walk(&mut self, k: usize, p: BTreeMap<u64, Value>, what: &str) -> Got {
        let mark = all_parts(&self.w).len();
        let g = self.g;
        let got = self.hands[k].act("eden:walk", g, p);
        say!("  {what}: {} {} {}", got.kind, got.reason, got.detail);
        self.stop(what);
        self.events(mark, what);
        self.ways(mark, what);
        got
    }

    /// Follows a hold-up's next as it says for up to three rounds: to the point it names `point`th, then on to `goal`,
    /// by carrier `k`, with the client's `carry to`, or when `plain` by plain crew walks (the point to the point, and
    /// on to `on`, this carrier's own end of the goal). Returns the round the crew got out in, if it did.
    fn follow(
        &mut self,
        mut got: Got,
        goal: (Vec3, Vec3),
        how: (usize, usize, bool),
    ) -> Option<usize> {
        self.follow_on(&mut got, goal, how)
    }

    /// [`Crew::follow`], the last answer left in `got`.
    fn follow_on(
        &mut self,
        got: &mut Got,
        (goal, on): (Vec3, Vec3),
        (k, point, plain): (usize, usize, bool),
    ) -> Option<usize> {
        let metres = |p: Vec3| format!("{:.3},{:.3}", p.x as f64 / 1e6, p.z as f64 / 1e6);
        let mut stops = vec![self.stop("before following the next")];
        let mut round = 0;
        while got.kind != 1 && round < 3 {
            let Some((_, next)) = got.detail.split_once("next: carry to ") else {
                say!("  NO NEXT to follow in: {} {}", got.reason, got.detail);
                break;
            };
            round += 1;
            let points: Vec<String> = (next.split(", then on").next().unwrap())
                .split(" or ")
                .filter_map(|p| p.split_whitespace().last().map(str::to_owned))
                .collect();
            assert!(
                point < points.len(),
                "NO RESULT: the next names only {points:?}"
            );
            let to = points[point].clone();
            say!(
                "ROUND {round}: the points named {points:?}; followed: {to}, by the {}, {}",
                WHO[k],
                if plain { "a plain walk" } else { "the client" }
            );
            let step = if plain {
                let n: Vec<i64> = (to.split(','))
                    .map(|v| (v.parse::<f64>().unwrap() * 1e6).round() as i64)
                    .collect();
                let what = format!("a plain walk to {to}");
                self.walk(k, to_point_at(v3(n[0], 0, n[1])), &what)
            } else {
                self.carry_to(k, &to)
            };
            stops.push(self.stop(&format!("round {round}, after the step")));
            if step.kind != 1 {
                *got = step;
                continue;
            }
            *got = if plain {
                self.walk(k, to_point_at(on), "a plain walk on")
            } else {
                self.carry_to(k, &metres(goal))
            };
            stops.push(self.stop(&format!("round {round}, after going on")));
        }
        for (n, a) in stops.iter().enumerate() {
            let same: Vec<usize> = (0..n)
                .filter(|j| (0..2).all(|c| apart_mm(a[c], stops[*j][c]) <= 20))
                .collect();
            say!("  stop {n}: both within 20 mm of where they were at stops {same:?}");
        }
        let holds = where_is(&self.w, self.part).0 == Some(self.crew);
        let out = got.kind == 1 && holds;
        say!(
            "VERDICT: {} after {round} rounds (by the {}, point {point}, {}); the crew holds its part: {holds}; the last answer: {} {} {}",
            if out { "OUT" } else { "NOT OUT" },
            WHO[k],
            if plain { "plain walks" } else { "the client" },
            got.kind,
            got.reason,
            got.detail
        );
        out.then_some(round)
    }
}

/// A walk's parameters, to `at` on the ground.
fn to_point_at(at: Vec3) -> BTreeMap<u64, Value> {
    BTreeMap::from([(1, Value::Array(vec![int(at.x), int(0), int(at.z)]))])
}

// Copied helpers.

/// Every part in the served world's log, those with no effects too. Not [`logged`]: that leaves them out, and a tick
/// whose only news is where a body is has none, so a walk read from it misses rows, its last ones included (#5612's
/// finding: `last_row` and `live` below are copied from its `step_out.rs` at 73498e721, `live` given the socket).
fn all_parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// Every row of `body` in the log, in order: its tick, whether its part has effects, and where it was.
fn rows_of(w: &Seeded, body: Id) -> Vec<(Option<Value>, bool, Vec3)> {
    let mut out = Vec::new();
    for p in all_parts(w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if b == body {
                    let tick = p.rest.get(&answers::TICK).cloned();
                    out.push((tick, !p.effects.is_empty(), pose.position));
                }
            }
        }
    }
    out
}

/// Where `body` last was by every body row in the log.
fn last_row(w: &Seeded, body: Id) -> Vec3 {
    rows_of(w, body).last().expect("a body row").2
}

/// Each of `bodies` as the running world holds it now, by a whole sync over its socket (its live copy of the tree, as
/// #5592 read it), never from the log: where it is, and whether it moves. A body it does not give is left out.
fn live(socket: &Path, bodies: &[Id]) -> BTreeMap<Id, (Vec3, bool)> {
    use replica::sync::{self, Copy, wire};
    let mut s = connect_socket(socket);
    s.set_read_timeout(Some(Duration::from_secs(60))).unwrap();
    let mut ask = |m: BTreeMap<u64, Value>| -> BTreeMap<u64, Value> {
        let bytes = encode(&Value::Map(m)).unwrap();
        s.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        s.write_all(&bytes).unwrap();
        loop {
            let mut len = [0u8; 4];
            s.read_exact(&mut len).unwrap();
            let mut out = vec![0u8; u32::from_be_bytes(len) as usize];
            s.read_exact(&mut out).unwrap();
            if let Value::Map(m) = decode(&out).unwrap().value
                && m.contains_key(&wire::ASK)
            {
                return m;
            }
        }
    };
    let a = ask(BTreeMap::from([
        (wire::ASK, Value::Uint(1)),
        (wire::IDS, Value::Array(vec![])),
    ]));
    let (ids, hashes) = sync::read_hashes(&a).expect("hashes");
    let mut copy = Copy::default();
    let mut d = copy.compare(&ids, hashes);
    loop {
        let asked = copy.ask(&mut d, wire::RECORDS_MOST);
        if asked.is_empty() {
            copy.finish(d).expect("the sync finishes");
            break;
        }
        let hs = asked.iter().cloned().map(Value::Bytes).collect();
        let a = ask(BTreeMap::from([
            (wire::ASK, Value::Uint(2)),
            (wire::RECORDS, Value::Array(hs)),
        ]));
        copy.take(&mut d, &asked, sync::read_records(&a).expect("records"))
            .expect("taken");
    }
    let mut out = BTreeMap::new();
    for h in copy.reach().expect("reached") {
        let Some(Value::Map(m)) = copy
            .record(&h)
            .and_then(|b| decode(b).ok())
            .map(|d| d.value)
        else {
            continue;
        };
        let Some(id) = m
            .get(&1)
            .and_then(|v| replica::effects::read_id(v).ok())
            .filter(|i| bodies.contains(i))
        else {
            continue;
        };
        // A node's own place, and, once it has moved, its last motion sample, which is where it is now.
        if let Some(p) = m
            .get(&7)
            .and_then(|v| replica::pose::Pose::from_value(v).ok())
        {
            out.insert(id, (p.position, false));
        }
        if let Some(h) = m
            .get(&8)
            .and_then(|v| replica::pose::HandOff::from_value(v).ok())
        {
            out.insert(id, (h.pose.position, h.linear != Vec3::ZERO));
        }
    }
    out
}

/// Where each of `bodies` is at rest: the running world's live sync and each one's last row in the log say the same to
/// the µm, twice 0.6 s apart, and none moves. When they don't within 30 s, the test says nothing and stops.
fn at_rest(w: &Seeded, socket: &Path, bodies: &[Id]) -> Vec<Vec3> {
    let t0 = Instant::now();
    let mut last: Option<Vec<Vec3>> = None;
    loop {
        let seen = live(socket, bodies);
        let now: Option<Vec<Vec3>> = (bodies.iter())
            .map(|b| seen.get(b).filter(|(_, moves)| !moves).map(|(p, _)| *p))
            .collect();
        // One read of the log for every body: a long log takes seconds to read in a test build.
        let rows: Vec<Vec3> = last_rows(w, bodies);
        let good = now.as_ref() == Some(&rows);
        if good && last == now {
            return rows;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(90),
            "NO RESULT: not at rest, or the readers differ, after 90 s: live {seen:?}, last rows {rows:?}"
        );
        last = if good { now } else { None };
        std::thread::sleep(Duration::from_millis(600));
    }
}

/// Where `body` was on the open ground in each logged part from `from` on ([`all_parts`]), in order.
fn way(w: &Seeded, body: Id, from: usize) -> Vec<Vec3> {
    let all = all_parts(w);
    (all[from.min(all.len())..].iter())
        .filter_map(|p| match p.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(worldd::bodies::read_row)
        .filter(|(b, pose, _)| *b == body && pose.frame.node == w.ground)
        .map(|(_, pose, _)| pose.position)
        .collect()
}

/// `worldd serve` on `w`, a checkpoint every 2048 bytes when `checkpoints`, and how it says it started.
fn start(w: &Seeded, socket: &Path, checkpoints: bool) -> (Served, String) {
    let mut c = Command::new(env!("CARGO_BIN_EXE_worldd"));
    c.args(["serve", "--dir"])
        .arg(&w.dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"]);
    if checkpoints {
        c.args(["--checkpoint-every", "2048"]);
    }
    let mut child = c
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worldd serve starts");
    let (tx, lines) = channel();
    let out = child.stdout.take().expect("stdout");
    let err = child.stderr.take().expect("stderr");
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    let s = Served { child, lines };
    let end = Instant::now() + Duration::from_secs(120);
    let mut how = String::new();
    loop {
        let left = end.saturating_duration_since(Instant::now());
        let l = s.lines.recv_timeout(left).expect("listening");
        if l.starts_with("restart: ") {
            how = l;
        } else if l.starts_with("listening ") {
            return (s, how);
        }
    }
}

/// How far from its target the world itself says body `body`'s last walk ended, mm (`souls:move-ended`'s field 7).
fn walk_ended_off(w: &Seeded, body: Id) -> Option<u64> {
    let ended = all_parts(w)
        .iter()
        .flat_map(|p| p.effects.clone())
        .collect::<Vec<_>>();
    (ended.iter().rev())
        .flat_map(|e| e.events.iter().flatten().rev())
        .find(|ev| {
            ev.name.as_str() == answers::MOVE_ENDED && ev.fields.get(&1) == Some(&body.to_value())
        })
        .and_then(|ev| match ev.fields.get(&7) {
            Some(Value::Uint(mm)) => Some(*mm),
            _ => None,
        })
}

fn holds(town: &mut Town, ground: Id, p: Vec3) -> bool {
    (town.view().surfaces().get(&ground)).is_some_and(|s| s.holds([p.x, p.z]))
}

/// Where every Soul's body is in the running world now, by its live sync (none for a Soul with no body yet): whether it
/// moves, and how far it is from `p` (mm). The world seeds no other bodies.
#[allow(dead_code)]
fn bodies_now(w: &Seeded, socket: &Path, p: Vec3) -> Vec<String> {
    let ids: Vec<(usize, Option<Id>)> = {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        (w.souls.iter().enumerate())
            .map(|(k, s)| {
                let body = (t.links_at(*s).iter())
                    .filter(|e| t.ty(e).as_str() == "souls:body-of")
                    .find_map(|e| Some(t.link(e.link)?.1[0]));
                (k + 1, body)
            })
            .collect()
    };
    let known: Vec<Id> = ids.iter().filter_map(|(_, b)| *b).collect();
    let seen = live(socket, &known);
    (ids.iter())
        .map(|(n, b)| match b.and_then(|b| seen.get(&b)) {
            Some((at, moves)) => format!(
                "Soul {n} ({}, {}) mm, moving {moves}, {} mm off",
                at.x / 1000,
                at.z / 1000,
                apart_mm(*at, p)
            ),
            None => format!("Soul {n}: no body by the live sync"),
        })
        .collect()
}

/// A Soul outside the crew, which reads the running world's ground by walking (here any Soul, not only Soul 3).
struct Prober {
    soul: Id,
    sequence: u64,
}

impl Prober {
    /// Whether the world's ground holds a body at `p`, by Soul 3's walk there; none when its end says neither.
    fn read(&mut self, w: &Seeded, socket: &Path, p: Vec3) -> Option<bool> {
        let soul = self.soul;
        println!(
            "      BODIES by the live sync, before this walk: {:?}",
            bodies_now(w, socket, p)
        );
        let mut hand = Hand::new(socket, w, soul);
        hand.sequence = self.sequence;
        hand.walk_to(w.ground, p);
        let got = socket_end(&mut hand.s);
        self.sequence = hand.sequence;
        let body = body_of(w, soul);
        let (at, said) = (at_rest(w, socket, &[body])[0], walk_ended_off(w, body));
        let off = apart_mm(at, p);
        println!(
            "      Soul 3's walk there: {} {} {}; its feet at rest are {off} mm off ({} , {} mm); the world says {said:?} mm",
            got.kind,
            got.reason,
            got.detail,
            at.x / 1000,
            at.z / 1000
        );
        // The reader's check on a known case: the engine measured field 7 from its own place for this body.
        if got.kind == 1 {
            let mm = said.expect("NO RESULT: a done walk's end says how far off it was");
            assert!(
                (off - mm as i64).abs() <= 1,
                "NO RESULT: the checked reader has it {off} mm off, the engine {mm} mm"
            );
        }
        println!(
            "      BODIES by the live sync, after it: {:?}",
            bodies_now(w, socket, p)
        );
        match (got.kind, got.reason.as_str(), off) {
            (2, "walk.no-ground-there" | "walk.stopped-short", _) => Some(false),
            (1, _, 300..) => Some(false),
            (1, _, 0..=200) => Some(true),
            _ => None,
        }
    }
}

/// A copy of `w`'s folder, taken as it runs, at `<d>/<name>`: its checkpoints first (only when asked for), its log last,
/// so the log is never older than them. A file its world took away meanwhile is passed over.
fn copied(w: &Seeded, d: &Path, name: &str, checkpoints: bool) -> Seeded {
    fn all(from: &Path, to: &Path) {
        if from.is_dir() {
            std::fs::create_dir_all(to).unwrap();
            for e in std::fs::read_dir(from).into_iter().flatten().flatten() {
                all(&e.path(), &to.join(e.file_name()));
            }
        } else if let Err(e) = std::fs::copy(from, to) {
            println!("    not copied: {:?}: {e}", from.file_name());
        }
    }
    let to = d.join(name);
    std::fs::create_dir_all(&to).unwrap();
    if checkpoints {
        all(&w.dir.join("checkpoints"), &to.join("checkpoints"));
    }
    for e in std::fs::read_dir(&w.dir).unwrap().flatten() {
        let n = e.file_name();
        if n != "checkpoints" && n != "log" {
            all(&e.path(), &to.join(n));
        }
    }
    all(&w.dir.join("log"), &to.join("log"));
    Seeded {
        dir: to,
        souls: w.souls.clone(),
        root: w.root,
        zone: w.zone,
        ground: w.ground,
        wall: w.wall.clone(),
    }
}

/// Soul 3's route from `start` to `goal`, 2 m apart on a straight line, by every logged row: all of it is printed, and where it
/// ended. Its approach, every row more than 0.7 m short of the goal (before any cut round the goal could turn it), must
/// be within 50 mm of the straight line, or going round something makes this walk unlike the others it is compared
/// with. A walk refused before it moved has no route, so it is told apart from one that moved.
fn approach(
    name: &str,
    side: &str,
    (start, goal): (Vec3, Vec3),
    route: &[Vec3],
    ends: Vec3,
) -> bool {
    let (dx, dz) = ((goal.x - start.x) as f64, (goal.z - start.z) as f64);
    let len = dx.hypot(dz).max(1.0);
    let (ux, uz) = (dx / len, dz / len);
    let left = |p: &Vec3| (goal.x - p.x) as f64 * ux + (goal.z - p.z) as f64 * uz;
    let aside =
        |p: &Vec3| (((p.x - start.x) as f64 * uz - (p.z - start.z) as f64 * ux).abs() / 1e3) as i64;
    let before: Vec<&Vec3> = (route.iter()).filter(|p| left(p) > 700_000.0).collect();
    let off = before.iter().map(|p| aside(p)).max();
    let far: i64 = route.windows(2).map(|p| apart_mm(p[0], p[1])).sum();
    println!(
        "    ROUTE to {name} from the {side}: start asked ({}, {}) mm; ended at {ends:?}, {} mm from the goal; {} rows, {far} mm long; its approach ({} rows) at most {off:?} mm off the straight line; all of it (mm): {:?}",
        start.x / 1000,
        start.z / 1000,
        apart_mm(ends, goal),
        route.len(),
        before.len(),
        route
            .iter()
            .map(|p| [p.x / 1000, p.z / 1000])
            .collect::<Vec<_>>()
    );
    if route.len() < 2 {
        println!(
            "    ROUTE to {name} from the {side}: it didn't move: refused before it set off, so it has no route to compare"
        );
        return true;
    }
    let fair = !before.is_empty() && off.is_some_and(|mm| mm <= 50);
    if !fair {
        println!(
            "    ROUTE: NO RESULT for this walk: Soul 3's approach to {name} from the {side} isn't a straight one like the others': {off:?} mm off"
        );
    }
    fair
}

/// Every `souls:restarted` in the log on `body`: when, its reason (field 2), the node, and where it was and is (4, 5).
fn restarted_events(w: &Seeded, body: Id) -> Vec<String> {
    (all_parts(w).into_iter())
        .flat_map(|p| p.effects)
        .flat_map(|e| {
            let at = e.envelope.at;
            (e.events.into_iter().flatten()).map(move |ev| (at, ev))
        })
        .filter(|(_, ev)| {
            ev.name.as_str() == worldd::unstick::RESTARTED
                && ev.fields.get(&1) == Some(&body.to_value())
        })
        .map(|(at, ev)| {
            let how = match ev.fields.get(&2) {
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                other => format!("{other:?}"),
            };
            format!("at {at}: reason {how}; fields {:?}", ev.fields)
        })
        .collect()
}

/// The carry's client walks (copied from #5612's probe, `put_next.rs` at dfbd6312d, with its made-up kind left out): its
/// own `carryIntents`, from a snapshot. Not the full command line or its daemon.
fn full(id: Id) -> String {
    // The whole id: at 6062ebd8c its scope was left out, so two things with one counter had one name.
    format!(
        "{}-{}",
        replica::encode::to_hex(&id.scope().0),
        id.counter()
    )
}

fn kinds_json() -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/construction");
    let mut out = Vec::new();
    for f in std::fs::read_dir(root).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let t = std::fs::read_to_string(&p).unwrap();
        if let Ok(j) = json::parse(&t)
            && let Some(k) = j.get("kind").and_then(json::Value::str)
        {
            out.push(format!("\"{k}\":{t}"));
        }
    }
    format!("{{{}}}", out.join(","))
}

/// The client's walks for `carry to <crew> <stand> <k>` sent by `me`: each parameter 1 and heading 3; whether more follow.
#[allow(clippy::too_many_arguments)]
fn client_walks(
    w: &Seeded,
    crew: Id,
    (front, back): (Id, Id),
    me: Id,
    held: Id,
    req: &str,
    clear: bool,
) -> (Vec<BTreeMap<u64, Value>>, bool) {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let g = t.handle(w.ground).unwrap();
    let mut rows = String::new();
    let mut ids: Vec<(Id, Id, Option<u64>)> = Vec::new();
    for h in t.children(g).unwrap() {
        let n = t.node(*h).unwrap();
        ids.push((n.id(), w.ground, None));
        for c in t.children(*h).unwrap_or(&[]) {
            let m = t.node(*c).unwrap();
            ids.push((m.id(), n.id(), m.slot()));
        }
    }
    for (id, parent, slot) in ids {
        let h = t.handle(id).unwrap();
        if [front, back].contains(&id) {
            continue;
        }
        let Ok(x) = sim::ground::scene::xform_to(t, h, g) else {
            continue;
        };
        let ax = x.rot.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
        let half = -(ax.z as f64).atan2(ax.x as f64) / 2.0;
        let _ = write!(
            rows,
            "{}{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":{},\"kind\":\"{}\",\"pos\":[{},{},{}],\"rot\":[{},0,{},0]}}",
            if rows.is_empty() { "" } else { "," },
            full(id),
            full(parent),
            slot.map_or("null".into(), |s| s.to_string()),
            plain(t.node(h).unwrap().kind().as_str()),
            x.pos.x,
            x.pos.y,
            x.pos.z,
            half.cos() * f64::from(1 << 30),
            half.sin() * f64::from(1 << 30),
        );
    }
    for b in [front, back] {
        let p = last_row(w, b); // #5612 at dfbd6312d read `body_at`, which leaves rows out
        let _ = write!(
            rows,
            ",{{\"id\":\"{}\",\"parent\":\"{}\",\"slot\":null,\"kind\":\"humanoid\",\"pos\":[{},{},{}],\"rot\":[{},0,0,0]}}",
            full(b),
            full(w.ground),
            p.x,
            p.y,
            p.z,
            1 << 30
        );
    }
    let snap = format!(
        "{{\"ground\":\"{}\",\"me\":\"{}\",\"crew\":\"{}\",\"req\":{req},\"held\":\"{}\",\"ends\":[\"{}\",\"{}\"],\"clear\":{clear},\"rows\":[{rows}],\"kinds\":{}}}",
        full(w.ground),
        full(me),
        full(crew),
        full(held),
        full(front),
        full(back),
        kinds_json()
    );
    let base = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut child = Command::new("node")
        .arg(base.join("tests/edit_served/held_up_client.mjs"))
        .arg(base.join("../../client/src/carry/carry.mjs"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(snap.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    println!("[{}]   client {req}: {}", test_name(), text.trim());
    if let Some(id) = text
        .split("\"thing\":\"")
        .nth(1)
        .and_then(|s| s.split('"').next())
    {
        println!("[{}]   the thing it names is {}", test_name(), named(w, id));
    }
    let j = json::parse(text.trim()).unwrap();
    let n = |v: &json::Value| match v {
        json::Value::Int(i) => i64::try_from(*i).unwrap(),
        v => v.to_json().parse::<f64>().unwrap() as i64,
    };
    let arr = |v: &json::Value| match v {
        json::Value::Arr(a) => Value::Array(a.iter().map(|x| int(n(x))).collect()),
        _ => panic!("{v:?}"),
    };
    let walks = match j.get("walks") {
        Some(json::Value::Arr(a)) => a
            .iter()
            .map(|p| {
                if let Some(json::Value::Str(_)) = p.get("1") {
                    return BTreeMap::from([
                        (1, w.ground.to_value()),
                        (3, arr(p.get("3").unwrap())),
                    ]);
                }
                let mut m = BTreeMap::from([(1, arr(p.get("1").unwrap()))]);
                if let Some(h) = p.get("3") {
                    m.insert(3, arr(h));
                }
                m
            })
            .collect(),
        _ => Vec::new(),
    };
    (walks, text.contains("\"then\":true"))
}

/// The boxes of the open ground's scene within 0.5 m of `p`: their corners on the plan and their heights, mm.
fn solids_near(tree: &Tree, ground: Id, p: Vec3) -> Vec<String> {
    solids_within(tree, ground, p, 500_000)
}

/// As [`solids_near`], within `far` µm.
fn solids_within(tree: &Tree, ground: Id, p: Vec3, far: i64) -> Vec<String> {
    let scene = Scene::of(tree, ground).expect("the open ground's scene");
    (scene.solids.iter())
        .filter(|s| within(&s.ring, [p.x, p.z], far))
        .map(|s| {
            let ring = s.ring.map(|[x, z]| [x / 1000, z / 1000]);
            format!("{ring:?} from {} to {} mm", s.y0 / 1000, s.y1 / 1000)
        })
        .collect()
}

/// Every part in the log at `file`, those with no effects too.
fn parts_in(file: &Path) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(file).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// A reading of kept logs, never a pass or a fail: for each of `KEPT_LOGS` (`name=file=from=to`, `;` between them),
/// every event from entry `from` to entry `to`, and every row of each body that moves between them.
#[test]
#[ignore = "reads kept logs named by KEPT_LOGS"]
fn kept_logs_said_out() {
    let named = std::env::var("KEPT_LOGS").expect("KEPT_LOGS");
    for one in named.split(';').filter(|s| !s.is_empty()) {
        let f: Vec<&str> = one.split('=').collect();
        let (name, file) = (f[0], Path::new(f[1]));
        let (from, to): (u64, u64) = (f[2].parse().unwrap(), f[3].parse().unwrap());
        let all = parts_in(file);
        println!("KEPT {name}: {} parts in the log", all.len());
        let mut seq = 0;
        let mut rows: BTreeMap<Id, Vec<(u64, [i64; 2])>> = BTreeMap::new();
        for (k, p) in all.iter().enumerate() {
            for e in &p.effects {
                seq = e.envelope.sequence;
                if !(from..=to).contains(&seq) {
                    continue;
                }
                for ev in e.events.iter().flatten() {
                    println!(
                        "KEPT {name}: part {k}, entry {seq}, at {} µs, by {:?}, cause {:?}: {} {:?}",
                        e.envelope.at,
                        e.envelope.actor,
                        e.envelope.cause,
                        ev.name.as_str(),
                        ev.fields
                    );
                }
            }
            if !(from..=to).contains(&seq) {
                continue;
            }
            if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
                for (b, pose, _) in r.iter().filter_map(worldd::bodies::read_row) {
                    let at = [pose.position.x, pose.position.z];
                    rows.entry(b).or_default().push((k as u64, at));
                }
            }
        }
        for (b, r) in &rows {
            let moves = r.windows(2).any(|w| w[0].1 != w[1].1);
            println!(
                "KEPT {name}: body {}: {} rows, it moves: {moves}; (part, x µm, z µm): {:?}",
                show(*b),
                r.len(),
                if moves { &r[..] } else { &r[..1] }
            );
        }
    }
}

/// The sleeper start: copied from #5612's `step_out.rs` at 774b2ab2e (`short_crew_env`, `pair_to`, `pair_exactly`,
/// `beside_a_sleeper`, `carried_to`'s walk) with its put and everything after it left out, its positions read by
/// [`at_rest`], and the crew builder (`stand_crew_env`) with its bay left out. Nothing is put.
const YARD: (i64, i64) = (56_000_000, -26_000_000);
const GOAL: (i64, i64) = (59_000_000, -26_000_000);
const HALF: i64 = 935_000;

/// The two carriers walk to `f` and `b`, both answered done.
fn pair_to(c: &mut Crew, f: Vec3, b: Vec3, what: &str) {
    let g = c.g;
    c.hands[0].walk_to(g, f);
    c.hands[1].walk_to(g, b);
    let (x, y) = (socket_end(&mut c.hands[0].s), socket_end(&mut c.hands[1].s));
    assert_eq!((x.kind, y.kind), (1, 1), "{what}: {x:?} {y:?}");
}

/// Each carrier walks to exactly `half` µm either side of `mid` along the frame's line, by legs of at most 65 mm.
fn pair_exactly(c: &mut Crew, mid: Vec3, half: i64) {
    let whole = |v: i64| (v + 500).div_euclid(1000) * 1000;
    let mid = v3(whole(mid.x), 0, whole(mid.z));
    let ends = |d: i64| (v3(mid.x + d, 0, mid.z), v3(mid.x - d, 0, mid.z));
    let (f, b) = ends(half + 300_000);
    pair_to(c, f, b, "near its edges");
    let g = c.g;
    for k in 0..2 {
        let side = if k == 0 { 1 } else { -1 };
        let to = v3(mid.x + side * half, 0, mid.z);
        let from = at_rest(&c.w, &c.socket, &c.bodies)[k];
        let legs = apart_mm(from, to) / 65 + 1;
        for n in 1..=legs {
            let at = |a: i64, b: i64| a + (b - a) * n / legs;
            let leg = v3(whole(at(from.x, to.x)), 0, whole(at(from.z, to.z)));
            c.hands[k].walk_to(g, leg);
            let got = socket_end(&mut c.hands[k].s);
            assert_eq!(
                got.kind, 1,
                "NO RESULT: carrier {k}, leg {n} of {legs}: {got:?}"
            );
            at_rest(&c.w, &c.socket, &c.bodies);
        }
    }
}

/// The front's crew walk to `to`, the load's heading east, its back `span` behind.
fn led_east(c: &mut Crew, to: Vec3, span: i64, what: &str) -> Got {
    c.walk(0, heading_walk(to, v3(to.x - span, 0, to.z)), what)
}

/// The sleeper start up to its crew holding the frame again, every Soul given the wind-down clocks `clocks` when there
/// are some: the crew and its span.
fn ready(tag: &str, clocks: Option<&str>) -> (Crew, i64) {
    let d = scratch(tag);
    let (facts, _) = yard_world(&d);
    let w = seed_entries(&d, &facts, 3, (52, -20), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let envs: Vec<(&str, &str)> = (clocks.iter()).map(|c| ("WORLDD_WIND_DOWN", *c)).collect();
    let s = serve_env(&w, &socket, None, &envs);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "placed: {got:?}");
            return got.names[&1];
        }
    };
    let g = w.ground;
    let stand_kind = (rules.kinds.keys())
        .find(|k| k.starts_with("mars:frame_stand@"))
        .unwrap();
    let stand = creator_edit(Op::Place {
        name: 1,
        kind: Name::new(stand_kind).unwrap(),
        parent: Ref::Node(g),
        at: Spot {
            slot: None,
            position: Vec3::new(48 * M, 0, -24 * M),
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: g,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    });
    let part = creator_edit(upright(&w, &rules, Some((stand, 1)), 0, 0));
    creator_edit(upright(&w, &rules, Some((stand, 2)), 0, 0));
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let (front, back) = frame_ends(where_is(&w, part).2);
    hands[0].walk_to(g, front);
    hands[1].walk_to(g, back);
    let (x, y) = (socket_end(&mut hands[0].s), socket_end(&mut hands[1].s));
    assert_eq!((x.kind, y.kind), (1, 1), "to its edges: {x:?} {y:?}");
    let bodies = [body_of(&w, w.souls[0]), body_of(&w, w.souls[1])];
    let got = hands[0].act(
        "activity:offer",
        g,
        BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![bodies[1].to_value()])),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let crew = created_by(&w, &got.entries, "mars:carry_activity@");
    let got = hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "accepted: {got:?}");
    let got = hands[0].act("part:take", crew, part_of(part));
    assert_eq!(got.kind, 1, "taken: {got:?}");
    let mut c = Crew {
        w,
        socket,
        _s: Some(s),
        hands,
        bodies,
        g,
        crew,
        part,
    };
    let at = c.stop("taken off its stand");
    let span = apart_mm(at[0], at[1]) * 1000;
    let out = at[0].z - FRAME_OUT;
    for to in [
        v3(at[0].x, 0, out),
        v3(YARD.0 + span / 2, 0, out),
        v3(YARD.0 + span / 2, 0, YARD.1),
    ] {
        let got = led_east(&mut c, to, span, "to the yard");
        assert_eq!(
            got.kind, 1,
            "NO RESULT: the setup's carry to the yard: {got:?}"
        );
    }
    let got = c.hands[0].act("carry:set-down", c.crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "NO RESULT: set down in the yard: {got:?}");
    c.stop("set down in the yard");
    let mid = where_is(&c.w, c.part).2;
    pair_to(
        &mut c,
        v3(mid.x + 1_500_000, 0, mid.z),
        v3(mid.x - 1_500_000, 0, mid.z),
        "off its edges",
    );
    c.stop("off its edges");
    pair_exactly(&mut c, mid, HALF);
    let at = c.stop("at its edges");
    let span = apart_mm(at[0], at[1]) * 1000;
    let got = c.hands[0].act("part:take", c.crew, part_of(c.part));
    assert_eq!(got.kind, 1, "NO RESULT: taken again: {got:?}");
    c.stop("taken again");
    (c, span)
}

/// The sleeper start, up to its carry: the crew, ready; where the crew's middle is to go; and its span. With `timer`
/// every Soul's wind-down clocks are shortened as there (25 s), and it waits until the third Soul sleeps; without it,
/// every Soul has the world's own clocks and it waits as long as the sleeper took (32 s), everyone awake.
fn sleeper(tag: &str, off: i64, timer: bool) -> (Crew, Vec3, i64) {
    let (mut c, span) = ready(tag, timer.then_some("25,2,3600,3600,3"));
    // The third Soul goes to where it then sleeps, or, without the timer, stands.
    let mark = all_parts(&c.w).len();
    let g = c.g;
    c.hands[2].walk_to(g, v3(GOAL.0 + 955_000, 0, GOAL.1 + 2_600_000));
    let got = socket_end(&mut c.hands[2].s);
    assert_eq!(got.kind, 1, "NO RESULT: the third Soul: {got:?}");
    let third = body_of(&c.w, c.w.souls[2]);
    let t0 = Instant::now();
    if timer {
        loop {
            let parts = all_parts(&c.w);
            let slept = (parts.iter())
                .flat_map(|p| p.effects.iter())
                .filter(|e| e.envelope.node == third)
                .flat_map(|e| e.events.iter().flatten())
                .any(|ev| ev.name.as_str() == "souls:asleep");
            let lying = (parts.iter())
                .filter_map(|p| match p.rest.get(&answers::BODIES) {
                    Some(Value::Array(rows)) => Some(rows),
                    _ => None,
                })
                .flatten()
                .filter_map(worldd::bodies::read_row)
                .filter(|(b, ..)| *b == third)
                .last()
                .is_some_and(|(_, _, s)| s == Some(sim::controller::Stance::Lie));
            if slept && lying {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(90),
                "NO RESULT: the third Soul never slept"
            );
            std::thread::sleep(Duration::from_millis(500));
        }
    } else {
        std::thread::sleep(Duration::from_secs(32));
    }
    say!(
        "the crew waited {} ms after the third Soul's walk; timer {timer}",
        t0.elapsed().as_millis()
    );
    let node = at_rest(&c.w, &c.socket, &[third])[0];
    let whole = |v: i64| v.div_euclid(1000) * 1000;
    let goes = v3(whole(node.x - 955_000), 0, whole(node.z - off));
    say!("the third Soul is at {node:?}; the crew's middle is to go to {goes:?}");
    c.stop("after the wait, before the carry");
    c.events(mark, "in the wait");
    say!(
        "every Soul before the carry, by the live sync: {:?}",
        bodies_now(&c.w, &c.socket, goes)
    );
    (c, goes, span)
}

/// The sleeper start's carry (the front leads, as there; nobody else sends a walk): held up, the crew, its answer and
/// its goal; else it says so and stops.
fn sleeper_held(tag: &str, off: i64, timer: bool) -> (Crew, Got, Vec3, i64) {
    let (mut c, goes, span) = sleeper(tag, off, timer);
    let to = v3(goes.x + span / 2, 0, goes.z);
    let got = led_east(&mut c, to, span, "the sleeper start's carry");
    say!(
        "THE START'S CARRY: {} {} {}",
        got.kind,
        got.reason,
        got.detail
    );
    assert_eq!(
        got.reason, "souls:crew-held-up",
        "NO RESULT: this start's crew wasn't held up: {got:?}"
    );
    c.held(&got, 0, span);
    (c, got, goes, span)
}

fn sleeper_follow(tag: &str, off: i64, (k, point, plain): (usize, usize, bool)) {
    let (mut c, got, goes, span) = sleeper_held(tag, off, true);
    let half = if k == 0 { span / 2 } else { -span / 2 };
    let on = v3(goes.x + half, 0, goes.z);
    let out = c.follow(got, (goes, on), (k, point, plain));
    assert!(
        out.is_some(),
        "NOT OUT: the named next didn't get the crew out"
    );
}

macro_rules! sleeper_tests {
    ($($name:ident: $tag:literal, $off:literal, $k:literal, $point:literal, $plain:literal;)*) => {$(
        #[test]
        #[ignore = "#5625: a diagnosis, run by name"]
        fn $name() {
            sleeper_follow($tag, $off, ($k, $point, $plain));
        }
    )*};
}

sleeper_tests! {
    s1_sleeper_client_front_first: "hs1", 1_500_000, 0, 0, false;
    s1_sleeper_client_front_second: "hs2", 1_500_000, 0, 1, false;
    s1_sleeper_client_back_first: "hs3", 1_500_000, 1, 0, false;
    s1_sleeper_client_back_second: "hs4", 1_500_000, 1, 1, false;
    s1_sleeper_plain_front_first: "hs5", 1_500_000, 0, 0, true;
    s1_sleeper_plain_front_second: "hs6", 1_500_000, 0, 1, true;
    s2_sleeper_clear_client_front_first: "hs7", 2_600_000, 0, 0, false;
    s3_sleeper_plain_back_first: "hs8", 1_500_000, 1, 0, true;
    s3_sleeper_plain_back_second: "hs9", 1_500_000, 1, 1, true;
}

/// The control for the sleeper start: the same steps and wait with every Soul's own clocks. It only says what
/// happened: done or held up.
#[test]
#[ignore = "#5625: a diagnosis, run by name"]
fn s1_control_the_normal_timer() {
    let (mut c, goes, span) = sleeper("hsc", 1_500_000, false);
    let to = v3(goes.x + span / 2, 0, goes.z);
    let got = led_east(&mut c, to, span, "the control's carry");
    say!(
        "THE CONTROL'S CARRY: {} {} {}",
        got.kind,
        got.reason,
        got.detail
    );
    if got.reason == "souls:crew-held-up" {
        c.held(&got, 0, span);
    } else {
        c.stop("after the control's carry");
    }
}

/// The `a4`-like start. Its three bays are built once by `a4`'s own steps (its two refused puts left out; nobody stands
/// in a frame's way), and the world's folder is copied while it runs to `BASE_5625`. Each start serves its own copy of
/// that folder, so **the walkers' ground is built whole when it starts**, and then `a4`'s own steps take the west bay's
/// beams and frames home, hold the middle bay's frames, take beam 2 home and take beam 1 out. The differences from
/// `a4`: that restart, the east bay is left standing, and a seventh Soul, which has no body until it walks.
const SOULS: u64 = 7;

fn base_dir() -> PathBuf {
    PathBuf::from(std::env::var("BASE_5625").expect("BASE_5625"))
}

/// Everything in the folder `from`, copied to the new folder `to`.
fn copy_all(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for e in std::fs::read_dir(from).unwrap() {
        let e = e.unwrap();
        let kind = e.file_type().unwrap();
        if kind.is_dir() {
            copy_all(&e.path(), &to.join(e.file_name()));
        } else if kind.is_file() {
            std::fs::copy(e.path(), to.join(e.file_name())).unwrap();
        }
    }
}

/// The three bays, their slots' places and their parts, as `a4` names them.
struct Bays {
    g: Id,
    /// West, middle and east.
    bays: [Id; 3],
    /// Each bay's upright A, upright B, low left beam and low right beam: places, then slot numbers.
    at: [[Vec3; 4]; 3],
    k: [u64; 4],
    /// Frames: the middle bay's A and B, the west's, the east's.
    frames: [Id; 6],
    beams: Vec<Id>,
    /// The west yard's stands: its own, and the second one.
    stands: [Id; 2],
    /// Where each part is as the world is seeded (frames, then beams).
    home: Vec<Vec3>,
}

fn bays_of(facts: &str, slots: &BTreeMap<String, u64>) -> Bays {
    let im = import_eden::load(facts).unwrap();
    let n = |k: &str| im.nodes[k];
    let g = n("ground");
    let t = &im.tree;
    let gh = t.handle(g).unwrap();
    let bays = [n("site-bay-w"), n("site-bay"), n("site-bay-e")];
    let k = ["upright_a", "upright_b", "beam_low_l", "beam_low_r"].map(|s| slots[s]);
    let at = bays.map(|b| {
        let p = sim::ground::scene::slot_points(t, t.handle(b).unwrap(), gh).unwrap();
        k.map(|k| p.iter().find(|(n, _)| *n == k).unwrap().1)
    });
    let frames = [
        "yard-frame-1",
        "yard-frame-e1",
        "yard-frame-2",
        "yard-frame-w",
        "yard-frame-e2",
        "yard-frame-e3",
    ]
    .map(n);
    let beams: Vec<Id> = (1..=6).map(|k| n(&format!("yard-beam-{k}"))).collect();
    let home = (frames.iter().chain(&beams))
        .map(|p| xform_to(t, t.handle(*p).unwrap(), gh).unwrap().pos)
        .collect();
    Bays {
        g,
        bays,
        at,
        k,
        frames,
        beams,
        stands: [n("yard-stand"), n("yard-stand-w2")],
        home,
    }
}

async fn gw_souls(w: &Seeded, socket: &Path, sequences: &[u64]) -> Vec<GwSoul> {
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(socket, &actors).await;
    let mut souls = Vec::new();
    for (k, t) in tokens.iter().enumerate() {
        let mut s = GwSoul::new(&url, t, w, w.souls[k]).await;
        s.sequence = sequences[k];
        souls.push(s);
    }
    souls
}

/// Builds the three bays by `a4`'s own steps and copies the world's folder to `BASE_5625`, which must be new.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_base_three_bays_built() {
    let out = base_dir();
    assert!(!out.exists(), "BASE_5625 must be a new folder");
    let d = scratch("hb0");
    let (facts, slots) = three_bays_world(&d);
    let w = seed_entries(&d, &facts, SOULS, (59, -34), Some(&d.join("entries")));
    let b = bays_of(&facts, &slots);
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let mut souls = gw_souls(&w, &socket, &[0; SOULS as usize]).await;
    let s = Site {
        w: &w,
        g: b.g,
        crew: pinned_activity(&w, "mars:carry_activity"),
    };
    let [s1, s2, s3, s4, s5, s6, _] = &mut souls[..] else {
        unreachable!()
    };
    let [ua, ub, ll, lr] = b.k;
    let [
        [w_a, w_b, w_l, w_r],
        [m_a, m_b, m_l, m_r],
        [e_a, e_b, e_l, e_r],
    ] = b.at;
    let [bw, bm, be] = b.bays;
    let [ma, mb, wa, wb, ea, eb] = b.frames;
    let e = frame_ends;
    let far_a = [v3(m_a.x, 0, m_a.z - 3_000_000)];
    let to_ma = [m_a];
    let (crew_ma, crew_mb) = tokio::join!(
        carry_in(&s, s1, s2, ma, e, &to_ma, into_slot(bm, ua), "middle A"),
        async {
            for at in [
                (v3(90 * M, 0, -20 * M), v3(86 * M, 0, -20 * M)),
                (v3(90 * M, 0, -24_150_000), v3(86 * M, 0, -22 * M)),
            ] {
                walk_two(&s, s4, s5, at, "team 2 to the east stand").await;
            }
            take_along(&s, s4, s5, mb, e, &far_a, "middle B waits").await
        },
    );
    walk_two(&s, s4, s5, frame_ends(m_b), "team 2 round frame A").await;
    let got = put_part(s4, crew_mb, into_slot(bm, ub)).await;
    assert_eq!(got.kind, 1, "middle B seated: {got:?}");
    beam_in(&s, s3, s6, b.beams[0], bm, ll, m_l, "beam 1").await;
    beam_in(&s, s3, s6, b.beams[1], bm, lr, m_r, "beam 2").await;
    let_go(s1, s2, crew_ma, "middle A").await;
    let_go(s4, s5, crew_mb, "middle B").await;
    stands(&w, bm, "middle");
    let via_e = [v3(e_b.x + 3 * M, 0, e_b.z), e_b];
    let crew_ea = carry_in(&s, s4, s5, ea, e, &[e_a], into_slot(be, ua), "east A").await;
    let crew_eb = carry_in(&s, s3, s6, eb, e, &via_e, into_slot(be, ub), "east B").await;
    beam_in(&s, s1, s2, b.beams[4], be, lr, e_r, "beam 5").await;
    beam_in(&s, s1, s2, b.beams[5], be, ll, e_l, "beam 6").await;
    let_go(s4, s5, crew_ea, "east A").await;
    let_go(s3, s6, crew_eb, "east B").await;
    stands(&w, be, "east");
    let via_w = [v3(w_b.x - 3 * M, 0, w_b.z), w_b];
    let crew_wa = carry_in(&s, s1, s2, wa, e, &[w_a], into_slot(bw, ua), "west A").await;
    let crew_wb = carry_in(&s, s3, s6, wb, e, &via_w, into_slot(bw, ub), "west B").await;
    beam_in(&s, s4, s5, b.beams[2], bw, ll, w_l, "beam 3").await;
    beam_in(&s, s4, s5, b.beams[3], bw, lr, w_r, "beam 4").await;
    let_go(s1, s2, crew_wa, "west A").await;
    let_go(s3, s6, crew_wb, "west B").await;
    for (bay, name) in [(bw, "west"), (bm, "middle"), (be, "east")] {
        stands(&w, bay, name);
    }
    let bodies: Vec<Id> = w.souls[..6].iter().map(|s| body_of(&w, *s)).collect();
    say!("every Soul at rest: {:?}", at_rest(&w, &socket, &bodies));
    std::fs::create_dir_all(&out).unwrap();
    copied(&w, &out, "w", true);
    let seq: Vec<String> = souls.iter().map(|s| s.sequence.to_string()).collect();
    std::fs::write(out.join("sequences"), seq.join(" ")).unwrap();
    say!("BASE written; sequences {seq:?}");
}

/// A start from the base: served, and `a4`'s take-down up to team 1 holding the middle bay's frame A. Next, team 2 is
/// to hold its frame B.
async fn a4_west_down(tag: &str) -> (Seeded, PathBuf, Served, Bays, Vec<GwSoul>) {
    let d = scratch(tag);
    let (facts, slots) = three_bays_world(&d);
    let b = bays_of(&facts, &slots);
    let base = base_dir();
    copy_all(&base.join("w"), &d.join("w"));
    let text = std::fs::read_to_string(d.join("w/world.json")).unwrap();
    let meta = json::parse(&text).unwrap();
    let scope: [u8; 16] = from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
        .unwrap()
        .try_into()
        .unwrap();
    let im = import_eden::load(&facts).unwrap();
    let root = im.nodes["world"];
    let w = Seeded {
        dir: d.join("w"),
        souls: (1..=SOULS)
            .map(|c| Id::new(Scope(scope), c).unwrap())
            .collect(),
        root,
        zone: import_eden::header(root, &im.rules).expect("a header").zone,
        ground: b.g,
        wall: Name::new("unused").unwrap(),
    };
    let sequences: Vec<u64> = (std::fs::read_to_string(base.join("sequences")).unwrap())
        .split_whitespace()
        .map(|s| s.parse().unwrap())
        .collect();
    let socket = d.join("s");
    let (served, how) = start(&w, &socket, false);
    say!("the base is served: {how}");
    let mut souls = gw_souls(&w, &socket, &sequences).await;
    let s = Site {
        w: &w,
        g: b.g,
        crew: pinned_activity(&w, "mars:carry_activity"),
    };
    let [s1, s2, s3, s4, s5, s6, _] = &mut souls[..] else {
        unreachable!()
    };
    let [[w_a, w_b, w_l, w_r], [m_a, _, _, _], _] = b.at;
    let [ma, _, wa, wb, _, _] = b.frames;
    let home = |k: usize| b.home[k];
    let hold_wa = hold_two(&s, s1, s2, wa, w_a, -1, "team 1 holds west A").await;
    let hold_wb = hold_two(&s, s3, s6, wb, w_b, 1, "Souls 3 and 6 hold west B").await;
    beam_out(
        &s,
        s4,
        s5,
        b.beams[3],
        w_r,
        home(9),
        "beam 4 out of the west bay",
    )
    .await;
    beam_out(
        &s,
        s4,
        s5,
        b.beams[2],
        w_l,
        home(8),
        "beam 3 out of the west bay",
    )
    .await;
    let to = (b.stands[1], 1, home(3));
    frame_home(&s, s3, s6, hold_wb, wb, to, "west B home").await;
    let to = (b.stands[0], 2, home(2));
    frame_home(&s, s1, s2, hold_wa, wa, to, "west A home").await;
    say!(
        "the west bay now holds {:?} (parts, crews)",
        bay_holds(&w, b.bays[0])
    );
    hold_two(&s, s1, s2, ma, m_a, -1, "team 1 holds middle A").await;
    (w, socket, served, b, souls)
}

/// A start from the base ([`a4_west_down`]), up to beam 1 just taken out of the middle bay, its crew of Souls 3 (front,
/// the +z end) and 6 (back) holding it, at rest. The crew, its span (µm) and the six others' hands.
async fn a4_start(tag: &str) -> (Crew, Bays, i64, Vec<GwSoul>) {
    let (w, socket, served, b, mut souls) = a4_west_down(tag).await;
    let s = Site {
        w: &w,
        g: b.g,
        crew: pinned_activity(&w, "mars:carry_activity"),
    };
    let [_, _, s3, s4, s5, s6, _] = &mut souls[..] else {
        unreachable!()
    };
    let [_, [_, m_b, m_l, m_r], _] = b.at;
    let mb = b.frames[1];
    let home = |k: usize| b.home[k];
    hold_two(&s, s4, s5, mb, m_b, 1, "team 2 holds middle B").await;
    beam_out(
        &s,
        s3,
        s6,
        b.beams[1],
        m_r,
        home(7),
        "beam 2 out of the middle bay",
    )
    .await;
    walk_two(&s, s3, s6, beam_ends(m_l), "Souls 3 and 6 to beam 1").await;
    let crew = crew_of(&s, s3, s6, b.g).await;
    let part = b.beams[0];
    let got = s3.act("part:unseat", crew, part_of(part)).await;
    assert_eq!(got.kind, 1, "NO RESULT: beam 1 out: {got:?}");
    let hands = [&*s3, &*s6].map(|g| {
        let mut h = Hand::new(&socket, &w, g.soul);
        (h.sequence, h.crew) = (g.sequence, Some(crew));
        h
    });
    let bodies = [body_of(&w, w.souls[2]), body_of(&w, w.souls[5])];
    let c = Crew {
        g: b.g,
        socket,
        _s: Some(served),
        hands: hands.into(),
        bodies,
        crew,
        part,
        w,
    };
    let at = c.stop("beam 1 just taken out, before its carry");
    let span = ((at[0].x - at[1].x) as f64).hypot((at[0].z - at[1].z) as f64) as i64;
    say!("the span now is {span} µm");
    say!(
        "every Soul before the carry, by the live sync: {:?}",
        bodies_now(&c.w, &c.socket, at[0])
    );
    (c, b, span, souls)
}

/// `a4`'s `beam_out` for beam 1, as it is at v0.152.0 but for one thing: carrier `lead`'s walk is sent first (0 the
/// front, `pair.0`; 1 the back), and the other's only once the log holds that walk's start. When the crew is held up,
/// this follows its named next and returns false, and the run ends there.
#[allow(clippy::too_many_arguments)]
async fn beam_one_out(
    s: &Site<'_>,
    socket: &Path,
    d: &Path,
    pair: (&mut GwSoul, &mut GwSoul),
    beam: Id,
    (at, home): (Vec3, Vec3),
    lead: usize,
    spare: Option<Id>,
    what: &str,
) -> bool {
    let (a, b) = pair;
    walk_two(s, a, b, beam_ends(at), what).await;
    let c = crew_of(s, a, b, s.g).await;
    let got = a.act("part:unseat", c, part_of(beam)).await;
    println!("{what}: {got:?}");
    assert_eq!(got.kind, 1, "{what}: out");
    assert_eq!(beam_way(at, home), [home], "NO RESULT: not one carry");
    let ends = beam_ends(home);
    let legs = frame_legs(crew_now(s.w, a.soul, b.soul), ends);
    assert_eq!(legs, [ends], "NO RESULT: not one leg");
    let (to, bodies) = (
        [ends.0, ends.1],
        [body_of(s.w, a.soul), body_of(s.w, b.soul)],
    );
    let log = s.w.dir.join("log");
    let from = std::fs::metadata(&log).unwrap().len() as usize;
    let (first, second) = if lead == 0 {
        (&mut *a, &mut *b)
    } else {
        (&mut *b, &mut *a)
    };
    let body = encode(&bodies[lead].to_value()).unwrap();
    let has = |b: &[u8], n: &[u8]| b.windows(n.len()).position(|x| x == n);
    let t0 = Instant::now();
    first.send("eden:walk", s.g, to_point(to[lead])).await;
    loop {
        // Only the log's new bytes are read: the whole log is long by now.
        let mut f = std::fs::File::open(&log).unwrap();
        std::io::Seek::seek(&mut f, std::io::SeekFrom::Start(from as u64)).unwrap();
        let mut new = Vec::new();
        f.read_to_end(&mut new).unwrap();
        let started = has(&new, answers::MOVE_STARTED.as_bytes())
            .is_some_and(|p| has(&new[p..new.len().min(p + 200)], &body).is_some());
        if started {
            break;
        }
        assert!(
            t0.elapsed() < Duration::from_secs(10),
            "NO RESULT: the {}'s walk didn't start in 10 s",
            WHO[lead]
        );
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let seen = t0.elapsed().as_millis();
    second
        .send("eden:walk", s.g, to_point(to[1 - lead]))
        .await;
    let (x, y) = (first.end().await, second.end().await);
    say!(
        "THE START'S CARRY ({what}): the {}'s walk was in the log after {seen} ms; its answer: {x:?} | the {}'s: {y:?}",
        WHO[lead],
        WHO[1 - lead]
    );
    let mut crew = Crew {
        w: Seeded {
            dir: s.w.dir.clone(),
            souls: s.w.souls.clone(),
            root: s.w.root,
            zone: s.w.zone,
            ground: s.w.ground,
            wall: s.w.wall.clone(),
        },
        socket: socket.to_owned(),
        _s: None,
        hands: Vec::new(),
        bodies,
        g: s.g,
        crew: c,
        part: beam,
    };
    // How many parts the log held just before the first walk was sent: read only now, so that nothing but the leader
    // differs from `a4` before the walks end.
    let parts = all_parts(&crew.w);
    let out = {
        let before = std::fs::read(&log).unwrap()[..from].to_vec();
        let before = sim::log::recover(&before).unwrap().records;
        before.iter().filter(|r| !sim::recorder::is_input(r)).count()
    };
    let led = crew.events(out, what);
    say!("VERDICT: who led beam 1's carry, by the log: {:?}", led.iter().map(|n| WHO[*n]).collect::<Vec<_>>());
    crew.ways(out, what);
    assert_eq!(led, [lead], "NO RESULT: by the log, not the leader chosen");
    // Whose walk was refused, if either was.
    let refused = [(&x, lead), (&y, 1 - lead)]
        .into_iter()
        .find(|(g, _)| g.reason == "souls:crew-held-up")
        .map(|(_, n)| n);
    let Some(sender) = refused else {
        assert_eq!((x.kind, y.kind), (1, 1), "{what}: sent to {to:?}: {x:?} {y:?}");
        say!("VERDICT: the {} led; not held up: both walks are done", WHO[lead]);
        let on_ground = BTreeMap::from([
            (1, s.g.to_value()),
            (3, Value::Array(vec![int(home.x), int(home.y), int(home.z)])),
        ]);
        let got = put_part(a, c, on_ground).await;
        assert_eq!(got.kind, 1, "{what}: laid in the yard: {got:?}");
        leave_crew(a, c, what).await;
        leave_crew(b, c, what).await;
        return true;
    };
    say!(
        "VERDICT: the {} led; HELD UP, as the {}'s answer says",
        WHO[lead],
        WHO[sender]
    );
    crew.hands = ([&*a, &*b].map(|g| {
        let mut h = Hand::new(socket, s.w, g.soul);
        (h.sequence, h.crew) = (g.sequence, Some(c));
        h
    }))
    .into();
    copied(&crew.w, d, "held", true);
    say!("the world's folder, copied as it runs, before anything else is sent: held");
    // The span at the take: each carrier's last row before its walk's first step.
    let mut began: [Option<Vec3>; 2] = [None; 2];
    for p in &parts[..out] {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if let Some(n) = bodies.iter().position(|x| *x == b) {
                    began[n] = Some(pose.position);
                }
            }
        }
    }
    let [f, k] = began.map(Option::unwrap);
    let span = ((f.x - k.x) as f64).hypot((f.z - k.z) as f64) as i64;
    say!("the span when the carry began, by last rows (not the checked reader): {span} µm, {f:?} {k:?}");
    let mut last = if sender == lead { x } else { y };
    crew.held(&last, lead, span);
    let goal = v3(home.x, 0, home.z);
    if let Some(soul) = spare {
        crew.after_held(last, [f, k], goal, soul);
        return false;
    }
    for (n, point) in [(sender, 0), (sender, 1), (1 - sender, 0), (1 - sender, 1)] {
        say!("FOLLOWING the named next: by the {}, point {point}", WHO[n]);
        if let Some(rounds) = crew.follow_on(&mut last, (goal, to[n]), (n, point, false)) {
            say!(
                "VERDICT: OUT by its named next in {rounds} rounds: the {}'s `carry to`, point {point}; nothing after that was tried",
                WHO[n]
            );
            return false;
        }
        if !last.detail.contains("next: carry to ") {
            break;
        }
    }
    say!("VERDICT: NOT OUT by any named next tried: STOP, and it goes to the coordinator");
    false
}

/// `a4` as it is at v0.152.0, every step, but for who leads beam 1's carry ([`beam_one_out`]) and its folder's name.
async fn a4_whole(tag: &str, lead: usize, souls_made: u64) {
    let d = scratch(tag);
    let (facts, slots) = three_bays_world(&d);
    let w = seed_entries(&d, &facts, souls_made, (59, -34), Some(&d.join("entries")));
    let socket = d.join("s");
    let served = serve_with(&w, &socket, None);
    served.line("listening ", 120);
    let im = import_eden::load(&facts).unwrap();
    let n = |k: &str| im.nodes[k];
    let (bw, bm, be) = (n("site-bay-w"), n("site-bay"), n("site-bay-e"));
    let (stand, stand_w2, stand_e, stand_e2) = (
        n("yard-stand"),
        n("yard-stand-w2"),
        n("yard-stand-e"),
        n("yard-stand-e2"),
    );
    // Frames: the middle bay's A from the west stand, its B from the east stand; the west bay's from the west yard,
    // the east bay's from the east yard. Beams 1, 2 to the middle bay, 3, 4 to the west, 5, 6 to the east.
    let (ma, wa, wb) = (n("yard-frame-1"), n("yard-frame-2"), n("yard-frame-w"));
    let (mb, ea, eb) = (n("yard-frame-e1"), n("yard-frame-e2"), n("yard-frame-e3"));
    let beam: Vec<Id> = (1..=6).map(|k| n(&format!("yard-beam-{k}"))).collect();
    let parts = [
        ma, mb, wa, wb, ea, eb, beam[0], beam[1], beam[2], beam[3], beam[4], beam[5],
    ];
    let g = w.ground;
    let actors: Vec<Actor> = w.souls.iter().map(|s| Actor::Soul(*s)).collect();
    let (url, tokens) = gateway(&socket, &actors).await;
    let mut souls = Vec::new();
    for (k, t) in tokens.iter().enumerate() {
        souls.push(GwSoul::new(&url, t, &w, w.souls[k]).await);
    }
    let s = Site {
        w: &w,
        g,
        crew: pinned_activity(&w, "mars:carry_activity"),
    };
    // As built: every node, where each part rests, and the slots' places (the bays and stands never move).
    let built: std::collections::BTreeSet<Id> = {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let mut out = std::collections::BTreeSet::new();
        let mut stack = vec![t.handle(w.root).unwrap()];
        while let Some(h) = stack.pop() {
            out.insert(t.node(h).unwrap().id());
            stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        }
        out
    };
    let start: Vec<_> = parts.iter().map(|p| where_is(&w, *p)).collect();
    let home = |k: usize| start[k].2;
    let (ua, ub, ll, lr) = (
        slots["upright_a"],
        slots["upright_b"],
        slots["beam_low_l"],
        slots["beam_low_r"],
    );
    let places = |bay: Id| {
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let p = sim::ground::scene::slot_points(t, t.handle(bay).unwrap(), t.handle(g).unwrap())
            .unwrap();
        let at = |k: u64| p.iter().find(|(n, _)| *n == k).unwrap().1;
        (at(ua), at(ub), at(ll), at(lr))
    };
    let (w_a, w_b, w_l, w_r) = places(bw);
    let (m_a, m_b, m_l, m_r) = places(bm);
    let (e_a, e_b, e_l, e_r) = places(be);
    let refused = |got: &Got, name: &str, what: &str| {
        println!("{what}: {got:?}");
        assert_eq!((got.kind, got.reason.as_str()), (2, name), "{what}");
    };
    let [s1, s2, s3, s4, s5, s6, ..] = &mut souls[..] else {
        unreachable!()
    };

    // Build. The middle bay: team 1 (Souls 1, 2) carries frame A into `upright_a` and stays to hold it, while team 2
    // (Souls 4, 5) carries its frame from the east yard to wait 3 m south of it; then it steps up to 0.4 m short of
    // the slot, from where each of its carriers still reaches its hold where the frame would go (#5067).
    let wait_a = v3(m_a.x, 0, m_a.z - 400_000);
    let far_a = v3(m_a.x, 0, m_a.z - 3_000_000);
    let (to_ma, to_wait) = ([m_a], [far_a]);
    let (crew_ma, crew_mb) = tokio::join!(
        carry_in(
            &s,
            s1,
            s2,
            ma,
            frame_ends,
            &to_ma,
            into_slot(bm, ua),
            "team 1 seats frame A in the middle bay and holds it"
        ),
        async {
            // Team 2 comes to its stand's east carrier place from the east: walked to straight from the west yard's
            // side, it stopped 0.7 m short of it (from the south) or was not answered in 30 s (from the north).
            for at in [
                (
                    v3(90_000_000, 0, -20_000_000),
                    v3(86_000_000, 0, -20_000_000),
                ),
                (
                    v3(90_000_000, 0, -24_150_000),
                    v3(86_000_000, 0, -22_000_000),
                ),
            ] {
                walk_two(&s, s4, s5, at, "team 2 to the east stand").await;
            }
            take_along(
                &s,
                s4,
                s5,
                mb,
                frame_ends,
                &to_wait,
                "team 2 brings frame B to the middle bay",
            )
            .await
        },
    );
    walk_two(&s, s4, s5, frame_ends(wait_a), "team 2 up to upright_a").await;
    let was = where_is(&w, crew_mb);
    let got = s4.act("part:put", crew_mb, into_slot(bm, ua)).await;
    refused(
        &got,
        "slot.occupied",
        "team 2 puts its frame in upright_a, where team 1's frame stands",
    );
    assert_eq!(
        where_is(&w, ma).0,
        Some(bm),
        "frame A still in the middle bay"
    );
    assert_eq!(
        where_is(&w, mb).0,
        Some(crew_mb),
        "team 2's frame still rides its crew"
    );
    assert_eq!(where_is(&w, crew_mb), was, "and nothing moved");
    // Team 2 brings its frame round the bay ([`frame_legs`]) to `upright_b`, while Soul 3 stands where frame B's west
    // column would be.
    let column = v3(m_b.x - 572_000, 0, m_b.z);
    let ((), got) = tokio::join!(
        walk_two(&s, s4, s5, frame_ends(m_b), "team 2 round frame A"),
        s3.act("eden:walk", g, to_point(column)),
    );
    assert_eq!(got.kind, 1, "Soul 3 to upright_b: {got:?}");
    let was = where_is(&w, crew_mb);
    let got = s4.act("part:put", crew_mb, into_slot(bm, ub)).await;
    refused(
        &got,
        "site.occupied",
        "team 2 puts its frame in upright_b, where Soul 3 stands",
    );
    assert_eq!(
        where_is(&w, mb).0,
        Some(crew_mb),
        "team 2's frame still rides its crew"
    );
    assert_eq!(where_is(&w, crew_mb), was, "and nothing moved");
    // Soul 3 steps out of the bay to the west; team 2's frame goes in, and team 2 stays to hold it.
    let got = s3
        .act(
            "eden:walk",
            g,
            to_point(v3(m_b.x - 3_000_000, 0, m_b.z + 2_000_000)),
        )
        .await;
    assert_eq!(got.kind, 1, "Soul 3 steps out: {got:?}");
    let got = put_part(s4, crew_mb, into_slot(bm, ub)).await;
    println!("team 2 seats frame B in the middle bay, Soul 3 gone: {got:?}");
    assert_eq!(got.kind, 1, "frame B seated, team 2 holding it");
    // The beams by Souls 3 and 6, each joined to both frames; then the holders let go.
    beam_in(
        &s,
        s3,
        s6,
        beam[0],
        bm,
        ll,
        m_l,
        "Souls 3 and 6 seat beam 1 in the middle bay",
    )
    .await;
    beam_in(
        &s,
        s3,
        s6,
        beam[1],
        bm,
        lr,
        m_r,
        "Souls 3 and 6 seat beam 2 in the middle bay",
    )
    .await;
    let_go(s1, s2, crew_ma, "team 1 lets go of frame A").await;
    let_go(s4, s5, crew_mb, "team 2 lets go of frame B").await;
    stands(&w, bm, "middle");

    // The east bay: team 2 its frame A, Souls 3 and 6 its frame B (each crew of two holding its frame), team 1 its
    // beams, all from the east yard.
    let crew_ea = carry_in(
        &s,
        s4,
        s5,
        ea,
        frame_ends,
        &[e_a],
        into_slot(be, ua),
        "team 2 seats frame A in the east bay and holds it",
    )
    .await;
    let crew_eb = carry_in(
        &s,
        s3,
        s6,
        eb,
        frame_ends,
        &[v3(e_b.x + 3_000_000, 0, e_b.z), e_b],
        into_slot(be, ub),
        "Souls 3 and 6 seat frame B in the east bay and hold it",
    )
    .await;
    beam_in(
        &s,
        s1,
        s2,
        beam[4],
        be,
        lr,
        e_r,
        "team 1 seats beam 5 in the east bay",
    )
    .await;
    beam_in(
        &s,
        s1,
        s2,
        beam[5],
        be,
        ll,
        e_l,
        "team 1 seats beam 6 in the east bay",
    )
    .await;
    let_go(s4, s5, crew_ea, "team 2 lets go of east frame A").await;
    let_go(s3, s6, crew_eb, "Souls 3 and 6 let go of east frame B").await;
    stands(&w, be, "east");

    // The west bay: team 1 its frame A, Souls 3 and 6 its frame B, team 2 its beams, all from the west yard.
    let crew_wa = carry_in(
        &s,
        s1,
        s2,
        wa,
        frame_ends,
        &[w_a],
        into_slot(bw, ua),
        "team 1 seats frame A in the west bay and holds it",
    )
    .await;
    let crew_wb = carry_in(
        &s,
        s3,
        s6,
        wb,
        frame_ends,
        &[v3(w_b.x - 3_000_000, 0, w_b.z), w_b],
        into_slot(bw, ub),
        "Souls 3 and 6 seat frame B in the west bay and hold it",
    )
    .await;
    beam_in(
        &s,
        s4,
        s5,
        beam[2],
        bw,
        ll,
        w_l,
        "team 2 seats beam 3 in the west bay",
    )
    .await;
    beam_in(
        &s,
        s4,
        s5,
        beam[3],
        bw,
        lr,
        w_r,
        "team 2 seats beam 4 in the west bay",
    )
    .await;
    let_go(s1, s2, crew_wa, "team 1 lets go of west frame A").await;
    let_go(s3, s6, crew_wb, "Souls 3 and 6 let go of west frame B").await;
    for (bay, name) in [(bw, "west"), (bm, "middle"), (be, "east")] {
        stands(&w, bay, name);
    }

    // Take down, in reverse. The west bay: team 1 holds its frame A and Souls 3 and 6 its frame B again, from behind
    // their posts; team 2 takes its beams out and lays each where it lay; then each hold crew takes its frame home.
    let hold_wa = hold_two(&s, s1, s2, wa, w_a, -1, "team 1 holds west frame A again").await;
    let hold_wb = hold_two(
        &s,
        s3,
        s6,
        wb,
        w_b,
        1,
        "Souls 3 and 6 hold west frame B again",
    )
    .await;
    beam_out(
        &s,
        s4,
        s5,
        beam[3],
        w_r,
        home(9),
        "team 2 takes beam 4 out of the west bay",
    )
    .await;
    beam_out(
        &s,
        s4,
        s5,
        beam[2],
        w_l,
        home(8),
        "team 2 takes beam 3 out of the west bay",
    )
    .await;
    frame_home(
        &s,
        s3,
        s6,
        hold_wb,
        wb,
        (stand_w2, 1, home(3)),
        "Souls 3 and 6 take west frame B home",
    )
    .await;
    frame_home(
        &s,
        s1,
        s2,
        hold_wa,
        wa,
        (stand, 2, home(2)),
        "team 1 takes west frame A home",
    )
    .await;
    // The east bay: team 2 holds its frame A, Souls 3 and 6 its frame B; team 1 takes its beams out.
    let hold_ea = hold_two(&s, s4, s5, ea, e_a, -1, "team 2 holds east frame A again").await;
    let hold_eb = hold_two(
        &s,
        s3,
        s6,
        eb,
        e_b,
        1,
        "Souls 3 and 6 hold east frame B again",
    )
    .await;
    beam_out(
        &s,
        s1,
        s2,
        beam[5],
        e_l,
        home(11),
        "team 1 takes beam 6 out of the east bay",
    )
    .await;
    beam_out(
        &s,
        s1,
        s2,
        beam[4],
        e_r,
        home(10),
        "team 1 takes beam 5 out of the east bay",
    )
    .await;
    frame_home(
        &s,
        s3,
        s6,
        hold_eb,
        eb,
        (stand_e2, 1, home(5)),
        "Souls 3 and 6 take east frame B home",
    )
    .await;
    frame_home(
        &s,
        s4,
        s5,
        hold_ea,
        ea,
        (stand_e, 2, home(4)),
        "team 2 takes east frame A home",
    )
    .await;
    // The middle bay: team 1 holds its frame A and team 2 its frame B; Souls 3 and 6 take its beams out; then each
    // team takes its frame home, round the bays it passes ([`frame_home`], #5441).
    {
        let hold_ma = hold_two(&s, s1, s2, ma, m_a, -1, "team 1 holds frame A again").await;
        let hold_mb = hold_two(&s, s4, s5, mb, m_b, 1, "team 2 holds frame B again").await;
        beam_out(
            &s,
            s3,
            s6,
            beam[1],
            m_r,
            home(7),
            "Souls 3 and 6 take beam 2 out of the middle bay",
        )
        .await;
        let what = "Souls 3 and 6 take beam 1 out of the middle bay";
        if !beam_one_out(&s, &socket, &d, (&mut *s3, &mut *s6), beam[0], (m_l, home(6)), lead, w.souls.get(6).copied(), what).await {
            return;
        }
        frame_home(
            &s,
            s1,
            s2,
            hold_ma,
            ma,
            (stand, 1, home(0)),
            "team 1 takes frame A home",
        )
        .await;
        frame_home(
            &s,
            s4,
            s5,
            hold_mb,
            mb,
            (stand_e, 1, home(1)),
            "team 2 takes frame B home",
        )
        .await;
    }

    // Every part where it started, under its id; every node of the world as built still there; the log replays.
    for (p, was) in parts.iter().zip(&start) {
        let now = where_is(&w, *p);
        println!(
            "part {}: was in {:?} slot {:?} at ({}, {}) mm, now in {:?} slot {:?} at ({}, {}) mm",
            p.counter(),
            was.0.map(|i| i.counter()),
            was.1,
            was.2.x / 1000,
            was.2.z / 1000,
            now.0.map(|i| i.counter()),
            now.1,
            now.2.x / 1000,
            now.2.z / 1000
        );
        assert_eq!((now.0, now.1), (was.0, was.1), "back where it started");
        let off =
            (i128::from(now.2.x - was.2.x).pow(2) + i128::from(now.2.z - was.2.z).pow(2)).isqrt();
        assert!(off < 5_000, "within 5 mm of where it lay: {off} µm");
    }
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let missing: Vec<Id> = built
        .iter()
        .filter(|id| t.handle(**id).is_none())
        .copied()
        .collect();
    assert!(
        missing.is_empty(),
        "every node as built is still there: {missing:?}"
    );
    println!(
        "{} nodes as built, all still there; the log replays to here",
        built.len()
    );
}

/// The last `a4` world's spare Soul: where it starts and waits, the points it goes by, the control and the point it
/// reads (µm). Set before the run (#5625), and never changed to get a reading. The point is 328 mm past the edge at
/// x = 61.938 and 404 mm from the old beam's other side, so a body stopped by that edge is the nearer one.
const SPARE: [(i64, i64); 5] = [
    (71_000_000, -34_000_000),
    (66_000_000, -33_000_000),
    (62_750_000, -27_500_000),
    (62_750_000, -24_894_000),
    (62_238_000, -24_894_000),
];
const SPARE_POINT: (i64, i64) = (61_610_000, -24_894_000);
/// The nearest the spare Soul may be to any other body, on its walks and at their ends, mm.
const SPARE_CLEAR: i64 = 1_500;

/// How near `p` is to the straight line from `a` to `b` on the plan, mm.
fn near_line(p: Vec3, (a, b): (Vec3, Vec3)) -> i64 {
    let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
    let (px, pz) = ((p.x - a.x) as f64, (p.z - a.z) as f64);
    let t = ((px * dx + pz * dz) / (dx * dx + dz * dz).max(1.0)).clamp(0.0, 1.0);
    ((px - t * dx).hypot(pz - t * dz) / 1e3) as i64
}

/// Known answers for [`near_line`] and [`nearest_on_the_way`]'s distances.
#[test]
fn known_how_near_a_line_is() {
    let line = (v3(0, 0, 0), v3(4_000_000, 0, 0));
    assert_eq!(near_line(v3(2_000_000, 0, 1_500_000), line), 1_500);
    assert_eq!(near_line(v3(-3_000_000, 0, 4_000_000), line), 5_000);
    assert_eq!(near_line(v3(7_000_000, 0, -4_000_000), line), 5_000);
    assert_eq!(
        near_line(v3(3_000_000, 0, 4_000_000), (line.0, line.0)),
        5_000
    );
}

/// The nearest body `who` came to another of `others` in any logged part from part `mark` on (mm), by every body's last
/// row so far, and which. None when `who` has no row from there on.
fn nearest_on_the_way(w: &Seeded, who: Id, others: &[Id], mark: usize) -> Option<(i64, Id)> {
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut least: Option<(i64, Id)> = None;
    for (k, p) in all_parts(w).iter().enumerate() {
        let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) else {
            continue;
        };
        let rows: Vec<_> = rows.iter().filter_map(worldd::bodies::read_row).collect();
        at.extend(rows.iter().map(|(b, pose, _)| (*b, pose.position)));
        if k < mark || !rows.iter().any(|(b, ..)| *b == who) {
            continue;
        }
        for o in others.iter().filter(|o| **o != who) {
            if let Some(p) = at.get(o) {
                let d = apart_mm(at[&who], *p);
                if least.is_none_or(|(l, _)| d < l) {
                    least = Some((d, *o));
                }
            }
        }
    }
    least
}

/// The next end of an intent on `s`, as [`socket_end`] reads it, or none when the socket gives none in its time.
fn end_or_none(s: &mut UnixStream) -> Option<Got> {
    loop {
        let mut len = [0u8; 4];
        s.read_exact(&mut len).ok()?;
        let mut frame = vec![0u8; u32::from_be_bytes(len) as usize];
        s.read_exact(&mut frame).ok()?;
        let got = read_answer(&decode(&frame).ok()?.value);
        if got.kind != 3 {
            return Some(got);
        }
    }
}

impl Crew {
    /// The crew's node as the running world holds it, at rest: two live syncs in a row agree to the µm and it doesn't
    /// move. None after 30 s.
    fn node(&self) -> Option<Vec3> {
        let t0 = Instant::now();
        let mut last = None;
        while t0.elapsed() < Duration::from_secs(30) {
            let now = (live(&self.socket, &[self.crew]).get(&self.crew))
                .filter(|(_, moves)| !moves)
                .map(|(p, _)| *p);
            if now.is_some() && now == last {
                return now;
            }
            last = now;
            std::thread::sleep(Duration::from_millis(600));
        }
        None
    }

    /// Every body there is, by its Soul's link: the carriers first.
    fn everyone(&self) -> Vec<Id> {
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let mut out = self.bodies.to_vec();
        for s in &self.w.souls {
            let body = (t.links_at(*s).iter())
                .filter(|e| t.ty(e).as_str() == "souls:body-of")
                .find_map(|e| Some(t.link(e.link)?.1[0]));
            out.extend(body.filter(|b| !self.bodies.contains(b)));
        }
        out
    }

    /// Prints every walk's end from part `mark` on and what the world said of a body. True only when that can be read
    /// and the world moved none of `ids`.
    fn no_move_since(&self, mark: usize, ids: &[Id], what: &str) -> bool {
        ends_since(&self.w, mark, what);
        let effects: Vec<_> = (all_parts(&self.w).into_iter().skip(mark))
            .flat_map(|p| p.effects)
            .collect();
        match world_said(effects.iter(), ids) {
            Ok(told) => {
                for s in &told {
                    say!("  THE WORLD said (a move: {}): {}", s.moves, s.text);
                }
                !told.iter().any(|s| s.moves)
            }
            Err(e) => {
                say!("  THE WORLD's entries can't be read, so nothing counts: {e}");
                false
            }
        }
    }

    /// Spare Soul `soul` reads the live ground at [`SPARE_POINT`], by the rule in #5625, then goes back to where it
    /// waits. It only says what happened: a reading that doesn't count is never tried again.
    fn spare_reads(&self, soul: Id) {
        let others = self.everyone();
        let feet = at_rest(&self.w, &self.socket, &others);
        let way = SPARE.map(|(x, z)| v3(x, 0, z));
        let point = v3(SPARE_POINT.0, 0, SPARE_POINT.1);
        let mut path = way.to_vec();
        path.push(point);
        for (leg, ends) in path.windows(2).enumerate() {
            let near: Vec<i64> = (feet.iter())
                .map(|p| near_line(*p, (ends[0], ends[1])))
                .collect();
            say!("SPARE leg {leg}, {ends:?}: its straight line is this near each body (mm): {near:?}");
            if near.iter().any(|mm| *mm < SPARE_CLEAR) {
                say!("VERDICT SPARE: NO READING: a leg is nearer than 1.5 m to a body; nothing was walked");
                return;
            }
        }
        let mut hand = Hand::new(&self.socket, &self.w, soul);
        let mut from = way[0];
        // One walk: where it ended and how far off, and whether it counts. None when it wasn't sent, or had no answer.
        // Before each, everyone's live place against the straight line it is about to walk.
        let mut walk = |to: Vec3, what: &str| -> Option<(i64, bool)> {
            let live = at_rest(&self.w, &self.socket, &others);
            let near: Vec<i64> = (live.iter()).map(|p| near_line(*p, (from, to))).collect();
            say!("SPARE before {what}, from {from:?} to {to:?}: its straight line is this near each body now (mm): {near:?}");
            if near.iter().any(|mm| *mm < SPARE_CLEAR) {
                say!("VERDICT SPARE: {what}: NOT SENT: nearer than 1.5 m to a body");
                return None;
            }
            let mark = all_parts(&self.w).len();
            hand.walk_to(self.g, to);
            let got = end_or_none(&mut hand.s);
            say!("SPARE {what}, sent to {to:?}: {got:?}");
            got?;
            let body = body_of(&self.w, soul);
            let mut all = others.clone();
            all.push(body);
            let now = at_rest(&self.w, &self.socket, &all);
            from = now[others.len()];
            let end = now[others.len()];
            let still = now[..others.len()] == feet[..];
            let quiet = self.no_move_since(mark, &all, what);
            let near = nearest_on_the_way(&self.w, body, &others, mark);
            let end_near = feet.iter().map(|p| apart_mm(end, *p)).min().unwrap();
            let clear = end_near >= SPARE_CLEAR && near.is_none_or(|(mm, _)| mm >= SPARE_CLEAR);
            say!(
                "SPARE {what}: at rest at {end:?}, {} mm off; nearest to a body on the way {:?}, at its end {end_near} mm; the others are where they were: {still}; no move by the world: {quiet}; counts: {}",
                apart_mm(end, to),
                near.map(|(mm, b)| (mm, show(b))),
                still && quiet && clear
            );
            Some((apart_mm(end, to), still && quiet && clear))
        };
        let mut reached = 0;
        let mut open = true;
        for (n, to) in way.iter().enumerate().skip(1) {
            let what = if n + 1 == way.len() {
                "to the control"
            } else {
                "on its way"
            };
            let got = walk(*to, what);
            if !matches!(got, Some((off, true)) if off <= 200) {
                say!("VERDICT SPARE: NO READING: {what}, to {to:?}, gave {got:?} (mm off, counts)");
                open = false;
                if got.is_none() {
                    say!("SPARE: not sent or no answer, so it stays where it is");
                    return;
                }
                break;
            }
            reached = n;
        }
        if open {
            let got = walk(point, "to the point");
            let reading = match got {
                Some((off, true)) if off <= 200 => "OPEN",
                Some((off, true)) if off >= 300 => "SHUT",
                Some((_, true)) => "NEITHER (between 200 and 300 mm)",
                _ => "NO READING: it doesn't count",
            };
            say!("VERDICT SPARE: the control is open; the point: {reading} {got:?} (mm off, counts)");
            if got.is_none() {
                return;
            }
        }
        // Back by the points it came by, the control aside, to where it waits.
        for to in way[..=reached.min(way.len() - 2)].iter().rev() {
            if walk(*to, "going back").is_none() {
                say!("SPARE: not sent or no answer, so it stays where it is");
                return;
            }
        }
    }

    /// Whether the crew is out by #5625's rule: its node is within 50 mm of `to`, it still holds its part, the world has
    /// moved nobody since part `mark`, and nobody but the carriers is elsewhere than at `before` (`ids`, the carriers
    /// first). `done` isn't enough.
    fn is_out(
        &self,
        to: Vec3,
        (ids, before): (&[Id], &[Vec3]),
        mark: usize,
        (read, done): (bool, Option<bool>),
        what: &str,
    ) -> bool {
        let now = at_rest(&self.w, &self.socket, ids);
        let others = now[2..] == before[2..];
        let quiet = self.no_move_since(mark, ids, what);
        let node = self.node();
        let off = node.map(|p| apart_mm(p, to));
        let holds = where_is(&self.w, self.part).0 == Some(self.crew);
        let out = read && done != Some(false) && quiet && others && holds && off.is_some_and(|mm| mm <= 50);
        say!(
            "VERDICT {what}: OUT: {out}: its last walk was done (none: its own lines say): {done:?}; the crew's node {node:?} is {off:?} mm from {to:?} (its reader's known answer passed: {read}); it holds its part: {holds}; no move by the world: {quiet}; nobody but the carriers is elsewhere: {others}; the carriers: {:?}",
            &now[..2]
        );
        out
    }

    /// The last `a4` world, from its first hold-up (its folder already copied), by the order and rules in #5625: the
    /// spare Soul's reading; the front's `carry to` to the first named point and then the back's to the second, for up
    /// to 3 rounds each; then the ways out, until one gets the crew out. It only says what happened.
    fn after_held(&mut self, held: Got, began: [Vec3; 2], goal: Vec3, spare: Id) {
        let reading = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            self.spare_reads(spare);
        }));
        if reading.is_err() {
            say!("VERDICT SPARE: NO READING: it stopped with the failure above; the next step goes on");
        }
        let at = self.stop("after the spare Soul, before the first carry");
        let middle = |a: Vec3, b: Vec3| v3((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
        // The node's reader on a known case: at a hold-up, a crew of two's node is midway between its two carriers.
        let node = self.node();
        let read = node.is_some_and(|p| apart_mm(p, middle(at[0], at[1])) <= 1);
        say!(
            "KNOWN: the crew's node by the live sync {node:?}, midway between its carriers {:?}: {read}",
            middle(at[0], at[1])
        );
        if !read {
            say!("VERDICT: the crew's node can't be read, so nothing below can be called out: the first carry that is done ends this");
        }
        let metres = |p: Vec3| format!("{:.3},{:.3}", p.x as f64 / 1e6, p.z as f64 / 1e6);
        let ids = self.everyone();
        let mut last = held;
        for (k, point) in [(0, 0), (1, 1)] {
            for round in 1..=3 {
                let Some((_, next)) = last.detail.split_once("next: carry to ") else {
                    say!("NO NEXT to follow: {} {} {}", last.kind, last.reason, last.detail);
                    break;
                };
                let points: Vec<String> = (next.split(", then on").next().unwrap())
                    .split(" or ")
                    .filter_map(|p| p.split_whitespace().last().map(str::to_owned))
                    .collect();
                let Some(to) = points.get(point).cloned() else {
                    say!("NO such point: it names {points:?}");
                    break;
                };
                let n: Vec<i64> = (to.split(','))
                    .map(|v| (v.parse::<f64>().unwrap() * 1e6).round() as i64)
                    .collect();
                let what = format!(
                    "round {round}, the {}'s client `carry to` {to} (point {point} of {points:?})",
                    WHO[k]
                );
                say!("FOLLOWING {what}");
                let before = at_rest(&self.w, &self.socket, &ids);
                let mark = all_parts(&self.w).len();
                let got = self.carry_to(k, &to);
                let target = v3(n[0], 0, n[1]);
                let all = (&ids[..], &before[..]);
                let done = got.kind == 1;
                if self.is_out(target, all, mark, (read, Some(done)), &what) {
                    let mark = all_parts(&self.w).len();
                    let before = at_rest(&self.w, &self.socket, &ids);
                    let on = self.carry_to(k, &metres(goal));
                    say!("THE CARRY ON to {}: {} {} {}", metres(goal), on.kind, on.reason, on.detail);
                    let all = (&ids[..], &before[..]);
                    let there = self.is_out(
                        goal,
                        all,
                        mark,
                        (read, Some(on.kind == 1)),
                        "the carry on, sent once",
                    );
                    say!("VERDICT: OUT by its named next: {what}; the carry on got there: {there}; nothing after that was tried");
                    return;
                }
                if done && !read {
                    say!("VERDICT: NO RESULT for out: {what} was done, and the crew's node can't be read: STOP, and it goes to the coordinator");
                    return;
                }
                if done {
                    // Done, but not out: there's no new next, so this sender's rounds end.
                    say!("DONE BUT NOT OUT: {what}: no new next to follow");
                    break;
                }
                last = got;
            }
        }
        for way in [WayOut::Back, WayOut::Round, WayOut::SetDown, WayOut::Leave] {
            let what = format!("the way out {way:?}, by the back");
            let before = at_rest(&self.w, &self.socket, &ids);
            let mark = all_parts(&self.w).len();
            let round = [v3(61 * M, 0, -31 * M), v3(52 * M, 0, -31 * M), goal];
            let target = match way {
                WayOut::Back => middle(began[0], began[1]),
                _ => goal,
            };
            self.way_out(way, 1, began, &round);
            let holding = where_is(&self.w, self.part).0 == Some(self.crew);
            if matches!(way, WayOut::SetDown | WayOut::Leave) {
                // Records only: neither is ever "out", and after one that worked there's no hold-up to leave.
                let now = at_rest(&self.w, &self.socket, &ids);
                let quiet = self.no_move_since(mark, &ids, &what);
                say!(
                    "VERDICT {what}: a record only: it holds its part: {holding}; no move by the world: {quiet}; the front is {} mm and the back {} mm from where they were",
                    apart_mm(now[0], before[0]),
                    apart_mm(now[1], before[1])
                );
                if !holding {
                    break;
                }
                continue;
            }
            // Its walks' answers are printed by the way out itself; the node's place says whether it got there.
            let all = (&ids[..], &before[..]);
            if self.is_out(target, all, mark, (read, None), &what) {
                say!("VERDICT: OUT by {what}; nothing after that was tried");
                return;
            }
        }
        say!("VERDICT: NOT OUT by anything tried: STOP, and it goes to the coordinator");
    }
}

/// The last `a4` world (#5625): the back leads beam 1's carry, with a seventh Soul that has no body until it walks.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_last_the_back_leads_beam_one() {
    known_the_body_the_world_moved_is_the_one_its_entry_is_on();
    known_how_near_a_line_is();
    a4_whole("hal", 1, 7).await;
}

/// `a4`, the back leading beam 1's carry: it only says what happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_whole_the_back_leads_beam_one() {
    a4_whole("hab", 1, 6).await;
}

/// `a4`, the front leading beam 1's carry: it only says what happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_whole_the_front_leads_beam_one() {
    a4_whole("haf", 0, 6).await;
}

/// What the world said of a body in an entry of its own (`worldd::unstick`), and whether it moved it.
struct Said {
    body: Id,
    moves: bool,
    text: String,
}

/// Every such entry of `effects` about one of `bodies`. Copied from #5612's `step_out.rs` at 9c4592a7b, which says why
/// each field: the body moved is field 3 of a step aside and field 1 of a walk-out or a restart, and is always the
/// entry's own node, or it is an error. A make-way and a shoulder turn move nobody: they are only said.
fn world_said<'a>(
    effects: impl Iterator<Item = &'a replica::effects::Effect>,
    bodies: &[Id],
) -> Result<Vec<Said>, String> {
    let mut out = Vec::new();
    for e in effects {
        for ev in e.events.iter().flatten() {
            let name = ev.name.as_str();
            let (field, moves) = match name {
                "souls:step-aside" => (3, true),
                "souls:walk-out" | "souls:walked-out" | "souls:restarted" => (1, true),
                "souls:make-way" => (3, false),
                "souls:shoulder-turn" => (1, false),
                _ => continue,
            };
            let body = ev.fields.get(&field);
            let body = body.and_then(|v| replica::effects::read_id(v).ok());
            let Some(body) = body else {
                return Err(format!("{name} names no body: {:?}", ev.fields));
            };
            let on = e.envelope.node;
            if moves && body != on {
                return Err(format!("{name} of {} is on {}", show(body), show(on)));
            }
            if bodies.contains(&body) {
                let (at, b) = (e.envelope.sequence, show(body));
                let text = format!("{name} of {b}, entry {at}: {:?}", ev.fields);
                out.push(Said { body, moves, text });
            }
        }
    }
    Ok(out)
}

/// Known answers for [`world_said`], in the entries the engine itself writes: copied with it.
#[test]
fn known_the_body_the_world_moved_is_the_one_its_entry_is_on() {
    use sim::unstick::{Record, Rung};
    use worldd::unstick::{entry, restarted, stepped_aside};
    let id = |n| Id::new(Scope([0x56; 16]), n).unwrap();
    let (walker, moved, ground) = (id(1), id(2), id(3));
    let (from, to) = (v3(1, 0, 2), v3(3, 0, 4));
    let of = |e: &replica::effects::Effect, body: Id| {
        let said = world_said([e].into_iter(), &[body])?;
        Ok::<_, String>(said.iter().map(|s| (s.body, s.moves)).collect::<Vec<_>>())
    };
    let mut aside = stepped_aside(5, walker, moved, ground, from, to);
    assert_eq!(of(&aside, moved), Ok(vec![(moved, true)]));
    assert_eq!(of(&aside, walker), Ok(vec![]), "the walker was not moved");
    aside.envelope.node = walker;
    assert!(of(&aside, moved).is_err() && of(&aside, walker).is_err());
    let rung = |rung| {
        let (who, order) = (walker, ground);
        entry(&Record {
            at: 5,
            who,
            order,
            rung,
        })
    };
    let node = ground;
    for out in [Rung::WalkOut { node, from, to }, Rung::WalkedOut { at: to }] {
        let mut out = rung(out);
        assert_eq!(of(&out, walker), Ok(vec![(walker, true)]));
        assert_eq!(of(&out, moved), Ok(vec![]));
        out.envelope.node = moved;
        assert!(of(&out, walker).is_err() && of(&out, moved).is_err());
    }
    let mut again = restarted(5, moved, "resume-placed", ground, from, to);
    assert_eq!(of(&again, moved), Ok(vec![(moved, true)]));
    again.envelope.node = walker;
    assert!(of(&again, moved).is_err());
    let way = rung(Rung::MakeWay { to: moved });
    assert_eq!(of(&way, moved), Ok(vec![(moved, false)]));
    assert_eq!(of(&way, walker), Ok(vec![]));
    let turn = rung(Rung::Shoulder);
    assert_eq!(of(&turn, walker), Ok(vec![(walker, false)]));
    assert_eq!(of(&rung(Rung::Reroute), walker), Ok(vec![]));
}

/// Prints every walk that ended from part `mark` on, with its end's word (field 2), how far off its point it was (7)
/// and the other body it names (11), and every event the world itself is the actor of. A walk refused or stopped has
/// neither field.
fn ends_since(w: &Seeded, mark: usize, what: &str) {
    let mut world: BTreeMap<String, usize> = BTreeMap::new();
    for (k, p) in all_parts(w).iter().enumerate().skip(mark) {
        for e in &p.effects {
            for ev in e.events.iter().flatten() {
                let name = ev.name.as_str();
                if e.envelope.actor == Actor::World {
                    *world.entry(name.to_owned()).or_default() += 1;
                }
                if name == answers::MOVE_ENDED {
                    let f = |n: u64| ev.fields.get(&n).map_or("none".to_owned(), said);
                    say!(
                        "  ENDED {what}: part {k}, entry {}: {} {}, field 7 {}, field 11 {} (9 {}, 10 {})",
                        e.envelope.sequence,
                        f(1),
                        f(2),
                        f(7),
                        f(11),
                        f(9),
                        f(10)
                    );
                }
            }
        }
    }
    say!("  EVENTS the world itself acted in, {what}: {world:?}");
}

/// The end of `s`'s last intent, as [`GwSoul::end`] reads it, or none after `secs`, where that fails at 30 s.
async fn ended_in(s: &mut GwSoul, secs: u64) -> Option<Got> {
    let until = tokio::time::Instant::now() + Duration::from_secs(secs);
    loop {
        let m = tokio::time::timeout_at(until, s.ws.next()).await.ok()?;
        let Message::Binary(b) = m.expect("the socket is open").expect("a message") else {
            continue;
        };
        let v = decode(&b).unwrap().value;
        let Value::Map(f) = &v else { continue };
        let Some(Value::Map(a)) = f.get(&2) else {
            continue;
        };
        if a.get(&2) == Some(&Value::Uint(s.sequence))
            && matches!(a.get(&3), Some(Value::Uint(1 | 2)))
        {
            return Some(read_answer(&v));
        }
    }
}

/// Soul 4's walk to hold the middle bay's frame B, from the kept base: in both pair starts it was refused
/// `walk.stopped-short`. When it is again, Soul 4 follows its next, then walks off: the walks, their order and what
/// counts are the coordinator's, in #5625. It only says what happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_soul_four_follows_its_next() {
    known_the_body_the_world_moved_is_the_one_its_entry_is_on();
    let (w, socket, _served, b, mut souls) = a4_west_down("h4").await;
    let [_, _, _, s4, s5, _, _] = &mut souls[..] else {
        unreachable!()
    };
    let [_, [_, m_b, _, _], _] = b.at;
    // `hold_two`'s points and its `walk_two`, which is one leg for two with no crew: both walks sent, then both ended.
    let to = (
        v3(m_b.x + 571_500, 0, m_b.z + 388_000),
        v3(m_b.x - 571_500, 0, m_b.z + 388_000),
    );
    let legs = frame_legs(crew_now(&w, s4.soul, s5.soul), to);
    assert_eq!(legs, [to], "NO RESULT: not the one leg of both pair starts");
    s4.send("eden:walk", b.g, to_point(to.0)).await;
    s5.send("eden:walk", b.g, to_point(to.1)).await;
    let (got, other) = (s4.end().await, s5.end().await);
    say!("Soul 4, sent to {:?}: {got:?}", to.0);
    say!("Soul 5, sent to {:?}: {other:?}", to.1);

    let (four, five) = (body_of(&w, s4.soul), body_of(&w, s5.soul));
    let mut ids = vec![four, five];
    for soul in &w.souls[..6] {
        let body = body_of(&w, *soul);
        if !ids.contains(&body) {
            ids.push(body);
        }
    }
    let at = at_rest(&w, &socket, &ids);
    say!(
        "at rest, by the checked reader (Soul 4, Soul 5, then Souls 1, 2, 3 and 6): {:?}",
        ids.iter()
            .zip(&at)
            .map(|(i, p)| (show(*i), *p))
            .collect::<Vec<_>>()
    );
    let parts = all_parts(&w);
    let began = (parts.iter().rposition(|p| {
        p.effects.iter().any(|e| {
            e.events.iter().flatten().any(|ev| {
                ev.name.as_str() == answers::MOVE_STARTED
                    && ev.fields.get(&1) == Some(&four.to_value())
            })
        })
    }))
    .expect("Soul 4's walk started");
    ends_since(&w, began, "the two walks to frame B");
    let (stop, beside) = (at[0], at[1]);
    for (who, p, point) in [("Soul 4", stop, to.0), ("Soul 5", beside, to.1)] {
        say!(
            "{who} stands at {p:?}: {} mm from its point, {} mm from frame B's middle {m_b:?}; the two stand {} mm apart",
            apart_mm(p, point),
            apart_mm(p, m_b),
            apart_mm(stop, beside)
        );
    }
    if got.reason != "walk.stopped-short" {
        say!(
            "VERDICT: not reached in 1 start: Soul 4's walk: {} {}",
            got.kind,
            got.reason
        );
        return;
    }
    say!(
        "VERDICT: reached: Soul 4's walk was refused {}; it stopped {} mm from where it did in both pair starts",
        got.reason,
        apart_mm(stop, v3(64_935_878, 0, -21_814_996))
    );
    {
        let (copy, rules) = served_copy(&w);
        let mut whole = committed_town(&copy, rules, b.g);
        for (what, p) in [
            ("Soul 4's point", to.0),
            ("Soul 5's point", to.1),
            ("where Soul 4 stopped", stop),
            ("where Soul 5 stopped", beside),
        ] {
            say!(
                "GROUND {what} {p:?}: built whole (NOT the engine, and not the running ground), it holds a body there: {}; boxes within 1.5 m in the world's tree: {:?}",
                holds(&mut whole, b.g, p),
                solids_within(copy.tree(), b.g, p, 1_500_000)
            );
        }
    }
    let way = way(&w, four, began);
    say!(
        "Soul 4's way there, {} rows (mm): {:?}",
        way.len(),
        way.iter()
            .map(|p| [p.x / 1000, p.z / 1000])
            .collect::<Vec<_>>()
    );
    // 1 m back along its logged rows.
    let (mut back, mut left) = (stop, 1e6f64);
    for p in way.iter().rev() {
        let (dx, dz) = ((p.x - back.x) as f64, (p.z - back.z) as f64);
        let l = dx.hypot(dz);
        if l >= left {
            back = v3(
                back.x + (dx / l * left) as i64,
                0,
                back.z + (dz / l * left) as i64,
            );
            left = 0.0;
            break;
        }
        (back, left) = (*p, left - l);
    }
    say!("1 m back along its way: {back:?}; {left} µm of the 1 m left over");
    // Left of the straight line from its way's first row to where it stopped, beside the point it was sent to.
    let (dx, dz) = (
        (stop.x - way[0].x) as f64,
        (stop.z - way[0].z) as f64,
    );
    let l = dx.hypot(dz);
    let side = |m: f64| {
        v3(
            to.0.x + (dz / l * m) as i64,
            0,
            to.0.z - (dx / l * m) as i64,
        )
    };
    // North is -z, as in #5623. A compass walk is from where Soul 4 then is.
    let walks = [
        ("next: walk there again", Some(to.0), [0, 0]),
        ("next: 0.5 m left of its point", Some(side(5e5)), [0, 0]),
        ("next: 0.5 m right of its point", Some(side(-5e5)), [0, 0]),
        ("1 m SW", None, [-707_000, 707_000]),
        ("1 m SE", None, [707_000, 707_000]),
        ("1 m NW", None, [-707_000, -707_000]),
        ("1 m NE", None, [707_000, -707_000]),
        ("1 m back along its way there", Some(back), [0, 0]),
    ];
    let (mut now, mut counted) = (at, Vec::new());
    let since_stop = parts.len();
    for (what, point, [x, z]) in walks {
        let from = now[0];
        let point = point.unwrap_or(v3(from.x + x, 0, from.z + z));
        let mark = all_parts(&w).len();
        say!(
            "WALK {what}: from {from:?} to {point:?}, {} mm",
            apart_mm(from, point)
        );
        s4.send("eden:walk", b.g, to_point(point)).await;
        let got = ended_in(s4, 90).await;
        say!("  its answer (none: no end in 90 s): {got:?}");
        let got = got.map_or("no answer".to_owned(), |g| format!("{} {}", g.kind, g.reason));
        let then = at_rest(&w, &socket, &ids);
        ends_since(&w, mark, what);
        let effects: Vec<_> = (all_parts(&w).into_iter().skip(mark))
            .flat_map(|p| p.effects)
            .collect();
        let told = world_said(effects.iter(), &ids);
        if let Err(e) = &told {
            say!("  THE WORLD's entries can't be read, so this walk doesn't count: {e}");
        }
        let unread = told.is_err();
        let told = told.unwrap_or_default();
        for s in &told {
            say!("  THE WORLD said (a move: {}): {}", s.moves, s.text);
        }
        let shifted: Vec<String> = (1..ids.len())
            .filter(|k| now[*k] != then[*k])
            .map(|k| format!("{} from {:?} to {:?}", show(ids[k]), now[k], then[k]))
            .collect();
        let (away, stepped) = (apart_mm(then[0], stop), apart_mm(then[0], from));
        let moved = unread || told.iter().any(|s| s.moves);
        let counts = away >= 900 && stepped > 0 && !moved && shifted.is_empty();
        say!(
            "VERDICT {what}: {got}; at rest at {:?}, {} mm from its target, {away} mm from where it stopped, {stepped} mm from where this walk began; a move by the world: {moved}; anyone else who isn't where they were: {shifted:?}; COUNTS: {counts}",
            then[0],
            apart_mm(then[0], point)
        );
        if counts {
            counted.push(what);
        }
        now = then;
    }
    let effects: Vec<_> = (all_parts(&w).into_iter().skip(since_stop))
        .flat_map(|p| p.effects)
        .collect();
    let told = world_said(effects.iter(), &ids).map(|told| {
        let moves = told.into_iter().filter(|s| s.moves);
        moves.map(|s| s.text).collect::<Vec<_>>()
    });
    say!(
        "VERDICT: the walks that left Soul 4 at least 0.9 m from where it stopped: {counted:?} (none: STOP, and it goes to the coordinator); moves by the world of anyone since it stopped: {told:?}"
    );
    say!("after all of them, at rest: {now:?}");
}

impl Crew {
    /// Both carriers' crew walks to `to`, carrier `lead`'s first; the other's is sent only once the log's new bytes
    /// hold that walk's start. Both answers (the leader's first). Who led is read again from the whole log after it;
    /// when that isn't `lead`, this start doesn't count and stops.
    fn lead(&mut self, lead: usize, to: [Vec3; 2], what: &str) -> (Got, Got) {
        let mark = all_parts(&self.w).len();
        let log = self.w.dir.join("log");
        let from = std::fs::metadata(&log).unwrap().len() as usize;
        let (other, g) = (1 - lead, self.g);
        let body = encode(&self.bodies[lead].to_value()).unwrap();
        self.hands[lead].send("eden:walk", g, to_point_at(to[lead]));
        let t0 = Instant::now();
        let has = |b: &[u8], n: &[u8]| b.windows(n.len()).position(|x| x == n);
        loop {
            let bytes = std::fs::read(&log).unwrap();
            let new = &bytes[from.min(bytes.len())..];
            let started = has(new, answers::MOVE_STARTED.as_bytes()).is_some_and(|p| {
                let after = &new[p..new.len().min(p + 200)];
                has(after, &body).is_some()
            });
            if started {
                break;
            }
            assert!(
                t0.elapsed() < Duration::from_secs(10),
                "NO RESULT: the {}'s walk didn't start in 10 s",
                WHO[lead]
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let seen = t0.elapsed().as_millis();
        self.hands[other].send("eden:walk", g, to_point_at(to[other]));
        let second = socket_end(&mut self.hands[other].s);
        let first = socket_end(&mut self.hands[lead].s);
        say!(
            "THE START'S CARRY ({what}): the {}'s walk was in the log after {seen} ms; its answer: {} {} {} | the {}'s: {} {} {}",
            WHO[lead],
            first.kind,
            first.reason,
            first.detail,
            WHO[other],
            second.kind,
            second.reason,
            second.detail
        );
        let led = self.events(mark, what);
        self.ways(mark, what);
        assert_eq!(led, [lead], "NO RESULT: by the log, not the leader chosen");
        (first, second)
    }
}

/// Where `a4` sends the two carriers of beam 1: its end places at its yard.
fn home_ends(b: &Bays) -> [Vec3; 2] {
    let (p, q) = beam_ends(b.home[6]);
    [p, q]
}

/// The `a4`-like start, held up by the back's lead: the crew, the refusal, where it began, and its goal.
async fn a4_held(tag: &str) -> (Crew, Got, [Vec3; 2], Bays, Vec<GwSoul>) {
    let (mut c, b, span, souls) = a4_start(tag).await;
    let began = c.stop("where the carry begins");
    let (got, _) = c.lead(1, home_ends(&b), "the back leads");
    assert_eq!(
        got.reason, "souls:crew-held-up",
        "NO RESULT: this start's crew wasn't held up: {got:?}"
    );
    c.held(&got, 1, span);
    (c, got, began, b, souls)
}

/// The `a4`-like pair, the back leading: it only says what happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_pair_the_back_leads() {
    let (mut c, b, span, _souls) = a4_start("hp1").await;
    let (got, _) = c.lead(1, home_ends(&b), "the back leads");
    if got.reason == "souls:crew-held-up" {
        c.held(&got, 1, span);
    } else {
        c.stop("after the carry");
    }
    say!("PAIR, the back leads: {} {}", got.kind, got.reason);
}

/// The `a4`-like pair, the front leading: it only says what happened.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_pair_the_front_leads() {
    let (mut c, b, span, _souls) = a4_start("hp2").await;
    let (got, _) = c.lead(0, home_ends(&b), "the front leads");
    if got.reason == "souls:crew-held-up" {
        c.held(&got, 0, span);
    } else {
        c.stop("after the carry");
    }
    say!("PAIR, the front leads: {} {}", got.kind, got.reason);
}

async fn a4_follow(tag: &str, (k, point, plain): (usize, usize, bool)) {
    let (mut c, got, _, b, _souls) = a4_held(tag).await;
    let goal = v3(b.home[6].x, 0, b.home[6].z);
    let out = c.follow(got, (goal, home_ends(&b)[k]), (k, point, plain));
    assert!(
        out.is_some(),
        "NOT OUT: the named next didn't get the crew out"
    );
}

macro_rules! a4_tests {
    ($($name:ident: $tag:literal, $k:literal, $point:literal, $plain:literal;)*) => {$(
        #[tokio::test(flavor = "multi_thread")]
        #[ignore = "#5625: a diagnosis, run by name"]
        async fn $name() {
            a4_follow($tag, ($k, $point, $plain)).await;
        }
    )*};
}

a4_tests! {
    a4_next_client_front_first: "hn1", 0, 0, false;
    a4_next_client_front_second: "hn2", 0, 1, false;
    a4_next_client_back_first: "hn3", 1, 0, false;
    a4_next_client_back_second: "hn4", 1, 1, false;
    a4_next_plain_back_first: "hn5", 1, 0, true;
    a4_next_plain_back_second: "hn6", 1, 1, true;
    a4_next_plain_front_first: "hn7", 0, 0, true;
    a4_next_plain_front_second: "hn8", 0, 1, true;
}

/// A way out of a hold-up that its refusal doesn't name. **Records only:** a set-down isn't a safe way out on any
/// build, and leaving sets the load down too.
#[derive(Clone, Copy, Debug)]
enum WayOut {
    Back,
    Round,
    SetDown,
    Leave,
}

impl Crew {
    /// Tries `way` by carrier `k`, from a hold-up: back to where its walk began (a plain crew walk), by the points
    /// `round` (the client's `carry to`, each in turn), a set-down, or both leaving. After a set-down or a leave, each
    /// carrier is sent 2 m straight away from the other, and what it is answered is printed. It only says what happened.
    fn way_out(&mut self, way: WayOut, k: usize, began: [Vec3; 2], round: &[Vec3]) {
        let at = self.stop("before the way out");
        match way {
            WayOut::Back => {
                let got = self.walk(k, to_point_at(began[k]), "back to where it began");
                say!(
                    "WAY OUT {way:?} by the {}: {} {} {}",
                    WHO[k],
                    got.kind,
                    got.reason,
                    got.detail
                );
            }
            WayOut::Round => {
                for p in round {
                    let to = format!("{:.3},{:.3}", p.x as f64 / 1e6, p.z as f64 / 1e6);
                    let got = self.carry_to(k, &to);
                    say!(
                        "WAY OUT {way:?} by the {}, to {to}: {} {} {}",
                        WHO[k],
                        got.kind,
                        got.reason,
                        got.detail
                    );
                    if got.kind != 1 {
                        break;
                    }
                }
            }
            WayOut::SetDown | WayOut::Leave => {
                let (crew, g) = (self.crew, self.g);
                let mark = all_parts(&self.w).len();
                if matches!(way, WayOut::SetDown) {
                    let got = self.hands[k].act("carry:set-down", crew, BTreeMap::new());
                    say!(
                        "WAY OUT {way:?} by the {}: {} {} {}",
                        WHO[k],
                        got.kind,
                        got.reason,
                        got.detail
                    );
                } else {
                    for n in [k, 1 - k] {
                        let got = self.hands[n].act("activity:leave", crew, BTreeMap::new());
                        say!(
                            "WAY OUT {way:?}, the {} leaves: {} {} {}",
                            WHO[n],
                            got.kind,
                            got.reason,
                            got.detail
                        );
                    }
                }
                self.stop("after it");
                let d = [(at[0].x - at[1].x) as f64, (at[0].z - at[1].z) as f64];
                let l = d[0].hypot(d[1]).max(1.0);
                let off = |m: f64| [(d[0] / l * m) as i64, (d[1] / l * m) as i64];
                for (n, m) in [(0, 2e6), (1, -2e6)] {
                    let o = off(m);
                    let to = v3(at[n].x + o[0], 0, at[n].z + o[1]);
                    self.hands[n].send("eden:walk", g, to_point_at(to));
                    let got = socket_end(&mut self.hands[n].s);
                    let there = at_rest(&self.w, &self.socket, &self.bodies)[n];
                    say!(
                        "WAY OUT {way:?}, the {} is then sent 2 m off, to {to:?}: {} {} {}; it is {} mm off",
                        WHO[n],
                        got.kind,
                        got.reason,
                        got.detail,
                        apart_mm(there, to)
                    );
                }
                self.events(mark, "the way out");
            }
        }
        self.stop("after the way out");
    }
}

async fn a4_way_out(tag: &str, way: WayOut) {
    let (mut c, _, began, b, _souls) = a4_held(tag).await;
    let home = b.home[6];
    let round = [
        v3(61 * M, 0, -31 * M),
        v3(52 * M, 0, -31 * M),
        v3(home.x, 0, home.z),
    ];
    c.way_out(way, 1, began, &round);
}

fn sleeper_way_out(tag: &str, way: WayOut) {
    let (mut c, _, goes, span) = sleeper_held(tag, 1_500_000, true);
    let x = YARD.0 + span / 2;
    let began = [v3(x, 0, YARD.1), v3(x - span, 0, YARD.1)];
    let round = [v3(YARD.0, 0, YARD.1 - 2 * M), goes];
    c.way_out(way, 0, began, &round);
}

macro_rules! ways_out {
    ($($a4:ident $sleeper:ident: $way:ident, $t:literal, $u:literal;)*) => {$(
        #[tokio::test(flavor = "multi_thread")]
        #[ignore = "#5625: a diagnosis, run by name"]
        async fn $a4() {
            a4_way_out($t, WayOut::$way).await;
        }

        #[test]
        #[ignore = "#5625: a diagnosis, run by name"]
        fn $sleeper() {
            sleeper_way_out($u, WayOut::$way);
        }
    )*};
}

ways_out! {
    a4_out_back s4_sleeper_out_back: Back, "ho1", "hw1";
    a4_out_round s4_sleeper_out_round: Round, "ho2", "hw2";
    a4_out_set_down s4_sleeper_out_set_down: SetDown, "ho3", "hw3";
    a4_out_leave s4_sleeper_out_leave: Leave, "ho4", "hw4";
}

/// What each reading of the ground says of `points` (name, point), each read by Soul 7's straight walk west along the
/// point's own z line, from x 63.6 m, with a control at x 62.6 m on that line first. A start or a control that isn't
/// reached, or an approach to the control that isn't straight, says so and leaves its point out.
fn read_ground(
    (w, socket): (&Seeded, &Path),
    what: &str,
    points: &[(&str, Vec3)],
    soul: &mut Prober,
) {
    let body = |w: &Seeded| body_of(w, soul_seven(w));
    for (name, p) in points {
        let from = v3(63_600_000, 0, p.z);
        for (n, to) in [("the control", v3(62_600_000, 0, p.z)), (*name, *p)] {
            let began = soul.read(w, socket, from);
            if began != Some(true) {
                say!("GROUND {what}, {name}: NO RESULT: its start is {began:?}");
                break;
            }
            let mark = all_parts(w).len();
            let walked = soul.read(w, socket, to);
            let b = body(w);
            let ends = at_rest(w, socket, &[b])[0];
            let fair = approach(n, what, (from, to), &way(w, b, mark), ends);
            let (copy, rules) = served_copy(w);
            let built = holds(&mut committed_town(&copy, rules, w.ground), w.ground, to);
            say!(
                "GROUND {what}, {name}: {n} {to:?}: the walk says it holds a body: {walked:?}; it ended {} mm off at {ends:?}; a fair approach: {fair}; built whole: {built}; boxes in the world's tree: {:?}",
                apart_mm(ends, to),
                solids_near(copy.tree(), w.ground, to)
            );
            if n == "the control" && !(fair && walked == Some(true) && built) {
                say!(
                    "GROUND {what}, {name}: NO RESULT: its control wasn't reached as it should be"
                );
                break;
            }
        }
    }
}

fn soul_seven(w: &Seeded) -> Id {
    w.souls[6]
}

/// The `a4`-like hold-up, the back leading; then its crew goes back to where it began and is carried 9 m south, and the
/// running ground is read by Soul 7's walks at where the carrier stopped, at its place and at the middle of the west
/// bay's old beam 4, and the same in a restart of a copy from its log alone and in one from a checkpoint. **A walk to a
/// point can't show what a carry's step is checked against.**
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_ground_where_it_stopped() {
    let (mut c, _, began, b, souls) = a4_held("hg1").await;
    let at = c.stop("held up");
    let m = c.w.dir.parent().unwrap().to_owned();
    let d = [(at[0].x - at[1].x) as f64, (at[0].z - at[1].z) as f64];
    let off = d[0].hypot(d[1]).max(1.0);
    let span = ((began[0].x - began[1].x) as f64).hypot((began[0].z - began[1].z) as f64);
    let place = v3(
        at[1].x + (d[0] / off * span) as i64,
        0,
        at[1].z + (d[1] / off * span) as i64,
    );
    let beam = v3(b.at[0][3].x, 0, b.at[0][3].z);
    let points = [
        ("where the carrier stopped", v3(at[0].x, 0, at[0].z)),
        ("the carrier's place", place),
        ("the middle of old beam 4", beam),
    ];
    let got = c.walk(1, to_point_at(began[1]), "back to where it began");
    assert_eq!(got.kind, 1, "NO RESULT: the crew didn't go back: {got:?}");
    let got = c.carry_to(1, "63.970,-33.000");
    assert_eq!(got.kind, 1, "NO RESULT: the crew didn't get away: {got:?}");
    let mut soul = Prober {
        soul: soul_seven(&c.w),
        sequence: souls[6].sequence,
    };
    read_ground((&c.w, &c.socket), "live", &points, &mut soul);
    for (name, checkpoints) in [("log", false), ("ckpt", true)] {
        let copy = copied(&c.w, &m, name, checkpoints);
        let socket = m.join(format!("s{name}"));
        let (_served, how) = start(&copy, &socket, false);
        say!("the copy is restarted ({name}): {how}");
        let mut again = Prober {
            soul: soul.soul,
            sequence: soul.sequence,
        };
        let what = format!("restarted ({name})");
        read_ground((&copy, &socket), &what, &points, &mut again);
    }
}

/// #5632, part 1: the back asleep and its agent silent, both holding the frame, the front awake: what the front can do
/// alone. **Nothing is sent for the back until each start's last step.** No move by the world counts as getting out.
impl Crew {
    /// What the world last said of carrier `n`'s wind-down, and whether its last row in the log lies.
    fn sleep(&self, n: usize) -> (String, bool) {
        let b = self.bodies[n];
        let (mut word, mut lies) = ("nothing said yet".to_owned(), false);
        for p in all_parts(&self.w) {
            for e in p.effects.iter().filter(|e| e.envelope.node == b) {
                for ev in e.events.iter().flatten() {
                    let name = ev.name.as_str();
                    if ["souls:awake", "souls:idle", "souls:zombie", "souls:asleep"].contains(&name)
                    {
                        word = name.to_owned();
                    }
                }
            }
            if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
                for (id, _, s) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if id == b {
                        lies = s == Some(sim::controller::Stance::Lie);
                    }
                }
            }
        }
        (word, lies)
    }

    /// Where things stand: both carriers at rest, each one's sleep by the log, the part's holder and place, and every
    /// link at each Soul, each body, the crew and the part. Whether the back is asleep by the log.
    fn state(&self, what: &str) -> bool {
        self.stop(what);
        for n in 0..2 {
            let (word, lies) = self.sleep(n);
            say!(
                "  STATE {what}: the {} is {word}; its last row lies: {lies}",
                WHO[n]
            );
        }
        say!(
            "  STATE {what}: the part's parent, slot and place: {:?}",
            where_is(&self.w, self.part)
        );
        let (copy, _) = served_copy(&self.w);
        let t = copy.tree();
        let all = [
            ("the front's Soul", self.hands[0].soul),
            ("the back's Soul", self.hands[1].soul),
            ("the front's body", self.bodies[0]),
            ("the back's body", self.bodies[1]),
            ("the crew", self.crew),
            ("the part", self.part),
        ];
        for (name, id) in all {
            let links: Vec<String> = (t.links_at(id).iter())
                .map(|e| {
                    let ends = t.link(e.link).map(|l| l.1.map(show));
                    format!("{} {ends:?}", t.ty(e).as_str())
                })
                .collect();
            say!(
                "  STATE {what}: {name} {} (in the tree: {}): links {links:?}",
                show(id),
                t.handle(id).is_some()
            );
        }
        if let Some(n) = t.handle(self.crew).and_then(|h| t.node(h)) {
            let fields: Vec<String> = (n.fields().iter())
                .map(|(k, v)| format!("{k}: {}", said(v)))
                .collect();
            say!(
                "  STATE {what}: the crew's fields {{{}}}",
                fields.join(", ")
            );
        }
        self.sleep(1).0 == "souls:asleep"
    }

    /// One act of carrier `n`, with the back's sleep by the log before and after it, every event about either carrier
    /// or the crew (who did it, the world included), and both ways. Before it, a back that isn't asleep is no result
    /// when `silent`.
    fn step(
        &mut self,
        n: usize,
        silent: bool,
        (verb, target, p): (&str, Id, BTreeMap<u64, Value>),
        what: &str,
    ) -> Got {
        let asleep = self.state(&format!("before {what}"));
        assert!(
            asleep || !silent,
            "NO RESULT: the back isn't asleep before {what}"
        );
        let mark = all_parts(&self.w).len();
        let got = self.hands[n].act(verb, target, p);
        say!(
            "STEP {what}, by the {}: {} {} {}",
            WHO[n],
            got.kind,
            got.reason,
            got.detail
        );
        let after = self.state(&format!("after {what}"));
        say!("STEP {what}: the back asleep before: {asleep}, after: {after}");
        self.events(mark, what);
        self.ways(mark, what);
        got
    }

    /// The front's own walk of 5 m (no crew named): east, then, only if that isn't done, north. Where it must end is
    /// set from where it is before the first. A refusal's named next is followed as it says, once for each next, then
    /// the walk is asked once more and this stops. Whether the front walked there by its own act.
    fn walk_away(&mut self, silent: bool) -> bool {
        let at = at_rest(&self.w, &self.socket, &self.bodies)[0];
        let (g, crew) = (self.g, self.crew);
        for (name, to) in [
            ("5 m east", v3(at.x + 5 * M, 0, at.z)),
            ("5 m north", v3(at.x, 0, at.z - 5 * M)),
        ] {
            self.hands[0].crew = None;
            let what = format!("the front's walk {name}");
            let mut got = self.step(0, silent, ("eden:walk", g, to_point_at(to)), &what);
            if got.kind != 1 {
                let words = got.detail.clone();
                let leave = words.contains("activity:leave") || words.contains("carry leave");
                let down = words.contains("carry:set-down") || words.contains("carry set-down");
                say!(
                    "  NEXT of {what}: {} {words}; leave: {leave}, set-down: {down}",
                    got.reason
                );
                if down {
                    self.step(
                        0,
                        silent,
                        ("carry:set-down", crew, BTreeMap::new()),
                        "the next named, set-down",
                    );
                }
                if leave {
                    self.step(
                        0,
                        silent,
                        ("activity:leave", crew, BTreeMap::new()),
                        "the next named, leave",
                    );
                }
                if leave || down {
                    self.hands[0].crew = None;
                    let again = format!("{what}, after the next");
                    got = self.step(0, silent, ("eden:walk", g, to_point_at(to)), &again);
                }
            }
            let there = at_rest(&self.w, &self.socket, &self.bodies)[0];
            say!(
                "WALK AWAY {name}: {} {} {}; it ended {} mm from {to:?} and {} mm from where it began",
                got.kind,
                got.reason,
                got.detail,
                apart_mm(there, to),
                apart_mm(there, at)
            );
            if got.kind == 1 && apart_mm(there, to) <= 100 {
                return true;
            }
            if got.kind != 1 {
                return false;
            }
        }
        false
    }
}

/// #5632, part 1's state, then the front's `verb` (a set-down or a leave), each refusal's next followed as it says,
/// once, then the front's walk away. Last, the back's agent acts for the first time: a walk 1 m west, told apart.
fn alone(tag: &str, verb: &str) {
    let (mut c, got, _, _) = sleeper_held(tag, 1_500_000, true);
    assert!(
        c.state("held up"),
        "NO RESULT: the back isn't asleep when the crew is held up"
    );
    let next = got.detail.split_once("next: carry to ").expect("a next").1;
    let to = (next.split(" or ").next().unwrap())
        .split_whitespace()
        .last()
        .unwrap()
        .trim_end_matches(',')
        .to_owned();
    let step = c.carry_to(0, &to);
    say!(
        "THE FRONT'S NAMED NEXT ({to}): {} {} {}",
        step.kind,
        step.reason,
        step.detail
    );
    assert_ne!(step.kind, 1, "NO RESULT: the front's named next was done");
    let crew = c.crew;
    let act = c.step(0, true, (verb, crew, BTreeMap::new()), verb);
    if act.kind != 1 {
        let words = act.detail.clone();
        let leave = words.contains("activity:leave") || words.contains("carry leave");
        let down = words.contains("carry:set-down") || words.contains("carry set-down");
        say!(
            "  NEXT of {verb}: {} {words}; leave: {leave}, set-down: {down}",
            act.reason
        );
        for (yes, next) in [(down, "carry:set-down"), (leave, "activity:leave")] {
            if yes && next != verb {
                c.step(
                    0,
                    true,
                    (next, crew, BTreeMap::new()),
                    &format!("the next named, {next}"),
                );
            }
        }
    }
    let walked = c.walk_away(true);
    let asleep = c.state("after the front's walk away");
    say!(
        "VERDICT {verb}: the front by itself: {}; {verb} was answered {} {}; the part is in {:?}; the back still asleep: {asleep}",
        if walked {
            "WALKED AWAY"
        } else {
            "DIDN'T WALK AWAY"
        },
        act.kind,
        act.reason,
        where_is(&c.w, c.part).0.map(show)
    );
    // From here its agent isn't silent: a separate result.
    let g = c.g;
    let from = at_rest(&c.w, &c.socket, &c.bodies)[1];
    let west = v3(from.x - M, 0, from.z);
    c.hands[1].crew = None;
    let got = c.step(
        1,
        false,
        ("eden:walk", g, to_point_at(west)),
        "the back's first act, a walk 1 m west",
    );
    let there = at_rest(&c.w, &c.socket, &c.bodies)[1];
    say!(
        "VERDICT {verb}, the back once its agent acts: {} {} {}; it ended {} mm from {west:?}, {} mm from where it was",
        got.kind,
        got.reason,
        got.detail,
        apart_mm(there, west),
        apart_mm(there, from)
    );
    assert!(
        walked,
        "NOT FREE: with the back asleep and silent, the front didn't walk away after {verb}"
    );
}

#[test]
#[ignore = "#5632: a diagnosis, run by name"]
fn p1_start_a_the_front_sets_it_down() {
    alone("hza", "carry:set-down");
}

#[test]
#[ignore = "#5632: a diagnosis, run by name"]
fn p1_start_b_the_front_leaves() {
    alone("hzb", "activity:leave");
}

/// An integer of a logged value.
fn num(v: &Value) -> i64 {
    match v {
        Value::Uint(n) => i64::try_from(*n).unwrap(),
        Value::Nint(n) => -1 - i64::try_from(*n).unwrap(),
        other => panic!("not an integer: {other:?}"),
    }
}

/// Carrier `n`'s follow inputs from part `mark` on (the velocity its order gave it each tick, as logged), each run
/// through the engine's own ground step ([`sim::mover::Surface::step`]) on each of `grounds`, from its first logged row:
/// how many ticks end where the log has it (to 1 µm), the first that doesn't, and where it ends. **In memory, not the
/// served ground:** it shows which of these grounds gives the logged rows, and only for this step. It has no other
/// bodies, so a ground that gives every row needs no body in the way.
fn replay(c: &Crew, mark: usize, n: usize, grounds: &mut [(&str, Town)]) {
    use replica::pose::{ControllerInput, Frame, Mode};
    let b = c.bodies[n];
    let mut rows: Vec<(i64, Vec3)> = Vec::new();
    let mut inputs: BTreeMap<i64, Vec3> = BTreeMap::new();
    for p in all_parts(&c.w).iter().skip(mark) {
        let Some(tick) = p.rest.get(&answers::TICK).map(num) else {
            continue;
        };
        for e in p.effects.iter().filter(|e| e.envelope.node == b) {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:order-input"
                    && let Some(Value::Array(v)) = ev.fields.get(&2)
                {
                    inputs.insert(tick, v3(num(&v[0]), num(&v[1]), num(&v[2])));
                }
            }
        }
        if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
            for (id, pose, _) in r.iter().filter_map(worldd::bodies::read_row) {
                if id == b {
                    rows.push((tick, pose.position));
                }
            }
        }
    }
    say!(
        "REPLAY of the {}: {} rows, {} ticks with inputs; from {:?} to {:?}",
        WHO[n],
        rows.len(),
        inputs.len(),
        rows.first(),
        rows.last()
    );
    let Some((t0, from)) = rows.first().copied() else {
        return;
    };
    for (name, town) in grounds {
        let view = town.view();
        let surface = view
            .surfaces()
            .get(&c.g)
            .expect("the open ground's surface");
        let frame = Frame {
            node: c.g,
            slot: None,
        };
        let mut body = match surface.place(b, frame, from, Quat::IDENTITY) {
            Ok(body) => body,
            Err(r) => {
                say!("REPLAY on {name}: it can't stand where its first row is: {r:?}");
                continue;
            }
        };
        let (mut same, mut first, mut most) = (0, None, 0);
        let logged: BTreeMap<i64, Vec3> = rows.iter().copied().collect();
        for tick in t0 + 1..=rows.last().unwrap().0 {
            let input = ControllerInput {
                velocity: inputs.get(&tick).copied().unwrap_or(Vec3::ZERO),
                mode: Mode::Surface,
            };
            surface
                .step(&mut body, input, 50_000, tick * 50_000)
                .expect("a step");
            let Some(want) = logged.get(&tick) else {
                continue;
            };
            let at = body.pose.position;
            let off = (at.x - want.x).abs().max((at.z - want.z).abs());
            most = most.max(off);
            if off <= 1 {
                same += 1;
            } else if first.is_none() {
                first = Some((tick - t0, at, *want));
            }
        }
        say!(
            "REPLAY on {name}: {same} of {} later rows are the same to 1 µm, at most {most} µm off; the first that isn't (ticks on, replayed, logged): {first:?}; it ends at {:?}, the log at {:?}",
            rows.len() - 1,
            body.pose.position,
            rows.last().unwrap().1
        );
    }
}

/// The `a4`-like start, the back leading, then [`replay`] of the front on the ground built whole from the world as it
/// is now, and on the one built whole from the base, where the west bay still stands.
#[tokio::test(flavor = "multi_thread")]
#[ignore = "#5625: a diagnosis, run by name"]
async fn a4_replay_the_front_on_two_grounds() {
    let (mut c, b, span, _souls) = a4_start("hr1").await;
    let mark = all_parts(&c.w).len();
    let (got, _) = c.lead(1, home_ends(&b), "the back leads");
    if got.reason == "souls:crew-held-up" {
        c.held(&got, 1, span);
    } else {
        c.stop("after the carry");
    }
    let base = Seeded {
        dir: base_dir().join("w"),
        souls: c.w.souls.clone(),
        root: c.w.root,
        zone: c.w.zone,
        ground: c.g,
        wall: c.w.wall.clone(),
    };
    let built = |w: &Seeded| {
        let (copy, rules) = served_copy(w);
        committed_town(&copy, rules, c.g)
    };
    let mut grounds = [
        ("the ground built whole from the world now", built(&c.w)),
        (
            "the ground built whole from the base, the west bay standing",
            built(&base),
        ),
    ];
    replay(&c, mark, 0, &mut grounds);
}

/// #5625, step 6: an ordinary crew whose way crosses where **another** frame stood. A creator places two released
/// frames (`mars:rack_upright`, two posts each) standing on the open ground. Souls 3 and 4 take frame X and carry it
/// north and then aside, set it down and leave. Then Souls 1 and 2 take frame Y: each walks to its end by the client's
/// own `carry grip`, and one of them sends the client's `carry to` 12 m north (or, for the plain walk beside it, the
/// same goal as a plain crew walk). One of X's old posts is in line with the straight way of carrier `on` and 1.9 m
/// off the other's. **Set before any run:** the four starts below, both carriers as `on` and as the sender.
const Y: Vec3 = Vec3 {
    x: 54 * M,
    y: 0,
    z: -20 * M,
};
/// How far from the frame's middle the client's `carry grip` stands a carrier, µm (48.9595 m for a frame at 48.0 m,
/// run in #5583).
const GRIP: i64 = 959_500;
const POST: i64 = 572_000;

fn ordinary(tag: &str, on: usize, sender: usize, plain: bool) {
    let d = scratch(tag);
    let (facts, _) = yard_world(&d);
    let w = seed_entries(&d, &facts, 4, (59, -34), Some(&d.join("entries")));
    let (creator_id, creator_actor) = creator(0xa8);
    static_creator(&w, creator_id);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut world = connect_socket(&socket);
    world
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let (mut edits, mut planned) = (0, 0);
    let mut creator_edit = |op: Op| loop {
        edits += 1;
        let bytes = edit_intent(&w, creator_actor, edits, planned, op.clone());
        world
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        world.write_all(&bytes).unwrap();
        let got = socket_answer(&mut world);
        planned = planned.max(got.version);
        if got.reason != "edit.stale" {
            assert_eq!(got.kind, 1, "NO RESULT: placed: {got:?}");
            return got.names[&1];
        }
    };
    let east = if on == 0 { 1 } else { -1 };
    let old = v3(Y.x + east * (GRIP + POST), 0, -26 * M);
    let y = creator_edit(upright(&w, &rules, None, Y.x, Y.z));
    let x = creator_edit(upright(&w, &rules, None, old.x, old.z));
    let g = w.ground;
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let both = |hands: &mut [Hand], k: usize, part: Id| -> Id {
        let back = body_of(&w, w.souls[k + 1]).to_value();
        let offer = BTreeMap::from([
            (1, pinned_activity(&w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![back])),
        ]);
        let got = hands[k].act("activity:offer", g, offer);
        assert_eq!(got.kind, 1, "NO RESULT: offered: {got:?}");
        let crew = created_by(&w, &got.entries, "mars:carry_activity@");
        let got = hands[k + 1].act("activity:accept", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "NO RESULT: accepted: {got:?}");
        let got = hands[k].act("part:take", crew, part_of(part));
        assert_eq!(got.kind, 1, "NO RESULT: taken: {got:?}");
        crew
    };
    // Souls 3 and 4 and frame X.
    let (f, r) = frame_ends(old);
    hands[2].walk_to(g, f);
    hands[3].walk_to(g, r);
    let (p, q) = (socket_end(&mut hands[2].s), socket_end(&mut hands[3].s));
    assert_eq!((p.kind, q.kind), (1, 1), "NO RESULT: to X: {p:?} {q:?}");
    let crew_x = both(&mut hands, 2, x);
    let away = v3(old.x + east * 6 * M, 0, -29 * M);
    for to in [v3(old.x, 0, -29 * M), away] {
        let walk = heading_walk(
            v3(to.x + FRAME_FROM, 0, to.z),
            v3(to.x - FRAME_FROM, 0, to.z),
        );
        let got = hands[2].act("eden:walk", g, walk);
        assert_eq!(got.kind, 1, "NO RESULT: X carried to {to:?}: {got:?}");
    }
    let got = hands[2].act("carry:set-down", crew_x, BTreeMap::new());
    assert_eq!(got.kind, 1, "NO RESULT: X set down: {got:?}");
    for k in [2, 3] {
        let got = hands[k].act("activity:leave", crew_x, BTreeMap::new());
        assert_eq!(got.kind, 1, "NO RESULT: its crew leaves: {got:?}");
    }
    say!("frame X stood at {old:?}; it now is {:?}", where_is(&w, x));
    // Souls 1 and 2 and frame Y: near it first (a Soul has a body only once it has walked), then the client's grips.
    for (k, p) in [
        (0, v3(Y.x + 2_400_000, 0, Y.z + 900_000)),
        (1, v3(Y.x - 2_300_000, 0, Y.z + 1_100_000)),
    ] {
        hands[k].walk_to(g, p);
        let got = socket_end(&mut hands[k].s);
        assert_eq!(got.kind, 1, "NO RESULT: near Y: {got:?}");
    }
    let bodies = [body_of(&w, w.souls[0]), body_of(&w, w.souls[1])];
    at_rest(&w, &socket, &bodies);
    for k in 0..2 {
        let req = format!(
            r#"{{"kind":"carry","do":"grip","thing":"{}","end":"{}"}}"#,
            full(y),
            WHO[k]
        );
        let walks = client_walks(&w, y, (bodies[0], bodies[1]), bodies[k], y, &req, true).0;
        assert_eq!(walks.len(), 1, "one walk to a grip: {walks:?}");
        let got = hands[k].act("eden:walk", g, walks[0].clone());
        assert_eq!(got.kind, 1, "NO RESULT: the client's grip: {got:?}");
    }
    let crew = both(&mut hands, 0, y);
    let mut c = Crew {
        w,
        socket,
        _s: Some(s),
        hands,
        bodies,
        g,
        crew,
        part: y,
    };
    let at = c.stop("an ordinary crew, ready");
    let span = ((at[0].x - at[1].x) as f64).hypot((at[0].z - at[1].z) as f64) as i64;
    say!(
        "the old post in line with the {}: at x {}; the {} is at x {}; the sender is the {}; plain: {plain}",
        WHO[on],
        old.x - east * POST,
        WHO[on],
        at[on].x,
        WHO[sender]
    );
    let goal = v3(Y.x, 0, -32 * M);
    let got = if plain {
        let mid = v3((at[0].x + at[1].x) / 2, 0, (at[0].z + at[1].z) / 2);
        let to = v3(
            goal.x + at[sender].x - mid.x,
            0,
            goal.z + at[sender].z - mid.z,
        );
        c.walk(sender, to_point_at(to), "a plain crew walk north")
    } else {
        c.carry_to(sender, "54.000,-32.000")
    };
    say!(
        "ORDINARY, {} path, sent by the {}, plain {plain}: {} {} {}",
        WHO[on],
        WHO[sender],
        got.kind,
        got.reason,
        got.detail
    );
    if got.reason == "souls:crew-held-up" {
        c.held(&got, sender, span);
        let on_to = v3(goal.x + at[sender].x - Y.x, 0, goal.z);
        c.follow(got, (goal, on_to), (sender, 0, false));
    } else {
        c.stop("after the ordinary carry");
    }
}

macro_rules! ordinary_tests {
    ($($name:ident: $tag:literal, $on:literal, $sender:literal, $plain:literal;)*) => {$(
        #[test]
        #[ignore = "#5625: a diagnosis, run by name"]
        fn $name() {
            ordinary($tag, $on, $sender, $plain);
        }
    )*};
}

ordinary_tests! {
    o1_old_post_on_the_backs_way_the_front_sends: "hq1", 1, 0, false;
    o2_old_post_on_the_backs_way_the_back_sends: "hq2", 1, 1, false;
    o3_old_post_on_the_fronts_way_the_back_sends: "hq3", 0, 1, false;
    o4_old_post_on_the_fronts_way_the_front_sends: "hq4", 0, 0, false;
    o5_plain_walk_beside_start_1: "hq5", 1, 0, true;
    o6_plain_walk_beside_start_2: "hq6", 1, 1, true;
    o7_plain_walk_beside_start_3: "hq7", 0, 1, true;
    o8_plain_walk_beside_start_4: "hq8", 0, 0, true;
}

/// #5632: the wandering stage. **Only the first idle time is shortened, from 3,600 s to 25 s.** The time to the walk to
/// a place to sleep (1,800 s), the gaps between the world's walks (120 to 240 s), their lengths (5 to 15 m) and the
/// latest time to sleep (3,000 s) are the world's own.
const WANDER: &str = "25,1800,120,240,3000";

/// What [`wandering`] watches: the crew's node and the part's parent, the crew's members, and how far apart the
/// carriers are by their last rows (mm).
fn crew_now_is(c: &Crew) -> (Option<Vec3>, Option<Id>, usize, i64) {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let node = t.handle(c.crew).and_then(|h| t.node(h));
    let at = node.and_then(|n| n.place()).map(|p| p.position);
    let members = (t.links_at(c.crew).iter())
        .filter(|e| t.ty(e).as_str() == "souls:member")
        .count();
    let rows = last_rows(&c.w, &c.bodies);
    let parent = where_is(&c.w, c.part).0;
    (at, parent, members, apart_mm(rows[0], rows[1]))
}

/// A crew holds a frame on open ground and waits. When `led`, it waits after a finished carry led by its front; if not,
/// no walk has been led since its take. The front's agent says a line every 8 s (set beforehand); **the back's agent is
/// silent.** Watched until the world has given the back two wander walks, or for 10 minutes.
///
/// **No result** when a gap between the front's acts is over 15 s, when the log says the front ever went idle, or when
/// it has an act of the back's Soul (the world writes a follower's orders under its Soul too: those are told apart by
/// name) or its body woken. Then the front: the client's `carry to` 3 m on, its refusal's named next once if it has
/// one, its set-down, and its walk of 5 m.
///
/// **When the part leaves the crew, a carrier leaves it, its node moves 50 mm, or the carriers' distance changes by
/// 0.5 m,** the watch ends 20 s later, and the `carry to` and its next are left out: the front's set-down (asked even
/// when its crew holds nothing, for its answer) and its walk come first, so that it is known whether it can get free.
fn wandering(tag: &str, led: bool) {
    use skills::wind_down::{KNOBS, WindDown};
    say!("CLOCKS, the world's own: {KNOBS:?}");
    say!(
        "CLOCKS, in this run ({WANDER}): {:?}",
        WindDown::knobs_from(WANDER)
    );
    let (mut c, span) = ready(tag, Some(WANDER));
    if led {
        let at = c.stop("before the finished carry");
        let to = v3(at[0].x + 3 * M, 0, at[0].z);
        let got = led_east(&mut c, to, span, "the finished carry");
        assert_eq!(got.kind, 1, "NO RESULT: the carry before the wait: {got:?}");
    }
    let mark = all_parts(&c.w).len();
    c.state("the wait begins");
    // Every order of the back's so far, by the log: whether one is open as the wait begins.
    let back = c.bodies[1];
    let mut open: BTreeMap<String, String> = BTreeMap::new();
    for p in all_parts(&c.w) {
        for e in p.effects.iter().filter(|e| e.envelope.node == back) {
            for ev in e.events.iter().flatten() {
                let id = ev.fields.get(&1).map(said).unwrap_or_default();
                match ev.name.as_str() {
                    "souls:order" => {
                        let f = |k| ev.fields.get(&k).map(said);
                        open.insert(id, format!("{:?} of {:?}, until {:?} µs", f(2), f(3), f(5)));
                    }
                    "souls:order-ended" => {
                        open.remove(&id);
                    }
                    _ => {}
                }
            }
        }
    }
    say!("THE BACK'S ORDERS with no end in the log as the wait begins: {open:?}");
    let began = crew_now_is(&c);
    say!("the crew as the wait begins (node, the part's parent, members, mm apart): {began:?}");
    let back_soul = Actor::Soul(c.hands[1].soul);
    let t0 = Instant::now();
    let (mut acted, mut gap) = (None::<Instant>, Duration::ZERO);
    let (mut seen, mut two, mut broke) = (String::new(), None, None::<Instant>);
    let mut legs;
    loop {
        let words = Value::Map([(worldd::words::WORDS, Value::Bytes(b"here".to_vec()))].into());
        if let Some(t) = acted {
            gap = gap.max(t.elapsed());
        }
        acted = Some(Instant::now());
        c.hands[0].send_to("eden:say", None, BTreeMap::from([(1, words)]));
        let got = socket_end(&mut c.hands[0].s);
        assert_eq!(
            got.kind, 1,
            "NO RESULT: the front's act was refused: {got:?}"
        );
        legs = 0;
        let (mut idle, mut words, mut not_silent) = (Vec::new(), Vec::new(), Vec::new());
        for p in all_parts(&c.w).iter().skip(mark) {
            for e in &p.effects {
                if e.envelope.actor == back_soul && e.events.iter().flatten().next().is_none() {
                    not_silent.push(format!("entry {} with no event", e.envelope.sequence));
                }
                for ev in e.events.iter().flatten() {
                    let name = ev.name.as_str();
                    let order = name.starts_with("souls:order");
                    if e.envelope.actor == back_soul && !order {
                        not_silent.push(name.to_owned());
                    }
                    let word = ["souls:idle", "souls:zombie", "souls:asleep", "souls:awake"];
                    if !word.contains(&name) {
                        continue;
                    }
                    if e.envelope.node == c.bodies[0] && name != "souls:awake" {
                        idle.push(name.to_owned());
                    }
                    if e.envelope.node == back {
                        words.push(format!("{name} {:?}", ev.fields.get(&1).map(said)));
                        legs += usize::from(ev.fields.get(&1) == Some(&Value::Uint(2)));
                        if name == "souls:awake" {
                            not_silent.push(name.to_owned());
                        }
                    }
                }
            }
        }
        assert!(
            idle.is_empty(),
            "NO RESULT: by the log, the front went {idle:?}"
        );
        assert!(
            not_silent.is_empty(),
            "NO RESULT: by the log, the back isn't silent: {not_silent:?}"
        );
        let now = crew_now_is(&c);
        let rows = last_rows(&c.w, &c.bodies);
        let line = format!(
            "crew node {:?}, the part is in {:?}, {} members, {} mm apart; front {:?}, back {:?}; the back's words (with their phases) {words:?}, {legs} wander walks",
            now.0,
            now.1.map(show),
            now.2,
            now.3,
            rows[0],
            rows[1]
        );
        if line != seen {
            say!("WATCH at {} s: {line}", t0.elapsed().as_secs());
            seen = line;
        }
        let moved = match (began.0, now.0) {
            (Some(a), Some(b)) => apart_mm(a, b) > 50,
            (a, b) => a.is_some() != b.is_some(),
        };
        let why = [
            (now.1 != began.1, "the part left the crew"),
            (now.2 != began.2, "a carrier left the crew"),
            (moved, "the crew's node moved"),
            ((now.3 - began.3).abs() > 500, "the carriers came apart"),
        ];
        if broke.is_none() && why.iter().any(|w| w.0) {
            broke = Some(Instant::now());
            let said: Vec<&str> = why.iter().filter(|w| w.0).map(|w| w.1).collect();
            say!(
                "BROKE at {} s: {said:?}; before {began:?}, now {now:?}",
                t0.elapsed().as_secs()
            );
        }
        if legs >= 2 && two.is_none() {
            two = Some(Instant::now());
        }
        let after = |t: Option<Instant>| t.is_some_and(|t| t.elapsed() > Duration::from_secs(20));
        if after(two) || after(broke) || t0.elapsed() > Duration::from_secs(600) {
            break;
        }
        std::thread::sleep(Duration::from_secs(8));
    }
    say!(
        "WATCH ended after {} s: {legs} wander walks of the back by the log; it broke: {}; the longest gap between the front's acts: {} ms; by the log, the front never went idle and the back's Soul did nothing",
        t0.elapsed().as_secs(),
        broke.is_some(),
        gap.as_millis()
    );
    assert!(
        gap <= Duration::from_secs(15),
        "NO RESULT: a gap of {} ms between the front's acts",
        gap.as_millis()
    );
    c.state("after the watch");
    c.events(mark, "in the watch");
    c.ways(mark, "in the watch");
    let held = |c: &Crew| where_is(&c.w, c.part).0 == Some(c.crew);
    let before = held(&c);
    if broke.is_some() {
        say!("it broke, so the front's carry to and its next are left out");
    } else {
        let at = c.stop("before the front's carry to");
        let to = format!(
            "{:.3},{:.3}",
            ((at[0].x + at[1].x) / 2 + 3 * M) as f64 / 1e6,
            ((at[0].z + at[1].z) / 2) as f64 / 1e6
        );
        let got = c.carry_to(0, &to);
        say!(
            "THE FRONT'S CARRY TO {to}: {} {} {}",
            got.kind,
            got.reason,
            got.detail
        );
        if let Some((_, next)) = got.detail.split_once("next: carry to ") {
            let first = next.split(" or ").next().unwrap().split(", then on").next();
            let point = first.unwrap().split_whitespace().last().unwrap();
            let step = c.carry_to(0, point);
            say!(
                "THE FRONT'S NAMED NEXT ({point}): {} {} {}",
                step.kind,
                step.reason,
                step.detail
            );
        } else if got.kind != 1 {
            say!("the front's refusal names no `next: carry to`, so none is followed");
        }
    }
    let crew = c.crew;
    let down = c.step(
        0,
        false,
        ("carry:set-down", crew, BTreeMap::new()),
        "the front's set-down",
    );
    let walked = c.walk_away(false);
    c.state("after the front's walk away");
    say!(
        "VERDICT wandering, after a finished carry: {led}: {legs} wander walks; it broke: {}; the part held at the watch's end: {before}; the set-down: {} {} {}; the front by itself: {}; the part is now in {:?}",
        broke.is_some(),
        down.kind,
        down.reason,
        down.detail,
        if walked {
            "WALKED AWAY"
        } else {
            "DIDN'T WALK AWAY"
        },
        where_is(&c.w, c.part).0.map(show)
    );
    assert!(walked, "NOT FREE: the front didn't walk away");
}

#[test]
#[ignore = "#5632: a diagnosis, run by name"]
fn w1_wandering_after_a_finished_carry() {
    wandering("hwa", true);
}

#[test]
#[ignore = "#5632: a diagnosis, run by name"]
fn w2_wandering_with_no_walk_led_since_the_take() {
    wandering("hwb", false);
}

/// A copy of the kept world `from` (the folder that holds its `facts.json`, `entries` and `w`) at the new folder `to`,
/// its log cut after the last record whose entries are all at most `upto`. Its tokens, checkpoints, stream copies and
/// sockets are left out; `from` is only read. How many records its log keeps.
fn kept_until(from: &Path, to: &Path, upto: u64) -> usize {
    std::fs::create_dir_all(to.join("w")).unwrap();
    // A start from the base has no facts beside its world, only in it; the base's own folder has its entries in it too.
    let or_in = |name: &str| {
        let beside = from.join(name);
        if beside.exists() {
            beside
        } else {
            from.join("w").join(name)
        }
    };
    std::fs::copy(or_in("facts.json"), to.join("facts.json")).unwrap();
    copy_all(&or_in("entries"), &to.join("entries"));
    let skip = [
        "log",
        "tokens",
        "souls.tokens",
        "checkpoints",
        "stream-backup",
        ".stream-recovery-store",
        "history",
        "removal.asks",
        "log.text",
    ];
    for e in std::fs::read_dir(from.join("w")).unwrap() {
        let e = e.unwrap();
        let name = e.file_name();
        if skip.iter().any(|s| name.to_str() == Some(*s)) {
            continue;
        }
        let there = to.join("w").join(&name);
        if e.file_type().unwrap().is_dir() {
            copy_all(&e.path(), &there);
        } else {
            std::fs::copy(e.path(), there).unwrap();
        }
    }
    let log = std::fs::read(from.join("w/log")).unwrap();
    let (head, frame) = (sim::log::HEADER_LEN, sim::log::HEAD_LEN);
    let (mut at, mut kept) = (head, 0);
    while at + frame <= log.len() {
        let n = u32::from_le_bytes(log[at..at + 4].try_into().unwrap()) as usize;
        let end = at + frame + n;
        if n == 0 || end > log.len() {
            break;
        }
        let bytes = &log[at + frame..end];
        let past = !sim::recorder::is_input(bytes)
            && (replica::effects::Part::read(bytes).unwrap().effects.iter())
                .any(|e| e.envelope.sequence > upto);
        if past {
            break;
        }
        (at, kept) = (end, kept + 1);
    }
    std::fs::write(to.join("w/log"), &log[..at]).unwrap();
    kept
}

/// What the tree holds at chosen moments of a kept world, by the engine's own replay of its log up to each
/// ([`kept_until`]), **not the live served tree**: the part's holder, pose and boxes on the ground, each body's place in
/// that tree and by its last row, and how far each is from each box (a standard body overlaps one nearer than its
/// radius). `KEPT_WORLD`: the kept folder; `KEPT_IDS`: the part, the crew, the front's and the back's body, as the
/// world shows them; `KEPT_AT`: the last entry of each moment, or `last`. A reading, never a pass or a fail.
#[test]
#[ignore = "reads a kept world named by KEPT_WORLD"]
fn kept_tree_at_moments() {
    let from = PathBuf::from(std::env::var("KEPT_WORLD").expect("KEPT_WORLD"));
    let ids = std::env::var("KEPT_IDS").expect("KEPT_IDS");
    let ids: Vec<&str> = ids.split(',').collect();
    let moments = std::env::var("KEPT_AT").expect("KEPT_AT");
    for (k, m) in moments.split(',').enumerate() {
        let upto = m.parse().unwrap_or(u64::MAX);
        let d = scratch(&format!("hk{k}"));
        let kept = kept_until(&from, &d, upto);
        let facts = std::fs::read_to_string(d.join("facts.json")).unwrap();
        let im = import_eden::load(&facts).unwrap();
        let w = Seeded {
            dir: d.join("w"),
            souls: Vec::new(),
            root: im.nodes["world"],
            zone: import_eden::header(im.nodes["world"], &im.rules)
                .expect("a header")
                .zone,
            ground: im.nodes["ground"],
            wall: Name::new("unused").unwrap(),
        };
        let (copy, _) = served_copy(&w);
        let t = copy.tree();
        let gh = t.handle(w.ground).unwrap();
        say!("TREE up to entry {m}: {kept} records replayed");
        let mut nodes = BTreeMap::new();
        let mut stack = vec![t.handle(w.root).unwrap()];
        while let Some(h) = stack.pop() {
            nodes.insert(show(t.node(h).unwrap().id()), h);
            stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        }
        let (Some(&part), Some(&crew)) = (nodes.get(ids[0]), nodes.get(ids[1])) else {
            say!("  the part or the crew isn't in this tree: {ids:?}");
            continue;
        };
        for (what, h) in [("the part", part), ("the crew", crew)] {
            let n = t.node(h).unwrap();
            let on = xform_to(t, h, gh);
            say!(
                "  {what} {}: parent {:?}, slot {:?}, its own place {:?}; on the open ground {:?}",
                show(n.id()),
                n.parent().map(show),
                n.slot(),
                n.place(),
                on.as_ref().map(|x| (x.pos, x.rot.parts()))
            );
        }
        let members: Vec<String> = (t.links_at(t.node(crew).unwrap().id()).iter())
            .map(|e| {
                format!(
                    "{} {:?}",
                    t.ty(e).as_str(),
                    t.link(e.link).map(|l| l.1.map(show))
                )
            })
            .collect();
        say!("  links at the crew: {members:?}");
        // The boxes of the thing on the open ground that the part is, or is held by.
        let mut top = part;
        while let Some(p) = t.node(top).unwrap().parent().and_then(|p| t.handle(p)) {
            if p == gh {
                break;
            }
            top = p;
        }
        let solids = match sim::ground::scene::solids_under(t, top, gh) {
            Ok(s) => s,
            Err(e) => {
                say!(
                    "  the boxes under {} can't be read from this tree: {e:?}",
                    show(t.node(top).unwrap().id())
                );
                Vec::new()
            }
        };
        for (n, s) in solids.iter().enumerate() {
            say!(
                "  box {n} under {}: {:?} from {} to {} mm",
                show(t.node(top).unwrap().id()),
                s.ring.map(|[x, z]| [x / 1000, z / 1000]),
                s.y0 / 1000,
                s.y1 / 1000
            );
        }
        for (what, id) in [("the front", ids[2]), ("the back", ids[3])] {
            let Some(&h) = nodes.get(id) else {
                say!("  {what} {id} isn't in this tree");
                continue;
            };
            let row = last_rows(&w, &[t.node(h).unwrap().id()])[0];
            let tree = xform_to(t, h, gh).map(|x| x.pos).ok();
            for (how, p) in [("by its last row", Some(row)), ("in the tree", tree)] {
                let Some(p) = p else {
                    say!("  {what} {how}: no place on the ground");
                    continue;
                };
                let off: Vec<Option<i64>> = (solids.iter())
                    .map(|s| (0..=3000).find(|mm| within(&s.ring, [p.x, p.z], mm * 1000)))
                    .collect();
                say!(
                    "  {what} {id} {how}: {p:?}; from each box, on the plan, in mm (its radius is {}; none: over 3 m): {off:?}",
                    sim::ground::HUMAN_RADIUS
                );
            }
        }
    }
}

/// The kept world `from`, its log up to entry `upto` ([`kept_until`]), as a world to read at the new folder `d`.
fn kept_world(from: &Path, d: &Path, upto: u64) -> Seeded {
    kept_until(from, d, upto);
    let facts = std::fs::read_to_string(d.join("facts.json")).unwrap();
    let im = import_eden::load(&facts).unwrap();
    let root = im.nodes["world"];
    Seeded {
        dir: d.join("w"),
        souls: Vec::new(),
        root,
        zone: import_eden::header(root, &im.rules).expect("a header").zone,
        ground: im.nodes["ground"],
        wall: Name::new("unused").unwrap(),
    }
}

/// Everything in a kept world's tree just after entry `KEPT_AT`, by the engine's replay of its log (not a live
/// reading): a line for each node (its parent, slot, kind, place and fields), each link, and each body's last row with
/// its whole pose. A reading to compare two starts by, never a pass or a fail.
#[test]
#[ignore = "reads a kept world named by KEPT_WORLD"]
fn kept_state_dump() {
    let from = PathBuf::from(std::env::var("KEPT_WORLD").expect("KEPT_WORLD"));
    let upto: u64 = std::env::var("KEPT_AT").expect("KEPT_AT").parse().unwrap();
    let d = scratch("hks");
    let w = kept_world(&from, &d, upto);
    let (copy, _) = served_copy(&w);
    let t = copy.tree();
    let mut lines = std::collections::BTreeSet::new();
    let mut stack = vec![t.handle(w.root).unwrap()];
    let mut count = 0;
    while let Some(h) = stack.pop() {
        let n = t.node(h).unwrap();
        count += 1;
        let fields: Vec<String> = (n.fields().iter())
            .map(|(k, v)| format!("{k}: {}", said(v)))
            .collect();
        lines.insert(format!(
            "NODE {} parent {:?} slot {:?} kind {} place {:?} fields {{{}}}",
            show(n.id()),
            n.parent().map(show),
            n.slot(),
            plain(n.kind().as_str()),
            n.place()
                .map(|p| (p.position, p.orientation.parts(), p.support)),
            fields.join(", ")
        ));
        for e in t.links_at(n.id()) {
            lines.insert(format!(
                "LINK {} {} {:?}",
                show(e.link),
                t.ty(e).as_str(),
                t.link(e.link).map(|l| l.1.map(show))
            ));
        }
        stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
    }
    let mut rows: BTreeMap<Id, String> = BTreeMap::new();
    for p in all_parts(&w) {
        if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
            for (b, pose, stance) in r.iter().filter_map(worldd::bodies::read_row) {
                rows.insert(
                    b,
                    format!(
                        "{:?} {:?} {stance:?}",
                        pose.position,
                        pose.orientation.parts()
                    ),
                );
            }
        }
    }
    for (b, r) in &rows {
        lines.insert(format!("ROW {} {r}", show(*b)));
    }
    println!(
        "DUMP {count} nodes, {} lines, {} bodies",
        lines.len(),
        rows.len()
    );
    for l in &lines {
        println!("DUMP {l}");
    }
}

/// The open ground `g` cut from `scene` as [`Town`] cuts it when a world starts (`Town::assemble_for` at v0.152.0): its
/// surface, and the squares it was cut in.
fn cut_from(scene: &Scene, g: Id) -> (sim::mover::Surface, Vec<(i32, i32)>) {
    let radius = replica::kinds::sizes::Size::Standard.radius_mm();
    let mut open = sim::ground::OpenGround::prepare(scene, radius).expect("the open ground");
    if let Some(t) = &scene.terrain {
        open = open.on(t.clone());
    }
    let pieces: Vec<_> = (open.cut_all(1).into_iter())
        .flat_map(|(_, p)| p.pieces)
        .collect();
    let on = open.on_terrain(&pieces);
    let squares = open.squares();
    let surface = sim::mover::Surface::new(g, pieces);
    let surface = match &scene.terrain {
        Some(t) => surface.on_terrain(t.clone(), on),
        None => surface,
    };
    (surface, squares)
}

/// Steps a copy of a body with the engine's own ground step ([`sim::mover::Surface::step`]), from `from` with the
/// same velocity for `ticks` ticks: where it ends. None when it can't stand there.
fn pushed(
    surface: &sim::mover::Surface,
    g: Id,
    from: Vec3,
    velocity: Vec3,
    ticks: i64,
) -> Option<Vec3> {
    use replica::pose::{ControllerInput, Frame, Mode};
    let frame = Frame {
        node: g,
        slot: None,
    };
    let id = Id::new(g.scope(), 999_999).unwrap();
    let mut body = surface.place(id, frame, from, Quat::IDENTITY).ok()?;
    for k in 1..=ticks {
        let input = ControllerInput {
            velocity,
            mode: Mode::Surface,
        };
        surface
            .step(&mut body, input, 50_000, k * 50_000)
            .expect("a step");
    }
    Some(body.pose.position)
}

/// What a thing is in a kept tree: its kind, its parent, its place on the ground, and its boxes there.
fn thing_in(tree: &Tree, g: Id, id: &str) -> (Id, String, Option<String>, Vec3, Quat, Vec<Solid>) {
    let gh = tree.handle(g).unwrap();
    let mut stack = vec![gh];
    while let Some(h) = stack.pop() {
        let n = tree.node(h).unwrap();
        if show(n.id()) == id {
            let x = xform_to(tree, h, gh).unwrap();
            let boxes = solids_under(tree, h, gh).unwrap();
            let (kind, parent) = (plain(n.kind().as_str()).to_owned(), n.parent().map(show));
            return (n.id(), kind, parent, x.pos, x.rot, boxes);
        }
        stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
    }
    panic!("NO RESULT: no {id} on the ground in this tree")
}

/// A follower's logged inputs on **two grounds that differ only in one bay's old boxes**, both cut by the engine's own
/// code from one kept world's tree just before its walk: without those boxes, and with them added. They are read from
/// the same world's log, while the bay stood. **Every check comes first, or it stops with NO RESULT** (#5625 has them,
/// and how a result is read). It runs the engine's own ground step in memory. **It isn't the live ground, and it
/// doesn't show which ground the live world had.** `KEPT_WORLD`: the kept folder. `KEPT_AT`: `first:last`, the entry
/// just before the walk and its last one. `KEPT_OLD`: the last entry while the bay stood. `KEPT_IDS`: the follower's
/// body, the bay, the bay whose frames stand in both trees, and those two frames. `KEPT_EDGE`: the edge's x, µm.
#[test]
#[ignore = "reads a kept world named by KEPT_WORLD"]
fn kept_replay_with_and_without_old_boxes() {
    let var = |n: &str| std::env::var(n).unwrap_or_else(|_| panic!("{n}"));
    let from = PathBuf::from(var("KEPT_WORLD"));
    let at = var("KEPT_AT");
    let (at, to) = at.split_once(':').expect("first:last");
    let (at, to): (u64, u64) = (at.parse().unwrap(), to.parse().unwrap());
    let stood: u64 = var("KEPT_OLD").parse().unwrap();
    let edge: i64 = var("KEPT_EDGE").parse().unwrap();
    let ids = var("KEPT_IDS");
    let names: Vec<&str> = ids.split(',').collect();
    let [follower, bay, standing, frames @ ..] = &names[..] else {
        panic!("KEPT_IDS: {ids}");
    };
    assert_eq!(frames.len(), 2, "KEPT_IDS names two frames");

    let now = kept_world(&from, &scratch("hkn"), at);
    let then = kept_world(&from, &scratch("hko"), stood);
    let g = now.ground;
    let ((now_copy, now_rules), (then_copy, _)) = (served_copy(&now), served_copy(&then));
    let (now_tree, then_tree) = (now_copy.tree(), then_copy.tree());

    // Check 1: the two trees.
    let (bay_now, bay_then) = (thing_in(now_tree, g, bay), thing_in(then_tree, g, bay));
    for (when, b) in [("just before the walk", &bay_now), ("while it stood", &bay_then)] {
        say!(
            "CHECK 1: {bay} {when}: kind {}, parent {:?}, at {:?} {:?}, {} boxes",
            b.1,
            b.2,
            b.3,
            b.4.parts(),
            b.5.len()
        );
    }
    let h = then_tree.handle(bay_then.0).unwrap();
    for c in then_tree.children(h).unwrap_or(&[]) {
        let id = show(then_tree.node(*c).unwrap().id());
        let t = thing_in(then_tree, g, &id);
        say!("CHECK 1: it held {id}: kind {}, at {:?}, boxes {:?}", t.1, t.3, t.5);
    }
    assert_eq!(
        (bay_now.3, bay_now.4.parts()),
        (bay_then.3, bay_then.4.parts()),
        "NO RESULT: the bay's pose"
    );
    assert!(
        bay_now.5.is_empty() && !bay_then.5.is_empty(),
        "NO RESULT: the bay's boxes, now {:?}, then {:?}",
        bay_now.5,
        bay_then.5
    );
    let mut posts = Vec::new();
    for f in frames {
        let (a, b) = (thing_in(now_tree, g, f), thing_in(then_tree, g, f));
        say!("CHECK 1: {f} just before the walk: {a:?}");
        say!("CHECK 1: {f} while the bay stood: {b:?}");
        assert!(
            a.1.starts_with("mars:rack_upright") && a.2.as_deref() == Some(*standing),
            "NO RESULT: {f} isn't a rack upright in {standing}"
        );
        assert_eq!(
            format!("{a:?}"),
            format!("{b:?}"),
            "NO RESULT: {f} differs between the trees"
        );
        // Its west post: the box whose west face is furthest west, and as tall as the frame.
        let post = (a.5.iter())
            .filter(|s| s.y1 - s.y0 > 2_000_000)
            .min_by_key(|s| s.ring.iter().map(|p| p[0]).min())
            .expect("NO RESULT: a post");
        let face = post.ring.iter().map(|p| p[0]).min().unwrap();
        let zs = || post.ring.iter().map(|p| p[1]);
        posts.push((*f, face, (zs().min().unwrap() + zs().max().unwrap()) / 2));
    }

    // Check 2: the two scenes. "With" is a copy of "without" with the old boxes added at the end of its list.
    let without = Scene::of(now_tree, g).expect("the open ground's scene");
    let added = bay_then.5;
    let mut with = without.clone();
    with.solids.extend(added.iter().cloned());
    let same = without.solids.len();
    assert_eq!(
        format!("{:?}", without.solids),
        format!("{:?}", &with.solids[..same]),
        "NO RESULT: the other boxes"
    );
    assert_eq!(
        format!("{added:?}"),
        format!("{:?}", &with.solids[same..]),
        "NO RESULT: the added boxes"
    );
    say!("CHECK 2: {same} boxes in both, {} added: {added:?}", added.len());

    // Check 3: the cut.
    let (no_boxes, squares) = cut_from(&without, g);
    let (boxes, other) = cut_from(&with, g);
    assert_eq!(squares, other, "NO RESULT: the squares differ");
    let mut town = committed_town(&now_copy, now_rules, g);
    let town_pieces = {
        let view = town.view();
        format!("{:?}", view.surfaces().get(&g).expect("its surface").pieces())
    };
    assert!(
        town_pieces == format!("{:?}", no_boxes.pieces()),
        "NO RESULT: cut here without the boxes, the open ground isn't the town's"
    );
    say!(
        "CHECK 3: {} squares in both; {} pieces without the boxes, the same as the town's, and {} with them",
        squares.len(),
        no_boxes.pieces().len(),
        boxes.pieces().len()
    );

    // Check 4: the added boxes are in one cut and not in the other.
    for s in &added {
        let mid = |k: usize| s.ring.iter().map(|p| p[k]).sum::<i64>() / 4;
        let p = [mid(0), mid(1)];
        let held = (no_boxes.holds(p), boxes.holds(p));
        say!("CHECK 4: at {p:?}, an added box's middle: it holds a body without {}, with {}", held.0, held.1);
        assert_eq!(held, (true, false), "NO RESULT: an added box's middle");
    }

    // Check 5: known answers on both grounds.
    let grounds = [
        ("WITHOUT the old boxes", &no_boxes),
        ("WITH the old boxes", &boxes),
    ];
    for (name, surface) in grounds {
        let open = v3(58 * M, 0, -31 * M);
        let got = pushed(surface, g, open, v3(-1_400_000, 0, 300_000), 10);
        let want = v3(open.x - 700_000, 0, open.z + 150_000);
        say!("CHECK 5 {name}: 10 steps over open ground from {open:?}: {got:?}, should be {want:?}");
        assert!(
            got.is_some_and(|p| (p.x, p.z) == (want.x, want.z)),
            "NO RESULT: {name}: the open-ground steps"
        );
        for (f, face, z) in &posts {
            let start = v3(face - 1_000_000, 0, *z);
            let got = pushed(surface, g, start, v3(1_400_000, 0, 0), 30);
            let want = face - 341_000;
            say!(
                "CHECK 5 {name}: pushed east from {start:?} into {f}'s west post, its face at x {face}: {got:?}, should stop at x {want}"
            );
            assert!(
                got.is_some_and(|p| (p.x - want).abs() <= 1_000),
                "NO RESULT: {name}: the push into {f}'s post"
            );
        }
    }
    say!("VERDICT: every check passed");

    // The walk's parts, from the first with an entry after `at` to the one that holds entry `to`, and no further.
    let mut parts = parts_in(&from.join("w/log"));
    let holds_entry = |p: &replica::effects::Part, yes: &dyn Fn(u64) -> bool| {
        p.effects.iter().any(|e| yes(e.envelope.sequence))
    };
    let first = (parts.iter())
        .position(|p| holds_entry(p, &|n| n > at))
        .expect("parts after the walk's first entry");
    let last = (parts.iter())
        .position(|p| holds_entry(p, &|n| n == to))
        .expect("the part with the walk's last entry");
    parts.truncate(last + 1);
    parts.drain(..first);
    // The kept parts are unbroken: each tick and each entry follows the one before, from just after `at`.
    let numbers = |p: &replica::effects::Part| -> Vec<u64> {
        p.effects.iter().map(|e| e.envelope.sequence).collect()
    };
    let ticks: Vec<i64> = (parts.iter())
        .map(|p| num(p.rest.get(&answers::TICK).expect("a tick")))
        .collect();
    let entries: Vec<u64> = parts.iter().flat_map(numbers).collect();
    say!(
        "THE CARRY'S PARTS: {first} (tick {}, entries {:?}) to {last} (tick {}, entries {:?})",
        ticks[0],
        numbers(&parts[0]),
        ticks[ticks.len() - 1],
        numbers(&parts[parts.len() - 1])
    );
    assert!(
        ticks.windows(2).all(|t| t[1] == t[0] + 1)
            && entries.windows(2).all(|e| e[1] == e[0] + 1)
            && entries[0] == at + 1
            && numbers(&parts[parts.len() - 1]).contains(&to),
        "NO RESULT: the kept parts are broken, or don't start and end where they should"
    );
    for (name, surface) in grounds {
        replay_rows(&parts, g, follower, name, surface, edge);
    }
}

/// Follower `body`'s logged inputs in `parts`, stepped on `surface`, and how its x compares with the edge's.
fn replay_rows(
    parts: &[replica::effects::Part],
    g: Id,
    body: &str,
    name: &str,
    surface: &sim::mover::Surface,
    edge: i64,
) {
    use replica::pose::{ControllerInput, Frame, Mode};
    let mut rows: Vec<(i64, Vec3)> = Vec::new();
    let mut inputs: BTreeMap<i64, Vec3> = BTreeMap::new();
    let mut id = None;
    for p in parts {
        let Some(tick) = p.rest.get(&answers::TICK).map(num) else {
            continue;
        };
        for e in p.effects.iter().filter(|e| show(e.envelope.node) == body) {
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() == "souls:order-input"
                    && let Some(Value::Array(v)) = ev.fields.get(&2)
                {
                    inputs.insert(tick, v3(num(&v[0]), num(&v[1]), num(&v[2])));
                }
            }
        }
        if let Some(Value::Array(r)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in r.iter().filter_map(worldd::bodies::read_row) {
                if show(b) == body {
                    id = Some(b);
                    rows.push((tick, pose.position));
                }
            }
        }
    }
    let (Some(id), Some(&(t0, from))) = (id, rows.first()) else {
        say!("REPLAY on {name}: NO RESULT: no rows of {body} after the moment");
        return;
    };
    let frame = Frame {
        node: g,
        slot: None,
    };
    let mut b = match surface.place(id, frame, from, Quat::IDENTITY) {
        Ok(b) => b,
        Err(r) => {
            say!("REPLAY on {name}: it can't stand where its first row is: {r:?}");
            return;
        }
    };
    let logged: BTreeMap<i64, Vec3> = rows.iter().copied().collect();
    let last = rows.last().unwrap().0;
    let (mut same, mut first, mut most, mut seen) = (0, None, 0, 0);
    let (mut west, mut run, mut longest) = (from.x, 0, 0);
    for tick in t0 + 1..=last {
        let input = ControllerInput {
            velocity: inputs.get(&tick).copied().unwrap_or(Vec3::ZERO),
            mode: Mode::Surface,
        };
        surface
            .step(&mut b, input, 50_000, tick * 50_000)
            .expect("a step");
        let Some(want) = logged.get(&tick) else {
            continue;
        };
        seen += 1;
        let at = b.pose.position;
        west = west.min(at.x);
        run = if (at.x - edge).abs() <= 2 { run + 1 } else { 0 };
        longest = longest.max(run);
        let off = (at.x - want.x).abs().max((at.z - want.z).abs());
        most = most.max(off);
        if off <= 2 {
            same += 1;
        } else if first.is_none() {
            first = Some((tick - t0, at, *want));
        }
    }
    let verdict = if west < edge - 2 {
        "PASSED"
    } else if longest >= 2 {
        "HELD"
    } else {
        "OTHER"
    };
    say!(
        "VERDICT {name}: {verdict}: at most {longest} replayed rows in a row within 2 µm of x {edge}; its furthest west is x {west}"
    );
    say!(
        "REPLAY of {body} on {name}: {} rows, {} inputs; {same} of {seen} later rows are the same to 2 µm, at most {most} µm off; the first that isn't (ticks on, replayed, logged): {first:?}; it ends at {:?}, the log at {:?}",
        rows.len(),
        inputs.len(),
        b.pose.position,
        rows.last().unwrap().1
    );
}

/// What the world said of any body in each kept log, by [`world_said`], its known answers first: each move with the
/// body it moved (always the entry's own node, or it is an error), where from, where to and when, and whether that was
/// before, during or after that log's carry. `KEPT_LOGS`: `name=file=first:last`, `+` between them, the carry's first
/// and last entries. `KEPT_CARRIERS`: its two carriers. How often the raw bytes hold each event's name must be how many
/// the reader has, the entries' numbers must follow on, and the log must not be torn, or there is no result.
#[test]
#[ignore = "reads kept logs named by KEPT_LOGS"]
fn kept_logs_world_moves() {
    known_the_body_the_world_moved_is_the_one_its_entry_is_on();
    let carriers = std::env::var("KEPT_CARRIERS").expect("KEPT_CARRIERS");
    let carriers: Vec<&str> = carriers.split(',').collect();
    for one in std::env::var("KEPT_LOGS").expect("KEPT_LOGS").split('+') {
        let [name, file, carry] = one.split('=').collect::<Vec<_>>()[..] else {
            panic!("KEPT_LOGS: {one}");
        };
        let (first, last) = carry.split_once(':').expect("first:last");
        let (first, last): (u64, u64) = (first.parse().unwrap(), last.parse().unwrap());
        let bytes = std::fs::read(file).unwrap();
        let found = sim::log::recover(&bytes).unwrap();
        assert!(found.torn.is_none(), "NO RESULT: {name}: a torn end");
        let parts = parts_in(Path::new(file));
        let mut bodies: Vec<Id> = Vec::new();
        for p in &parts {
            if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
                for (b, ..) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if !bodies.contains(&b) {
                        bodies.push(b);
                    }
                }
            }
        }
        let all = || parts.iter().flat_map(|p| p.effects.iter());
        let entries: Vec<u64> = all().map(|e| e.envelope.sequence).collect();
        assert!(
            entries.windows(2).all(|e| e[1] == e[0] + 1),
            "NO RESULT: {name}: the entries don't follow on"
        );
        for event in [
            "souls:step-aside",
            "souls:walk-out",
            "souls:walked-out",
            "souls:restarted",
            "souls:make-way",
            "souls:shoulder-turn",
        ] {
            let raw = (bytes.windows(event.len()))
                .filter(|b| *b == event.as_bytes())
                .count();
            let read = (all().flat_map(|e| e.events.iter().flatten()))
                .filter(|e| e.name.as_str() == event)
                .count();
            say!("{name}: {event}: {raw} in the raw bytes, {read} read");
            assert_eq!(raw, read, "NO RESULT: {name}: {event}");
        }
        let (mut moves, mut said_only, mut carriers_before) = (0, 0, 0);
        for (k, p) in parts.iter().enumerate() {
            let tick = p.rest.get(&answers::TICK).map(said);
            for e in &p.effects {
                let told = world_said([e].into_iter(), &bodies);
                for s in told.unwrap_or_else(|e| panic!("NO RESULT: {name}: {e}")) {
                    let n = e.envelope.sequence;
                    let when = if n < first {
                        "before"
                    } else if n <= last {
                        "during"
                    } else {
                        "after"
                    };
                    let carrier = carriers.contains(&show(s.body).as_str());
                    let fields: Vec<String> = (e.events.iter().flatten())
                        .flat_map(|ev| ev.fields.iter())
                        .map(|(k, v)| format!("{k}: {}", said(v)))
                        .collect();
                    say!(
                        "{name}: part {k}, tick {tick:?}, entry {n} ({when} the carry {first}:{last}), at {} µs: {} {}, a carrier: {carrier}; on {}; {{{}}}: {}",
                        e.envelope.at,
                        if s.moves { "MOVED" } else { "said of" },
                        show(s.body),
                        show(e.envelope.node),
                        fields.join(", "),
                        s.text
                    );
                    if s.moves {
                        moves += 1;
                    } else {
                        said_only += 1;
                    }
                    if s.moves && carrier && when == "before" {
                        carriers_before += 1;
                    }
                }
            }
        }
        say!(
            "VERDICT {name}: {} entries, {} bodies; moves by the world: {moves}, of a carrier before its carry: {carriers_before}; other things it said: {said_only}",
            entries.len(),
            bodies.len()
        );
    }
}
