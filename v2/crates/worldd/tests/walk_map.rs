//! #5735 B2–B7: parts' live walk maps, safe landings, and unchanged restart positions (#7128: a crew's lift and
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
    // #5583: an assembly that is not a rack, its posts' rows and its beam's from its own entry.
    std::fs::copy(
        root.join("carpentry/timber_bent.json"),
        entries.join("timber_bent.json"),
    )
    .unwrap();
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
            for (r, kind) in [
                ("crate@1", "test:crate"),
                ("supports@1", "test:supports"),
                ("bent@1", "mars:timber_bent"),
            ] {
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
                ("bent", "bent@1", None, [-30_000, 0, 24_000, 0]),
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
                // #5583: recorded as a frame placed before its entry closed the web between its posts; without them
                // it stands by its entry's rows, as one placed now does.
                if name == "standing" && recorded_solids {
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

struct Case {
    w: Seeded,
    process: Option<Served>,
    socket: PathBuf,
    hands: Vec<Hand>,
    nodes: BTreeMap<String, Id>,
}

impl Case {
    fn new(tag: &str) -> Self {
        Self::with_solids(tag, true)
    }

    fn with_solids(tag: &str, recorded_solids: bool) -> Self {
        let d = scratch(tag);
        let text = facts(&d, recorded_solids);
        let nodes = import_eden::load(&text)
            .unwrap()
            .nodes
            .into_iter()
            .collect();
        let w = seed_entries(&d, &text, 3, (-42, 35), Some(&d.join("entries")));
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
        self.process.take();
        let process = serve_with(&self.w, &self.socket, None);
        process.line("listening ", 120);
        self.process = Some(process);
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
    let mut c = Case::new(if leave { "b4" } else { "b3" });
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    c.carry(Vec3::new(4 * M, 0, 0));
    let (a, b) = (c.at(0), c.at(1));
    let center = Vec3::new((a.x + b.x) / 2, 0, (a.z + b.z) / 2);
    if occupied {
        c.walk(2, center);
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

/// The rows of `body` the world wrote from part `from` on, µm: every place its walk was drawn at.
fn rows_of(w: &Seeded, body: Id, from: usize) -> Vec<Vec3> {
    logged(w)[from..]
        .iter()
        .filter_map(|part| match part.rest.get(&answers::BODIES) {
            Some(Value::Array(rows)) => Some(rows.clone()),
            _ => None,
        })
        .flatten()
        .filter_map(|r| worldd::bodies::read_row(&r))
        .filter(|(b, _, _)| *b == body)
        .map(|(_, pose, _)| pose.position)
        .collect()
}

/// How far `at` is from a box of half-size `hx` × `hz` µm round `middle` on the plan, µm.
fn off_box(at: Vec3, middle: Vec3, hx: i64, hz: i64) -> i64 {
    let dx = ((at.x - middle.x).abs() - hx).max(0);
    let dz = ((at.z - middle.z).abs() - hz).max(0);
    (i128::from(dx).pow(2) + i128::from(dz).pow(2)).isqrt() as i64
}

/// #5583: a standing frame is one obstacle from post to post. A walker sent from 2 m on one side of its middle to 2 m on
/// the other goes round it, never between its posts through its ties, and gets there. The rule is the entry's rows, not
/// the kind: a timber bent, whose only tie is a beam above a standing body, is walked through between its posts.
#[test]
fn b8_a_walker_goes_round_a_standing_frame_not_between_its_posts() {
    let mut c = Case::with_solids("b8", false);
    let body = body_of(&c.w, c.w.souls[2]);
    let frame = p(6 * M, 0);
    let (from, to) = (p(6 * M, -2 * M), p(6 * M, 2 * M));
    c.walk(2, from);
    c.settle();
    let before = logged(&c.w).len();
    c.walk(2, to);
    c.settle();
    let rows = rows_of(&c.w, body, before);
    assert!(rows.len() > 5, "the walk was observed: {}", rows.len());
    let clear = sim::ground::HUMAN_RADIUS * 1000;
    for at in &rows {
        assert!(
            off_box(*at, frame, 610_000, 38_000) >= clear,
            "between the frame's posts: {at:?}, {} µm from the frame",
            off_box(*at, frame, 610_000, 38_000)
        );
    }
    assert!(
        distance(c.at(2), to) < 50_000,
        "the walk got there: {:?}",
        c.at(2)
    );
    // Not a rack: the bent's beam is above a standing body, so between its posts is open, and the walk goes straight.
    let bent = p(6 * M, -6 * M);
    let (from, to) = (p(6 * M, -8 * M), p(6 * M, -4 * M));
    c.walk(2, from);
    c.settle();
    let before = logged(&c.w).len();
    c.walk(2, to);
    c.settle();
    let rows = rows_of(&c.w, body, before);
    assert!(rows.len() > 5, "the walk was observed: {}", rows.len());
    // Its posts' inner faces are 800 mm from its middle: a walk round it would pass more than 900 mm out.
    for at in &rows {
        assert!(
            (at.x - bent.x).abs() < 800_000,
            "went round the bent, not between its posts: {at:?}"
        );
    }
    assert!(
        distance(c.at(2), to) < 50_000,
        "the walk got there: {:?}",
        c.at(2)
    );
}
