//! A two-place timber plan and both parts arrive by creator edits after startup (#8142).
use super::*;

#[path = "defined_assembly/revisions.rs"]
mod revisions;
#[path = "defined_assembly/slots.rs"]
mod slots;
use replica::effects::{Cause, read_id};
use replica::kinds::defined;
use sim::activity::carry::{F_GOAL, F_LOAD, grips};
use worldd::assembly::in_slot;

const PLAN: &str = r#"{
  "format":"souls-entry/1","kind":"atelier:site","owner":"thing",
  "slots":{
    "a":{"admits":"thing","kinds":["atelier:post"],"most":1,"at_mm":[0,0,-1500]},
    "b":{"admits":"thing","kinds":["atelier:span"],"most":1,"at_mm":[-850,1900,0],
         "joins":[{"to":"a","own":"end_l","its":"seat_front_l"}]}
  },
  "children":{"build":{"kind":"mars:carry_activity","most":1}},
  "geometry":{"bounds_mm":[1900,2030,3100]},
  "motion":{"how":"fixed"},
  "loose":{"ever":true}
}"#;

fn parts() -> [String; 2] {
    let read = |file: &str| {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
        std::fs::read_to_string(path.join(file))
            .unwrap()
            .replace("mars:timber_bent", "atelier:post")
            .replace("mars:timber_rail", "atelier:span")
    };
    [
        read("timber_bent.json"),
        read("timber_rail.json").replace("\"most\": 2", "\"most\": 1"),
    ]
}

struct Live {
    w: Seeded,
    socket: PathBuf,
    maker: UnixStream,
    seq: u64,
    basis: u64,
    _server: Served,
}

impl Live {
    fn start(tag: &str) -> Self {
        Self::seed(tag, false)
    }
    fn seed(tag: &str, mixed: bool) -> Self {
        let d = scratch(tag);
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
        let entries = d.join("entries");
        std::fs::create_dir_all(&entries).unwrap();
        let mut paths = vec!["construction/carry.json", "body/humanoid.json"];
        if mixed {
            paths.extend([
                "carpentry/shade_site.json",
                "carpentry/timber_bent.json",
                "carpentry/timber_rail.json",
                "carpentry/shade_cloth.json",
            ]);
        }
        for path in paths {
            let path = root.join(path);
            std::fs::copy(&path, entries.join(path.file_name().unwrap())).unwrap();
        }
        let w = seed_entries(
            &d,
            &testworld::generate(1, 0).unwrap().text,
            3,
            (testworld::SITE_X / 1000 - 4, testworld::YARD_Z / 1000 - 5),
            Some(&entries),
        );
        static_creator(&w, creator(0xe3).0);
        let socket = d.join("s");
        let server = serve_clocked(&w, &socket);
        server.line("listening ", 120);
        let maker = connect_socket(&socket);
        maker
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        let mut live = Self {
            w,
            socket,
            maker,
            seq: 0,
            basis: 0,
            _server: server,
        };
        for part in parts() {
            live.define(&part);
        }
        live
    }

    fn edit(&mut self, ops: Vec<Op>) -> Got {
        self.ask(Asked::Batch(ops, None))
    }

    fn ask(&mut self, asked: Asked) -> Got {
        self.ask_mode(asked, false)
    }

    fn ask_mode(&mut self, asked: Asked, check: bool) -> Got {
        let (id, actor) = creator(0xe3);
        for _ in 0..20 {
            self.seq += 1;
            let bytes = asked_intent(&self.w, actor, self.seq, self.basis, &asked);
            let bytes = if check {
                let mut intent = Intent::read(&bytes).unwrap();
                intent.parameters = replica::edit::wire::with_check(intent.parameters, true);
                encode(&intent.to_value()).unwrap()
            } else {
                bytes
            };
            self.maker
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            self.maker.write_all(&bytes).unwrap();
            clock_sent(&self.maker, clock_of(&self.w.dir).as_ref(), id, self.seq);
            let got = socket_end(&mut self.maker);
            self.basis = got.version;
            if check || got.reason != "edit.stale" {
                return got;
            }
        }
        panic!("stale creator edits")
    }

    fn restart(self) -> Self {
        let Self {
            w,
            socket,
            maker,
            seq,
            basis,
            _server,
        } = self;
        drop(maker);
        drop(_server);
        // The normal clock supplies the first tick after a restart.
        CLOCKS.lock().unwrap().remove(&w.dir);
        CLOCKED.lock().unwrap().remove(&socket);
        let socket = socket.with_file_name("r");
        let server = serve_with(&w, &socket, None);
        server.line("listening ", 120);
        let maker = connect_socket(&socket);
        maker
            .set_read_timeout(Some(Duration::from_secs(60)))
            .unwrap();
        Self {
            w,
            socket,
            maker,
            seq,
            basis,
            _server: server,
        }
    }

    fn loose(&self, name: u64, record: &str, dx: i64, dz: i64) -> Op {
        Op::Place {
            name,
            kind: full(record),
            parent: Ref::Node(self.w.ground),
            at: Spot {
                slot: None,
                position: v3(
                    (testworld::SITE_X + dx) * 1000,
                    0,
                    (testworld::YARD_Z + dz) * 1000,
                ),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: self.w.ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    fn record(&self, name: u64, record: &str) -> Op {
        Op::Place {
            name,
            kind: Name::new(&defined::kind().0).unwrap(),
            parent: Ref::Node(self.w.root),
            at: Spot {
                slot: None,
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(record.as_bytes().to_vec()))]),
        }
    }

    fn define(&mut self, record: &str) {
        let got = self.edit(vec![self.record(1, record)]);
        assert_eq!(got.kind, 1, "definition {got:?}");
        let (copy, _) = served_copy(&self.w);
        let d = defined::read(record.as_bytes(), &|_| false).unwrap();
        let node = copy
            .tree()
            .node(copy.tree().handle(got.names[&1]).unwrap())
            .unwrap();
        assert_eq!(defined::named(node.fields()), Some(d.full.as_str()));
        assert_eq!(node.fields()[&defined::ENTRY], Value::Bytes(d.bytes));
    }
}

#[test]
fn malformed_plan_never_commits() {
    let mut live = Live::start("live-bad");
    let bad = PLAN.replace(r#""to":"a""#, r#""to":"missing""#);
    let other = PLAN.replace("atelier:site", "atelier:other");
    let got = live.edit(vec![live.record(1, &other), live.record(2, &bad)]);
    assert_eq!(got.reason, "kind.invalid", "malformed plan {got:?}");
    assert!(
        got.detail.contains("operation 1") && got.detail.contains("slots.b.joins"),
        "{got:?}"
    );
    let (copy, _) = served_copy(&live.w);
    for record in [other, bad] {
        let d = defined::read(record.as_bytes(), &|_| false).unwrap();
        assert!(defined::entry_named(copy.tree(), &d.full).is_none());
    }
    live.define(PLAN);
}

#[test]
fn live_custom_plan_carries_and_seats_first_part() {
    let mut live = Live::start("live-plan");
    live.define(PLAN);
    let (copy, _) = served_copy(&live.w);
    let structure = sim::structure::Structure::from_entries(&json::Value::Obj(
        worldd::activity_kinds::definitions(copy.tree()),
    ));
    let [post, span] = parts();
    let got = live.edit(vec![
        live.loose(1, PLAN, 0, 0),
        live.loose(2, &post, 0, -2000),
        live.loose(3, &span, -1350, 0),
    ]);
    assert_eq!(got.kind, 1, "staging {got:?}");
    let (site, post, span) = (got.names[&1], got.names[&2], got.names[&3]);
    witness_first_seat(&mut live, site, post, span, structure);
}

fn witness_first_seat(
    live: &mut Live,
    site: Id,
    post: Id,
    span: Id,
    structure: sim::structure::Structure,
) {
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = &live.w;
    let (mut copy, _) = served_copy(w);
    let t = copy.tree();
    assert_eq!(
        structure.waits(t, site),
        Some(BTreeMap::from([(1, vec![]), (2, vec![1])]))
    );
    for id in [site, post, span] {
        let node = t.node(t.handle(id).unwrap()).unwrap();
        assert_eq!((node.parent(), node.slot()), (Some(w.ground), None));
    }
    let mut cursor = logged(w).len();
    let mut opener = Hand::new(&live.socket, w, w.souls[2]);
    opener.walk_to(w.ground, v3((x - 10000) * 1000, 0, (z - 7500) * 1000));
    let walk = socket_end(&mut opener.s);
    assert_eq!(walk.kind, 1, "positioning {walk:?}");
    let got = opener.act(
        "activity:propose",
        site,
        BTreeMap::from([(1, pinned_activity(w, "mars:carry_activity"))]),
    );
    assert_eq!(got.kind, 1, "propose {got:?}");
    let parent = created_by(w, &got.entries, "mars:carry_activity@");
    let mut hands = [0, 1].map(|i| Hand::new(&live.socket, w, w.souls[i]));
    let mut receipts = BTreeMap::new();
    for h in &mut hands {
        let got = h.act("activity:join", parent, BTreeMap::new());
        assert_eq!(got.kind, 1, "join {got:?}");
        receipts.insert(h.soul, got.entries);
    }
    let mut joins = BTreeMap::new();
    let mut steps = std::collections::BTreeSet::new();
    let mut child = None;
    let mut phases = Vec::new();
    let mut lifted = false;
    let mut held = false;
    let start = world_tick(w);
    loop {
        let records = logged(w);
        for part in &records[cursor..] {
            structure.check(copy.tree(), &part.effects).unwrap();
            copy.apply(part).unwrap();
            let t = copy.tree();
            for e in &part.effects {
                let env = e.envelope;
                assert!(!matches!(env.actor, Actor::Creator(_)));
                for ev in e.events.iter().flatten() {
                    let f = &ev.fields;
                    let member = || {
                        let Actor::Soul(soul) = env.actor else {
                            panic!("member expected {:?} {:?} {f:?}", ev.name, env.actor)
                        };
                        assert_eq!(joins.get(&soul), Some(&env.cause));
                        soul
                    };
                    match ev.name.as_str() {
                        "souls:activity-joined" if env.node == parent => {
                            let Actor::Soul(soul) = env.actor else {
                                panic!()
                            };
                            assert!(receipts[&soul].contains(&env.sequence));
                            assert!(matches!(env.cause, Cause::Intent(_)));
                            assert!(joins.insert(soul, env.cause).is_none());
                        }
                        "souls:activity-started" if env.node != parent => {
                            member();
                            let fields = t.node(t.handle(env.node).unwrap()).unwrap().fields();
                            assert_eq!(
                                fields[&worldd::engine::steps::F_MEMBER_ACTIVITY],
                                parent.to_value()
                            );
                            let Value::Array(goal) = &fields[&F_GOAL] else {
                                panic!()
                            };
                            assert_eq!(goal, &[site.to_value(), Value::Uint(1)]);
                            let Value::Array(load) = &fields[&F_LOAD] else {
                                panic!()
                            };
                            assert_eq!(read_id(&load[0]).unwrap(), post);
                            assert!(child.replace(env.node).is_none());
                        }
                        "souls:member-step" => {
                            steps.insert(member());
                        }
                        "souls:member-waiting" => {
                            let Value::Bytes(reason) = &f[&2] else {
                                panic!()
                            };
                            assert!(
                                reason.is_empty()
                                    || (reason == b"member.crew-missing" && joins.len() < 2),
                                "waiting {} {f:?}",
                                String::from_utf8_lossy(reason)
                            );
                        }
                        "souls:carry-track" => {
                            assert_eq!(read_id(&f[&1]).unwrap(), child.unwrap());
                            assert_eq!(f[&2], post.to_value());
                            let Value::Text(phase) = &f[&3] else { panic!() };
                            if matches!(phase.as_str(), "souls:lift" | "souls:fit" | "souls:fitted")
                            {
                                member();
                                phases.push(phase.as_str().to_owned());
                            }
                        }
                        grips::GRIPS => {
                            let h = grips::Holds::read(&Value::Map(f.clone())).unwrap();
                            assert_eq!(h.load, post);
                            for grip in &h.holds {
                                assert!(hands.iter().any(|m| body_of(w, m.soul) == grip.body));
                            }
                            if h.phase == grips::LIFT {
                                assert_eq!(h.holds.len(), 2);
                                assert_ne!(h.holds[0].body, h.holds[1].body);
                                lifted = true;
                            }
                            if h.phase == grips::HELD && h.holds.len() == 1 {
                                held = true;
                            }
                        }
                        _ => {}
                    }
                }
            }
            if held && in_slot(t, site, 1) == Some(post) {
                assert_eq!(joins.len(), 2);
                assert_eq!(steps.len(), 2);
                assert!(lifted);
                assert_eq!(phases, ["souls:lift", "souls:fit", "souls:fitted"]);
                assert!(structure.braced(t, site).unwrap().is_empty());
                assert_eq!(
                    t.node(t.handle(post).unwrap())
                        .unwrap()
                        .place()
                        .unwrap()
                        .support,
                    Support::Slot
                );
                assert_eq!(in_slot(t, site, 2), None);
                assert_eq!(
                    t.node(t.handle(span).unwrap()).unwrap().parent(),
                    Some(w.ground)
                );
                // After the first placement, changing metadata must leave the live hold intact.
                let crew = child.unwrap();
                let before = worldd::engine::holds_on(t, crew).unwrap();
                assert_eq!(before.load, post);
                live.define(&parts()[0].replace("A timber bent", "A labeled timber bent"));
                pass(&live.w, Duration::from_millis(250));
                let (after, _) = served_copy(&live.w);
                assert_eq!(in_slot(after.tree(), site, 1), Some(post));
                assert_eq!(
                    worldd::engine::holds_on(after.tree(), crew).as_ref(),
                    Some(&before)
                );
                return;
            }
        }
        cursor = records.len();
        assert!(
            world_since(w, start) < Duration::from_secs(30),
            "no seat after two joins, child={child:?} phases={phases:?}"
        );
        pass(w, Duration::from_millis(250));
    }
}

fn full(record: &str) -> Name {
    Name::new(&defined::read(record.as_bytes(), &|_| false).unwrap().full).unwrap()
}

// Seat a part without a holder. The rule must already be in force within a defining batch.
fn unsupported(live: &Live) -> Vec<Op> {
    let site = live.loose(2, PLAN, 0, 0);
    let post = Op::Place {
        name: 3,
        kind: full(&parts()[0]),
        parent: Ref::New(2),
        at: Spot {
            slot: Some(1),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::new(),
    };
    vec![site, post]
}

#[test]
fn definitions_guard_their_batch_undo_redo_and_reopen() {
    let mut live = Live::start("live-rule");
    let mut ops = vec![live.record(1, PLAN)];
    ops.extend(unsupported(&live));
    let got = live.edit(ops);
    assert_eq!(got.reason, "support.none", "same batch {got:?}");
    let known = |live: &Live| defined::defines(served_copy(&live.w).0.tree(), &full(PLAN));
    assert!(!known(&live));
    live.define(PLAN);
    let undo = live.ask(Asked::Undo);
    assert_eq!(undo.kind, 1, "{undo:?}");
    assert!(!known(&live));
    let got = live.edit(unsupported(&live));
    assert_eq!(got.reason, "edit.kind-unknown", "withdrawn {got:?}");
    let redo = live.ask(Asked::Redo);
    assert_eq!(redo.kind, 1, "{redo:?}");
    assert!(known(&live));
    let got = live.edit(unsupported(&live));
    assert_eq!(got.reason, "support.none", "restored {got:?}");
    assert_part_required(&mut live);
    let mut live = live.restart();
    let got = live.edit(unsupported(&live));
    assert_eq!(got.reason, "support.none", "reopened {got:?}");
}

fn assert_part_required(live: &mut Live) {
    let (copy, _) = served_copy(&live.w);
    let def = defined::nodes(copy.tree())
        .into_iter()
        .find(|(_, name, _)| name == full(&parts()[1]).as_str())
        .unwrap()
        .0;
    let got = live.edit(vec![Op::Remove {
        node: Ref::Node(def),
    }]);
    assert_eq!(
        got.reason, "kind.in-use",
        "plan still refers to this part {got:?}"
    );
}

#[test]
fn a_plan_without_joins_still_requires_support() {
    let mut live = Live::start("live-nojoins");
    let plan = PLAN.replace(
        r#",
         "joins":[{"to":"a","own":"end_l","its":"seat_front_l"}]"#,
        "",
    );
    assert!(!plan.contains("joins"));
    let mut ops = unsupported(&live);
    let Op::Place { kind, .. } = &mut ops[0] else {
        unreachable!()
    };
    *kind = full(&plan);
    ops.insert(0, live.record(1, &plan));
    let got = live.edit(ops);
    assert_eq!(got.reason, "support.none", "implicit plan {got:?}");
    assert!(!defined::defines(
        served_copy(&live.w).0.tree(),
        &full(&plan)
    ));
    live.define(&plan);
    assert_part_required(&mut live);
}

#[test]
fn check_only_definitions_leave_live_loads_and_object_ids_untouched() {
    let records = [PLAN.to_owned(), parts()[0].clone(), parts()[1].clone()]
        .map(|s| s.replace("atelier:", "probe:"));
    let stage = |live: &Live| {
        let mut ops: Vec<_> = records
            .iter()
            .enumerate()
            .map(|(i, r)| live.record(i as u64 + 1, r))
            .collect();
        ops.extend([
            live.loose(4, &records[0], 0, 0),
            live.loose(5, &records[1], 0, -2000),
            live.loose(6, &records[2], -1350, 0),
        ]);
        ops
    };
    let mut committed = Vec::new();
    for probe in [false, true] {
        let mut live = Live::start(if probe { "live-probed" } else { "live-direct" });
        let ops = stage(&live);
        if probe {
            let (before, _) = served_copy(&live.w);
            let history = logged(&live.w);
            let checked = live.ask_mode(Asked::Batch(ops.clone(), None), true);
            assert_eq!(checked.kind, 1, "defining batch check {checked:?}");
            assert!(checked.entries.is_empty() && checked.names.is_empty());
            let (after, _) = served_copy(&live.w);
            assert_eq!(before.version(), after.version());
            assert_eq!(before.tree().to_state(), after.tree().to_state());
            assert_eq!(history, logged(&live.w));
            for record in &records {
                let d = defined::read(record.as_bytes(), &|_| false).unwrap();
                assert!(defined::entry_named(after.tree(), &d.full).is_none());
            }
        }
        // Repeat the same normal admission on both worlds so its own allocated intent cannot skew the counter comparison.
        for op in &ops[3..] {
            let missing = live.edit(vec![op.clone()]);
            assert_eq!(missing.reason, "edit.kind-unknown", "{missing:?}");
            assert!(missing.names.is_empty());
        }
        let got = live.edit(ops);
        assert_eq!(got.kind, 1, "{got:?}");
        assert_eq!(got.names.len(), 6);
        committed.push(
            got.names
                .values()
                .map(|id| id.counter())
                .collect::<Vec<_>>(),
        );
        if probe {
            let (copy, _) = served_copy(&live.w);
            let structure = sim::structure::Structure::from_entries(&json::Value::Obj(
                worldd::activity_kinds::definitions(copy.tree()),
            ));
            witness_first_seat(
                &mut live,
                got.names[&4],
                got.names[&5],
                got.names[&6],
                structure,
            );
        }
    }
    assert_eq!(
        committed[0], committed[1],
        "a defining check consumes no object IDs"
    );
}

// Append to defined_assembly.rs after landing. Uses existing Live, unsupported and full.
// Geometry is inferred for this standalone load. Each exact revision keeps its own solids.
#[test]
fn old_and_new_inferred_loads_keep_exact_geometry_after_reopening() {
    use sim::ground::scene::{F_SOLIDS, solids_for_entry};
    let mut live = Live::start("live-thin");
    let thin = r#"{"format":"souls-entry/1","kind":"maker:thin","owner":"thing",
       "points":{"left":{"role":"grip","at_mm":[0,50,-1000]},"right":{"role":"grip","at_mm":[0,50,1000]}},
       "geometry":{"bounds_mm":[600,100,2000]},"motion":{"how":"two_hands"},"loose":{"ever":true}}"#;
    let thick = thin.replace("600,100,2000", "600,120,2000");
    let records = [thin, thick.as_str()];
    let defs = records.map(|r| defined::read(r.as_bytes(), &|_| false).unwrap());
    let expected = defs
        .each_ref()
        .map(|d| solids_for_entry(&d.entry).unwrap().unwrap());
    assert_ne!(expected[0], expected[1]);
    let got = live.edit(vec![live.record(1, thin), live.record(2, &thick)]);
    assert_eq!(got.kind, 1, "ordinary revisions {got:?}");
    live.define(PLAN);
    let places = |live: &Live, row: i64| {
        vec![
            live.loose(1, thin, 0, row),
            live.loose(2, &thick, 3000, row),
        ]
    };
    let before = live.edit(places(&live, 0));
    assert_eq!(before.kind, 1, "before restart {before:?}");
    let mut live = live.restart();
    let after = live.edit(places(&live, 4000));
    assert_eq!(after.kind, 1, "after restart {after:?}");
    let (copy, _) = served_copy(&live.w);
    for got in [before, after] {
        for (i, name) in [1, 2].into_iter().enumerate() {
            let node = copy
                .tree()
                .node(copy.tree().handle(got.names[&name]).unwrap())
                .unwrap();
            assert_eq!(node.kind().as_str(), defs[i].full);
            assert_eq!(node.fields().get(&F_SOLIDS), Some(&expected[i]));
        }
    }
}

// Adopt the preserve-work path: the last plan may go, both loose part definitions remain.
#[test]
fn removing_or_undoing_the_last_plan_keeps_a_loose_take_through_put() {
    for undo in [false, true] {
        let mut live = Live::start(if undo { "live-unhold" } else { "live-rmhold" });
        let (x, z) = (testworld::SITE_X * 1000, (testworld::YARD_Z - 2000) * 1000);
        let op = live.loose(2, &parts()[0], 0, -2000);
        let placed = live.edit(vec![op]);
        assert_eq!(placed.kind, 1, "stage {placed:?}");
        let post = placed.names[&2];
        let definition = live.edit(vec![live.record(1, PLAN)]);
        assert_eq!(definition.kind, 1, "plan {definition:?}");
        let g = live.w.ground;
        let mut hands = [0, 1].map(|i| Hand::new(&live.socket, &live.w, live.w.souls[i]));
        for (h, dx) in hands.iter_mut().zip([1_350_000, -1_350_000]) {
            h.walk_to(g, v3(x + dx, 0, z));
            assert_eq!(socket_end(&mut h.s).kind, 1);
        }
        let invited = body_of(&live.w, hands[1].soul);
        let offered = hands[0].act(
            "activity:offer",
            g,
            BTreeMap::from([
                (1, pinned_activity(&live.w, "mars:carry_activity")),
                (2, Value::Text(Name::new("mars:front").unwrap())),
                (3, Value::Array(vec![invited.to_value()])),
            ]),
        );
        assert_eq!(offered.kind, 1, "offer {offered:?}");
        let crew = created_by(&live.w, &offered.entries, "mars:carry_activity@");
        assert_eq!(
            hands[1].act("activity:accept", crew, BTreeMap::new()).kind,
            1
        );
        let take = hands[0].act("part:take", crew, part_of(post));
        assert_eq!(take.kind, 1, "take {take:?}");
        assert_eq!(where_is(&live.w, post).0, Some(crew));
        let withdrawn = if undo {
            live.ask(Asked::Undo)
        } else {
            live.edit(vec![Op::Remove {
                node: Ref::Node(definition.names[&1]),
            }])
        };
        assert_eq!(withdrawn.kind, 1, "withdrawal {withdrawn:?}");
        assert!(!defined::defines(
            served_copy(&live.w).0.tree(),
            &full(PLAN)
        ));
        assert_eq!(where_is(&live.w, post).0, Some(crew));
        // A copy of the held node alone would not prove the assembly still knows its crew.
        let put = hands[0].act(
            "part:put",
            crew,
            BTreeMap::from([
                (1, g.to_value()),
                (3, Value::Array(vec![int(x), int(0), int(z)])),
            ]),
        );
        assert_eq!(put.kind, 1, "put after withdrawal {put:?}");
        assert_eq!(where_is(&live.w, post).0, Some(g));
    }
}

/// A different kind's definition can turn a dormant plan into a live assembly.
#[test]
fn a_late_kind_must_not_activate_an_unsupported_assembly() {
    let mut live = Live::start("late-plan");
    let plan = PLAN
        .replace(
            r#",
         "joins":[{"to":"a","own":"end_l","its":"seat_front_l"}]"#,
            "",
        )
        .replace(r#"  "geometry":{"bounds_mm":[1900,2030,3100]},"#, "")
        .replace("atelier:", "latecase:");
    assert!(!plan.contains("joins") && !plan.contains("bounds_mm"));
    let [post, span] = parts().map(|record| record.replace("atelier:", "latecase:"));
    live.define(&post);
    live.define(&plan);

    let structure = |copy: &replica::apply::Replica| {
        sim::structure::Structure::from_entries(&json::Value::Obj(
            worldd::activity_kinds::definitions(copy.tree()),
        ))
    };
    let before = served_copy(&live.w).0;
    assert!(
        !structure(&before).is_assembly("latecase:site"),
        "dormant before the span"
    );
    assert!(defined::entry_named(before.tree(), full(&span).as_str()).is_none());

    // Two ordinary revisions can differ. A later definition must not make
    // the older one lose its supports because the newer one admits only posts.
    live.define(&plan.replace("latecase:span", "latecase:post"));
    let got = live.edit(vec![live.record(1, &span)]);
    assert_eq!(got.reason, "kind.invalid", "ambiguous plan {got:?}");
    assert_eq!(live.ask(Asked::Undo).kind, 1);

    let mut ops = unsupported(&live);
    let Op::Place { kind, .. } = &mut ops[0] else {
        unreachable!()
    };
    *kind = full(&plan);
    let Op::Place { kind, .. } = &mut ops[1] else {
        unreachable!()
    };
    *kind = full(&post);
    let staged = live.edit(ops);
    assert_eq!(
        staged.kind, 1,
        "a seat without a holder in the dormant plan: {staged:?}"
    );
    let (site, post) = (staged.names[&2], staged.names[&3]);
    let staged = served_copy(&live.w).0;
    assert!(!structure(&staged).is_assembly("latecase:site"));
    assert_eq!(in_slot(staged.tree(), site, 1), Some(post));
    assert_eq!(in_slot(staged.tree(), site, 2), None);

    let result = live.edit(vec![live.record(1, &span)]);
    let after = served_copy(&live.w).0;
    let active = structure(&after).is_assembly("latecase:site");
    let seated = in_slot(after.tree(), site, 1) == Some(post);
    assert_ne!(
        result.kind, 1,
        "activation over the unsupported post must refuse: {result:?}"
    );
    assert!(!active, "a refused edit leaves the plan dormant");
    assert!(defined::entry_named(after.tree(), full(&span).as_str()).is_none());
    assert!(seated, "a refused edit leaves the original seat intact");
}

#[test]
fn typed_places_override_the_broad_admission_for_joints() {
    let mut live = Live::start("live-kinds");
    let plan = PLAN.replace(
        r#""slots":{"#,
        r#""slots":{
      "c":{"admits":"atelier:post","kinds":["atelier:span"],"most":1,"at_mm":[0,0,1500],
        "joins":[{"to":"b","own":"seat_front_l","its":"end_l"}]},"#,
    );
    let result = live.edit(vec![live.record(1, &plan)]);
    assert_eq!(result.reason, "kind.invalid", "{result:?}");
    assert!(result.detail.contains("slots.c.joins"), "{result:?}");
}

#[test]
fn a_holder_keeps_its_exact_bounds_and_slot_positions() {
    let mut live = Live::start("live-holder");
    let old = r#"{"format":"souls-entry/1","kind":"maker:holder","owner":"thing",
        "slots":{"p":{"kinds":["maker:other"],"admits":"thing","most":1,"at_mm":[0,300,0]}},
        "geometry":{"bounds_mm":[600,300,800]},"motion":{"how":"fixed"},"loose":{"ever":true}}"#;
    let new = old.replace("300", "500");
    live.define(old);
    live.define(&new);
    let got = live.edit(vec![live.loose(1, old, 0, 0), live.loose(2, &new, 3000, 0)]);
    assert_eq!(got.kind, 1, "{got:?}");
    let (copy, _) = served_copy(&live.w);
    for (name, r) in [(1, old), (2, new.as_str())] {
        let d = defined::read(r.as_bytes(), &|_| false).unwrap();
        let node = copy
            .tree()
            .node(copy.tree().handle(got.names[&name]).unwrap())
            .unwrap();
        assert_eq!(
            node.fields().get(&sim::ground::scene::F_SOLIDS),
            Some(&defined::solids_of(&d.entry).unwrap())
        );
        assert_eq!(
            node.fields().get(&sim::ground::scene::F_SLOTS),
            Some(&defined::slots_of(&d.entry).unwrap())
        );
    }
}
