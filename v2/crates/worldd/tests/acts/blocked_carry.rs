//! #6300: the real world clock must admit body and held-load movement together.
//! Minimal generic-panel analogue, not an exact replay of the preserved historical beam journal.
use super::*;
use sim::activity::carry::{self, Load, grips};
use std::sync::mpsc::{Receiver, channel};

fn origin() -> Vec3 {
    Vec3::new(-40_000_000, 0, 30_000_000)
}

fn positions() -> [(Id, Vec3); 2] {
    [
        (w1(), Vec3::new(origin().x + 1_050_000, 0, origin().z)),
        (w2(), Vec3::new(origin().x - 1_050_000, 0, origin().z)),
    ]
}

fn panel() -> Json {
    parse(
        r#"{ "format": "souls-entry/1", "kind": "test:plank", "owner": "thing",
      "points": {
        "end_a": { "role": "grip", "at_mm": [-700,300,0],
          "hand_offsets_mm": [[-200,0,400],[200,0,-400]] },
        "end_b": { "role": "grip", "at_mm": [700,300,0],
          "hand_offsets_mm": [[-200,0,400],[200,0,-400]] } },
      "geometry": { "bounds_mm": [1400,600,1000] } }"#,
    )
    .unwrap()
}

fn fixture(blocked: bool) -> Replica {
    built(blocked, true)
}

/// The fixed geometry the load is swept against: the fixture without the load itself.
fn fixed(blocked: bool) -> carry::Fixed {
    carry::Fixed::of(built(blocked, false).tree(), ground()).unwrap()
}

fn built(blocked: bool, load: bool) -> Replica {
    built_with(blocked, load, None)
}
fn built_with(blocked: bool, load: bool, stranger: Option<(Id, Vec3)>) -> Replica {
    let g = ground();
    let (_, mut floor) = create(g, OPEN_GROUND, zone_place(), Vec3::ZERO);
    if let Change::Create { fields, .. } = &mut floor {
        // The reduced world has no imported scene to bound its open ground. Give the actual Town
        // four explicit flat tiles covering both carriers, their full paths and the load sweep.
        fields.insert(sim::ground::scene::F_TILE_SIZE, Value::Uint(10_000));
        let mut tiles = Vec::new();
        for x in [-5_i64, -4] {
            for z in [2_u64, 3] {
                tiles.push(Value::Array(vec![
                    Value::Nint(x.unsigned_abs() - 1),
                    Value::Uint(z),
                    Value::Bytes(vec![0; 16]),
                    Value::Bytes(vec![0]),
                ]));
            }
        }
        fields.insert(sim::ground::scene::F_TILES, Value::Array(tiles));
    }
    let mut changes = vec![(zone_place(), floor)];
    for (body, p) in positions() {
        changes.push(create(body, WALKER, g, p));
    }
    if let Some((body, at)) = stranger {
        changes.push(create(body, WALKER, g, at));
    }
    // A created load carries its canonical resting solids, as a creator's edit records them. Left unrecorded, the
    // world writes them at startup before its first tick, and a lockstep clock waits for that unpublished part.
    if load {
        let (on, mut plank) = create(plank(), PLANK, g, origin());
        if let Change::Create { fields, .. } = &mut plank {
            let solids = sim::ground::scene::solids_for_entry(&panel())
                .unwrap()
                .expect("the panel has resting geometry");
            fields.insert(sim::ground::scene::F_SOLIDS, solids);
        }
        changes.push((on, plank));
    }
    if blocked {
        let (on, mut post) = create(id(91), WALLS, g, origin());
        if let Change::Create { fields, .. } = &mut post {
            // A 50 mm square post, 25 mm beyond the panel's south edge. The carriers pass either side.
            fields.insert(
                sim::ground::scene::F_SOLIDS,
                Value::Array(vec![Value::Array(vec![
                    Value::Uint(0),
                    Value::Nint(549),
                    Value::Uint(25),
                    Value::Uint(25),
                    Value::Uint(0),
                    Value::Uint(0),
                    Value::Uint(2400),
                ])]),
            );
        }
        changes.push((on, post));
    }
    world_of(zone_place(), changes)
}

fn native_bodies(blocked: bool) -> Result<Bodies, replica::effects::Refusal> {
    let r = fixture(blocked);
    let g = ground();
    let town = Town::new(
        r.tree().frozen(),
        g,
        Doors::new(r.header().clone(), tree_rules(), r.tree().to_state().next),
    )
    .unwrap();
    let frame = Frame {
        node: g,
        slot: None,
    };
    let placed: Vec<_> = positions()
        .into_iter()
        .map(|(body, p)| {
            town.surfaces[&g]
                .place(body, frame, p, Quat::IDENTITY)
                .unwrap()
        })
        .collect();
    for body in &placed {
        let to = Vec3::new(body.pose.position.x, 0, body.pose.position.z - 2_000_000);
        assert!(
            town.walks_straight(body, to),
            "the actual carrier controller path is clear"
        );
    }
    let mut b = Bodies::new(town, 50_000)?;
    for body in placed {
        b.add_body(humanoid(), body)?;
    }
    Ok(b)
}

struct Clock {
    run: Run,
    sequences: BTreeMap<Id, u64>,
}

impl Clock {
    fn new(blocked: bool, tick_us: u64) -> Self {
        let store = Mem::default();
        let mut cfg = Config::new(LINEAGE, 1);
        cfg.lockstep = true;
        cfg.measures = false;
        cfg.tick = Duration::from_micros(tick_us);
        cfg.bodies = Some(Box::new(move |_| native_bodies(blocked)));
        cfg.engine = Some((
            tree_rules(),
            vec![activity(CARRY, ["test:front", "test:back"])],
        ));
        let Json::Obj(mut kinds) = entries() else {
            unreachable!()
        };
        kinds.iter_mut().find(|(k, _)| k == PLANK).unwrap().1 = panel();
        let rules = Rules {
            kinds: Json::Obj(kinds).into(),
            moves: Json::Obj(Vec::new()),
        };
        let world = answers::start(fixture(blocked), rules, store.clone(), cfg).unwrap();
        Self {
            run: Run {
                world,
                store,
                path: std::path::PathBuf::new(),
            },
            sequences: BTreeMap::new(),
        }
    }

    fn to(&self, tick: i64) {
        let (done, ran) = channel();
        self.run
            .world
            .events
            .send(answers::Event::RunTo { tick, done })
            .unwrap();
        ran.recv_timeout(Duration::from_secs(20))
            .expect("the native clock finishes");
    }

    fn ask(
        &mut self,
        tick: i64,
        soul: Id,
        verb: &str,
        target: Id,
        parameters: BTreeMap<u64, Value>,
    ) -> Receiver<Vec<u8>> {
        let sequence = self.sequences.entry(soul).or_default();
        *sequence += 1;
        let bytes = intent_bytes(soul, *sequence, verb, Some(target), parameters);
        let (reply, rx) = channel();
        self.run
            .world
            .events
            .send(answers::Event::ArrivalAt { tick, bytes, reply })
            .unwrap();
        rx
    }

    fn act(
        &mut self,
        tick: i64,
        soul: Id,
        verb: &str,
        target: Id,
        parameters: BTreeMap<u64, Value>,
    ) -> Vec<u64> {
        let rx = self.ask(tick, soul, verb, target, parameters);
        self.to(tick + 1);
        terminal(&rx).unwrap_or_else(|why| panic!("{verb}: {why}"))
    }
}

fn terminal(rx: &Receiver<Vec<u8>>) -> Result<Vec<u64>, String> {
    rx.try_iter()
        .find(|f| answers::progress_of(f).is_none())
        .map(|f| answer_in(&f).1)
        .expect("an actual terminal answer")
}

/// The material's actual pose on the ground. Ground geometry reads F_SLOTS only; a carried rider's published frame
/// is its activity's F_RIDES point (observer as in `held_unstuck.rs`, #5635).
fn material_xform(tree: &replica::tree::Tree) -> sim::ground::scene::Xform {
    let gh = tree.handle(ground()).unwrap();
    let node = tree.node(tree.handle(plank()).unwrap()).unwrap();
    let Some(slot) = node.slot() else {
        return sim::ground::scene::xform_to(tree, tree.handle(plank()).unwrap(), gh).unwrap();
    };
    let parent = tree.handle(node.parent().unwrap()).unwrap();
    let local = node.place().unwrap();
    let Some(Value::Array(rows)) = tree
        .node(parent)
        .unwrap()
        .fields()
        .get(&replica::activity::F_RIDES)
    else {
        panic!("a carried rider's published points");
    };
    let mm = |v: &Value| match v {
        Value::Uint(n) => i64::try_from(*n).unwrap() * 1000,
        Value::Nint(n) => -(i64::try_from(*n).unwrap() + 1) * 1000,
        _ => panic!("a rider coordinate"),
    };
    let offsets: Vec<_> = rows
        .iter()
        .filter_map(|row| match row {
            Value::Array(r) if matches!(r.first(), Some(Value::Uint(n)) if *n == slot) => {
                Some(Vec3::new(mm(&r[1]), mm(&r[2]), mm(&r[3])))
            }
            _ => None,
        })
        .collect();
    assert_eq!(offsets.len(), 1, "one published rider point for the slot");
    let frame = sim::ground::scene::xform_to(tree, parent, gh).unwrap();
    sim::ground::scene::Xform {
        pos: frame
            .point(offsets[0].plus(local.position).unwrap())
            .unwrap(),
        rot: frame.rot.then(local.orientation).unwrap(),
    }
}

struct Audit {
    violations: Vec<String>,
    legal_carried: usize,
    released: bool,
    blocked: bool,
    end: BTreeMap<Id, Vec3>,
}

fn audit(clock: &Clock, blocked: bool, activity: Id) -> Audit {
    let mut r = fixture(blocked);
    let mut feet: BTreeMap<Id, Pose> = positions()
        .into_iter()
        .map(|(body, p)| {
            (
                body,
                Pose {
                    frame: Frame {
                        node: ground(),
                        slot: None,
                    },
                    position: p,
                    orientation: Quat::IDENTITY,
                    support: Support::Surface {
                        surface: ground(),
                        height: 0,
                    },
                },
            )
        })
        .collect();
    let mut out = Audit {
        violations: Vec::new(),
        legal_carried: 0,
        released: false,
        blocked: false,
        end: BTreeMap::new(),
    };
    let mut original_holds = None;
    let mut original_members = None;
    let fixed = fixed(blocked);
    let load = Load::of(&panel()).unwrap();
    let mut last_material = None;
    let bytes = clock.run.store.0.lock().unwrap().bytes.clone();
    for (index, record) in recover(&bytes).unwrap().records.into_iter().enumerate() {
        if sim::recorder::is_input(&record) {
            continue;
        }
        let part = Part::read(&record).unwrap();
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (body, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                if feet.contains_key(&body) {
                    feet.insert(body, pose);
                }
            }
        }
        for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            if event.name.as_str() == "souls:carry-set-down" {
                out.blocked |= event
                    .fields
                    .values()
                    .any(|v| matches!(v, Value::Text(t) if t.as_str() == "souls:carry-blocked"));
            }
        }
        r.apply(&part).expect("each native Part replays");
        let tree = r.tree();
        let Some(holds) = worldd::engine::holds_on(tree, activity) else {
            assert!(
                original_holds.is_none() || out.released,
                "contacts cannot disappear before a genuine release"
            );
            continue;
        };
        let material = material_xform(tree);
        let material_pose = (material.pos, material.rot);
        assert_eq!(
            holds.load,
            plank(),
            "the original material remains authoritative"
        );
        assert_eq!(holds.holds.len(), 2, "no invented or dropped holder");
        let identity: Vec<_> = holds
            .holds
            .iter()
            .map(|h| (h.body, h.grip.clone(), h.hands))
            .collect();
        match &original_holds {
            None => original_holds = Some(identity),
            Some(original) => {
                assert_eq!(&identity, original, "original joins keep the same contacts")
            }
        }
        for pose in feet.values() {
            assert_eq!(
                pose.support,
                Support::Surface {
                    surface: ground(),
                    height: 0
                }
            );
        }
        if holds.phase == grips::RELEASED {
            if let Some(previous) = last_material {
                let material_load = load.held_at(Vec3::ZERO, Quat::IDENTITY).unwrap();
                carry::node_way(&fixed, &material_load, 0, previous, material_pose)
                    .expect("actual release transfer preserves the last safe material sweep");
            }
            last_material = Some(material_pose);
            out.released = true;
            assert_eq!(
                parent(&r, plank()),
                (Some(ground()), None),
                "real transfer to the ground"
            );
            assert!(
                matches!(tree.node(tree.handle(plank()).unwrap()).unwrap().place().unwrap().support,
                Support::Surface { surface, .. } if surface == ground())
            );
            continue;
        }
        assert_eq!(
            parent(&r, plank()),
            (Some(activity), Some(carry::SLOT)),
            "only the original carry owns the held material"
        );
        let members = replica::activity::Node::from_fields(
            tree.node(tree.handle(activity).unwrap()).unwrap().fields(),
        )
        .unwrap()
        .members;
        assert_eq!(
            members.iter().map(|m| m.body).collect::<Vec<_>>(),
            vec![w1(), w2()]
        );
        match &original_members {
            None => original_members = Some(members.clone()),
            Some(original) => assert_eq!(
                &members, original,
                "original join intents and links stay authoritative"
            ),
        }
        for member in &members {
            let (ty, ends, owner, _) = tree
                .link(member.link)
                .expect("the actual membership link remains");
            assert_eq!(ty.as_str(), replica::activity::MEMBER);
            assert_eq!(ends, [member.body, activity]);
            assert_eq!(owner, replica::world_model::End::Second);
        }
        // Sweep the actual material poses, including any change of its local slot pose.
        let material_load = load.held_at(Vec3::ZERO, Quat::IDENTITY).unwrap();
        carry::node_way(
            &fixed,
            &material_load,
            0,
            last_material.unwrap_or(material_pose),
            material_pose,
        )
        .expect("the actual load sweep between every held sample clears fixed geometry");
        last_material = Some(material_pose);
        let x = material_xform(tree);
        let mut legal = true;
        for hold in &holds.holds {
            let body = feet.get(&hold.body).expect("a real original carrier");
            for hand in hold.hands {
                let hand = x.pos.plus(x.rot.rotate(hand).unwrap()).unwrap();
                let dx = i128::from(hand.x - body.position.x);
                let dz = i128::from(hand.z - body.position.z);
                let horizontal = (dx * dx + dz * dz).isqrt();
                let above = hand.y - body.position.y;
                if horizontal > i128::from(carry::GRIP_REACH) || above > 2_060_000 {
                    legal = false;
                    out.violations.push(format!(
                        "Part {index}, {:?}: hand {horizontal} um, height {above} um",
                        part.rest.get(&answers::TICK)
                    ));
                }
            }
        }
        if legal && holds.phase == grips::CARRY {
            out.legal_carried += 1;
        }
    }
    out.end = feet.into_iter().map(|(id, p)| (id, p.position)).collect();
    out
}

fn run_case(blocked: bool, tick_us: u64) -> Audit {
    let fixed = fixed(blocked);
    let load = Load::of(&panel()).unwrap();
    assert_eq!(load.places(), [-1_050_000, 1_050_000]);
    let [(front, f), (back, b)] = positions();
    let ends = ([f.x, f.z], [b.x, b.z]);
    carry::way(&fixed, &load, ends, ends, &[]).expect("last safe pose admitted");
    let proposed = ([f.x, f.z - 70_000], [b.x, b.z - 70_000]);
    let checked = carry::way(&fixed, &load, ends, proposed, &[]);
    if blocked {
        assert_eq!(checked.unwrap_err().name, "carry-load-blocked");
    } else {
        checked.expect("same carry step is clear without the post");
    }
    let mut clock = Clock::new(blocked, tick_us);
    let entries = clock.act(
        1,
        front,
        "activity:propose",
        ground(),
        p(&[(1, Value::Text(name(&fullname(CARRY))))]),
    );
    let activity = clock.run.created(&entries, CARRY);
    clock.act(
        3,
        front,
        "activity:join",
        activity,
        p(&[(1, Value::Text(name("test:front")))]),
    );
    clock.act(
        5,
        back,
        "activity:join",
        activity,
        p(&[(1, Value::Text(name("test:back")))]),
    );
    clock.act(7, front, "activity:start", activity, BTreeMap::new());
    clock.act(
        9,
        front,
        "carry:lift",
        activity,
        p(&[(1, plank().to_value())]),
    );
    clock.to(40);
    let ready = audit(&clock, blocked, activity);
    assert!(
        ready.legal_carried > 0 && ready.violations.is_empty(),
        "a genuinely admitted, reachable carried sample precedes movement: {:?}",
        ready.violations
    );
    // Ordinary input drives the leader; native activity-owned follow drives the other carrier.
    let mut destination = point(Vec3::new(f.x, 0, f.z - 2_000_000));
    destination.insert(4, activity.to_value());
    let walked = clock.ask(41, front, "eden:walk", ground(), destination);
    // One RunTo catches up many world ticks; a 100 ms world tick also runs two 50 ms controller sub-ticks.
    // The oracle observes resulting Parts, not each private intermediate controller candidate.
    clock.to(100);
    if blocked {
        assert_eq!(terminal(&walked), Err("souls:carry-blocked".into()));
    } else {
        terminal(&walked).expect("unobstructed crew arrives");
        let down = clock.ask(102, front, "carry:set-down", activity, BTreeMap::new());
        clock.to(140);
        terminal(&down).expect("native lowering completes");
    }
    let out = audit(&clock, blocked, activity);
    clock.run.world.stop();
    assert!(
        out.released,
        "audit continues through native lowering and genuine release"
    );
    out
}

#[test]
fn i6300_blocked_load_holds_real_controllers_until_genuine_release() {
    let out = run_case(true, 50_000);
    assert!(out.blocked, "the existing named blocked-lowering path runs");
    assert!(
        out.violations.is_empty(),
        "active held hands stay within 700000 um in every Part: {:?}",
        out.violations
    );
}

#[test]
fn i6300_catch_up_world_tick_keeps_resulting_parts_reachable() {
    let out = run_case(true, 100_000);
    assert!(out.blocked);
    assert!(
        out.violations.is_empty(),
        "catch-up resulting Parts must keep active hands reachable: {:?}",
        out.violations
    );
}

#[test]
fn i6300_unobstructed_ordinary_leader_and_activity_follower_advance() {
    let out = run_case(false, 50_000);
    assert!(!out.blocked);
    assert!(
        out.violations.is_empty(),
        "unobstructed contacts remain reachable: {:?}",
        out.violations
    );
    for (body, start) in positions() {
        assert!(
            out.end[&body].z < start.z - 1_000_000,
            "both real controllers advance normally"
        );
    }
}

#[path = "crew_tick.rs"]
mod crew_tick;
