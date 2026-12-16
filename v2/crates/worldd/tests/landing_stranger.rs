//! #7129, on a served world: a crew's set-down never lands its load on a body outside the crew, and a restart moves
//! nobody.
//!
//! - **A set-down onto a stranger** is refused by name before the load moves, naming the body in the way and the next
//!   step; the crew keeps holding, the stranger stands where it stood, and the load comes down once it steps clear.
//! - **A restart moves nobody.** A walker sent to the middle of a set-down load stops outside it (the walkers' map holds
//!   the landing, #7128), and every body stays where it stands across restarts, with no transient move published.
//!
//! The load is a plain two-grip crate with no assembly roles: the rule is the general one. Adapted from the #5735
//! walk-map cases (b3, b5) on the V1 integration branch.
#![allow(clippy::disallowed_methods)]

include!("landing_stranger/support.rs");

fn scratch(tag: &str) -> PathBuf {
    let root = std::env::var_os("SOULS_TEST_SCRATCH").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../.local/landing-stranger"),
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

/// A two-grip load with no assembly roles or joint rules.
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

/// N2's test world with the crate lying on the open ground, away from its buildings.
fn facts(d: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    // The carry activity and the body: no part kinds, so no assembly rule is in play.
    for (from, to) in [
        ("construction/carry.json", "carry.json"),
        ("body/humanoid.json", "humanoid.json"),
    ] {
        std::fs::copy(root.join(from), entries.join(to)).unwrap();
    }
    std::fs::write(entries.join("crate.json"), crate_entry().to_json()).unwrap();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |n: i64| json::Value::Int(i128::from(n));
    for (key, value) in top.iter_mut() {
        if let ("kinds", json::Value::Arr(kinds)) = (key.as_str(), &mut *value) {
            kinds.push(
                json::parse(&format!(
                    r#"{{"ref":"crate@1","hash":"{}","name":"test:crate","form":"point"}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"crate@1"))
                ))
                .unwrap(),
            );
        }
        if let ("things", json::Value::Arr(things)) = (key.as_str(), value) {
            things.push(json::Value::Obj(vec![
                ("id".into(), json::Value::s("crate")),
                ("ref".into(), json::Value::s("crate@1")),
                ("def".into(), json::Value::s("crate@1")),
                ("parent".into(), json::Value::Null),
                (
                    "pose".into(),
                    json::Value::Arr([-36_000, 0, 38_000, 0].map(num).to_vec()),
                ),
                ("scale_ppm".into(), num(1_000_000)),
                ("name".into(), json::Value::s("crate")),
                (
                    "solids".into(),
                    json::parse("[[0,0,300,1000,0,0,600,5,0]]").unwrap(),
                ),
            ]));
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
    socket: PathBuf,
    hands: Vec<Hand>,
    nodes: BTreeMap<String, Id>,
}

impl Case {
    fn new(tag: &str) -> Self {
        Self::new_with(tag, |_, text| text)
    }

    /// [`Case::new`] on the facts `more` makes of N2's test world with the crate (in the scratch folder).
    fn new_with(tag: &str, more: impl FnOnce(&Path, String) -> String) -> Self {
        Self::setup(tag, more, false)
    }

    // #8418: the obstacle to lowering must first be able to walk under the
    // held load. Keep the walking radius, ground and all three routes intact.
    fn under_load(tag: &str) -> Self {
        Self::setup(tag, |_, text| text, true)
    }

    fn setup(tag: &str, more: impl FnOnce(&Path, String) -> String, short: bool) -> Self {
        let d = scratch(tag);
        let text = more(&d, facts(&d));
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
        let process = serve_with(&w, &socket, None);
        process.line("listening ", 120);
        let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let mut c = Self {
            w,
            process: Some(process),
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

    /// Souls 0 and 1 take the load up as a crew, standing at its two places.
    fn crew(&mut self, name: &str, at: Vec3, load: &json::Value) -> Id {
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

    fn set_down(&mut self, crew: Id) -> Got {
        let got = self.hands[1].act("carry:set-down", crew, BTreeMap::new());
        self.settle();
        got
    }

    fn restart(&mut self) {
        // Each Soul's intents go on numbering from where they were: a number used before is answered from its receipt.
        let sequences: Vec<u64> = self.hands.drain(..).map(|h| h.sequence).collect();
        self.process.take();
        let process = serve_with(&self.w, &self.socket, None);
        process.line("listening ", 120);
        self.process = Some(process);
        self.hands = self
            .w
            .souls
            .iter()
            .zip(sequences)
            .map(|(s, sequence)| Hand {
                sequence,
                ..Hand::new(&self.socket, &self.w, *s)
            })
            .collect();
        self.settle();
    }
}

include!("landing_stranger/positions.rs");

fn distance(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// How far `body` stands outside the crate's footprint turned as it lies (`at`, its x and z axes from [`axes_of`]), on
/// the plan, µm: 0 inside it.
fn off_footprint(body: Vec3, (at, ax, az): (Vec3, Vec3, Vec3)) -> i64 {
    let d = (body.x - at.x, body.z - at.z);
    let along = |a: Vec3| {
        (i128::from(d.0) * i128::from(a.x) + i128::from(d.1) * i128::from(a.z)) / i128::from(M)
    };
    let dx = (along(ax).abs() - 300_000).max(0);
    let dz = (along(az).abs() - i128::from(M)).max(0);
    (dx * dx + dz * dz).isqrt() as i64
}

/// Whether a body standing at `body` meets the crate (600 × 2000 mm, lying along z) resting at `at`.
fn under(body: Vec3, at: Vec3) -> bool {
    let dx = ((body.x - at.x).abs() - 300_000).max(0);
    let dz = ((body.z - at.z).abs() - M).max(0);
    i128::from(dx).pow(2) + i128::from(dz).pow(2)
        < i128::from(sim::ground::HUMAN_RADIUS * 1000).pow(2)
}

#[test]
fn a_set_down_onto_a_stranger_is_refused_and_the_crew_keeps_holding() {
    let mut c = Case::under_load("onto-stranger");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    c.walk(2, center);
    let stood = c.at(2);
    assert!(
        under(stood, center),
        "the stranger stands where the held load would rest: {stood:?}, middle {center:?}"
    );
    let stranger = body_of(&c.w, c.w.souls[2]);
    let got = c.set_down(crew);
    assert_ne!(
        got.kind, 1,
        "a set-down onto a stranger is refused: {got:?}"
    );
    assert!(
        got.why.contains("edit.would-bury"),
        "refused by its name: {got:?}"
    );
    assert!(
        got.why.contains(&replica::world_model::show(stranger)),
        "the refusal names who is in the way: {got:?}"
    );
    assert!(
        got.why.contains("next:"),
        "the refusal names its next step: {got:?}"
    );
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(
        parent,
        Some(c.w.ground),
        "the load did not come down: the crew keeps holding it"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    // Once the stranger steps clear, the same set-down lands the load, clear of every body.
    c.walk(2, Vec3::new(center.x + 3 * M, 0, center.z));
    let got = c.set_down(crew);
    assert_eq!(
        got.kind, 1,
        "the set-down lands once the place is clear: {got:?}"
    );
    let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
    assert_eq!(parent, Some(c.w.ground), "the load lies on the ground");
    for hand in 0..3 {
        assert!(
            !under(c.at(hand), at),
            "the load came down on body {hand}: {:?}, load {at:?}",
            c.at(hand)
        );
    }
}

#[test]
fn restarts_after_a_set_down_move_nobody() {
    let mut c = Case::new("restart");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let got = c.set_down(crew);
    assert_eq!(got.kind, 1, "free set-down: {got:?}");
    let (_, _, at) = where_is(&c.w, c.nodes["crate"]);
    let start = c.at(2);
    // Up to 0.7 m off the load's west face first, then on toward its middle.
    let beside = c.aim(2, Vec3::new(at.x - 1_000_000, 0, at.z));
    assert_eq!(
        beside.kind, 1,
        "the walker walks up beside the load: {beside:?}"
    );
    let middle = c.aim(2, at);
    println!("sent on to the load's middle: {middle:?}");
    assert!(
        middle.kind == 2 && middle.why.starts_with("walk.no-ground-there"),
        "the load's middle is not ground to stand on: {middle:?}"
    );
    let before: Vec<_> = (0..3).map(|i| c.at(i)).collect();
    let saved: BTreeMap<_, _> =
        c.w.souls
            .iter()
            .zip(&before)
            .map(|(soul, position)| (body_of(&c.w, *soul), *position))
            .collect();
    let inside = under(before[2], at);
    // #7128: the walkers' map holds a crew's landing now, so a walker sent on to the load's middle stays outside it
    // (before, it stood inside, and each restart reported the overlap and its own walk took it out). No walk reaches inside a
    // resting load any more; what is left to check is that a restart moves nobody.
    assert!(
        !inside,
        "the walker stops outside the set-down load: {:?}, load {at:?}",
        before[2]
    );
    // It got there by walking: within a metre of the load's outline, and nearer it than it started (squared µm).
    let off = |b: Vec3| {
        let dx = ((b.x - at.x).abs() - 300_000).max(0);
        let dz = ((b.z - at.z).abs() - M).max(0);
        i128::from(dx).pow(2) + i128::from(dz).pow(2)
    };
    assert!(
        off(before[2]) <= i128::from(M).pow(2) && off(before[2]) < off(start),
        "the walker walked up to the load: from {start:?} to {:?}, load {at:?}",
        before[2]
    );
    for restart in 1..=5 {
        let first = logged(&c.w).len();
        c.restart();
        let after: Vec<_> = (0..3).map(|i| c.at(i)).collect();
        assert_eq!(after, before, "restart {restart} moved a body");
        // Answer-only and empty-effect records too: a startup jump followed by a correction back fails here.
        for part in &logged(&c.w)[first..] {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if let Some(position) = saved.get(&body) {
                        assert_eq!(
                            pose.position, *position,
                            "restart {restart} published a transient body move"
                        );
                    }
                }
            }
        }
    }
}

/// #7250: a load the clock sets down. When a crew's partner leaves mid-carry, the carry breaks off and the world lowers
/// the load on its own track (`souls:partner-left`), with no set-down asked. A stranger stands where the load would rest:
/// the leave is taken and waits, and the world says why on the crew (`souls:set-down-waiting`, `edit.would-bury`, naming the
/// leaver and the stranger); the crew keeps holding and the stranger is not moved. Once the stranger steps clear, the
/// waiting leave goes through on its own: the clock lowers the load, clear of every body. Before #7250 the leave went
/// through at once and the load came down on the stranger.
#[test]
fn a_load_the_clock_sets_down_never_lands_on_a_stranger() {
    let mut c = Case::under_load("clock-set-down");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    c.walk(2, center);
    let stood = c.at(2);
    assert!(
        under(stood, center),
        "the stranger stands where the held load would rest: {stood:?}, middle {center:?}"
    );
    let stranger = body_of(&c.w, c.w.souls[2]);
    let leaver = body_of(&c.w, c.w.souls[1]);
    let first = logged(&c.w).len();
    // The leave is sent and left unanswered while it waits.
    c.hands[1].send("activity:leave", crew, BTreeMap::new());
    let end = Instant::now() + Duration::from_secs(20);
    let said = loop {
        let said = logged(&c.w)[first..]
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .find(|e| e.name.as_str() == "souls:set-down-waiting")
            .cloned();
        if let Some(said) = said {
            break said;
        }
        assert!(
            Instant::now() < end,
            "the world never said why the leave waits"
        );
        std::thread::sleep(Duration::from_millis(250));
    };
    assert_eq!(
        said.fields.get(&1),
        Some(&crew.to_value()),
        "on the crew: {said:?}"
    );
    assert_eq!(
        said.fields.get(&3),
        Some(&Value::Bytes(b"edit.would-bury".to_vec())),
        "by the safety rule's name: {said:?}"
    );
    assert_eq!(
        said.fields.get(&4),
        Some(&Value::Text(Name::new("souls:partner-left").unwrap())),
        "naming the break-off it waits on: {said:?}"
    );
    assert_eq!(
        said.fields.get(&6),
        Some(&leaver.to_value()),
        "naming the leaver: {said:?}"
    );
    assert_eq!(
        said.fields.get(&5),
        Some(&Value::Array(vec![stranger.to_value()])),
        "naming who stands in the way: {said:?}"
    );
    std::thread::sleep(Duration::from_secs(1));
    // Said once while the same stranger stands there, not every tick the leave is asked again.
    let times = logged(&c.w)[first..]
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|e| e.name.as_str() == "souls:set-down-waiting")
        .count();
    assert_eq!(times, 1, "said once: {times} times");
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(
        parent,
        Some(c.w.ground),
        "the load did not come down: the crew keeps holding it"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    // Once the stranger steps clear, the waiting leave goes through: the clock lowers the load, clear of every body.
    c.walk(2, Vec3::new(center.x + 3 * M, 0, center.z));
    let got = socket_end(&mut c.hands[1].s);
    assert_eq!(
        got.kind, 1,
        "the leave is done once the place is clear: {got:?}"
    );
    let end = Instant::now() + Duration::from_secs(20);
    let at = loop {
        let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
        if parent == Some(c.w.ground) {
            break at;
        }
        assert!(Instant::now() < end, "the load never came down");
        std::thread::sleep(Duration::from_millis(250));
    };
    c.settle();
    for hand in 0..3 {
        assert!(
            !under(c.at(hand), at),
            "the clock set the load down on body {hand}: {:?}, load {at:?}",
            c.at(hand)
        );
    }
}

/// A fixed box with no roles, `half` its half-extents on the plan and `high` tall (mm): a post, a slab.
fn box_entry(name: &str, half: [i64; 2], high: i64) -> json::Value {
    let [x, z] = half;
    json::parse(&format!(
        r#"{{
      "format":"souls-entry/1", "kind":"test:{name}", "owner":"thing",
      "geometry":{{"bounds_mm":[{},{high},{}],"solids_mm":[[0,0,{x},{z},0,0,{high}]]}}
    }}"#,
        2 * x,
        2 * z
    ))
    .unwrap()
}

/// `text`'s world with each box `(name, middle, half, high)` standing there (the open ground's frame, µm; its size,
/// mm), its entry written beside the others.
fn with_boxes(d: &Path, text: String, boxes: &[(&str, Vec3, [i64; 2], i64)]) -> String {
    let mut f = json::parse(&text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |n: i64| json::Value::Int(i128::from(n));
    for (name, at, half, high) in boxes {
        std::fs::write(
            d.join(format!("entries/{name}.json")),
            box_entry(name, *half, *high).to_json(),
        )
        .unwrap();
        let r = format!("{name}@1");
        for (key, value) in top.iter_mut() {
            if let ("kinds", json::Value::Arr(kinds)) = (key.as_str(), &mut *value) {
                kinds.push(
                    json::parse(&format!(
                        r#"{{"ref":"{r}","hash":"{}","name":"test:{name}","form":"point"}}"#,
                        replica::encode::to_hex(&replica::ids::sha256(r.as_bytes()))
                    ))
                    .unwrap(),
                );
            }
            if let ("things", json::Value::Arr(things)) = (key.as_str(), value) {
                things.push(json::Value::Obj(vec![
                    ("id".into(), json::Value::s(name)),
                    ("ref".into(), json::Value::s(&r)),
                    ("def".into(), json::Value::s(&r)),
                    ("parent".into(), json::Value::Null),
                    (
                        "pose".into(),
                        json::Value::Arr([at.x / 1000, 0, at.z / 1000, 0].map(num).to_vec()),
                    ),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s(name)),
                    (
                        "solids".into(),
                        json::parse(&format!("[[0,0,{},{},0,0,{high},5,0]]", half[0], half[1]))
                            .unwrap(),
                    ),
                ]));
            }
        }
    }
    f.to_json()
}

/// #7259: a load the world sets down as its carriers walk apart. The back is held up by a wall while the front's walk is
/// sent on east again and again, each held up a little further off, until the carry would break off
/// `souls:carriers-apart` (#5441's backstop) and the world lower its load where its last sample had it. A stranger stands
/// under the load: the world keeps the crew holding it and says why (`souls:set-down-waiting`, `edit.would-bury`, the
/// break-off it waits on, the stranger); the stranger is not moved. Once the stranger steps clear, the carry breaks off and
/// the load comes down, clear of every body. Before #7259 the load came down on the stranger.
#[test]
fn a_load_its_carriers_walk_apart_from_never_lands_on_a_stranger() {
    let at = p(0, 8 * M);
    let [back, _] = sim::activity::carry::Load::of(&crate_entry())
        .unwrap()
        .places();
    // A metre east of where the back stands to lift, in its way as the crew is walked east.
    // #7128: a carrier's walk is on the walkers' map, so the back walked round the 300 mm post this scene first used
    // and the crew carried on together, never apart. The wall runs along z from 4 m before the back's place to 1 m past
    // it, toward the front: going round means leaving its crew. It is 300 mm thick and 500 mm tall: the load, carried
    // at the hands, passes over it.
    let wall = Vec3::new(at.x + M, 0, at.z + back - 3 * M / 2);
    // A full-height walker inside the carried crate stops the crew before
    // its ends can separate. Keep the same horizontal radius and the same
    // walk. A shorter body clears the raised load but blocks its descent.
    let mut c = Case::setup(
        "walk-apart",
        |d, text| with_boxes(d, text, &[("wall", wall, [150, 2500], 500)]),
        true,
    );
    let crew = c.crew("crate", at, &crate_entry());
    let stranger = body_of(&c.w, c.w.souls[2]);
    let first = logged(&c.w).len();
    let waiting = |c: &Case| {
        logged(&c.w)[first..]
            .iter()
            .flat_map(|p| p.effects.iter())
            .flat_map(|e| e.events.iter().flatten())
            .find(|e| e.name.as_str() == "souls:set-down-waiting")
            .cloned()
    };
    let mut stood = None;
    let mut ends = Vec::new();
    for _ in 0..14 {
        let f = c.at(0);
        let got = c.aim(0, Vec3::new(f.x + 3 * M, 0, f.z));
        c.settle();
        ends.push(got.why.clone());
        let (parent, _, load) = where_is(&c.w, c.nodes["crate"]);
        // #7576: wherever the load comes down, never on the stranger nor within a body's room of it, by the crate's
        // footprint turned as it lies.
        if parent == Some(c.w.ground) {
            let s = c.at(2);
            let off = off_footprint(s, axes_of(&c.w, c.nodes["crate"]));
            assert!(
                off >= sim::ground::HUMAN_RADIUS * 1000,
                "the load came down within a body's room of the stranger: {off} µm off its footprint, at {load:?}; \
                 walks ended {ends:?}"
            );
        }
        assert_ne!(
            parent,
            Some(c.w.ground),
            "the load came down: walks ended {ends:?}"
        );
        if waiting(&c).is_some() {
            break;
        }
        // Held up once: the stranger goes to stand under the load's middle, between its carriers.
        if stood.is_none() && got.why.contains("crew-held-up") {
            let (a, b) = (c.at(0), c.at(1));
            let middle = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
            c.walk(2, middle);
            let s = c.at(2);
            assert!(
                under(s, middle),
                "the stranger stands under the held load: {s:?}, middle {middle:?}"
            );
            stood = Some(s);
        }
    }
    let stood = stood.unwrap_or_else(|| panic!("the crew was never held up: {ends:?}"));
    let said = waiting(&c).unwrap_or_else(|| panic!("the carry never came apart: {ends:?}"));
    assert_eq!(
        said.fields.get(&1),
        Some(&crew.to_value()),
        "on the crew: {said:?}"
    );
    assert_eq!(
        said.fields.get(&3),
        Some(&Value::Bytes(b"edit.would-bury".to_vec())),
        "by the safety rule's name: {said:?}"
    );
    assert_eq!(
        said.fields.get(&4),
        Some(&Value::Text(Name::new("souls:carriers-apart").unwrap())),
        "naming the break-off it waits on: {said:?}"
    );
    assert_eq!(
        said.fields.get(&5),
        Some(&Value::Array(vec![stranger.to_value()])),
        "naming who stands in the way: {said:?}"
    );
    std::thread::sleep(Duration::from_secs(1));
    // Said once while the same stranger stands there, not every tick it is judged again.
    let times = logged(&c.w)[first..]
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|e| e.name.as_str() == "souls:set-down-waiting")
        .count();
    assert_eq!(times, 1, "said once: {times} times");
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(
        parent,
        Some(c.w.ground),
        "the load did not come down: the crew keeps holding it"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    // Once the stranger steps clear, the carry breaks off and the load comes down, clear of every body.
    c.walk(2, Vec3::new(stood.x, 0, stood.z - 4 * M));
    let end = Instant::now() + Duration::from_secs(20);
    let rest = loop {
        let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
        if parent == Some(c.w.ground) {
            break at;
        }
        assert!(Instant::now() < end, "the load never came down");
        std::thread::sleep(Duration::from_millis(250));
    };
    c.settle();
    // #7576: by the crate's footprint turned as it lies, not lying along z.
    let lies = axes_of(&c.w, c.nodes["crate"]);
    for hand in 0..3 {
        let off = off_footprint(c.at(hand), lies);
        assert!(
            off >= sim::ground::HUMAN_RADIUS * 1000,
            "the load came down within a body's room of body {hand}: {off} µm off its footprint, at {:?}, load {rest:?}",
            c.at(hand)
        );
    }
}

/// The middle between two bodies on the plan.
fn middle_of(a: Vec3, b: Vec3) -> Vec3 {
    Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2)
}

/// The world's `souls:set-down-waiting` words since part `first`.
fn waiting_words(c: &Case, first: usize) -> Vec<replica::effects::Event> {
    logged(&c.w)[first..]
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|e| e.name.as_str() == "souls:set-down-waiting")
        .cloned()
        .collect()
}

/// #7270: a carrier gone from the world (a retire) leaves nobody holding its end, so its load is never kept while it
/// can come down: with a stranger standing where it would land, it is set down on the nearest clear ground beside, the
/// world saying why on the crew (`souls:set-down-waiting`, `edit.would-bury`, `souls:partner-left`, the stranger, and how
/// far aside). It goes across at the height it is held, then down: never lower while over the stranger. It lands clear
/// of every body, and the stranger is not moved. Before #7270 it came down on the stranger.
#[test]
fn a_carrier_gone_from_the_world_sets_its_load_down_beside_a_stranger() {
    let mut c = Case::under_load("gone-beside");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let middle = middle_of(c.at(0), c.at(1));
    c.walk(2, middle);
    let stood = c.at(2);
    assert!(
        under(stood, middle),
        "the stranger stands under the held load: {stood:?}, middle {middle:?}"
    );
    let stranger = body_of(&c.w, c.w.souls[2]);
    let first = logged(&c.w).len();
    let (_, _, held) = where_is(&c.w, crew);
    c.hands[1].send_to("life:leave", None, BTreeMap::new());
    let got = socket_end(&mut c.hands[1].s);
    assert_eq!(got.kind, 1, "Soul 1 leaves the world: {got:?}");
    let end = Instant::now() + Duration::from_secs(20);
    let rest = loop {
        let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
        if parent == Some(c.w.ground) {
            break at;
        }
        // On its way: never lower than it was held while still over the stranger.
        let (_, _, on) = where_is(&c.w, crew);
        assert!(
            !under(stood, on) || on.y >= held.y - 20_000,
            "it came down over the stranger: {on:?}, held at {held:?}"
        );
        assert!(Instant::now() < end, "the load never came down");
        std::thread::sleep(Duration::from_millis(50));
    };
    for hand in [0, 2] {
        assert!(
            !under(c.at(hand), rest),
            "the load came down on body {hand}: {:?}, load {rest:?}",
            c.at(hand)
        );
    }
    std::thread::sleep(Duration::from_millis(500));
    let said = waiting_words(&c, first);
    assert_eq!(said.len(), 1, "said once: {said:?}");
    let said = &said[0];
    assert_eq!(
        said.fields.get(&1),
        Some(&crew.to_value()),
        "on the crew: {said:?}"
    );
    assert_eq!(
        said.fields.get(&3),
        Some(&Value::Bytes(b"edit.would-bury".to_vec())),
        "by the safety rule's name: {said:?}"
    );
    assert_eq!(
        said.fields.get(&4),
        Some(&Value::Text(Name::new("souls:partner-left").unwrap())),
        "naming the break-off: {said:?}"
    );
    assert_eq!(
        said.fields.get(&5),
        Some(&Value::Array(vec![stranger.to_value()])),
        "naming who stands in the way: {said:?}"
    );
    assert!(
        said.fields.contains_key(&7),
        "saying how far aside: {said:?}"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
}

/// #7270: with no clear ground beside within the load's own length, a load whose carrier is gone from the world stays
/// where it is, unsupported: the world says so by name (`carry.no-clear-ground`) and goes on, another Soul's walk
/// answered. The crate lies in a walled pen 250 mm wider than it each side, closed past its carriers, with a gap a
/// body and 400 mm wide where each carrier and the stranger come in; the crew lifts it and carries it 100 mm across,
/// and the stranger stands under its middle. Aside is a wall each way across and a carrier and the pen's end along it.
/// Its last carrier gone too, it is left in the world where it was held, never taken with the crew.
#[test]
fn a_load_with_no_clear_ground_beside_stays_where_it_is_and_the_world_goes_on() {
    let [back, front] = sim::activity::carry::Load::of(&crate_entry())
        .unwrap()
        .places();
    let at = 8 * M;
    let r = sim::ground::HUMAN_RADIUS;
    let mm = |v: i64| v / 1000;
    // The pen, µm from the crate's middle: its ends 600 mm past a carrier's reach, its walls 250 mm off the crate's
    // sides and 100 mm thick, each gap a body and 400 mm wide.
    let (lo, hi, g) = (
        back - (r + 600) * 1000,
        front + (r + 600) * 1000,
        (2 * r + 400) * 1000 / 2,
    );
    let side = |x: i64, a: i64, b: i64| (p(x, at + (a + b) / 2), [50, mm(b - a) / 2], 2000);
    let walls = [
        ("east", side(600_000, lo, hi)),
        ("west_a", side(-600_000, lo, back - g)),
        ("west_b", side(-600_000, back + g, -g)),
        ("west_c", side(-600_000, g, front - g)),
        ("west_d", side(-600_000, front + g, hi)),
        ("end_back", (p(0, at + lo - 50_000), [650, 50], 2000)),
        ("end_front", (p(0, at + hi + 50_000), [650, 50], 2000)),
    ];
    let mut c = Case::setup(
        "no-clear",
        |d, text| {
            let boxes: Vec<_> = walls
                .iter()
                .map(|(n, (at, half, high))| (*n, *at, *half, *high))
                .collect();
            with_boxes(d, text, &boxes)
        },
        true,
    );
    c.crew("crate", p(0, at), &crate_entry());
    c.carry(Vec3::new(100_000, 0, 0));
    let middle = middle_of(c.at(0), c.at(1));
    c.walk(2, Vec3::new(middle.x - 2 * M, 0, middle.z));
    c.walk(2, middle);
    let stood = c.at(2);
    assert!(
        under(stood, middle),
        "the stranger stands under the held load: {stood:?}, middle {middle:?}"
    );
    c.hands[1].send_to("life:leave", None, BTreeMap::new());
    let got = socket_end(&mut c.hands[1].s);
    assert_eq!(got.kind, 1, "Soul 1 leaves the world: {got:?}");
    let said = c
        .process
        .as_ref()
        .unwrap()
        .line("worldd: carry.no-clear-ground", 20);
    assert!(said.contains("unsupported"), "named, and why: {said}");
    std::thread::sleep(Duration::from_secs(1));
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(parent, Some(c.w.ground), "the load stays where it is");
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    // Its last carrier gone too, the crew's node goes: the load stays in the world where it was held, on the ground.
    c.hands[0].send_to("life:leave", None, BTreeMap::new());
    let got = socket_end(&mut c.hands[0].s);
    assert_eq!(got.kind, 1, "Soul 0 leaves the world: {got:?}");
    let end = Instant::now() + Duration::from_secs(20);
    let left = loop {
        let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
        if parent == Some(c.w.ground) {
            break at;
        }
        assert!(Instant::now() < end, "the load went with its crew");
        std::thread::sleep(Duration::from_millis(250));
    };
    assert!(
        left.y > 100_000,
        "left where it was held, not set down on the stranger: {left:?}"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    // The world goes on: the stranger's walk out by the gap is answered.
    let got = c.aim(2, Vec3::new(stood.x - 2 * M, 0, stood.z));
    assert!(
        matches!(got.kind, 1 | 2),
        "the stranger's walk is answered: {got:?}"
    );
    eprintln!("the stranger's walk out: {got:?}");
}

/// #7353's pen: walls north, south and east of a place 4 m east of where the crew lifts its crate, open only to the
/// west, where the crate held across its mouth would close it. The stranger stands inside; the crew carries the crate
/// to the mouth. µm.
fn pen(tag: &str) -> (Case, Id, Vec3, Vec3) {
    pen_at(tag, 4 * M)
}

/// [`pen`], the crew carrying the crate `east` µm toward the pen before the case goes on.
fn pen_at(tag: &str, east: i64) -> (Case, Id, Vec3, Vec3) {
    pen_with(tag, east, &[])
}

/// [`pen_at`] with more boxes `more` (name, where, half sizes, height).
fn pen_with(tag: &str, east: i64, more: &[(&str, Vec3, [i64; 2], i64)]) -> (Case, Id, Vec3, Vec3) {
    let at = p(0, 8 * M);
    let x = at.x + 4 * M;
    let walls = [
        (
            "pen_north",
            Vec3::new(x + 1_500_000, 0, at.z + M),
            [1_050, 50],
        ),
        (
            "pen_south",
            Vec3::new(x + 1_500_000, 0, at.z - M),
            [1_050, 50],
        ),
        ("pen_east", Vec3::new(x + 2_600_000, 0, at.z), [50, 1_050]),
    ];
    let mut c = Case::new_with(tag, |d, text| {
        let mut boxes: Vec<_> = walls
            .iter()
            .map(|(n, at, half)| (*n, *at, *half, 2000))
            .collect();
        boxes.extend_from_slice(more);
        with_boxes(d, text, &boxes)
    });
    let inside = Vec3::new(x + 1_500_000, 0, at.z);
    c.walk(2, inside);
    let crew = c.crew("crate", at, &crate_entry());
    c.carry(Vec3::new(east, 0, 0));
    (c, crew, at, inside)
}

/// The crate's outline on the plan, held between carriers at `a` and `b` (it lies along the line between them, 600 ×
/// 2000 mm): whether a body at `body` is inside it by more than `slack` µm.
fn through(body: Vec3, a: Vec3, b: Vec3, slack: i64) -> bool {
    let (mx, mz) = ((a.x + b.x) / 2, (a.z + b.z) / 2);
    let (ux, uz) = (b.x - a.x, b.z - a.z);
    let l = (i128::from(ux).pow(2) + i128::from(uz).pow(2))
        .isqrt()
        .max(1) as i64;
    let (dx, dz) = (body.x - mx, body.z - mz);
    let along = ((i128::from(dx) * i128::from(ux) + i128::from(dz) * i128::from(uz))
        / i128::from(l)) as i64;
    let across = ((i128::from(dz) * i128::from(ux) - i128::from(dx) * i128::from(uz))
        / i128::from(l)) as i64;
    let r = sim::ground::HUMAN_RADIUS * 1000 - slack;
    let ex = (along.abs() - M).max(0);
    let ez = (across.abs() - 300_000).max(0);
    i128::from(ex).pow(2) + i128::from(ez).pow(2) < i128::from(r).pow(2)
}

/// Every committed tick from part `first` on, each body where the log last put it: the stranger (Soul 2) never inside
/// the crate held between its carriers (Souls 0 and 1), by more than the 50 mm a row may lag its step.
fn never_through(c: &Case, first: usize) {
    let bodies: Vec<Id> = c.w.souls.iter().map(|s| body_of(&c.w, *s)).collect();
    let mut at: BTreeMap<Id, Vec3> = BTreeMap::new();
    let mut ticks = 0;
    for (index, part) in logged(&c.w).iter().enumerate() {
        let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) else {
            continue;
        };
        for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
            at.insert(id, pose.position);
        }
        let (Some(a), Some(b), Some(s)) =
            (at.get(&bodies[0]), at.get(&bodies[1]), at.get(&bodies[2]))
        else {
            continue;
        };
        if index < first {
            continue;
        }
        ticks += 1;
        assert!(
            !through(*s, *a, *b, 50_000),
            "the stranger passed through the held crate at part {index}: {s:?}, carriers {a:?} {b:?}"
        );
    }
    assert!(ticks > 10, "the walk out was read tick by tick: {ticks}");
}

/// #7353: a set-down that would cut a Soul off is refused before the load goes down, by the guard's own rule, judged
/// off the clock; nothing rests. The crate is held across the pen's mouth, the stranger inside: the set-down is refused
/// (`edit.would-cut-off`, naming it), the crew keeps holding, carries the crate off, and the stranger walks out. At no
/// committed tick is the stranger inside the crate; once clear, the crew sets the crate down.
#[test]
fn a_set_down_that_would_cut_a_soul_off_is_refused_and_the_crew_walks_off() {
    let (mut c, crew, at, _) = pen("cut-off");
    let stranger = body_of(&c.w, c.w.souls[2]);
    let first = logged(&c.w).len();
    let got = c.set_down(crew);
    assert_ne!(
        got.kind, 1,
        "a set-down cutting a Soul off is refused: {got:?}"
    );
    assert!(
        got.why.contains("edit.would-cut-off"),
        "by the guard's rule: {got:?}"
    );
    assert!(
        got.why.contains(&replica::world_model::show(stranger)),
        "naming who it would cut off: {got:?}"
    );
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(parent, Some(c.w.ground), "the crew keeps holding it");
    // The crew carries it back off the mouth, and the stranger walks out of the pen and away north.
    c.carry(Vec3::new(-4 * M, 0, 0));
    c.walk(2, Vec3::new(at.x + 3 * M, 0, at.z + 3 * M));
    c.settle();
    never_through(&c, first);
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(parent, Some(c.w.ground), "nothing came down meanwhile");
    let got = c.set_down(crew);
    assert_eq!(got.kind, 1, "set down once nobody is cut off: {got:?}");
    let (parent, _, rest) = where_is(&c.w, c.nodes["crate"]);
    assert_eq!(parent, Some(c.w.ground), "the crate lies on the ground");
    for hand in 0..3 {
        assert!(
            !under(c.at(hand), rest),
            "the crate came down on body {hand}"
        );
    }
}

/// #7353: a restart while a landing is judged moves nothing and rests nothing. The set-down is sent and the world
/// stopped once its landing is out to be judged, before its answer is read (it may have come back by then: either way
/// nothing may rest); after the restart the crate is still held across the mouth, never at rest there,
/// and the same set-down is refused again by the guard's rule.
#[test]
fn a_restart_while_a_landing_is_judged_rests_nothing() {
    let (mut c, crew, _, _) = pen("cut-off-restart");
    let stood = c.at(2);
    c.hands[1].send_to("carry:set-down", Some(crew), BTreeMap::new());
    // Its landing is out to be judged (said by name when it is sent), then the world stops.
    let said = c
        .process
        .as_ref()
        .unwrap()
        .line("worldd: carry.landing-judged", 20);
    assert!(
        said.contains("judged"),
        "the landing went out to be judged: {said}"
    );
    c.restart();
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(
        parent,
        Some(c.w.ground),
        "the crate never rested across the mouth"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    let got = c.set_down(crew);
    assert_ne!(got.kind, 1, "refused again after the restart: {got:?}");
    assert!(
        got.why.contains("edit.would-cut-off"),
        "by the guard's rule: {got:?}"
    );
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(parent, Some(c.w.ground), "still held");
}

/// #7353, none clear: a carrier gone from the world with the crate held across the mouth. Straight down would cut the
/// stranger off, and so would each of the nearest places beside, each judged by its landing's guard: the load stays
/// where it is (`carry.no-clear-ground`, #7270), held, never rested across the mouth, and the world goes on.
#[test]
fn a_load_whose_every_landing_would_cut_a_soul_off_stays_held() {
    let (mut c, _, _, inside) = pen("cut-off-none");
    let first = logged(&c.w).len();
    c.hands[1].send_to("life:leave", None, BTreeMap::new());
    let got = socket_end(&mut c.hands[1].s);
    assert_eq!(got.kind, 1, "Soul 1 leaves the world: {got:?}");
    let said = c
        .process
        .as_ref()
        .unwrap()
        .line("worldd: carry.no-clear-ground", 20);
    assert!(said.contains("unsupported"), "named, and why: {said}");
    std::thread::sleep(Duration::from_secs(2));
    let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
    assert_ne!(parent, Some(c.w.ground), "never rested across the mouth");
    let said = waiting_words(&c, first);
    assert!(
        said.iter()
            .any(|e| e.fields.get(&3) == Some(&Value::Bytes(b"edit.would-cut-off".to_vec()))),
        "the crew is told why it keeps holding, by the guard's rule: {said:?}"
    );
    // The world goes on: the stranger's walk is answered.
    let got = c.aim(2, Vec3::new(inside.x + 500_000, 0, inside.z));
    assert!(
        matches!(got.kind, 1 | 2),
        "the stranger's walk is answered: {got:?}"
    );
}

/// #7353: both carriers leave the world at once with the ground below clear. The first one gone sends the load's
/// landing to be judged; the last one gone leaves nobody to hold it while it is, so it comes straight down as before,
/// never left hanging. Both retires are answered and the crate comes down onto the ground.
#[test]
fn both_carriers_leaving_the_world_at_once_set_the_load_down() {
    let mut c = Case::new("both-leave");
    c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    c.hands[0].send_to("life:leave", None, BTreeMap::new());
    // The first one gone sends the landing to be judged (said by name); the last retires while it is out.
    let said = c
        .process
        .as_ref()
        .unwrap()
        .line("worldd: carry.landing-judged", 20);
    assert!(
        said.contains("judged"),
        "the landing went out to be judged: {said}"
    );
    c.hands[1].send_to("life:leave", None, BTreeMap::new());
    for hand in [0, 1] {
        let got = socket_end(&mut c.hands[hand].s);
        assert_eq!(got.kind, 1, "Soul {hand} leaves the world: {got:?}");
    }
    let end = Instant::now() + Duration::from_secs(20);
    let rest = loop {
        let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
        if parent == Some(c.w.ground) {
            break at;
        }
        assert!(Instant::now() < end, "the crate never came down");
        std::thread::sleep(Duration::from_millis(100));
    };
    // On the ground at its foot, not left on it at the height it was held (as a load with nowhere clear is).
    assert!(
        rest.y < 100_000,
        "set down, not left where it was held: {rest:?}"
    );
}

/// #7408: a member's leave at the pen's mouth. Its break-off is judged before the load goes down: straight down and
/// each place beside would cut the stranger off, so the remaining carrier keeps holding it (`edit.would-cut-off` said
/// on the crew), nothing rests across the mouth, the leave is answered. The last carrier's leave then leaves it where
/// it was held, never brought down there, and the world goes on.
#[test]
fn a_leave_at_a_pen_mouth_never_rests_the_load_across_it() {
    let (mut c, crew, _, inside) = pen("leave-mouth");
    let first = logged(&c.w).len();
    let got = c.hands[1].act("activity:leave", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "the leave is answered: {got:?}");
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
        assert_ne!(
            parent,
            Some(c.w.ground),
            "the crate rested across the mouth"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let said = waiting_words(&c, first);
    assert!(
        said.iter()
            .any(|e| e.fields.get(&3) == Some(&Value::Bytes(b"edit.would-cut-off".to_vec()))),
        "the crew is told why it keeps holding, by the guard's rule: {said:?}"
    );
    // The last carrier leaves too, its landing refused: nobody holds it, and it is left where it was held, never
    // brought down across the mouth.
    let got = c.hands[0].act("activity:leave", crew, BTreeMap::new());
    assert_eq!(got.kind, 1, "the last leave is answered: {got:?}");
    let end = Instant::now() + Duration::from_secs(2);
    while Instant::now() < end {
        let (_, _, at) = where_is(&c.w, c.nodes["crate"]);
        assert!(
            at.y > 100_000,
            "the crate came down across the mouth: {at:?}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let got = c.aim(2, Vec3::new(inside.x + 500_000, 0, inside.z));
    assert!(
        matches!(got.kind, 1 | 2),
        "the stranger's walk is answered: {got:?}"
    );
}

/// #7408: a carry blocked at the pen's mouth. The crew walks the crate east into the mouth; its ends meet the pen's
/// walls, so the carry breaks off there, its walk stopped with its reason. Its landing across the mouth would cut the
/// stranger off, so the crate is kept held, never rested there, the crew is told why (`edit.would-cut-off`), and the
/// world goes on.
#[test]
fn a_carry_blocked_at_a_pen_mouth_never_rests_the_load_across_it() {
    let (mut c, _, _, inside) = pen_at("blocked-mouth", 3 * M);
    let first = logged(&c.w).len();
    let f = c.at(0);
    let got = c.aim(0, Vec3::new(f.x + 2 * M, 0, f.z));
    assert!(
        got.why.contains("souls:carry-blocked"),
        "the walk stops with its reason: {got:?}"
    );
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
        assert_ne!(
            parent,
            Some(c.w.ground),
            "the crate rested across the mouth"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let said = waiting_words(&c, first);
    assert!(
        said.iter()
            .any(|e| e.fields.get(&3) == Some(&Value::Bytes(b"edit.would-cut-off".to_vec()))),
        "the crew is told why it keeps holding, by the guard's rule: {said:?}"
    );
    let got = c.aim(2, Vec3::new(inside.x + 500_000, 0, inside.z));
    assert!(
        matches!(got.kind, 1 | 2),
        "the stranger's walk is answered: {got:?}"
    );
}

/// #7408: carriers apart at the pen's mouth. A low post (500 mm, under the held load) stands just north of the back
/// carrier; the front's walk north along the mouth is sent again and again, the back held up by the post each time,
/// until the carry breaks off `souls:carriers-apart`. Its landing across the mouth would cut the stranger off, so the
/// crate is kept held, never rested there, the crew is told why (`edit.would-cut-off`), and the world goes on.
#[test]
fn carriers_apart_at_a_pen_mouth_never_rest_the_load_across_it() {
    let at = p(0, 8 * M);
    let [back, _] = sim::activity::carry::Load::of(&crate_entry())
        .unwrap()
        .places();
    let post = Vec3::new(at.x + 4 * M, 0, at.z + back + 600_000);
    let (mut c, _, _, inside) = pen_with("apart-mouth", 4 * M, &[("post", post, [150, 150], 500)]);
    let first = logged(&c.w).len();
    let mut ends = Vec::new();
    for _ in 0..12 {
        let f = c.at(0);
        let got = c.aim(0, Vec3::new(f.x, 0, f.z + 3 * M));
        c.settle();
        let apart = got.why.contains("carriers-apart");
        ends.push(got.why);
        let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
        assert_ne!(
            parent,
            Some(c.w.ground),
            "the crate rested: walks ended {ends:?}"
        );
        if apart {
            break;
        }
    }
    assert!(
        ends.last().is_some_and(|w| w.contains("carriers-apart")),
        "pushed on, the carry breaks off: {ends:?}"
    );
    let end = Instant::now() + Duration::from_secs(3);
    while Instant::now() < end {
        let (parent, _, _) = where_is(&c.w, c.nodes["crate"]);
        assert_ne!(
            parent,
            Some(c.w.ground),
            "the crate rested across the mouth"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    let said = waiting_words(&c, first);
    assert!(
        said.iter()
            .any(|e| e.fields.get(&3) == Some(&Value::Bytes(b"edit.would-cut-off".to_vec()))),
        "the crew is told why it keeps holding, by the guard's rule: {said:?}"
    );
    let got = c.aim(2, Vec3::new(inside.x + 500_000, 0, inside.z));
    assert!(
        matches!(got.kind, 1 | 2),
        "the stranger's walk is answered: {got:?}"
    );
}

/// #7759 (A1, A3): a crate's landing refused for a stranger's body is kept across a restart. The set-down onto the
/// stranger is refused by name. After the restart the crate is still held where it was, by the same crew with the same
/// contacts; the world says again why (`souls:set-down-waiting`, why `souls:world-restarted`, naming the stranger); the
/// stranger and the carriers stand where they stood. Once the stranger steps clear, the crate lands clear of every
/// body.
#[test]
fn a_refused_landing_is_kept_across_a_restart() {
    let mut c = Case::under_load("refused-restart");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    c.walk(2, center);
    let stood = c.at(2);
    let got = c.set_down(crew);
    assert!(
        got.kind != 1 && got.why.contains("edit.would-bury"),
        "refused by its name: {got:?}"
    );
    let (parent, slot, held_at) = where_is(&c.w, c.nodes["crate"]);
    assert_eq!(parent, Some(crew), "held by its crew before the restart");
    let (copy, _) = served_copy(&c.w);
    let holds = worldd::engine::holds_on(copy.tree(), crew).expect("its crew's contacts");
    let crew_at = where_is(&c.w, crew).2;
    let feet = [c.at(0), c.at(1)];
    c.restart();
    let (copy, _) = served_copy(&c.w);
    let kept = worldd::engine::holds_on(copy.tree(), crew).expect("its crew's contacts, restarted");
    println!(
        "after the restart: {:?} {:?} {:?}",
        where_is(&c.w, c.nodes["crate"]),
        kept.phase,
        where_is(&c.w, crew).2
    );
    assert_eq!(
        where_is(&c.w, c.nodes["crate"]),
        (Some(crew), slot, held_at),
        "the crate is held where it was"
    );
    assert_eq!(
        where_is(&c.w, crew).2,
        crew_at,
        "its crew's node where it was"
    );
    assert_ne!(
        kept.phase,
        sim::activity::carry::grips::RELEASED,
        "still held"
    );
    assert_eq!(
        kept.holds, holds.holds,
        "by the same carriers at the same contacts"
    );
    assert_eq!(c.at(2), stood, "the stranger was not moved");
    assert_eq!([c.at(0), c.at(1)], feet, "nor were its carriers");
    c.walk(2, Vec3::new(center.x + 3 * M, 0, center.z));
    let got = c.set_down(crew);
    let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
    assert_eq!(
        parent,
        Some(c.w.ground),
        "the crate lies on the ground: {got:?}"
    );
    for hand in 0..3 {
        assert!(!under(c.at(hand), at), "the crate came down on body {hand}");
    }
}

/// The ids a kept leave's row names, `[intent, Soul, body, activity]`, and its answer, as `crew`'s node last had them
/// in `parts` (`worldd::engine::steps::F_PARKED_LEAVES`).
fn kept_leaves(parts: &[replica::effects::Part], crew: Id) -> Option<Vec<(Vec<Value>, Value)>> {
    use replica::effects::{Body, Change};
    let mut last = None;
    for e in parts.iter().flat_map(|p| &p.effects) {
        let Body::Changes(cs) = &e.body else { continue };
        for c in cs {
            if let Change::Set {
                node, field, to, ..
            } = &c.change
                && *node == crew
                && *field == worldd::engine::steps::F_PARKED_LEAVES
            {
                last = Some(to.clone());
            }
        }
    }
    let Value::Array(top) = last? else {
        panic!("kept leaves")
    };
    let Value::Array(rows) = &top[1] else {
        panic!("kept rows")
    };
    Some(
        rows.iter()
            .map(|r| match r {
                Value::Array(pair) => match (&pair[0], &pair[1]) {
                    (Value::Array(ids), answer) => (ids.clone(), answer.clone()),
                    _ => panic!("kept row"),
                },
                _ => panic!("kept row"),
            })
            .collect(),
    )
}

/// The final answers the log holds for `intent` (progress answers left out).
fn final_answers(w: &Seeded, intent: Id) -> Vec<Got> {
    logged(w)
        .iter()
        .flat_map(|p| match p.rest.get(&answers::ANSWERED) {
            Some(Value::Array(rows)) => rows.clone(),
            _ => Vec::new(),
        })
        .filter_map(|r| {
            let Value::Map(row) = r else { return None };
            if row.get(&3) != Some(&intent.to_value()) {
                return None;
            }
            let Some(Value::Bytes(frame)) = row.get(&4) else {
                return None;
            };
            (!answers::is_progress(frame)).then(|| read_answer(&decode(frame).unwrap().value))
        })
        .collect()
}

/// The fifth order: a leave is always accepted, and while what its member holds still needs it, it waits for the next
/// safe moment. Here a two-member hold of a plain load (no rack, no assembly) that a leave would set down on a stranger:
/// the leave is kept on the crew's node with its accepted request in the same commit, is not timed out by the act's
/// deadline, outlives a restart, and is answered once, a receipt, at the safe moment after it.
#[test]
fn a_waiting_leave_outlives_its_deadline_and_a_restart_and_is_answered_once() {
    let mut c = Case::under_load("kept-leave");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    c.walk(2, center);
    assert!(
        under(c.at(2), center),
        "the stranger stands where the load would rest"
    );
    let leaver = body_of(&c.w, c.w.souls[1]);
    c.hands[1].send("activity:leave", crew, BTreeMap::new());
    let end = Instant::now() + Duration::from_secs(20);
    let rows = loop {
        if let Some(rows) = kept_leaves(&logged(&c.w), crew).filter(|r| !r.is_empty()) {
            break rows;
        }
        assert!(Instant::now() < end, "the leave was never kept");
        std::thread::sleep(Duration::from_millis(250));
    };
    // One row: this leave, and its answer written with it (never an empty answer in the log).
    assert_eq!(rows.len(), 1, "one kept leave: {rows:?}");
    let (ids, answer) = &rows[0];
    let intent = replica::effects::read_id(&ids[0]).unwrap();
    assert_eq!(ids[2], leaver.to_value(), "the leaver's body");
    assert_eq!(ids[3], crew.to_value(), "the activity it leaves");
    assert!(
        matches!(answer, Value::Array(a) if a.len() == 4 && a[0] == ids[0]),
        "the accepted request is kept with it: {answer:?}"
    );
    // Past the act's deadline, on the world's own clock: still waiting, never timed out.
    past_deadline(&mut c, 0);
    assert!(
        final_answers(&c.w, intent).is_empty(),
        "not answered while it waits"
    );
    let kept = logged(&c.w);
    assert_eq!(
        kept_leaves(&kept, crew).map(|rows| rows.len()),
        Some(1),
        "still kept as the world stops"
    );
    c.restart();
    // The kept leave is asked again against the world as the restart left it, and goes through once its load can come
    // down clear of the stranger (#7259): answered once, a receipt.
    let end = Instant::now() + Duration::from_secs(20);
    let got = loop {
        let got = final_answers(&c.w, intent);
        if !got.is_empty() {
            break got;
        }
        assert!(Instant::now() < end, "the kept leave was never answered");
        std::thread::sleep(Duration::from_millis(250));
    };
    // The clock lowers the load, clear of every body.
    let end = Instant::now() + Duration::from_secs(20);
    let at = loop {
        let (parent, _, at) = where_is(&c.w, c.nodes["crate"]);
        if parent == Some(c.w.ground) {
            break at;
        }
        assert!(Instant::now() < end, "the load never came down");
        std::thread::sleep(Duration::from_millis(250));
    };
    c.settle();
    for hand in 0..3 {
        assert!(
            !under(c.at(hand), at),
            "never on body {hand}: {:?}, load {at:?}",
            c.at(hand)
        );
    }
    // A later tick of the world's: still answered once.
    let probe = c.hands[0].act("test:clock-probe", c.w.ground, BTreeMap::new());
    assert_eq!(probe.kind, 2, "the clock probe changes nothing");
    let got_again = final_answers(&c.w, intent);
    assert_eq!(got_again.len(), 1, "answered once: {got_again:?}");
    let parts = logged(&c.w);
    assert!(
        parts[kept.len()..].iter().any(|p| matches!(p.rest.get(&answers::ANSWERED),
            Some(Value::Array(rows)) if rows.iter().any(|r| matches!(r, Value::Map(m) if m.get(&3) == Some(&intent.to_value()))))),
        "answered by the restarted world"
    );
    assert_eq!(got[0].kind, 1, "the leave is done: {:?}", got[0]);
    assert!(
        kept_leaves(&parts, crew).is_none_or(|rows| rows.is_empty()) || copy_lacks(&c.w, crew),
        "the kept row is cleared once the leave goes through"
    );
}

/// Whether `crew` is gone from the served world.
fn copy_lacks(w: &Seeded, crew: Id) -> bool {
    let (copy, _) = served_copy(w);
    copy.tree().handle(crew).is_none()
}

/// The last tick the world has logged.
fn tick_of(w: &Seeded) -> u64 {
    logged(w)
        .iter()
        .filter_map(|p| match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => Some(*t),
            _ => None,
        })
        .max()
        .unwrap_or(0)
}

/// Waits until the world's own clock has passed an act's deadline: hand `prober` asks a verb nobody has (refused,
/// changing nothing) each half second, so idle ticks are logged.
fn past_deadline(c: &mut Case, prober: usize) {
    let cfg = answers::Config::new(c.w.root.scope(), 1);
    let ticks = u64::try_from(cfg.deadline).unwrap() / cfg.tick.as_micros() as u64 + 2;
    let from = tick_of(&c.w);
    let end = Instant::now() + Duration::from_secs(60);
    while tick_of(&c.w) <= from + ticks {
        let probe = c.hands[prober].act("test:clock-probe", c.w.ground, BTreeMap::new());
        assert_eq!(probe.kind, 2, "the clock probe changes nothing");
        assert!(
            Instant::now() < end,
            "the world's clock never passed the deadline"
        );
        std::thread::sleep(Duration::from_millis(500));
    }
}

/// The bodies `crew`'s node names as its members, in the served world.
fn members_of(w: &Seeded, crew: Id) -> Vec<Id> {
    let (copy, _) = served_copy(w);
    let Some(n) = copy.tree().handle(crew).and_then(|h| copy.tree().node(h)) else {
        return Vec::new();
    };
    let Some(Value::Array(ms)) = n.fields().get(&replica::activity::F_MEMBERS) else {
        return Vec::new();
    };
    ms.iter()
        .filter_map(|m| match m {
            Value::Array(m) => replica::effects::read_id(&m[1]).ok(),
            _ => None,
        })
        .collect()
}

/// Hand `hand` cancels its own open act `replaces` (`souls:cancel`).
fn send_cancel(hand: &mut Hand, replaces: u64) {
    hand.sequence += 1;
    let i = Intent {
        actor: Actor::Soul(hand.soul),
        verb: Name::new("souls:cancel").unwrap(),
        target: None,
        parameters: BTreeMap::new(),
        sequence: hand.sequence,
        basis: basis(hand.lineage, 0),
        expiry: answers::now() + 120_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: Some(replaces),
        body: None,
        reflex: false,
    };
    let bytes = encode(&i.to_value()).unwrap();
    hand.s
        .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
        .unwrap();
    hand.s.write_all(&bytes).unwrap();
}

/// The intents of the kept rows on `crew`, waiting until there are `n`.
fn kept_intents(c: &Case, crew: Id, n: usize) -> Vec<Id> {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(rows) = kept_leaves(&logged(&c.w), crew).filter(|r| r.len() == n) {
            return rows
                .iter()
                .map(|(ids, _)| replica::effects::read_id(&ids[0]).unwrap())
                .collect();
        }
        assert!(Instant::now() < end, "{n} leaves were never kept");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// A kept leave's row goes with its answer however its request ends, not only when the leave goes through: cancelled
/// by its Soul (the member stays in its crew), or a second leave by the same Soul, answered once the first is through. More than
/// the 16 answers a Soul's sequence keeps are then sent, and the world restarted: each leave is still answered once,
/// and no row is left to open it again.
#[test]
fn a_kept_leave_ended_any_way_is_cleared_with_its_answer_and_never_answered_again() {
    for twice in [false, true] {
        let mut c = Case::under_load(if twice {
            "kept-leave-twice"
        } else {
            "kept-leave-cancel"
        });
        let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
        c.carry(Vec3::new(4 * M, 0, 0));
        let (a, b) = (c.at(0), c.at(1));
        let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
        c.walk(2, center);
        let leaver = body_of(&c.w, c.w.souls[1]);
        c.hands[1].send("activity:leave", crew, BTreeMap::new());
        let first = c.hands[1].sequence;
        let mut intents = kept_intents(&c, crew, 1);
        if twice {
            // The same Soul asks to leave again while the first waits: kept too. The stranger steps clear: the first
            // goes through, then the second, no longer a member's, is answered done and changes nothing.
            c.hands[1].send("activity:leave", crew, BTreeMap::new());
            intents = kept_intents(&c, crew, 2);
            c.walk(2, Vec3::new(center.x - 6 * M, 0, center.z - 6 * M));
        } else {
            send_cancel(&mut c.hands[1], first);
        }
        let end = Instant::now() + Duration::from_secs(30);
        while intents.iter().any(|i| final_answers(&c.w, *i).is_empty()) {
            assert!(Instant::now() < end, "a kept leave was never answered");
            std::thread::sleep(Duration::from_millis(100));
        }
        let answered: Vec<u64> = intents
            .iter()
            .map(|i| final_answers(&c.w, *i)[0].kind)
            .collect();
        if twice {
            assert_eq!(
                answered,
                vec![1, 1],
                "the first goes through, then the second, a leave of nothing"
            );
        } else {
            assert_eq!(answered, vec![2], "the cancelled leave is ended, not done");
            assert!(
                members_of(&c.w, crew).contains(&leaver),
                "still in its crew"
            );
        }
        assert!(
            kept_leaves(&logged(&c.w), crew).is_none_or(|rows| rows.is_empty()),
            "no row is left once each request has ended"
        );
        // More answers than a Soul's sequence keeps, on a new connection (the old one holds the ended answers).
        let sequence = c.hands[1].sequence;
        c.hands[1] = Hand {
            sequence,
            ..Hand::new(&c.socket, &c.w, c.w.souls[1])
        };
        for _ in 0..17 {
            let probe = c.hands[1].act("test:clock-probe", c.w.ground, BTreeMap::new());
            assert_eq!(probe.kind, 2, "the probe changes nothing");
        }
        c.restart();
        let probe = c.hands[0].act("test:clock-probe", c.w.ground, BTreeMap::new());
        assert_eq!(probe.kind, 2, "the restarted world answers");
        for i in &intents {
            assert_eq!(
                final_answers(&c.w, *i).len(),
                1,
                "answered once across the restart"
            );
        }
        assert!(
            kept_leaves(&logged(&c.w), crew).is_none_or(|rows| rows.is_empty()),
            "no row came back"
        );
        if !twice {
            assert!(
                members_of(&c.w, crew).contains(&leaver),
                "the cancelled leaver is still in its crew after the restart"
            );
        }
    }
}

/// #8418: the same walk with the default height stops outside the held
/// material. The crew stands still. Every pair of consecutive observed
/// positions must stay on the approach side of the same face by a radius.
#[test]
fn a_standard_walker_cannot_enter_the_held_crate() {
    let mut c = Case::new("held-headroom");
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    let (held, _, across) = axes_of(&c.w, crew);
    let load = sim::activity::carry::Load::of(&crate_entry()).unwrap();
    let underside = held.y + load.above - load.half.y;
    let ordinary = replica::kinds::sizes::Build::STANDARD;
    assert!(SHORT_MM * 1000 < underside && underside < ordinary.height_mm * 1000);
    let projection = |p: Vec3| ((p.x - held.x) * across.x + (p.z - held.z) * across.z) / M;
    let start = projection(c.at(2));
    let radius = ordinary.size.radius_mm() * 1000;
    let gap = |p| projection(p) * start.signum() - load.half.x;
    let stranger = body_of(&c.w, c.w.souls[2]);
    let first = logged(&c.w).len();
    let got = c.aim(2, center);
    assert_eq!(got.kind, 2, "{got:?}");
    assert_eq!(got.why.trim(), "goal-unreachable");
    assert_eq!([c.at(0), c.at(1)], [a, b]);
    assert_eq!(where_is(&c.w, crew).2, held);
    assert_eq!(where_is(&c.w, c.nodes["crate"]).0, Some(crew));
    let mut nearest = gap(c.at(2));
    for part in &logged(&c.w)[first..] {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if id == stranger {
                    nearest = nearest.min(gap(pose.position));
                }
            }
        }
    }
    println!("held underside {underside}, ordinary walker kept {nearest} µm from the face");
    assert!(
        nearest >= radius,
        "{nearest} µm from the crate, radius {radius}"
    );
}
