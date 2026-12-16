//! #5735 B2–B7, and B8 (#5911: a set-down cut off by a restart): parts' live walk maps, safe landings, and unchanged restart positions (#7128: a crew's lift and
//! landing are written with the walkers' maps). These tests use fresh synthetic worlds and read every body row,
//! including parts with no effects. B1 is `creator_geometry`'s start-up walk (#7101); the own-member landing pause
//! comes with the member leave (rack cut 2l).
#![allow(clippy::disallowed_methods)]

include!("walk_map/support.rs");

fn scratch(tag: &str) -> PathBuf {
    let root = std::env::var_os("SOULS_TEST_SCRATCH").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.local/walk-map"),
        PathBuf::from,
    );
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let d = root.join(format!("{tag}-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    d.canonicalize().unwrap()
}

fn p(x: i64, z: i64) -> Vec3 {
    Vec3::new(-36 * M + x, 0, 30 * M + z)
}

/// The same two-grip load rule on a crate, without assembly roles or joint rules.
fn crate_entry() -> json::Value {
    json::parse(
        r#"{
      "format":"souls-entry/1", "kind":"test:crate", "owner":"thing",
      "points": {
        "left":{"role":"grip","at_mm":[0,300,-1000]},
        "middle":{"role":"grip","at_mm":[0,300,0]},
        "right":{"role":"grip","at_mm":[0,300,1000]}
      },
      "geometry":{"bounds_mm":[600,600,2000],"solids_mm":[[0,0,300,1000,0,0,600]]},
      "motion":{"how":"two_hands"}, "loose":{"ever":true}
    }"#,
    )
    .unwrap()
}

/// A supported low beam, a free-standing frame, and a crate, away from the test world's buildings.
fn facts(d: &Path, recorded_solids: bool) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for f in std::fs::read_dir(root.join("construction")).unwrap() {
        let path = f.unwrap().path();
        if path.extension().is_some_and(|s| s == "json") {
            std::fs::copy(&path, entries.join(path.file_name().unwrap())).unwrap();
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    std::fs::write(entries.join("crate.json"), crate_entry().to_json()).unwrap();
    std::fs::write(
        entries.join("supports.json"),
        r#"{
      "format":"souls-entry/1", "kind":"test:supports", "owner":"thing",
      "slots":{"load":{"admits":"thing","kinds":["mars:rack_beam"],"most":1,"at_mm":[0,400,0]}},
      "geometry":{"under":"open","bounds_mm":[200,400,2800],
        "solids_mm":[[0,-1300,100,100,0,0,400],[0,1300,100,100,0,0,400]]},
      "motion":{"how":"fixed"}
    }"#,
    )
    .unwrap();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |n: i64| json::Value::Int(i128::from(n));
    for (key, value) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(kinds)) = (key.as_str(), &mut *value) {
            for (r, kind) in [("crate@1", "test:crate"), ("supports@1", "test:supports")] {
                kinds.push(
                    json::parse(&format!(
                        r#"{{"ref":"{r}","hash":"{}","name":"{kind}","form":"point"}}"#,
                        replica::encode::to_hex(&replica::ids::sha256(r.as_bytes()))
                    ))
                    .unwrap(),
                );
            }
        }
        if let ("things", json::Value::Arr(things)) = (key.as_str(), value) {
            for (name, kind, parent, at) in [
                ("supports", "supports@1", None, [-36_000, 0, 30_000, 0]),
                (
                    "low",
                    "testworld-rack-beam@1",
                    Some("supports"),
                    [0, 400, 0, 0],
                ),
                (
                    "standing",
                    "testworld-rack-upright@1",
                    None,
                    [-30_000, 0, 30_000, 0],
                ),
                ("crate", "crate@1", None, [-36_000, 0, 38_000, 0]),
            ] {
                let mut fields = vec![
                    ("id".into(), json::Value::s(name)),
                    ("ref".into(), json::Value::s(kind)),
                    ("def".into(), json::Value::s(kind)),
                    (
                        "parent".into(),
                        parent.map_or(json::Value::Null, json::Value::s),
                    ),
                    ("pose".into(), json::Value::Arr(at.map(num).to_vec())),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s(name)),
                ];
                if name == "crate" && recorded_solids {
                    fields.push((
                        "solids".into(),
                        json::parse("[[0,0,300,1000,0,0,600,5,0]]").unwrap(),
                    ));
                }
                if name == "standing" {
                    fields.push((
                        "solids".into(),
                        json::parse("[[-571,0,38,38,0,0,2438,5,0],[571,0,38,38,0,0,2438,5,0]]")
                            .unwrap(),
                    ));
                }
                if name == "supports" {
                    fields.push((
                        "solids".into(),
                        json::parse("[[0,-1300,100,100,0,0,400,5,0],[0,1300,100,100,0,0,400,5,0]]")
                            .unwrap(),
                    ));
                }
                if name == "low" {
                    fields.push(("slot".into(), json::parse(r#"{"n":1}"#).unwrap()));
                }
                if name == "supports" {
                    fields.push((
                        "slots".into(),
                        json::parse(r#"[{"n":1,"at":[0,400,0],"yaw":0,"capacity":1}]"#).unwrap(),
                    ));
                }
                things.push(json::Value::Obj(fields));
            }
        }
    }
    f.to_json()
}

const SHORT_MM: i64 = 700;
/// The carried crate is 600 mm high, held at its middle 1,050 mm above
/// the floor. Only the third walker is shorter than the 750 mm underside.
/// A set-down would still bury this body. Use the ordinary body catalogue.
fn short_walker(w: &Seeded) {
    let bodies = format!(
        r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"short","hash":"{}","size":"standard","height":{SHORT_MM},"hover":0}}]}}"#,
        "31".repeat(32)
    );
    std::fs::write(w.dir.join("bodies.json"), bodies).unwrap();
    let file = w.dir.join("world.json");
    let mut meta = json::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let json::Value::Obj(top) = &mut meta else {
        panic!("world")
    };
    let (_, json::Value::Arr(rows)) = top.iter_mut().find(|(k, _)| k == "souls").unwrap() else {
        panic!("souls")
    };
    let json::Value::Arr(third) = &mut rows[2] else {
        panic!("third walker")
    };
    assert_eq!(third.len(), 3);
    third.push(json::Value::s("short"));
    std::fs::write(file, meta.to_json()).unwrap();
}

struct Case {
    w: Seeded,
    process: Option<Served>,
    /// On the test clock (#6999): what runs its ticks while the test waits as on the wall clock ([`Ticking`]).
    ticking: Option<Ticking>,
    clocked: bool,
    socket: PathBuf,
    hands: Vec<Hand>,
    nodes: BTreeMap<String, Id>,
}

/// Asks a world on the test clock (`<socket>.clock`, #6999) to run to tick `to` once it has been handed `sent` intents
/// (`to` = `i64::MIN` runs none): the tick it stands at, and the intents it has been handed.
fn clock_ask(clock: &mut UnixStream, to: i64, sent: u64) -> (i64, u64) {
    let mut ask = to.to_be_bytes().to_vec();
    ask.extend(sent.to_be_bytes());
    clock.write_all(&ask).unwrap();
    let (mut b8, mut state, mut b4) = ([0u8; 8], [0u8; 32], [0u8; 4]);
    clock.read_exact(&mut b8).unwrap();
    let tick = i64::from_be_bytes(b8);
    clock.read_exact(&mut state).unwrap();
    clock.read_exact(&mut b8).unwrap();
    let handed = u64::from_be_bytes(b8);
    clock.read_exact(&mut b4).unwrap();
    for _ in 0..u32::from_be_bytes(b4) {
        clock.read_exact(&mut b4).unwrap();
        let mut frame = vec![0u8; u32::from_be_bytes(b4) as usize];
        clock.read_exact(&mut frame).unwrap();
    }
    (tick, handed)
}

/// Runs a world on the test clock one tick at a time, on its own thread, until stopped: the case's walks and waits
/// go on as on the wall clock, and a test stops it to run the ticks it names itself.
struct Ticking {
    stop: std::sync::Arc<std::sync::atomic::AtomicBool>,
    thread: Option<std::thread::JoinHandle<UnixStream>>,
}

impl Ticking {
    fn start(socket: &Path) -> Self {
        let mut clock = connect_socket(&socket.with_extension("clock"));
        clock
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stopped = std::sync::Arc::clone(&stop);
        let thread = std::thread::spawn(move || {
            let (mut tick, _) = clock_ask(&mut clock, i64::MIN, 0);
            while !stopped.load(std::sync::atomic::Ordering::Acquire) {
                tick = clock_ask(&mut clock, tick + 1, 0).0;
                std::thread::sleep(Duration::from_millis(1));
            }
            clock
        });
        Self {
            stop,
            thread: Some(thread),
        }
    }

    /// Stops the ticks: none runs after this returns, until the test asks on the clock it gets back.
    fn stop(mut self) -> UnixStream {
        self.stop.store(true, std::sync::atomic::Ordering::Release);
        self.thread.take().unwrap().join().unwrap()
    }
}

/// A world served on the test clock when `clocked`, else on the wall clock.
fn serve_clocked(w: &Seeded, socket: &Path, clocked: bool) -> Served {
    if clocked {
        serve_env(w, socket, None, &[("WORLDD_TEST_CLOCK", "1")])
    } else {
        serve_with(w, socket, None)
    }
}

impl Case {
    /// On the test clock: stops its [`Ticking`] and hands back the clock, for the test to name the ticks that run.
    fn stop_ticking(&mut self) -> Option<UnixStream> {
        self.ticking.take().map(Ticking::stop)
    }

    fn new(tag: &str) -> Self {
        Self::with_solids(tag, true)
    }

    fn with_solids(tag: &str, recorded_solids: bool) -> Self {
        Self::served(tag, recorded_solids, false)
    }

    /// A case served on the test clock, its ticks run by a [`Ticking`] until a test stops it ([`Case::stop_ticking`]).
    fn clocked(tag: &str) -> Self {
        Self::served(tag, true, true)
    }

    fn served(tag: &str, recorded_solids: bool, clocked: bool) -> Self {
        let d = scratch(tag);
        let text = facts(&d, recorded_solids);
        Self::from_facts(d, text, clocked)
    }

    fn from_facts(d: PathBuf, text: String, clocked: bool) -> Self {
        Self::setup(d, text, clocked, false)
    }

    fn setup(d: PathBuf, text: String, clocked: bool, short: bool) -> Self {
        let nodes = import_eden::load(&text)
            .unwrap()
            .nodes
            .into_iter()
            .collect();
        let w = seed_entries(&d, &text, 3, (-42, 35), Some(&d.join("entries")));
        if short {
            short_walker(&w);
        }
        // #7515: its sockets in a short folder, never under the checkout (`world_child::socket_dir`).
        let socket = world_child::socket_dir(&d.file_name().unwrap().to_string_lossy()).join("s");
        let process = serve_clocked(&w, &socket, clocked);
        process.line("listening ", 120);
        let ticking = clocked.then(|| Ticking::start(&socket));
        let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let mut c = Self {
            w,
            process: Some(process),
            ticking,
            clocked,
            socket,
            hands,
            nodes,
        };
        for i in 0..3 {
            c.walk(i, p(-6 * M + i as i64 * 2 * M, 5 * M));
        }
        c
    }

    fn walk(&mut self, hand: usize, to: Vec3) -> Got {
        let got = self.aim(hand, to);
        assert_eq!(got.kind, 1, "walk: {}", got.why);
        got
    }

    fn aim(&mut self, hand: usize, to: Vec3) -> Got {
        self.hands[hand].walk_to(self.w.ground, to);
        socket_end(&mut self.hands[hand].s)
    }

    fn at(&self, hand: usize) -> Vec3 {
        last_row(&self.w, body_of(&self.w, self.w.souls[hand])).expect("body row")
    }

    fn crew(&mut self, name: &str, at: Vec3, load: &json::Value) -> Id {
        self.crew_members(name, at, load, false)
    }

    fn crew_members(&mut self, name: &str, at: Vec3, load: &json::Value, side: bool) -> Id {
        let [back, front] = sim::activity::carry::Load::of(load).unwrap().places();
        for (i, z) in [(0, front), (1, back)] {
            self.walk(i, Vec3::new(at.x - 2 * M, 0, at.z + z));
            self.walk(i, Vec3::new(at.x, 0, at.z + z));
        }
        let body = body_of(&self.w, self.w.souls[1]);
        let got = self.hands[0].act(
            "activity:offer",
            self.w.ground,
            BTreeMap::from([
                (1, pinned_activity(&self.w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![body.to_value()])),
            ]),
        );
        assert_eq!(got.kind, 1, "offer: {got:?}");
        let crew = created_by(&self.w, &got.entries, "mars:carry_activity@");
        let got = self.hands[1].act("activity:accept", crew, BTreeMap::new());
        assert_eq!(got.kind, 1, "accept: {got:?}");
        if side {
            self.walk(2, Vec3::new(at.x - 750_000, 0, at.z));
            let joined = self.hands[2].act(
                "activity:join",
                crew,
                BTreeMap::from([(1, Value::Text(Name::new("mars:side").unwrap()))]),
            );
            assert_eq!(joined.kind, 1, "third member joins before lift: {joined:?}");
        }
        let got = self.hands[0].act(
            "carry:lift",
            crew,
            BTreeMap::from([(1, self.nodes[name].to_value())]),
        );
        assert_eq!(got.kind, 1, "lift: {got:?}");
        self.settle();
        crew
    }

    fn settle(&self) {
        let bodies: Vec<_> = self.w.souls.iter().map(|s| body_of(&self.w, *s)).collect();
        rest(&self.w, &self.socket, &bodies);
    }

    fn carry(&mut self, by: Vec3) {
        let a = self.at(0);
        let goal = Vec3::new(a.x + by.x, 0, a.z + by.z);
        self.walk(0, goal);
        self.settle();
        assert!(
            distance(self.at(0), goal) < 50_000,
            "the carry reached its destination"
        );
    }

    fn down(&mut self, crew: Id, leave: bool) -> Got {
        let got = self.hands[1].act(
            if leave {
                "activity:leave"
            } else {
                "carry:set-down"
            },
            crew,
            BTreeMap::new(),
        );
        self.settle();
        got
    }

    fn restart(&mut self) {
        self.hands.clear();
        self.stop_ticking();
        let clocked = self.clocked;
        self.process.take();
        let process = serve_clocked(&self.w, &self.socket, clocked);
        process.line("listening ", 120);
        self.process = Some(process);
        self.ticking = clocked.then(|| Ticking::start(&self.socket));
        self.hands = self
            .w
            .souls
            .iter()
            .map(|s| Hand::new(&self.socket, &self.w, *s))
            .collect();
        self.settle();
    }
}

// The live sync and log-row readers are shared with the tested restart reader, copied as new fixture code.
include!("walk_map/positions.rs");

fn distance(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

#[test]
fn b2_a_taken_part_releases_its_old_ground_immediately() {
    let mut c = Case::new("b2");
    c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    c.walk(2, p(0, 8 * M));
    assert!(
        distance(c.at(2), p(0, 8 * M)) < 50_000,
        "B2: old footprint stays shut: {:?}",
        c.at(2)
    );
}

fn landing(leave: bool, occupied: bool) {
    let d = scratch(if leave { "b4" } else { "b3" });
    let text = facts(&d, true);
    let mut c = Case::setup(d, text, false, occupied);
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    if occupied {
        // The full-height refusal is exercised by landing_stranger's
        // a_standard_walker_cannot_enter_the_held_crate. Check the served
        // visitor and the actual gap before asking it to obstruct the landing.
        let visitor = body_of(&c.w, c.w.souls[2]);
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        let fields = tree.node(tree.handle(visitor).unwrap()).unwrap().fields();
        let bodies = std::fs::read_to_string(c.w.dir.join("bodies.json")).unwrap();
        let catalogue = skills::wear::Catalogue::read(&bodies).unwrap();
        let build = skills::wear::built(Some(&catalogue), fields).unwrap();
        let ordinary = replica::kinds::sizes::Build::STANDARD;
        assert_eq!(
            build,
            replica::kinds::sizes::Build {
                height_mm: SHORT_MM,
                ..ordinary
            }
        );
        let held = where_is(&c.w, crew).2;
        let load = sim::activity::carry::Load::of(&crate_entry()).unwrap();
        let underside = held.y + load.above - load.half.y;
        assert!(build.height_mm * 1000 < underside && underside < ordinary.height_mm * 1000);
        c.walk(2, center);
        let stood = c.at(2);
        assert_eq!(stood.y, 0);
        let dx = ((stood.x - held.x).abs() - load.half.x).max(0);
        let dz = ((stood.z - held.z).abs() - load.half.z).max(0);
        assert!(
            i128::from(dx).pow(2) + i128::from(dz).pow(2)
                < i128::from(build.size.radius_mm() * 1000).pow(2),
            "under the crate: {stood:?}, held {held:?}"
        );
        assert_eq!(where_is(&c.w, c.nodes["crate"]).0, Some(crew));
    }
    let before = logged(&c.w).len();
    // #7250: a leave that would set the load down on a stranger waits, the world saying why on the crew, and is
    // answered once the stranger steps clear.
    let got = if leave && occupied {
        let stranger = body_of(&c.w, c.w.souls[2]);
        c.hands[1].send_to("activity:leave", Some(crew), BTreeMap::new());
        let end = Instant::now() + Duration::from_secs(20);
        while !logged(&c.w)[before..]
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .any(|e| {
                e.name.as_str() == "souls:set-down-waiting"
                    && e.fields.get(&5) == Some(&Value::Array(vec![stranger.to_value()]))
            })
        {
            assert!(
                Instant::now() < end,
                "the world never said why the leave waits"
            );
            std::thread::sleep(Duration::from_millis(100));
        }
        let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
        assert_ne!(
            parent,
            Some(c.w.ground),
            "held while the stranger stands there"
        );
        c.walk(2, Vec3::new(center.x + 3 * M, 0, center.z));
        let got = socket_end(&mut c.hands[1].s);
        c.settle();
        got
    } else {
        c.down(crew, leave)
    };
    if leave {
        assert_eq!(got.kind, 1, "leaving is accepted: {got:?}");
        let body = body_of(&c.w, c.w.souls[1]);
        let (copy, _) = served_copy(&c.w);
        assert!(
            !copy
                .tree()
                .links_at(body)
                .iter()
                .any(|link| link.other == crew
                    && copy.tree().ty(link).as_str() == replica::activity::MEMBER),
            "the leaver is no longer a member"
        );
        let at = c.at(1);
        c.walk(1, Vec3::new(at.x - 2 * M, 0, at.z));
    }
    let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
    if parent == Some(c.w.ground) {
        for hand in 0..3 {
            let body = c.at(hand);
            let dx = ((body.x - at.x).abs() - 300_000).max(0);
            let dz = ((body.z - at.z).abs() - M).max(0);
            assert!(
                i128::from(dx).pow(2) + i128::from(dz).pow(2)
                    >= i128::from(sim::ground::HUMAN_RADIUS * 1000).pow(2),
                "part came down on body {hand}: {body:?}, part {at:?}"
            );
        }
        c.aim(2, at);
        assert!(
            distance(c.at(2), at) >= 580_000,
            "new footprint stays open: {:?}",
            c.at(2)
        );
    } else {
        assert!(occupied, "an unobstructed set-down must finish");
    }
    if occupied && !leave {
        let body = body_of(&c.w, c.w.souls[2]);
        assert!(
            got.why.contains(&replica::world_model::show(body))
                || logged(&c.w)[before..]
                    .iter()
                    .flat_map(|p| &p.effects)
                    .flat_map(|e| e.events.iter().flatten())
                    .any(|e| e.fields.values().any(|v| v == &body.to_value())),
            "the landing names who is in the way"
        );
    }
}

#[test]
fn b3_set_down_blocks_walkers_and_never_buries_a_stranger() {
    let cases: [fn(); 2] = [|| landing(false, false), || landing(false, true)];
    let failures = cases
        .into_iter()
        .filter(|case| std::panic::catch_unwind(*case).is_err())
        .count();
    assert_eq!(failures, 0, "both set-down cases must hold");
}

#[test]
fn b4_a_carrier_leaving_never_drops_a_part_on_a_stranger() {
    landing(true, true);
}

#[test]
fn b5_twenty_restarts_after_take_and_set_down_move_nobody() {
    let mut c = Case::new("b5");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let got = c.down(crew, false);
    assert_eq!(got.kind, 1, "free set-down: {got:?}");
    let (_, _, at) = where_is(&c.w, c.nodes["crate"]);
    c.aim(2, at);
    let before: Vec<_> = (0..3).map(|i| c.at(i)).collect();
    let saved: BTreeMap<_, _> =
        c.w.souls
            .iter()
            .zip(&before)
            .map(|(soul, position)| (body_of(&c.w, *soul), *position))
            .collect();
    for restart in 1..=20 {
        let first = logged(&c.w).len();
        c.restart();
        let after: Vec<_> = (0..3).map(|i| c.at(i)).collect();
        assert_eq!(after, before, "B5: restart {restart} moved a body");
        // Include answer-only and empty-effect records: a startup jump followed by a correction back must
        // fail even when the live, settled position above is unchanged.
        // A restart writes no row for a body that stands where its last row has it (`Bodies::moved_and_poses`);
        // every row it does write is checked here, and the live positions above.
        for part in &logged(&c.w)[first..] {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if let Some(position) = saved.get(&body) {
                        assert_eq!(
                            pose.position, *position,
                            "B5: restart {restart} published a transient body move"
                        );
                    }
                }
            }
        }
    }
}

#[test]
fn b6_a_carry_follower_keeps_a_walkers_distance_from_strangers() {
    let mut c = Case::new("b6");
    c.crew("crate", p(0, 8 * M), &crate_entry());
    let follower = c.at(1);
    let stranger = Vec3::new(follower.x + 2 * M, 0, follower.z);
    c.walk(2, stranger);
    let mut stranger_at = c.at(2);
    let before = logged(&c.w).len();
    c.carry(Vec3::new(4 * M, 0, 0));
    let follower = body_of(&c.w, c.w.souls[1]);
    let stranger_body = body_of(&c.w, c.w.souls[2]);
    let mut seen = 0;
    for part in &logged(&c.w)[before..] {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            if let Some((_, pose, _)) = rows
                .iter()
                .filter_map(worldd::bodies::read_row)
                .find(|(body, _, _)| *body == stranger_body)
            {
                stranger_at = pose.position;
            }
            for (_, pose, _) in rows
                .iter()
                .filter_map(worldd::bodies::read_row)
                .filter(|(b, _, _)| *b == follower)
            {
                seen += 1;
                assert!(
                    distance(pose.position, stranger_at)
                        >= 2 * skills::route::ROOM + skills::route::SLACK,
                    "B6: follower overlaps stranger: follower {:?}, stranger {:?}, distance {}",
                    pose.position,
                    stranger_at,
                    distance(pose.position, stranger_at)
                );
            }
        }
    }
    assert!(seen > 5, "the follower was observed");
    assert!(
        c.at(1).x > stranger.x + 2 * skills::route::ROOM + skills::route::SLACK,
        "the follower passed the stranger instead of stopping before it"
    );
}

#[test]
fn b7_a_crate_uses_the_same_obstacle_and_landing_rules() {
    landing(false, false);
    landing(false, true);
    landing(true, true);
}

/// The set-down rows of the log's tick parts (field 7, #5911): each `[intent id, actor key, actor, sequence]`.
fn accepted_setdowns(w: &Seeded) -> Vec<(Id, Vec<u8>, u64)> {
    logged_all(w)
        .iter()
        .filter_map(|p| match p.rest.get(&7) {
            Some(Value::Array(rows)) => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match row {
            Value::Array(r) => match r.as_slice() {
                [id, Value::Bytes(key), _, Value::Uint(seq)] => {
                    Some((replica::effects::read_id(id).ok()?, key.clone(), *seq))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// Every tick part of the log, with no effects too (an acceptance part may have none).
fn logged_all(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// The answer frames the log holds for intent `id` (field 3 of its ANSWERED rows), decoded.
fn answers_for(w: &Seeded, id: Id) -> Vec<Vec<u8>> {
    logged_all(w)
        .iter()
        .filter_map(|p| match p.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|row| match row {
            Value::Map(m) if m.get(&3) == Some(&id.to_value()) => match m.get(&4) {
                Some(Value::Bytes(f)) => Some(f.clone()),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// A Soul as an intent's actor (field 1), as intake keys it.
fn soul_actor(soul: Id) -> Value {
    Value::Map(BTreeMap::from([(1, Value::Uint(1)), (2, soul.to_value())]))
}

#[test]
fn b8_a_set_down_cut_off_by_a_restart_is_answered_interrupted_once_by_its_own_identity() {
    // #5911 through intake, on the test clock: both carriers ask to set the crate down, and the world is stopped on
    // the tick whose record holds the follower's acceptance (field 7), long before the lowering ends: no tick runs
    // after it, so the stop always comes before the final answer.
    let mut c = Case::clocked("b8");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let sequences: Vec<u64> = c.hands.iter().map(|h| h.sequence).collect();
    let mut clock = c.stop_ticking().expect("served on the test clock");
    let (mut tick, handed) = clock_ask(&mut clock, i64::MIN, 0);
    c.hands[1].send_to("carry:set-down", Some(crew), BTreeMap::new());
    c.hands[0].send_to("carry:set-down", Some(crew), BTreeMap::new());
    let key = encode(&soul_actor(c.w.souls[1])).unwrap();
    let taken = |c: &Case| {
        accepted_setdowns(&c.w)
            .into_iter()
            .any(|(_, k, seq)| k == key && seq == sequences[1] + 1)
    };
    // Each run waits until the world has both intents and its tick is on the disk.
    for _ in 0..3 {
        if taken(&c) {
            break;
        }
        tick = clock_ask(&mut clock, tick + 1, handed + 2).0;
    }
    assert!(
        taken(&c),
        "the tick that took the set-down recorded it in field 7"
    );
    drop(clock);
    c.process.take();
    c.hands.clear();
    // Only the stop needs the test clock. A restart on it does not reach "listening" today, so the restarts run on
    // the wall clock.
    c.clocked = false;
    let keys: Vec<Vec<u8>> = (0..2)
        .map(|i| encode(&soul_actor(c.w.souls[i])).unwrap())
        .collect();
    let accepted = accepted_setdowns(&c.w);
    let mine = |hand: usize| {
        accepted
            .iter()
            .find(|(_, k, seq)| *k == keys[hand] && *seq == sequences[hand] + 1)
            .map(|(id, ..)| *id)
    };
    let first = mine(1).expect("the tick that took the set-down recorded its intent id in field 7");
    let open: Vec<Id> = accepted
        .iter()
        .map(|(id, ..)| *id)
        .filter(|id| answers_for(&c.w, *id).is_empty())
        .collect();
    assert!(open.contains(&first), "stopped before its final answer");
    let second = mine(0).expect("the leader's set-down is recorded by its own identity too");
    assert_ne!(second, first, "the second Soul keeps its own intent id");
    // After each restart, a retry of the follower's request is answered through a tick, and a reply leaves only once its
    // tick's record (with the first tick's `act.interrupted` rows before it) is on the disk: the log is read after it.
    let retry = |c: &mut Case| {
        c.hands[1].sequence = sequences[1];
        c.hands[1].send_to("carry:set-down", Some(crew), BTreeMap::new());
        socket_end(&mut c.hands[1].s)
    };
    c.restart();
    let after_first = retry(&mut c);
    assert_eq!(
        answers_for(&c.w, first).len(),
        1,
        "the first restart answered it, on the disk before the world stops"
    );
    c.restart();
    let after_second = retry(&mut c);
    for id in &open {
        let frames = answers_for(&c.w, *id);
        assert_eq!(frames.len(), 1, "answered exactly once over two restarts");
        let got = read_answer(&decode(&frames[0]).unwrap().value);
        assert_eq!(got.kind, 2, "never answered done: {got:?}");
        assert!(got.why.contains("act.interrupted"), "{got:?}");
    }
    for (hand, id) in [(1, first), (0, second)] {
        let frames = answers_for(&c.w, id);
        let Value::Map(f) = decode(&frames[0]).unwrap().value else {
            panic!("a frame")
        };
        let Some(Value::Map(a)) = f.get(&2) else {
            panic!("an answer")
        };
        assert_eq!(
            a.get(&1),
            Some(&soul_actor(c.w.souls[hand])),
            "its own actor"
        );
        assert_eq!(
            a.get(&2),
            Some(&Value::Uint(sequences[hand] + 1)),
            "its own sequence"
        );
    }
    // A retry gets the same answer after each restart, and the second restart and the retries write no second answer.
    let kept = read_answer(&decode(&answers_for(&c.w, first)[0]).unwrap().value);
    for again in [after_first, after_second] {
        assert_eq!(
            (again.kind, &again.why),
            (kept.kind, &kept.why),
            "a retry gets the same answer"
        );
    }
}

fn frame_web_case() -> Case {
    let d = scratch("b8-frame-web");
    let mut value = json::parse(&facts(&d, true)).unwrap();
    let json::Value::Obj(top) = &mut value else {
        panic!("facts")
    };
    let things = top.iter_mut().find(|(k, _)| k == "things").unwrap();
    let json::Value::Arr(things) = &mut things.1 else {
        panic!("things")
    };
    let frame = things
        .iter_mut()
        .find(|thing| thing.get("id").and_then(json::Value::str) == Some("standing"))
        .unwrap();
    let json::Value::Obj(fields) = frame else {
        panic!("standing frame")
    };
    // This fresh frame gets the admitted entry's current rows at start-up.
    fields.retain(|(key, _)| key != "solids");
    things.push(
        json::parse(
            r#"{
        "id":"bent","ref":"bent@1","def":"bent@1","parent":null,
        "pose":[-30000,0,24000,0],"scale_ppm":1000000,"name":"bent"
    }"#,
        )
        .unwrap(),
    );
    let kinds = top.iter_mut().find(|(k, _)| k == "kinds").unwrap();
    let json::Value::Arr(kinds) = &mut kinds.1 else {
        panic!("kinds")
    };
    let hash = replica::encode::to_hex(&replica::ids::sha256(b"bent@1"));
    kinds.push(
        json::parse(&format!(
            r#"{{"ref":"bent@1","hash":"{hash}","name":"mars:timber_bent","form":"point"}}"#
        ))
        .unwrap(),
    );
    std::fs::copy(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/carpentry/timber_bent.json"),
        d.join("entries/timber_bent.json"),
    )
    .unwrap();
    Case::from_facts(d, value.to_json(), false)
}

/// The body's native rows, including parts whose only news is movement.
fn frame_web_walk(c: &mut Case, middle: Vec3) -> Vec<Vec3> {
    let point = |dz| Vec3::new(middle.x, 0, middle.z + dz);
    let (from, to) = (point(-2 * M), point(2 * M));
    let body = body_of(&c.w, c.w.souls[2]);
    c.walk(2, from);
    c.settle();
    let start = c.at(2);
    assert!(distance(start, from) <= 50_000, "walk start {start:?}");
    let before = logged_all(&c.w).len();
    c.walk(2, to);
    c.settle();
    let parts = logged_all(&c.w);
    let rows = parts[before..]
        .iter()
        .filter_map(|part| match part.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => Some(rows),
            _ => None,
        })
        .flatten()
        .filter_map(worldd::bodies::read_row)
        .filter_map(|(id, pose, _)| {
            if id != body {
                return None;
            }
            assert_eq!(pose.frame.node, c.w.ground, "walk stays in ground frame");
            Some(pose.position)
        })
        .collect::<Vec<_>>();
    assert!(rows.len() > 5, "observed {} body rows", rows.len());
    assert!(distance(*rows.last().unwrap(), to) <= 50_000);
    std::iter::once(start).chain(rows).collect()
}

/// Strict distance from either endpoint to the opposite line segment, including interior intersections.
fn web_segments_near(a: [i64; 2], b: [i64; 2], c: [i64; 2], d: [i64; 2], r: i64) -> bool {
    let sub = |p: [i64; 2], q: [i64; 2]| [i128::from(p[0] - q[0]), i128::from(p[1] - q[1])];
    let dot = |p: [i128; 2], q: [i128; 2]| p[0] * q[0] + p[1] * q[1];
    let cross = |p: [i128; 2], q: [i128; 2]| p[0] * q[1] - p[1] * q[0];
    let ab = sub(b, a);
    let cd = sub(d, c);
    if cross(ab, sub(c, a)).signum() * cross(ab, sub(d, a)).signum() < 0
        && cross(cd, sub(a, c)).signum() * cross(cd, sub(b, c)).signum() < 0
    {
        return true;
    }
    let r2 = i128::from(r).pow(2);
    let close = |p, u, v| {
        let edge = sub(v, u);
        let rel = sub(p, u);
        let length = dot(edge, edge);
        let projection = dot(rel, edge);
        if projection <= 0 {
            dot(rel, rel) < r2
        } else if projection >= length {
            let end = sub(p, v);
            dot(end, end) < r2
        } else {
            cross(rel, edge).pow(2) < r2 * length
        }
    };
    close(a, c, d) || close(b, c, d) || close(c, a, b) || close(d, a, b)
}

#[test]
fn b8_a_walker_goes_round_a_standing_frame_not_between_its_posts() {
    let mut c = frame_web_case();
    let frame = p(6 * M, 0);
    let bent = p(6 * M, -6 * M);
    {
        let (copy, _) = served_copy(&c.w);
        let t = copy.tree();
        for (label, file, middle) in [
            ("standing", "rack_upright.json", frame),
            ("bent", "timber_bent.json", bent),
        ] {
            let node = t.node(t.handle(c.nodes[label]).unwrap()).unwrap();
            assert_eq!(node.parent(), Some(c.w.ground));
            let pose = node.place().unwrap();
            assert_eq!(pose.position, middle);
            assert_eq!(pose.orientation, replica::pose::Quat::IDENTITY);
            let entry = json::parse(
                &std::fs::read_to_string(c.w.dir.parent().unwrap().join("entries").join(file))
                    .unwrap(),
            )
            .unwrap();
            let solids = sim::ground::scene::solids_for_entry(&entry).unwrap();
            assert!(solids.is_some(), "{label} declares boxes");
            assert_eq!(
                node.fields().get(&sim::ground::scene::F_SOLIDS),
                solids.as_ref(),
                "{label} uses the admitted entry boxes"
            );
        }
    }

    // A timber bent's gap stays open. Check it first, including on the expected red run.
    let rows = frame_web_walk(&mut c, bent);
    assert!(
        rows.iter().all(|at| (at.x - bent.x).abs() < 800_000),
        "the walker detoured around the timber bent"
    );

    let rows = frame_web_walk(&mut c, frame);
    let r = sim::ground::HUMAN_RADIUS * 1000;
    let (hx, hz) = (610_000, 38_000);
    let corners = [[-hx, -hz], [hx, -hz], [hx, hz], [-hx, hz]];
    let xz = |at: Vec3| [at.x - frame.x, at.z - frame.z];
    for &at in &rows {
        let [x, z] = xz(at);
        let dx = (x.abs() - hx).max(0);
        let dz = (z.abs() - hz).max(0);
        assert!(
            i128::from(dx).pow(2) + i128::from(dz).pow(2) >= i128::from(r).pow(2),
            "between the frame's posts: authoritative row {at:?}"
        );
    }
    assert!(
        rows.windows(2).all(|p| {
            (0..4).all(|k| {
                !web_segments_near(xz(p[0]), xz(p[1]), corners[k], corners[(k + 1) % 4], r)
            })
        }),
        "the segment between two authority rows crossed the frame"
    );
}
