use super::super::{
    creator_bay::{BUILT, plan_world},
    member_steps::{set, work},
};
use super::*;
use replica::activity::Node;
use replica::effects::Cause;
use sim::activity::carry::grips;
use worldd::assembly::in_slot;

fn prepared(
    tag: &str,
    target: &str,
    dx: i64,
    dz: i64,
    workers: usize,
    offset: Option<i128>,
    private: bool,
) -> (Yard, Id, Id, Vec<Id>) {
    prepare_in(
        tag,
        target,
        (dx, dz),
        workers,
        offset,
        private,
        Layout::Current,
    )
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Current,
    TwoPosts,
    Neighbour,
}

fn prepare_in(
    tag: &str,
    target: &str,
    (dx, dz): (i64, i64),
    workers: usize,
    offset: Option<i128>,
    private: bool,
    layout: Layout,
) -> (Yard, Id, Id, Vec<Id>) {
    let d = scratch(tag);
    let (facts, slots) = plan_world(&d, true);
    let entries = d.join("entries");
    for name in ["carry", "deck_bay"] {
        let path = entries.join(format!("{name}.json"));
        let mut e = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if name == "carry" {
            work(&mut e, "assembly");
        } else {
            let child = r#"{"build":{"kind":"mars:carry_activity","most":1}}"#;
            set(&mut e, "children", json::parse(child).unwrap());
        }
        std::fs::write(path, e.to_json()).unwrap();
    }
    if let Some(mm) = offset {
        let file = entries.join("rack_upright_12ft.json");
        let mut e = json::parse(&std::fs::read_to_string(&file).unwrap()).unwrap();
        let mut state = e.get("state").unwrap().clone();
        let mut foot = state.get("member_raise_foot_mm").unwrap().clone();
        set(&mut foot, "default", json::Value::Int(mm));
        set(&mut state, "member_raise_foot_mm", foot);
        set(&mut e, "state", state);
        std::fs::write(file, e.to_json()).unwrap();
    }
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    // Retain the old walk between two posts as a separate obstruction control.
    if layout == Layout::TwoPosts {
        let path = entries.join("rack_upright_12ft.json");
        let mut entry = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut geometry = entry.get("geometry").unwrap().clone();
        let rows = json::parse("[[-572,0,38,38,0,0,3658],[572,0,38,38,0,0,3658]]").unwrap();
        set(&mut geometry, "solids_mm", rows);
        set(&mut entry, "geometry", geometry);
        std::fs::write(path, entry.to_json()).unwrap();
    }
    let facts = if layout == Layout::Neighbour {
        let mut f = json::parse(&facts).unwrap();
        let json::Value::Obj(ref mut top) = f else {
            panic!()
        };
        let json::Value::Arr(things) = &mut top.iter_mut().find(|(k, _)| k == "things").unwrap().1
        else {
            panic!()
        };
        let mut next = things
            .iter()
            .find(|r| r.get("id").and_then(json::Value::str) == Some("deck-bay"))
            .unwrap()
            .clone();
        set(&mut next, "id", json::Value::s("next"));
        set(
            &mut next,
            "pose",
            json::parse(&format!("[{},0,{z},0]", x + 5000)).unwrap(),
        );
        things.push(next);
        f.to_json()
    } else {
        facts
    };
    let nodes = served_nodes(&d, &facts);
    let site = nodes["deck-bay"];
    let start = if target == "upright_a" {
        (x - 6_000, z - 7_000)
    } else {
        (x + 6_000, z - 5_000)
    };
    let w = seed_entries(
        &d,
        &facts,
        workers as u64 + 1,
        (start.0 / 1000, start.1 / 1000),
        Some(&entries),
    );
    let (maker_id, actor) = creator(0xe3);
    static_creator(&w, maker_id);
    let socket = d.join("s");
    let server = serve_clocked(&w, &socket);
    server.line("listening ", 120);
    let (_, rules) = served_copy(&w);
    let mut ops = Vec::new();
    let mark = || BTreeMap::from([(replica::who_may::F_ACCESS, Value::Uint(2))]);
    let (count, expected): (usize, &[&str]) = match target {
        "upright_a" => (1, &[]),
        "j1" => (11, &["beam_high_l", "beam_high_r"]),
        "s1" => (13, &["j1", "j2", "j3"]),
        "s2" => (13, &["j3", "j4", "j5"]),
        _ => panic!("unknown target"),
    };
    for &(kind, name) in &BUILT[..count] {
        let loose = name == target;
        let part = rules
            .kinds
            .keys()
            .find(|k| replica::world_model::plain(k) == kind)
            .unwrap();
        let parent = if loose { w.ground } else { site };
        let mut at = Spot {
            slot: Some(slots[name]),
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::Slot,
        };
        if loose {
            at.slot = None;
            at.position = v3((x + dx) * 1000, 0, (z + dz) * 1000);
            at.support = Support::Surface {
                surface: w.ground,
                height: 0,
            };
            if target == "upright_a" {
                at.position.y = 38_000;
                at.orientation = Quat::new(759_250_125, -759_250_125, 0, 0).unwrap();
            }
        }
        ops.push(Op::Place {
            name: slots[name],
            kind: Name::new(part).unwrap(),
            parent: Ref::Node(parent),
            at,
            audience: Audience::Everyone,
            fields: if private && loose {
                mark()
            } else {
                BTreeMap::new()
            },
        });
    }
    // Both frames and all four braces, seated by the same ordinary edit.
    if layout == Layout::Neighbour {
        let mut braces = ops[..6].to_vec();
        for part in &mut braces {
            let Op::Place { name, parent, .. } = part else {
                panic!()
            };
            *name += 100;
            *parent = Ref::Node(nodes["next"]);
        }
        ops.extend(braces);
    }
    // A nearer, private frame must not hide the usable one.
    if target == "upright_a" && !private {
        let mut rival = ops[0].clone();
        let Op::Place {
            name, at, fields, ..
        } = &mut rival
        else {
            panic!()
        };
        *name = slots["upright_b"];
        at.position.x = (x - 7000) * 1000;
        *fields = mark();
        ops.push(rival);
    }
    // Creator setup only, using the normal edit, support and default joint rules.
    let mut maker = connect_socket(&socket);
    maker
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut basis = 0;
    let placed = (1..=20)
        .find_map(|seq| {
            let bytes = edit_batch_intent(&w, actor, seq, basis, ops.clone());
            maker
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            maker.write_all(&bytes).unwrap();
            clock_sent(&maker, clock_of(&w.dir).as_ref(), maker_id, seq);
            let got = socket_answer(&mut maker);
            basis = got.version;
            if got.reason == "edit.stale" {
                return None;
            }
            assert_eq!(got.kind, 1, "static supports and loose part {got:?}");
            Some(got.names)
        })
        .unwrap();
    let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let y = Yard {
        w,
        _s: server,
        hands,
        slots,
        nodes,
        x,
        z,
    };
    let stock = placed[&y.slots[target]];
    let (copy, _) = served_copy(&y.w);
    for &(_, name) in &BUILT[..count] {
        let slot = y.slots[name];
        let at = in_slot(copy.tree(), site, slot);
        assert_eq!(at, (name != target).then_some(placed[&slot]));
    }
    assert_eq!(where_is(&y.w, stock).0, Some(y.w.ground));
    let mut joints: Vec<_> = expected
        .iter()
        .map(|name| placed[&y.slots[*name]])
        .collect();
    joints.sort();
    (y, site, stock, joints)
}

pub(super) fn join(y: &mut Yard, site: Id, workers: &[usize], opener: usize) -> Id {
    join_receipt(y, site, workers, opener).0
}

fn join_receipt(y: &mut Yard, site: Id, workers: &[usize], opener: usize) -> (Id, Vec<u64>) {
    let kind = pinned_activity(&y.w, "mars:carry_activity");
    let proposed = y.hands[opener].act("activity:propose", site, BTreeMap::from([(1, kind)]));
    assert_eq!(proposed.kind, 1, "{proposed:?}");
    let parent = created_by(&y.w, &proposed.entries, "mars:carry_activity@");
    for &i in workers {
        let before = y.hands[i].sequence;
        y.ok(i, "activity:join", parent, BTreeMap::new(), "join once");
        assert_eq!(y.hands[i].sequence, before + 1);
    }
    (parent, proposed.entries)
}

pub(super) fn phase(w: &Seeded, part: Id, name: &str) -> bool {
    logged(w)
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
        .any(|ev| {
            ev.name.as_str() == "souls:carry-track"
                && ev.fields[&2] == part.to_value()
                && matches!(&ev.fields[&3], Value::Text(t) if t.as_str() == name)
        })
}

pub(super) fn until(w: &Seeded, done: impl Fn() -> bool) {
    let from = world_tick(w);
    while !done() {
        assert!(world_since(w, from) < Duration::from_secs(60));
        pass(w, Duration::from_secs(1));
    }
}

// Use the same audit after the joined beam and rail fixtures. Check physical events and every walk cause.
pub(super) fn check(
    y: &Yard,
    (parent, site, stock, slot): (Id, Id, Id, u64),
    workers: &[(usize, u64)],
    expected: &[Id],
    fits: usize,
    from: usize,
) {
    let w = &y.w;
    let done = || in_slot(served_copy(w).0.tree(), site, slot);
    until(w, || done() == Some(stock));
    let (copy, _) = served_copy(w);
    let tree = copy.tree();
    let ms = Node::from_fields(tree.node(tree.handle(parent).unwrap()).unwrap().fields())
        .unwrap()
        .members;
    assert_eq!(ms.len(), workers.len());
    // The first two workers in the check carried the part. A holder may have joined the parent earlier.
    let ms: Vec<_> = workers
        .iter()
        .map(|&(i, sequence)| {
            let h = &y.hands[i];
            let m = ms.iter().find(|m| m.soul == h.soul).unwrap();
            assert_eq!((m.body, h.sequence), (body_of(w, h.soul), sequence));
            m
        })
        .collect();
    assert_ne!(ms[0].intent, ms[1].intent);
    assert_eq!(y.joined(stock), expected);
    let by = (Actor::Soul(ms[0].soul), Cause::Intent(ms[0].intent));
    let (done, fit_crew) = super::super::member_steps::tracks(w, stock, by);
    let mut contacts = false;
    for e in logged(w)[from..].iter().flat_map(|p| &p.effects) {
        for v in e.events.iter().flatten() {
            let cause = |m: &replica::activity::Member| {
                assert_eq!(e.envelope.cause, Cause::Intent(m.intent), "{v:?}");
                assert_eq!(e.envelope.actor, Actor::Soul(m.soul));
            };
            if v.name.as_str() == "souls:member-step" {
                let by = ms.iter().find(|m| m.body.to_value() == v.fields[&2]);
                cause(by.unwrap());
            }
            if v.name.as_str() == grips::GRIPS {
                let hands = grips::Holds::read(&Value::Map(v.fields.clone())).unwrap();
                if hands.load == stock && hands.phase == grips::RETURN {
                    cause(ms[0]);
                    assert!(ms[..2].iter().all(|m| hands.of(m.body).is_some()));
                }
                if hands.load == stock && hands.phase == grips::LIFT {
                    assert_eq!(hands.holds.len(), 2);
                    assert!(ms[..2].iter().all(|m| hands.of(m.body).is_some()));
                    contacts = true;
                }
            }
        }
    }
    assert!(contacts);
    if fits == 0 {
        let expected = [
            "souls:lift",
            "souls:set-down",
            "souls:raise",
            "souls:raised",
        ];
        assert_eq!(done, expected);
        assert_eq!(crews_on(w, stock), (1, 0));
    } else {
        let mut wanted = vec!["souls:lift"];
        wanted.extend(vec!["souls:fit"; fits]);
        wanted.push("souls:fitted");
        assert_eq!(done, wanted);
        assert_eq!(crews_on(w, stock), (0, 0));
        if expected.len() == 3 || y.slots.get("j1") == Some(&slot) {
            super::super::two_bays::Row::fed_over(w, fit_crew, "one-piece feed");
        }
    }
}

fn run(tag: &str, target: &str, dx: i64, dz: i64, workers: usize) {
    let (mut y, site, stock, joints) = prepared(tag, target, dx, dz, workers, None, false);
    let ids: Vec<_> = (0..workers).collect();
    let (parent, receipt) = join_receipt(&mut y, site, &ids, workers);
    let expected = ids.iter().map(|&i| (i, 1)).collect::<Vec<_>>();
    let fits = usize::from(target != "upright_a");
    let job = (parent, site, stock, y.slots[target]);
    check(&y, job, &expected, &joints, fits, 0);
    if target == "s2" {
        use super::super::member_bay::proposal;
        use replica::effects::{Body, Change, Effect};

        // #8233. Match the two proposals to the real opener and the crew that fitted this sheet.
        let (copy, _) = served_copy(&y.w);
        let t = copy.tree();
        let n = t.node(t.handle(parent).unwrap()).unwrap();
        let members = Node::from_fields(n.fields()).unwrap().members;
        let m = &members[0];
        let by = (Actor::Soul(m.soul), Cause::Intent(m.intent));
        let (_, child) = super::super::member_steps::tracks(&y.w, stock, by);
        let proposals = logged(&y.w)
            .into_iter()
            .flat_map(|p| p.effects)
            .filter(|e| {
                e.events
                    .iter()
                    .flatten()
                    .any(|v| v.name.as_str() == "souls:activity-proposed")
            })
            .collect::<Vec<_>>();
        let [opening, working] = proposals.as_slice() else {
            panic!("one parent, one child")
        };
        let ids = (site, parent, y.w.ground);
        let audit = |e: &Effect, opener, entries: &[u64]| {
            proposal(e, n.kind(), ids, (opener, entries), &members)
        };
        let opener = y.hands[workers].soul;
        assert_eq!(audit(opening, opener, &receipt).unwrap().0, parent);
        assert_eq!(audit(working, opener, &receipt), Some((child, m.intent)));
        assert!(audit(opening, m.soul, &receipt).is_none());
        assert!(audit(opening, opener, &[]).is_none());
        let mut wrong = working.clone();
        wrong.envelope.cause = Cause::Intent(members[1].intent);
        assert!(audit(&wrong, opener, &receipt).is_none());
        let mut wrong = working.clone();
        wrong.envelope.actor = Actor::Soul(opener);
        assert!(audit(&wrong, opener, &receipt).is_none());
        let mut wrong = opening.clone();
        wrong.envelope.node = parent;
        assert!(audit(&wrong, opener, &receipt).is_none());
        let mut wrong = working.clone();
        let Body::Changes(changes) = &mut wrong.body else {
            panic!()
        };
        let Change::Create { node, .. } = &mut changes[0].change else {
            panic!()
        };
        *node = parent;
        assert!(audit(&wrong, opener, &receipt).is_none());
    }
}

#[test]
fn member_two_by_four() {
    run("ms-j1", "j1", 4_700, J1_Z, 2);
}

#[test]
fn member_sheet() {
    run("ms-s1", "s1", 4_700, S1_Z, 2);
}

#[test]
fn member_bay_final_sheet_with_four_joins() {
    run("ms-s2", "s2", 7_500, 2_707, 4);
}

#[test]
fn member_frame_laid_then_raised() {
    run("ms-raise", "upright_a", -3_200, -1_508, 2);
}

#[test]
fn member_frame_restarts_after_the_lay_without_another_join() {
    let (mut y, site, stock, joints) =
        prepared("ms-lay-resume", "upright_a", -3_200, -1_508, 2, None, false);
    let parent = join(&mut y, site, &[0, 1], 2);
    until(&y.w, || {
        phase(&y.w, stock, "souls:set-down") && where_is(&y.w, stock).0 == Some(y.w.ground)
    });
    assert!(!phase(&y.w, stock, "souls:raise"));
    let at = where_is(&y.w, stock);
    assert_eq!((at.0, at.1), (Some(y.w.ground), None));
    assert!(super::super::member_unloaded::flat(at.2, y.at(0, -1_508)) <= skills::route::AT_SPOT);
    let tick = world_tick(&y.w);
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    // What the restart starts from: the stopped world's log, with the frame laid.
    let (mut copy, _) = served_copy(&y.w);
    let stopped = logged(&y.w).len();
    assert_eq!(place_in(copy.tree(), y.w.ground, stock), at);
    // A restarted test clock has already passed tick zero. As in the held-crew
    // restart control, exercise ordinary startup, with no new commands.
    y._s = restart_on_time(&y.w, tick);
    y._s.line("listening ", 120);
    // The restarted world runs on from here (#8268): until it is stopped again, read only what stays true once it is.
    let start = Instant::now();
    while !phase(&y.w, stock, "souls:raised") {
        assert!(start.elapsed() < Duration::from_secs(60));
        std::thread::sleep(Duration::from_millis(100));
    }
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    // It found the frame where it was laid: the first move its log gives the frame is into its crew's hands.
    let moved = logged(&y.w)[stopped..]
        .iter()
        .find_map(|part| {
            copy.apply(part).unwrap();
            let now = place_in(copy.tree(), y.w.ground, stock);
            (now != at).then_some(now)
        })
        .expect("the frame is taken up");
    let t = copy.tree();
    let crew = t.node(t.handle(moved.0.unwrap()).unwrap()).unwrap();
    assert!(crew.kind().as_str().starts_with("mars:carry_activity@"));
    assert_eq!(where_is(&y.w, stock).0, Some(site));
    let job = (parent, site, stock, y.slots["upright_a"]);
    check(&y, job, &[(0, 1), (1, 1)], &joints, 0, 0);
}

/// #8268: world `w`, stopped on the test clock at `tick`, served again on the machine's clock as a prompt restart
/// finds it: the clock reads the end of that tick, so the world catches up only its own start-up. The test clock's
/// world time is real time from the epoch; on the machine's clock as it is, the world would find itself decades
/// behind and run its ticks back to back, which a world's off-clock work (a part's maps) does not keep up with
/// (#8305). A debug build's world reads the step (`WORLDD_TEST_CLOCK_STEP`).
fn restart_on_time(w: &Seeded, tick: i64) -> Served {
    let step = w.dir.with_file_name("clock-step");
    let real = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let real = i64::try_from(real.as_micros()).unwrap();
    std::fs::write(&step, ((tick + 1) * TICK_US - real).to_string()).unwrap();
    let env = [("WORLDD_TEST_CLOCK_STEP", step.to_str().unwrap())];
    serve_env(w, &w.dir.with_file_name("r"), None, &env)
}

pub(super) fn reason(w: &Seeded, name: &str) -> Option<(Id, String)> {
    logged(w).iter().flat_map(|p| &p.effects).find_map(|e| {
        let v = e.events.iter().flatten().find(|v| {
            v.name.as_str() == "souls:member-waiting"
                && v.fields[&2] == Value::Bytes(name.as_bytes().to_vec())
        })?;
        assert_eq!(
            (e.envelope.actor, e.envelope.cause),
            (Actor::World, Cause::World)
        );
        let Value::Bytes(bytes) = &v.fields[&3] else {
            panic!()
        };
        Some((
            replica::effects::read_id(&v.fields[&1]).unwrap(),
            String::from_utf8(bytes.clone()).unwrap(),
        ))
    })
}

#[test]
fn signed_foot_outside_the_native_raise_waits_before_walking() {
    let (mut y, site, stock, _) =
        prepared("ms-foot", "upright_a", -3200, -1508, 2, Some(-300), false);
    let parent = join(&mut y, site, &[0, 1], 2);
    let why = || reason(&y.w, "raise.not-at-slot");
    until(&y.w, || why().is_some());
    assert_eq!(why().unwrap().0, parent);
    assert!(phase(&y.w, stock, "souls:lift"));
    assert!(!phase(&y.w, stock, "souls:set-down"));
}

#[test]
fn a_seated_beam_blocks_the_rear_sheet_worker() {
    let (mut y, site, stock, _) = prepare_in(
        "ms-held",
        "s2",
        (1500, 607),
        4,
        None,
        false,
        Layout::TwoPosts,
    );
    closing::frames(&y, site, 2);
    let parent = join(&mut y, site, &[0, 1, 2, 3], 4);
    let w = &y.w;
    let blocked = || reason(w, "souls:crew-held-up");
    until(w, || blocked().is_some());
    let (child, detail) = blocked().unwrap();
    let beam = in_slot(served_copy(w).0.tree(), site, y.slots["beam_low_r"]).unwrap();
    let ms = [0, 1].map(|i| body_of(w, y.hands[i].soul));
    for id in [ms[1], beam] {
        assert!(detail.contains(&replica::world_model::show(id)), "{detail}");
    }
    let feet = ms.map(|id| body_at(w, id));
    pass(w, Duration::from_secs(1));
    assert_eq!(feet, ms.map(|id| body_at(w, id)));
    assert_eq!(where_is(w, stock).0, Some(child));
    assert!(!phase(w, stock, "souls:fit"));
    y.leave(1, parent);
    assert_eq!(tree_members(&y.w, parent), Some(3));
    let t = served_copy(&y.w).0;
    assert_eq!(in_slot(t.tree(), site, y.slots["s2"]), None);
}

#[test]
fn private_stock_is_not_assigned() {
    let (mut y, site, stock, _) = prepared("ms-private", "upright_a", -3200, -1508, 2, None, true);
    let parent = join(&mut y, site, &[0, 1], 2);
    until(&y.w, || reason(&y.w, "object.private").is_some());
    let why = reason(&y.w, "object.private");
    assert_eq!(why, Some((parent, String::new())));
    assert_eq!(where_is(&y.w, stock).0, Some(y.w.ground));
    assert!(!phase(&y.w, stock, "souls:lift"));
}

mod closing {
    use super::super::super::member_unloaded::step_points;
    use super::*;

    pub(super) fn frames(y: &Yard, site: Id, rows: usize) {
        let (copy, _) = served_copy(&y.w);
        let tree = copy.tree();
        for slot in ["upright_a", "upright_b"] {
            let id = in_slot(tree, site, y.slots[slot]).unwrap();
            let frame = tree.node(tree.handle(id).unwrap()).unwrap();
            let Value::Array(solids) = &frame.fields()[&sim::ground::scene::F_SOLIDS] else {
                panic!()
            };
            assert_eq!(solids.len(), rows);
            if rows == 3 {
                assert_eq!(
                    solids[2],
                    Value::Array([0, 0, 534, 19, 0, 0, 3658].map(Value::Uint).to_vec())
                );
            }
        }
    }

    #[test]
    fn the_web_closes_the_original_sheet_pickup_before_lift() {
        let (mut y, site, stock, _) = prepared("ms-closed", "s2", 1500, 607, 4, None, false);
        frames(&y, site, 3);
        let parent = join(&mut y, site, &[0, 1, 2, 3], 4);
        let w = &y.w;
        let loose = where_is(w, stock);
        let refused = || reason(w, "member.place-unreachable");
        until(w, || refused().is_some() || phase(w, stock, "souls:lift"));
        assert_eq!(refused().unwrap().0, parent);
        let rear = body_of(w, y.hands[1].soul);
        assert!(step_points(w, rear).contains(&v3((y.x + 236) * 1000, 0, (y.z + 607) * 1000)));
        pass(w, Duration::from_secs(1));
        assert_eq!(where_is(w, stock), loose);
        assert!(!phase(w, stock, "souls:lift"));
        assert!(!phase(w, stock, "souls:fit"));
        assert!(reason(w, "souls:crew-held-up").is_none());
        assert_eq!(in_slot(served_copy(w).0.tree(), site, y.slots["s2"]), None);
    }

    #[test]
    fn a_reachable_rear_worker_holds_at_the_next_low_beam() {
        // Stock east of the second bay. Both pickup points are outside,
        // with the rear worker 379 mm clear of its right low beam.
        let (mut y, site, stock, _) = prepare_in(
            "ms-neighbour",
            "s2",
            (7240, 607),
            4,
            None,
            false,
            Layout::Neighbour,
        );
        let next = y.nodes["next"];
        frames(&y, site, 3);
        frames(&y, next, 3);
        let parent = join(&mut y, site, &[0, 1, 2, 3], 4);
        let w = &y.w;
        let refused = || reason(w, "souls:crew-held-up");
        until(w, || refused().is_some() || phase(w, stock, "souls:fit"));
        let (child, detail) = refused().unwrap();
        let beam = in_slot(served_copy(w).0.tree(), next, y.slots["beam_low_r"]).unwrap();
        let workers = [0, 1].map(|i| body_of(w, y.hands[i].soul));
        let said = format!(
            "{} would walk into {}, seated in {}",
            replica::world_model::show(workers[1]),
            replica::world_model::show(beam),
            replica::world_model::show(next)
        );
        assert!(detail.starts_with(&said), "{detail}");
        assert!(phase(w, stock, "souls:lifted"));
        assert!(reason(w, "member.place-unreachable").is_none());
        let held = || {
            let (copy, _) = served_copy(w);
            let hands = worldd::engine::holds_on(copy.tree(), child).unwrap();
            assert_eq!(hands.load, stock);
            assert_eq!(hands.phase, grips::CARRY);
            assert_eq!(hands.holds.len(), 2);
            assert!(workers.iter().all(|id| hands.of(*id).is_some()));
        };
        held();
        let feet = workers.map(|id| body_at(w, id));
        assert_eq!(where_is(w, stock).0, Some(child));
        let start = logged_all(w).len();
        pass(w, Duration::from_secs(1));
        for part in &logged_all(w)[start..] {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if let Some(i) = workers.iter().position(|id| *id == body) {
                        assert_eq!(pose.position, feet[i]);
                    }
                }
            }
        }
        assert_eq!(workers.map(|id| body_at(w, id)), feet);
        held();
        assert_eq!(where_is(w, stock).0, Some(child));
        assert!(!phase(w, stock, "souls:fit"));
        y.leave(1, parent);
        assert_eq!(tree_members(&y.w, parent), Some(3));
        grips_said(&y.w, child, |phase, _| phase == grips::RELEASED);
        let (copy, _) = served_copy(&y.w);
        let tree = copy.tree();
        for id in [parent, child] {
            if let Some(node) = tree.handle(id).and_then(|h| tree.node(h)) {
                let activity = Node::from_fields(node.fields()).unwrap();
                assert!(activity.members.iter().all(|m| m.body != workers[1]));
            }
        }
        let (on, slot, at) = where_is(&y.w, stock);
        assert_eq!((on, slot, at.y), (Some(y.w.ground), None, 0));
        assert_eq!(
            in_slot(served_copy(&y.w).0.tree(), site, y.slots["s2"]),
            None
        );
        assert!(!phase(&y.w, stock, "souls:fit"));
    }
}

/// #8305: a yard whose crew of two has laid a frame at its foot, stopped there on the test clock and served again on
/// the machine's clock, stepped so that the world is `behind` behind it (the test clock's world time is real time from
/// the epoch, rate one: the machine's clock is set to the last tick's end plus `behind`), with an edit checker that
/// takes `delay_ms` for a seating's maps (`WORLDD_TEST_SEAT_DELAY_MS`). The yard, its site and the frame, how many
/// parts the log held at the stop, and the tick it stopped at.
fn laid_then_restarted(tag: &str, behind: Duration, delay_ms: &str) -> (Yard, Id, Id, usize, i64) {
    let (mut y, site, stock, _) = prepared(tag, "upright_a", -3_200, -1_508, 2, None, false);
    join(&mut y, site, &[0, 1], 2);
    until(&y.w, || {
        phase(&y.w, stock, "souls:set-down") && where_is(&y.w, stock).0 == Some(y.w.ground)
    });
    assert!(!phase(&y.w, stock, "souls:raise"));
    let from = logged(&y.w).len();
    let tick = world_tick(&y.w);
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    let step = y.w.dir.with_file_name("clock-step");
    let real = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let wanted = (tick + 1) * TICK_US + i64::try_from(behind.as_micros()).unwrap();
    std::fs::write(
        &step,
        (wanted - i64::try_from(real.as_micros()).unwrap()).to_string(),
    )
    .unwrap();
    let again = y.w.dir.with_file_name("r");
    let env = [
        ("WORLDD_TEST_CLOCK_STEP", step.to_str().unwrap()),
        ("WORLDD_TEST_SEAT_DELAY_MS", delay_ms),
    ];
    y._s = serve_env(&y.w, &again, None, &env);
    y._s.line("listening ", 120);
    (y, site, stock, from, tick)
}

/// What the world said of `stock`'s track in the log's parts from `from` on (`souls:carry-track`), each word with the
/// tick of its part.
fn track_words(w: &Seeded, from: usize, stock: Id) -> Vec<(String, u64)> {
    logged(w)[from..]
        .iter()
        .flat_map(|p| {
            let tick = match p.rest.get(&answers::TICK) {
                Some(Value::Uint(n)) => *n,
                _ => 0,
            };
            p.effects
                .iter()
                .flat_map(|e| e.events.iter().flatten())
                .filter(|v| {
                    v.name.as_str() == "souls:carry-track" && v.fields[&2] == stock.to_value()
                })
                .map(move |v| match &v.fields[&3] {
                    Value::Text(t) => (t.as_str().to_owned(), tick),
                    _ => panic!(),
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// The recorder's `Late` inputs in the world's log after tick `after`: each tick that counted a wait or an act's open
/// time from past its own start, and the world time it counted from.
fn late_after(w: &Seeded, after: i64) -> Vec<(u64, u64)> {
    let records = sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records;
    sim::recorder::inputs(&records)
        .unwrap()
        .into_iter()
        .filter(|(tick, _)| *tick > after as u64)
        .flat_map(|(tick, inputs)| {
            inputs.into_iter().filter_map(move |i| match i {
                sim::recorder::Input::Late { due } => Some((tick, due)),
                _ => None,
            })
        })
        .collect()
}

/// The world's stall gauge (`stalled` in its `health.json`): how long it is stalled now, ms, and how many stalls ended.
fn stalls(w: &Seeded) -> (i128, i128) {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let h = std::fs::read_to_string(w.dir.join("health.json"))
            .ok()
            .and_then(|t| json::parse(&t).ok());
        if let Some(s) = h.as_ref().and_then(|h| h.get("stalled"))
            && let (Some(json::Value::Int(now)), Some(json::Value::Int(ended))) =
                (s.get("now_ms"), s.get("ended"))
        {
            return (*now, *ended);
        }
        assert!(Instant::now() < end, "health.json's stalled");
        std::thread::sleep(Duration::from_millis(200));
    }
}

/// #8305: a world restarted behind its clock runs every owed tick back to back until it has caught up. A frame laid
/// at its foot just before the stop is raised once by the same crew after the restart, and is never turned back and
/// raised again while the world catches up, with an edit checker that takes 1 s for a seating's maps, as a busy one
/// may: a wait counted in ticks from each tick's own past start is over long before. The wait is counted from where
/// the clock had got to, which the recorder is told (`Late`), so a replay counts from there too. The stall gauge
/// stays at none through the slow checker.
fn raised_once_while_catching_up(tag: &str, behind: Duration) {
    let (mut y, site, stock, from, tick) = laid_then_restarted(tag, behind, "1000");
    let start = Instant::now();
    while !phase(&y.w, stock, "souls:raised") {
        assert!(start.elapsed() < Duration::from_secs(120), "never raised");
        std::thread::sleep(Duration::from_millis(100));
    }
    let stalled = stalls(&y.w);
    for l in y._s.lines.try_iter().filter(|l| l.contains("stall")) {
        println!("D8792 after listening: {l}");
    }
    println!("D8792 stopped at tick {tick}; gauge {stalled:?}");
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    let words: Vec<String> = track_words(&y.w, from, stock)
        .into_iter()
        .map(|w| w.0)
        .collect();
    assert_eq!(words, ["souls:raise", "souls:raised"], "behind {behind:?}");
    assert_eq!(where_is(&y.w, stock).0, Some(site));
    let late = late_after(&y.w, tick);
    println!("#8305 behind {behind:?}: Late inputs {late:?}");
    assert!(
        late.iter().all(|(tick, due)| *due > tick * TICK_US as u64),
        "each counted from past its tick's start"
    );
    assert!(
        !late.is_empty(),
        "a wait begun behind the clock is recorded"
    );
    assert_eq!(stalled, (0, 0), "never stalled");
}

/// #8305: an edit checker that never answers. The world on time gives the stood-up frame's seating up after its wait
/// (200 ticks), as it always did: the frame is laid down again, said once, and it is: it lies on the ground. Nothing
/// waits for the checker: another Soul's waves are answered all the while, and the world never stalls. With no
/// checker nothing is taken up again, so nothing more is said of the frame.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the clock step and the seat delay are a debug build's only"
)]
fn a_raise_whose_checker_never_answers_is_laid_down_once_and_the_world_goes_on() {
    let (mut y, _, stock, from, _) = laid_then_restarted("ms-dead", Duration::ZERO, "3600000");
    // The Soul that proposed the build is no member of its crew.
    let mut other = Hand::new(&y.w.dir.with_file_name("r"), &y.w, y.hands[2].soul);
    other.sequence = y.hands[2].sequence;
    other.clock = None;
    let body = body_of(&y.w, other.soul);
    let start = Instant::now();
    let mut waves = 0;
    let mut lowered = None;
    // Until the frame lies again, and 15 s more: a second wait's length and half again.
    while lowered.is_none_or(|at: Instant| at.elapsed() < Duration::from_secs(15)) {
        assert!(start.elapsed() < Duration::from_secs(180), "never lowered");
        let got = other.act("eden:wave", body, BTreeMap::new());
        assert_eq!(got.kind, 1, "a wave beside a dead checker: {got:?}");
        waves += 1;
        if lowered.is_none() && phase(&y.w, stock, "souls:lowered") {
            lowered = Some(Instant::now());
        }
        std::thread::sleep(Duration::from_millis(200));
    }
    let stalled = stalls(&y.w);
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    let words = track_words(&y.w, from, stock);
    println!("#8305 dead checker: {words:?}; {waves} waves answered; stalled {stalled:?}");
    let said: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
    assert_eq!(said, ["souls:raise", "souls:lower", "souls:lowered"]);
    assert!(
        words[1].1 - words[0].1 > 200,
        "laid down again after the raise and its seating's wait"
    );
    let at = where_is(&y.w, stock);
    assert_eq!(
        (at.0, at.1),
        (Some(y.w.ground), None),
        "it lies on the ground"
    );
    assert!(waves >= 3, "{waves} waves");
    assert_eq!(stalled, (0, 0), "never stalled");
}

/// #8305: an edit checker slower than the wait (15 s for a seating's maps). The seating that comes back after its
/// raise was turned back is never written: the lowering the world said goes on and ends, the frame lying on the
/// ground, and no raise is said ended between.
#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the clock step and the seat delay are a debug build's only"
)]
fn a_seating_back_after_its_raise_was_turned_back_is_not_written() {
    let (mut y, _, stock, from, _) = laid_then_restarted("ms-late-seat", Duration::ZERO, "15000");
    let start = Instant::now();
    while !phase(&y.w, stock, "souls:lowered") {
        assert!(start.elapsed() < Duration::from_secs(180), "never lowered");
        std::thread::sleep(Duration::from_millis(100));
    }
    y._s.child.kill().unwrap();
    y._s.child.wait().unwrap();
    let words = track_words(&y.w, from, stock);
    println!("#8305 a checker slower than the wait: {words:?}");
    let said: Vec<&str> = words.iter().map(|w| w.0.as_str()).collect();
    assert_eq!(
        said[..3],
        ["souls:raise", "souls:lower", "souls:lowered"],
        "{said:?}"
    );
}

#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the clock step and the seat delay are a debug build's only"
)]
fn a_frame_raised_while_the_world_catches_up_30_s_is_raised_once() {
    raised_once_while_catching_up("ms-catch30", Duration::from_secs(30));
}

#[test]
#[cfg_attr(
    not(debug_assertions),
    ignore = "the clock step and the seat delay are a debug build's only"
)]
fn a_frame_raised_while_the_world_catches_up_10_min_is_raised_once() {
    raised_once_while_catching_up("ms-catch600", Duration::from_secs(600));
}
