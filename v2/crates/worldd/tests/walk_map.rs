//! #5735 B1–B7: parts' live walk maps, safe landings, and unchanged restart positions.
//! These tests use fresh synthetic worlds and read every body row, including parts with no effects.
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
fn b1_a_walker_goes_round_a_seated_low_beam_and_standing_frame() {
    let mut c = Case::new("b1");
    for (at, half) in [
        (p(0, 0), [25_500, 1_371_500]),
        (p(6 * M + 571_500, 0), [38_000, 38_000]),
    ] {
        c.walk(2, Vec3::new(at.x - 2 * M, 0, at.z));
        let before = logged(&c.w).len();
        c.walk(2, Vec3::new(at.x + 2 * M, 0, at.z));
        let body = body_of(&c.w, c.w.souls[2]);
        let rows: Vec<_> = logged(&c.w)[before..]
            .iter()
            .flat_map(|r| match r.rest.get(&answers::BODIES) {
                Some(Value::Array(rows)) => rows
                    .iter()
                    .filter_map(worldd::bodies::read_row)
                    .filter(|(b, _, _)| *b == body)
                    .map(|(_, p, _)| p.position)
                    .collect(),
                _ => Vec::new(),
            })
            .collect();
        assert!(rows.len() > 5, "the walk was observed");
        let radius = sim::ground::HUMAN_RADIUS * 1000;
        for row in rows {
            let dx = ((row.x - at.x).abs() - half[0]).max(0);
            let dz = ((row.z - at.z).abs() - half[1]).max(0);
            assert!(
                i128::from(dx).pow(2) + i128::from(dz).pow(2) >= i128::from(radius).pow(2),
                "B1: body inside resting part outline: {row:?}"
            );
        }
    }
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
    let got = c.down(crew, leave);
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
    if occupied && leave {
        let body = body_of(&c.w, c.w.souls[2]);
        let leave_end = *got.entries.iter().max().expect("accepted Leave entries");
        let mut point = None;
        let mut named = false;
        // Body rows and effects share a committed tick. Keep its actual blocker point,
        // including earlier rows when a stationary body is omitted from a later part.
        for (index, part) in logged(&c.w).iter().enumerate() {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if id == body {
                        point = Some(pose.position);
                    }
                }
            }
            if index < before {
                continue;
            }
            for effect in &part.effects {
                if effect.envelope.sequence <= leave_end {
                    continue;
                }
                for event in effect.events.iter().flatten().filter(|event| {
                    event.name.as_str() == "souls:landing-waiting"
                        && event.fields.get(&1) == Some(&crew.to_value())
                }) {
                    assert_eq!(effect.envelope.cause, replica::effects::Cause::World);
                    assert_eq!(effect.envelope.actor, Actor::World);
                    assert_eq!(event.fields.len(), 2, "typed landing-wait fields");
                    let Some(Value::Array(findings)) = event.fields.get(&2) else {
                        panic!("landing-wait findings are an array");
                    };
                    let at = point.expect("blocker has a body row at the wait event");
                    let expected = Value::Array(vec![
                        Value::Bytes(b"edit.would-bury".to_vec()),
                        body.to_value(),
                        c.w.ground.to_value(),
                        Value::Array(vec![int(at.x), int(at.y), int(at.z)]),
                        Value::Array(vec![]), // This standing stranger has no active use.
                    ]);
                    named |= findings.contains(&expected);
                }
            }
        }
        assert!(named, "the World wait names this landing's actual blocker");
    } else if occupied {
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

fn own_member_blocked_landing() -> (Case, Id, Vec3, (Vec3, replica::pose::Quat)) {
    use replica::pose::{Frame, Quat, Support};
    use sim::ground::scene::cut_at;

    let mut c = Case::with_solids("own-member", false);
    let crew = c.crew("crate", p(0, 8 * M), &crate_entry());
    let load = c.nodes["crate"];
    let body = body_of(&c.w, c.w.souls[2]);
    let carriers = [body_of(&c.w, c.w.souls[0]), body_of(&c.w, c.w.souls[1])];
    let (front, back) = (c.at(0), c.at(1));
    let center = Vec3::new((front.x + back.x) / 2, 0, (front.z + back.z) / 2);
    // The third Soul walks independently before consenting to any crew membership.
    c.walk(2, center);
    let refused = c.down(crew, false);
    assert_eq!(
        refused.kind, 2,
        "the stranger blocks the first landing: {refused:?}"
    );
    assert!(refused.why.contains("edit.would-bury"), "{refused:?}");
    let joined = c.hands[2].act(
        "activity:join",
        crew,
        BTreeMap::from([(1, Value::Text(Name::new("mars:side").unwrap()))]),
    );
    assert_eq!(
        joined.kind, 1,
        "explicit join of the refused crew: {joined:?}"
    );

    let before = c.at(2);
    let target = {
        let (copy, _) = served_copy(&c.w);
        let tree = copy.tree();
        assert!(
            tree.links_at(body).iter().any(|link| {
                link.other == crew && tree.ty(link).as_str() == replica::activity::MEMBER
            }),
            "the blocker is a current member, not just a sent join"
        );
        let part = tree.node(tree.handle(load).unwrap()).unwrap();
        assert_eq!(
            (part.parent(), part.slot()),
            (Some(crew), Some(sim::activity::carry::SLOT))
        );
        assert_eq!(part.place().expect("held load pose").support, Support::Slot);
        let holds = worldd::engine::holds_on(tree, crew).expect("durable load holds");
        assert_eq!(holds.load, load);
        for carrier in carriers {
            assert!(
                holds.holds.iter().any(|hold| hold.body == carrier),
                "original carrier still supports the load"
            );
        }
        let body_pose = logged(&c.w)
            .iter()
            .filter_map(|part| match part.rest.get(&answers::BODIES) {
                Some(Value::Array(rows)) => rows
                    .iter()
                    .filter_map(worldd::bodies::read_row)
                    .find(|(id, _, _)| *id == body)
                    .map(|(_, pose, _)| pose),
                _ => None,
            })
            .next_back()
            .expect("actual blocker body row");
        assert_eq!(body_pose.position, before);
        assert_eq!(
            body_pose.frame,
            Frame {
                node: c.w.ground,
                slot: None
            }
        );
        assert_eq!(
            body_pose.support,
            Support::Surface {
                surface: c.w.ground,
                height: 0
            }
        );

        // Field 156's existing version-1 refusal stores the exact checked destination.
        // Read that committed destination instead of a stale carrier midpoint.
        let Value::Array(landing) = &tree.node(tree.handle(crew).unwrap()).unwrap().fields()[&156]
        else {
            panic!("durable refused landing");
        };
        assert_eq!(landing.len(), 15);
        assert_eq!(landing[0], Value::Uint(1));
        assert_eq!(landing[1], load.to_value());
        assert_eq!(landing[2], c.w.ground.to_value());
        assert_eq!(landing[10], c.w.ground.to_value());
        let Value::Array(pose) = &landing[11] else {
            panic!("recorded resting pose")
        };
        let numbers: Vec<i64> = pose
            .iter()
            .map(|v| match v {
                Value::Uint(n) => i64::try_from(*n).unwrap(),
                Value::Nint(n) => -1 - i64::try_from(*n).unwrap(),
                _ => panic!("integer pose coordinate"),
            })
            .collect();
        let [x, y, z, w, qx, qy, qz] = numbers.as_slice() else {
            panic!("resting pose shape")
        };
        assert!(
            cut_at(
                tree,
                c.w.ground,
                load,
                Frame {
                    node: c.w.ground,
                    slot: None
                },
                Vec3::new(*x, *y, *z),
                Quat::new(*w, *qx, *qy, *qz).unwrap(),
                sim::ground::HUMAN_RADIUS,
                before
            )
            .unwrap(),
            "current member overlaps the exact pending ground landing immediately before retry"
        );
        (Vec3::new(*x, *y, *z), Quat::new(*w, *qx, *qy, *qz).unwrap())
    };
    (c, crew, before, target)
}

#[test]
fn b3_own_member_safe_pause_recovers_after_leave_and_walk_clear() {
    use replica::pose::{Frame, Support};
    use sim::ground::scene::{cut_at, xform_to};

    let (mut c, crew, before, target) = own_member_blocked_landing();
    let load = c.nodes["crate"];
    let ground = c.w.ground;
    let blocker = body_of(&c.w, c.w.souls[2]);
    let carriers = [body_of(&c.w, c.w.souls[0]), body_of(&c.w, c.w.souls[1])];
    let refused = c.down(crew, false);
    assert_eq!(
        refused.kind, 2,
        "automatic clearance remains unproved: {refused:?}"
    );
    assert!(refused.why.contains("edit.would-bury"), "{refused:?}");
    let (mut replay, _) = served_copy(&c.w);
    let held =
        |tree: &replica::tree::Tree| {
            let part = tree.node(tree.handle(load).unwrap()).unwrap();
            assert_eq!(
                (part.parent(), part.slot()),
                (Some(crew), Some(sim::activity::carry::SLOT))
            );
            let pose = part.place().expect("held load pose");
            assert_eq!(pose.support, Support::Slot);
            // A carry's unnamed slot has identity placement; preserve the exact
            // load-local Place together with its owning crew's ground transform.
            let world = xform_to(
                tree,
                tree.handle(crew).unwrap(),
                tree.handle(ground).unwrap(),
            )
            .unwrap();
            let grips = worldd::engine::holds_on(tree, crew).expect("two original supports");
            assert_eq!(grips.load, load);
            assert_eq!(
                grips.holds.len(),
                2,
                "joining did not invent a third physical grip"
            );
            assert!(!grips.holds.iter().any(|hold| hold.body == blocker));
            for body in carriers {
                assert!(grips.holds.iter().any(|hold| hold.body == body));
                assert!(tree.links_at(body).iter().any(|link| link.other == crew
                    && tree.ty(link).as_str() == replica::activity::MEMBER));
            }
            (pose, world.pos, world.rot, grips)
        };
    let saved = held(replay.tree());
    let left = c.hands[2].act("activity:leave", crew, BTreeMap::new());
    assert_eq!(
        left.kind, 1,
        "nonholding member may leave the supported pause: {left:?}"
    );
    {
        let (copy, _) = served_copy(&c.w);
        assert!(
            !copy
                .tree()
                .links_at(blocker)
                .iter()
                .any(|link| link.other == crew
                    && copy.tree().ty(link).as_str() == replica::activity::MEMBER)
        );
        assert_eq!(
            held(copy.tree()),
            saved,
            "Leave changes neither load nor supporting grips"
        );
    }
    assert_eq!(c.at(2), before, "Leave alone does not relocate the blocker");
    c.walk(2, Vec3::new(before.x - 2 * M, 0, before.z));
    let cleared = c.at(2);
    assert_ne!(cleared, before, "the departed member actually walks");
    {
        let (copy, _) = served_copy(&c.w);
        assert_eq!(
            held(copy.tree()),
            saved,
            "walking changes neither load nor supports"
        );
        assert!(
            !cut_at(
                copy.tree(),
                ground,
                load,
                Frame {
                    node: ground,
                    slot: None
                },
                target.0,
                target.1,
                sim::ground::HUMAN_RADIUS,
                cleared
            )
            .unwrap(),
            "the actual walk clears the exact pending landing"
        );
    }
    let before_retry = logged(&c.w)
        .iter()
        .flat_map(|p| &p.effects)
        .map(|e| e.envelope.sequence)
        .max()
        .unwrap();
    let done = c.down(crew, false);
    assert_eq!(
        done.kind, 1,
        "an original holder completes the cleared landing: {done:?}"
    );

    // Replay every committed native part: no hidden load move or lost support during
    // the pause, Leave or walk; exactly one admitted transition to ground after retry.
    let mut bodies = BTreeMap::new();
    let mut landed = false;
    let mut transfers = 0;
    for part in logged(&c.w) {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                bodies.insert(body, pose);
            }
        }
        if part
            .effects
            .last()
            .is_some_and(|e| e.envelope.sequence >= replay.version())
        {
            replay.apply(&part).expect("native part replays");
            let tree = replay.tree();
            let load_node = tree.node(tree.handle(load).unwrap()).unwrap();
            if load_node.parent() == Some(crew) {
                assert!(!landed, "a landed load never returns to the crew");
                assert_eq!(
                    held(tree),
                    saved,
                    "every held part preserves physical truth"
                );
            } else {
                assert!(
                    part.effects.last().unwrap().envelope.sequence > before_retry,
                    "no landing before the retry"
                );
                if !landed {
                    transfers += 1;
                    landed = true;
                }
                let pose = load_node.place().expect("resting load pose");
                assert_eq!((load_node.parent(), load_node.slot()), (Some(ground), None));
                assert_eq!(
                    pose.support,
                    Support::Surface {
                        surface: ground,
                        height: 0
                    }
                );
                assert_eq!(
                    (pose.position, pose.orientation),
                    target,
                    "one unchanged checked destination"
                );
            }
        }
        // Parts with only body rows still have to respect the installed resting cut.
        if landed {
            for body_pose in bodies.values() {
                assert!(
                    !cut_at(
                        replay.tree(),
                        ground,
                        load,
                        Frame {
                            node: ground,
                            slot: None
                        },
                        target.0,
                        target.1,
                        sim::ground::HUMAN_RADIUS,
                        body_pose.position
                    )
                    .unwrap(),
                    "no logged body is buried, including body-only parts"
                );
            }
        }
    }
    assert_eq!(transfers, 1, "exactly one held-to-ground transition");
    assert_eq!(bodies.len(), 3, "all three bodies were checked");
    let tree = replay.tree();
    let activity = tree.node(tree.handle(crew).unwrap()).unwrap();
    assert_eq!(
        activity.fields().get(&156),
        Some(&Value::Array(vec![])),
        "refused landing state is cleared"
    );
    let released = worldd::engine::holds_on(tree, crew).expect("release fact");
    assert_eq!(released.load, load);
    assert_eq!(released.phase, sim::activity::carry::grips::RELEASED);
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
        let mut observed = std::collections::BTreeSet::new();
        for part in &logged(&c.w)[first..] {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if let Some(position) = saved.get(&body) {
                        assert_eq!(
                            pose.position, *position,
                            "B5: restart {restart} published a transient body move"
                        );
                        observed.insert(body);
                    }
                }
            }
        }
        assert_eq!(
            observed,
            saved.keys().copied().collect(),
            "B5: restart {restart} published every restored body"
        );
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
