//! #5899: observe durable command state after a real refused B7 landing.
//! Retains the original fixture and native receipts. Its failing walk is diagnostic evidence,
//! not permission to relax crew admission or proof that an endpoint certifies a whole trajectory.
//! This historical source includes the not-yet-integrated GenericLanding owner stage.
#![allow(dead_code, clippy::disallowed_methods)]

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
        let socket = d.join("s");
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
fn refused_landing_retains_its_sample_and_wrong_load_refusal_after_replay() {
    let mut c = Case::with_solids("landing-state", false);
    let center = p(0, 8 * M);
    for (hand, sign) in [(0, 1), (1, -1)] {
        c.walk(
            hand,
            Vec3::new(center.x + sign * 650_000, 0, center.z + sign * M),
        );
    }
    let partner = body_of(&c.w, c.w.souls[1]);
    let offered = c.hands[0].act(
        "activity:offer",
        c.w.ground,
        BTreeMap::from([
            (1, pinned_activity(&c.w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![partner.to_value()])),
        ]),
    );
    assert_eq!(offered.kind, 1, "ordinary offer: {offered:?}");
    let crew = created_by(&c.w, &offered.entries, "mars:carry_activity@");
    let accepted = c.hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(accepted.kind, 1, "ordinary acceptance: {accepted:?}");
    let lifted = c.hands[0].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(
        lifted.kind, 1,
        "legal diagonal lift precondition: {lifted:?}"
    );
    c.settle();
    let before = [c.at(0), c.at(1)];
    let (copy, _) = served_copy(&c.w);
    let tree = copy.tree();
    let frame = sim::ground::scene::xform_to(
        tree,
        tree.handle(crew).unwrap(),
        tree.handle(c.w.ground).unwrap(),
    )
    .unwrap();
    let load = sim::activity::carry::Load::of(&crate_entry()).unwrap();
    let (outline, _) = sim::activity::carry::outline_at(&load, (frame.pos, frame.rot), 0).unwrap();
    let covered =
        |at: Vec3| sim::ground::cut_round(&outline, [at.x, at.z], sim::ground::HUMAN_RADIUS);
    assert!(
        before.iter().copied().any(covered),
        "actual rotated resting cut must cover an admitted carrier: outline={outline:?}, feet={before:?}"
    );
    let holds = worldd::engine::holds_on(tree, crew).expect("canonical admitted contacts");
    for hand in 0..2 {
        let body = body_of(&c.w, c.w.souls[hand]);
        assert!(
            tree.links_at(body)
                .iter()
                .any(|link| link.other == crew
                    && tree.ty(link).as_str() == replica::activity::MEMBER)
        );
        assert!(
            holds.holds.iter().any(|hold| hold.body == body),
            "each tested member really holds"
        );
    }
    let down_sequence = c.hands[1].sequence + 1;
    let down = c.down(crew, false);
    assert_eq!(
        down.kind, 2,
        "the original unsafe landing is refused: {down:?}"
    );
    assert!(
        down.why.contains("edit.would-bury"),
        "named body exclusion: {down:?}"
    );
    assert_terminal(&c.w, c.w.souls[1], down_sequence, "carry:set-down", crew, 2);
    let (paused, _) = served_copy(&c.w);
    let t = paused.tree();
    let n = t.node(t.handle(c.nodes["crate"]).unwrap()).unwrap();
    assert_eq!(
        n.parent(),
        Some(crew),
        "refusal retains the actual load in its supported crew slot"
    );
    let place = n.place().unwrap();
    assert_eq!(place.support, replica::pose::Support::Slot);
    let kept = worldd::engine::holds_on(t, crew).unwrap();
    assert_ne!(kept.phase, sim::activity::carry::grips::RELEASED);
    assert_eq!(kept.holds, holds.holds, "the same real contacts remain");
    let raw_holds = t.node(t.handle(crew).unwrap()).unwrap().fields()
        [&sim::activity::carry::grips::F_GRIPS]
        .clone();

    let marker = t.node(t.handle(crew).unwrap()).unwrap().fields()[&156].clone();
    let Value::Array(saved) = &marker else {
        panic!("durable landing marker")
    };
    assert_eq!(saved.len(), 15);
    let crew_pose =
        sim::ground::scene::xform_to(t, t.handle(crew).unwrap(), t.handle(c.w.ground).unwrap())
            .unwrap();
    let as_value = |p: Vec3, q: replica::pose::Quat| {
        Value::Array(
            [p.x, p.y, p.z]
                .into_iter()
                .chain(q.parts())
                .map(int)
                .collect(),
        )
    };
    assert_eq!(
        saved[9],
        as_value(crew_pose.pos, crew_pose.rot),
        "saved last sample is the actual retained crew pose"
    );
    assert_ne!(
        saved[9], saved[8],
        "the rejected final lowering sample never reached canonical state"
    );
    assert_eq!(saved[14], Value::Text(Name::new("souls:set-down").unwrap()));
    println!(
        "retained crew={crew_pose:?} load={place:?} saved_from={:?} saved_to={:?} saved_at={:?} floor={:?} transfer={:?}",
        saved[7], saved[8], saved[9], saved[12], saved[13]
    );
    let check_retained = |c: &Case| {
        let (live, _) = served_copy(&c.w);
        let t = live.tree();
        let n = t.node(t.handle(c.nodes["crate"]).unwrap()).unwrap();
        assert_eq!(
            (n.parent(), n.slot(), n.place()),
            (Some(crew), Some(1), Some(place))
        );
        let a = t.node(t.handle(crew).unwrap()).unwrap();
        assert_eq!(a.fields()[&sim::activity::carry::grips::F_GRIPS], raw_holds);
        let at =
            sim::ground::scene::xform_to(t, t.handle(crew).unwrap(), t.handle(c.w.ground).unwrap())
                .unwrap();
        assert_eq!((at.pos, at.rot), (crew_pose.pos, crew_pose.rot));
        assert_eq!([c.at(0), c.at(1)], before);
        a.fields()[&156].clone()
    };
    let again_sequence = c.hands[1].sequence + 1;
    let again = c.down(crew, false);
    assert_eq!(again.kind, 2);
    assert!(again.why.contains("edit.would-bury"), "{again:?}");
    assert_terminal(&c.w, c.w.souls[1], down_sequence, "carry:set-down", crew, 2);
    assert_terminal(
        &c.w,
        c.w.souls[1],
        again_sequence,
        "carry:set-down",
        crew,
        2,
    );
    let repeated = check_retained(&c);
    let Value::Array(repeated_saved) = &repeated else {
        panic!("repeated marker")
    };
    for index in [0, 1, 2, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14] {
        assert_eq!(
            saved[index], repeated_saved[index],
            "retry preserves physical/transfer field {index}"
        );
    }
    assert_ne!(
        saved[3], repeated_saved[3],
        "the retry has new request authority"
    );
    // Check existing operations without requesting a new movement policy. These named failures
    // describe the dead command state; the original B7 test remains the failing recovery acceptance.
    for replay in [false, true] {
        if replay {
            let seats: Vec<_> = c.hands.iter().map(|h| (h.sequence, h.crew)).collect();
            c.restart(); // The helper kills/reaps the process; this is log replay, not graceful shutdown.
            for (hand, (sequence, crew)) in c.hands.iter_mut().zip(seats) {
                hand.sequence = sequence;
                hand.crew = crew;
            }
            assert_eq!(
                check_retained(&c),
                repeated,
                "replay does not silently recover or transfer"
            );
        }
        let sequence = c.hands[0].sequence + 1;
        let lift = c.hands[0].act(
            "carry:lift",
            crew,
            BTreeMap::from([(1, c.nodes["standing"].to_value())]),
        );
        assert_eq!(lift.kind, 2, "{lift:?}");
        assert!(lift.why.contains("carry-lifted"), "{lift:?}");
        assert_terminal(&c.w, c.w.souls[0], sequence, "carry:lift", crew, 2);
        let sequence = c.hands[0].sequence + 1;
        let walk = c.aim(0, before[0]); // Even a no-displacement request encounters the command-state gate.
        assert_eq!(walk.kind, 2, "{walk:?}");
        assert!(walk.why.contains("in-a-crew"), "{walk:?}");
        assert_terminal(&c.w, c.w.souls[0], sequence, "eden:walk", c.w.ground, 2);
        assert_eq!(check_retained(&c), repeated);
        println!("replay={replay} lift={lift:?} no_displacement_walk={walk:?}");
    }
    assert_terminal(&c.w, c.w.souls[1], down_sequence, "carry:set-down", crew, 2);
    assert_terminal(
        &c.w,
        c.w.souls[1],
        again_sequence,
        "carry:set-down",
        crew,
        2,
    );
}

fn assert_terminal(w: &Seeded, soul: Id, sequence: u64, verb: &str, target: Id, kind: u64) {
    let mut count = 0;
    for p in logged(w) {
        let Some(Value::Array(rows)) = p.rest.get(&answers::ANSWERED) else {
            continue;
        };
        for row in rows {
            let Value::Map(fields) = row else { continue };
            let Some(input) = fields.get(&5) else {
                continue;
            };
            let request = Intent::read(&encode(input).unwrap()).unwrap();
            if request.actor != Actor::Soul(soul) || request.sequence != sequence {
                continue;
            }
            assert_eq!(request.verb.as_str(), verb);
            assert_eq!(request.target, Some(Target::Node(target)));
            let Some(Value::Bytes(frame)) = fields.get(&4) else {
                panic!("terminal frame")
            };
            assert_eq!(read_answer(&decode(frame).unwrap().value).kind, kind);
            count += 1;
        }
    }
    assert_eq!(
        count, 1,
        "one terminal answer for the exact original request"
    );
}

fn recovery_ready() -> (Case, Id) {
    let mut c = Case::with_solids("landing-recovery", false);
    let center = p(0, 8 * M);
    for (hand, sign) in [(0, 1), (1, -1)] {
        c.walk(
            hand,
            Vec3::new(center.x + sign * 650_000, 0, center.z + sign * M),
        );
    }
    let partner = body_of(&c.w, c.w.souls[1]);
    let offered = c.hands[0].act(
        "activity:offer",
        c.w.ground,
        BTreeMap::from([
            (1, pinned_activity(&c.w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(vec![partner.to_value()])),
        ]),
    );
    assert_eq!(offered.kind, 1, "ordinary offer: {offered:?}");
    let crew = created_by(&c.w, &offered.entries, "mars:carry_activity@");
    let accepted = c.hands[1].act("activity:accept", crew, BTreeMap::new());
    assert_eq!(accepted.kind, 1, "ordinary acceptance: {accepted:?}");
    let lifted = c.hands[0].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(
        lifted.kind, 1,
        "legal diagonal lift precondition: {lifted:?}"
    );
    c.settle();

    let down = c.down(crew, false);
    assert_eq!(down.kind, 2, "unsafe landing remains refused: {down:?}");
    assert!(down.why.contains("edit.would-bury"), "{down:?}");
    let first = body_of(&c.w, c.w.souls[0]);
    let second = body_of(&c.w, c.w.souls[1]);
    let (paused, _) = served_copy(&c.w);
    let frame = sim::ground::scene::xform_to(
        paused.tree(),
        paused.tree().handle(crew).unwrap(),
        paused.tree().handle(c.w.ground).unwrap(),
    )
    .unwrap();
    let old_holds = worldd::engine::holds_on(paused.tree(), crew).unwrap();
    let left = c.hands[1].act("activity:leave", crew, BTreeMap::new());
    assert_eq!(left.kind, 1, "one real holder may leave: {left:?}");
    c.settle();
    let (held, _) = served_copy(&c.w);
    let holds = worldd::engine::holds_on(held.tree(), crew).unwrap();
    assert_eq!(
        holds.holds.len(),
        1,
        "only the remaining actual hand supports the load"
    );
    assert_eq!(holds.holds[0].body, first);
    assert_eq!(
        holds.holds[0],
        *old_holds.holds.iter().find(|h| h.body == first).unwrap()
    );
    let before = c.at(1);
    let from = c.at(0);
    let span = distance(before, from);
    let clear = Vec3::new(
        before.x + (before.x - from.x) * 400_000 / span,
        before.y,
        before.z + (before.z - from.z) * 400_000 / span,
    );
    c.walk(1, clear);
    c.settle();
    let joined = c.hands[1].act(
        "activity:join",
        crew,
        BTreeMap::from([(1, Value::Text(Name::new("mars:back").unwrap()))]),
    );
    assert_eq!(
        joined.kind, 1,
        "departed holder rejoins by consent: {joined:?}"
    );
    let (joined_state, _) = served_copy(&c.w);
    let held_frame = sim::ground::scene::xform_to(
        joined_state.tree(),
        joined_state.tree().handle(crew).unwrap(),
        joined_state.tree().handle(c.w.ground).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (held_frame.pos, held_frame.rot),
        (frame.pos, frame.rot),
        "leave, walk and join never move the supported load"
    );
    let holds = worldd::engine::holds_on(joined_state.tree(), crew).unwrap();
    assert!(
        !holds.holds.iter().any(|h| h.body == second),
        "joining is not a fabricated hold"
    );
    (c, crew)
}

/// Recovery uses ordinary consent and movement; both original holders can ultimately leave.
#[test]
fn refused_landing_recovers_after_a_holder_rejoins_at_a_clear_station() {
    let (mut c, crew) = recovery_ready();
    let sequence = c.hands[0].sequence + 1;
    let lift = c.hands[0].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(
        lift.kind, 1,
        "explicit recovery lift from the actual retained pose: {lift:?}"
    );
    c.settle();
    assert_terminal(&c.w, c.w.souls[0], sequence, "carry:lift", crew, 1);
    let down = c.down(crew, false);
    assert_eq!(
        down.kind, 1,
        "wider admitted carrier stations permit landing: {down:?}"
    );
    assert_recovery_samples(&c.w, crew, terminal_id(&c.w, c.w.souls[0], sequence));
    let (landed, _) = served_copy(&c.w);
    let node = landed
        .tree()
        .node(landed.tree().handle(c.nodes["crate"]).unwrap())
        .unwrap();
    assert_eq!(node.parent(), Some(c.w.ground));
    assert!(matches!(
        node.place().unwrap().support,
        replica::pose::Support::Surface { .. }
    ));
    for hand in 0..2 {
        let left = c.hands[hand].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(
            left.kind, 1,
            "both actual carriers ultimately leave: {left:?}"
        );
        let at = c.at(hand);
        c.walk(hand, at);
    }
}

fn assert_recovery_samples(w: &Seeded, crew: Id, request: Id) {
    let (final_copy, _) = served_copy(w);
    let mut copy = replica::apply::Replica::start(final_copy.header().stored()).unwrap();
    let mut feet = BTreeMap::new();
    let mut previous: Option<(Vec3, replica::pose::Quat)> = None;
    let mut samples = 0;
    let mut retired = false;
    for part in logged(w) {
        let before_holds = worldd::engine::holds_on(copy.tree(), crew);
        let before = copy
            .tree()
            .handle(crew)
            .and_then(|h| copy.tree().node(h))
            .and_then(|node| node.place());
        if !part.effects.is_empty() {
            copy.apply(&part).unwrap();
        }
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                feet.insert(body, pose.position);
            }
        }
        let tree = copy.tree();
        let Some(node) = tree.handle(crew).and_then(|h| tree.node(h)) else {
            continue;
        };
        let Some(Value::Array(marker)) = node.fields().get(&156) else {
            continue;
        };
        if marker.is_empty() && previous.is_some() {
            let held = worldd::engine::holds_on(tree, crew).unwrap();
            assert_eq!(held.phase, sim::activity::carry::grips::CARRY);
            assert_eq!(
                tree.node(tree.handle(held.load).unwrap()).unwrap().parent(),
                Some(crew),
                "recovery marker retires while the actual load remains held"
            );
            retired = true;
            break;
        }
        if marker.first() != Some(&Value::Uint(2)) || marker.get(3) != Some(&request.to_value()) {
            continue;
        }
        let pose = node.place().unwrap();
        if previous.is_none() {
            assert_eq!(
                Some(pose),
                before,
                "recovery admission moves no supported pose"
            );
        }
        let held = worldd::engine::holds_on(tree, crew).unwrap();
        assert_eq!(held.holds.len(), 2, "both actual grips throughout recovery");
        if previous.is_none() {
            let before = before_holds.expect("actual retained support before admission");
            assert!(!before.holds.is_empty());
            assert!(
                before.holds.iter().all(|hold| held.holds.contains(hold)),
                "admission preserves every existing real hold"
            );
        }
        let load = tree.node(tree.handle(held.load).unwrap()).unwrap();
        assert_eq!(load.parent(), Some(crew));
        assert_eq!(load.slot(), Some(sim::activity::carry::SLOT));
        let place = load.place().unwrap();
        assert_eq!(place.support, replica::pose::Support::Slot);
        let contacts: Vec<_> = held
            .holds
            .iter()
            .map(|hold| {
                let at = |point| {
                    let p = place.orientation.rotate(point).unwrap();
                    Vec3::new(
                        p.x + place.position.x,
                        p.y + place.position.y,
                        p.z + place.position.z,
                    )
                };
                worldd::assembly::Carrier {
                    body: hold.body,
                    feet: feet[&hold.body],
                    reach: sim::slots::STANDARD_REACH,
                    grip: at(hold.hands[0]),
                    hands: Some(hold.hands.map(at)),
                }
            })
            .collect();
        worldd::assembly::out_of_reach(&contacts, (pose.position, pose.orientation))
            .expect("each real hand reaches its grip at every recorded sample");
        let load = sim::activity::carry::Load::of(&crate_entry())
            .unwrap()
            .held_at(place.position, place.orientation)
            .unwrap();
        let fixed = sim::activity::carry::Fixed::of(tree, w.ground).unwrap();
        if let Some((prior, turn)) = previous {
            let delta = Vec3::new(
                pose.position.x - prior.x,
                pose.position.y - prior.y,
                pose.position.z - prior.z,
            );
            let length = (i128::from(delta.x).pow(2)
                + i128::from(delta.y).pow(2)
                + i128::from(delta.z).pow(2))
            .isqrt();
            assert!(
                length <= 100_000,
                "recovery follows small existing lift samples: {length}"
            );
            sim::activity::carry::node_way(
                &fixed,
                &load,
                0,
                (prior, turn),
                (pose.position, pose.orientation),
            )
            .expect("each recorded recovery segment clears fixed geometry");
        }
        previous = Some((pose.position, pose.orientation));
        samples += 1;
    }
    assert!(
        samples >= 5,
        "a real sampled recovery, not just its endpoint"
    );
    assert!(
        retired,
        "the committed recovery marker retires when the lift settles"
    );
}

fn terminal_id(w: &Seeded, soul: Id, sequence: u64) -> Id {
    logged(w)
        .iter()
        .find_map(|part| {
            let Value::Array(rows) = part.rest.get(&answers::ANSWERED)? else {
                return None;
            };
            rows.iter().find_map(|row| {
                let Value::Map(fields) = row else { return None };
                let request = Intent::read(&encode(fields.get(&5)?).ok()?).ok()?;
                if request.actor != Actor::Soul(soul) || request.sequence != sequence {
                    return None;
                }
                replica::effects::read_id(fields.get(&3)?).ok()
            })
        })
        .expect("exact request's minted authority")
}

#[test]
fn interrupted_recovery_lift_pauses_at_its_actual_pose_and_accepts_a_fresh_lift() {
    let (mut c, crew) = recovery_ready();
    let first_sequence = c.hands[0].sequence + 1;
    let lift = c.hands[0].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(lift.kind, 1, "recovery committed: {lift:?}");
    let seats: Vec<_> = c.hands.iter().map(|h| (h.sequence, h.crew)).collect();
    c.hands.clear();
    c.process.take(); // SIGKILL and reap, immediately after the durable admission receipt.
    let (cut, _) = served_copy(&c.w);
    let tree = cut.tree();
    let node = tree.node(tree.handle(crew).unwrap()).unwrap();
    let pose = node.place().unwrap();
    let marker = node.fields()[&156].clone();
    let Value::Array(record) = &marker else {
        panic!("recovery marker")
    };
    assert_eq!(record[0], Value::Uint(2));
    assert_eq!(record[14], Value::Text(Name::new("souls:lift").unwrap()));
    let intent = terminal_id(&c.w, c.w.souls[0], first_sequence);
    assert_eq!(
        record[3],
        intent.to_value(),
        "marker names the new lift's exact request"
    );
    assert!(
        pose.position.y < 1_050_000,
        "killed before the lift's final sample"
    );
    let held = worldd::engine::holds_on(tree, crew).unwrap();
    let bodies = [c.at(0), c.at(1)];
    c.restart();
    for (hand, (sequence, crew)) in c.hands.iter_mut().zip(seats) {
        hand.sequence = sequence;
        hand.crew = crew;
    }
    let (replayed, _) = served_copy(&c.w);
    let node = replayed
        .tree()
        .node(replayed.tree().handle(crew).unwrap())
        .unwrap();
    assert_eq!(
        node.place(),
        Some(pose),
        "replay installs no saved endpoint or automatic jump"
    );
    assert_eq!(node.fields()[&156], marker);
    assert_eq!(
        worldd::engine::holds_on(replayed.tree(), crew).unwrap(),
        held
    );
    assert_eq!([c.at(0), c.at(1)], bodies);
    assert_terminal(&c.w, c.w.souls[0], first_sequence, "carry:lift", crew, 1);
    let second_sequence = c.hands[0].sequence + 1;
    let lift = c.hands[0].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(
        lift.kind, 1,
        "fresh request can recover the real replay pause: {lift:?}"
    );
    c.settle();
    assert_ne!(terminal_id(&c.w, c.w.souls[0], second_sequence), intent);
    assert_terminal(&c.w, c.w.souls[0], second_sequence, "carry:lift", crew, 1);
    let down = c.down(crew, false);
    assert_eq!(down.kind, 1, "recovered landing: {down:?}");
    for hand in 0..2 {
        let left = c.hands[hand].act("activity:leave", crew, BTreeMap::new());
        assert_eq!(
            left.kind, 1,
            "both original carriers leave after replay: {left:?}"
        );
    }
    assert_terminal(&c.w, c.w.souls[0], first_sequence, "carry:lift", crew, 1);
}

#[test]
fn interrupted_recovery_lands_then_allows_an_ordinary_lift_with_a_replacement() {
    let (mut c, crew) = recovery_ready();
    let front = c.at(0);
    let back = c.at(1);
    let span = distance(front, back);
    let outward = |amount| {
        Vec3::new(
            front.x + (front.x - back.x) * amount / span,
            front.y,
            front.z + (front.z - back.z) * amount / span,
        )
    };
    let lift = c.hands[0].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(lift.kind, 1, "recovery admitted: {lift:?}");
    let (active, _) = served_copy(&c.w);
    let node = active
        .tree()
        .node(active.tree().handle(crew).unwrap())
        .unwrap();
    let Value::Array(marker) = &node.fields()[&156] else {
        panic!("active marker")
    };
    assert_eq!(
        marker[0],
        Value::Uint(2),
        "leave interrupts the active recovery"
    );
    let left = c.hands[0].act("activity:leave", crew, BTreeMap::new());
    assert_eq!(left.kind, 1, "one actual holder leaves: {left:?}");
    let (supported, _) = served_copy(&c.w);
    let holds = worldd::engine::holds_on(supported.tree(), crew).unwrap();
    assert_eq!(holds.holds.len(), 1, "departure retains actual support");
    assert_eq!(holds.holds[0].body, body_of(&c.w, c.w.souls[1]));
    c.walk(0, outward(800_000));
    let until = std::time::Instant::now() + Duration::from_secs(5);
    loop {
        let (state, _) = served_copy(&c.w);
        let load = state
            .tree()
            .node(state.tree().handle(c.nodes["crate"]).unwrap())
            .unwrap();
        if load.parent() == Some(c.w.ground) {
            assert!(matches!(
                load.place().unwrap().support,
                replica::pose::Support::Surface { .. }
            ));
            break;
        }
        assert!(
            std::time::Instant::now() < until,
            "interrupted recovery lawfully lands"
        );
        std::thread::sleep(Duration::from_millis(20));
    }
    c.walk(2, outward(200_000));
    let joined = c.hands[2].act(
        "activity:join",
        crew,
        BTreeMap::from([(1, Value::Text(Name::new("mars:front").unwrap()))]),
    );
    assert_eq!(joined.kind, 1, "replacement joins by consent: {joined:?}");
    let lift = c.hands[2].act(
        "carry:lift",
        crew,
        BTreeMap::from([(1, c.nodes["crate"].to_value())]),
    );
    assert_eq!(
        lift.kind, 1,
        "a landed recovery cannot poison a later ordinary lift: {lift:?}"
    );
    c.settle();
    let down = c.hands[2].act("carry:set-down", crew, BTreeMap::new());
    assert_eq!(down.kind, 1, "replacement crew lawfully releases: {down:?}");
}
