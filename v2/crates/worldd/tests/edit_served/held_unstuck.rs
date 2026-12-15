//! A body holding a part is never stepped aside (#7756, rack cut 2f; #5635, #6940), through real served commands.
//! Each seated frame keeps one sole holder while other Souls walk past it; its contacts, membership and the load's
//! pose are read from the world's own log and tree, before and after. Taken from `agent/5733-v1-integration`'s
//! `held_unstuck.rs`, on the take-down's bay ([`super::teardown::Bay`]).
use super::teardown::Bay;
use super::*;

#[derive(Clone, Debug)]
struct Holding {
    member: Id,
    grips: Value,
    load_pose: (Option<Id>, Option<u64>, replica::tree::Place),
    load_world: (Vec3, replica::pose::Quat),
    feet: Vec3,
    hands: [Vec3; 2],
}

fn holding(
    tree: &replica::tree::Tree,
    ground: Id,
    activity: Id,
    load: Id,
    body: Id,
    rows: &BTreeMap<Id, replica::pose::Pose>,
) -> Holding {
    use sim::activity::carry::grips;
    let a = tree.node(tree.handle(activity).unwrap()).unwrap();
    assert_eq!(a.parent(), Some(load), "the crew holds this seated part");
    assert_eq!(
        a.fields().get(&replica::activity::F_STATE),
        Some(&Value::Uint(2)),
        "started"
    );
    let members: Vec<_> = tree
        .links_at(activity)
        .iter()
        .filter(|e| tree.ty(e).as_str() == replica::activity::MEMBER)
        .map(|e| (e.link, e.other))
        .collect();
    assert_eq!(
        members.len(),
        1,
        "one actual membership, not a fixture role"
    );
    assert_eq!(members[0].1, body);
    let raw = a
        .fields()
        .get(&grips::F_GRIPS)
        .expect("stored contacts")
        .clone();
    let h = grips::Holds::read(&raw).expect("canonical contacts");
    assert_eq!(h.phase, grips::HELD);
    assert_eq!(h.load, load);
    assert_eq!(h.holds.len(), 1);
    assert_eq!(h.holds[0].body, body);
    let gh = tree.handle(ground).unwrap();
    let lh = tree.handle(load).unwrap();
    let load_world = sim::ground::scene::xform_to(tree, lh, gh).unwrap();
    let pose = rows.get(&body).expect("an actual native body row");
    let frame =
        sim::ground::scene::xform_to(tree, tree.handle(pose.frame.node).unwrap(), gh).unwrap();
    let feet = frame
        .pos
        .plus(frame.rot.rotate(pose.position).unwrap())
        .unwrap();
    let hands = h.holds[0].hands.map(|p| {
        load_world
            .pos
            .plus(load_world.rot.rotate(p).unwrap())
            .unwrap()
    });
    Holding {
        member: members[0].0,
        grips: raw,
        load_pose: {
            let n = tree.node(lh).unwrap();
            (n.parent(), n.slot(), n.place().expect("seated load pose"))
        },
        load_world: (load_world.pos, load_world.rot),
        feet,
        hands,
    }
}

fn reach_um(h: &Holding) -> i64 {
    h.hands
        .iter()
        .map(|p| {
            let dx = i128::from(p.x - h.feet.x);
            let dz = i128::from(p.z - h.feet.z);
            i64::try_from((dx * dx + dz * dz).isqrt()).unwrap()
        })
        .max()
        .unwrap()
}

fn body_rows(parts: &[replica::effects::Part]) -> BTreeMap<Id, replica::pose::Pose> {
    let mut rows = BTreeMap::new();
    for p in parts {
        if let Some(Value::Array(rs)) = p.rest.get(&answers::BODIES) {
            for (body, pose, _) in rs.iter().filter_map(worldd::bodies::read_row) {
                rows.insert(body, pose);
            }
        }
    }
    rows
}

fn seated_frames(b: &mut Bay) -> [Id; 2] {
    let mut crews = Vec::new();
    for (k, (dz, holder, slot)) in [(-1_448, 1, "upright_a"), (1_448, 2, "upright_b")]
        .into_iter()
        .enumerate()
    {
        b.walk(
            &[(0, Bay::at(1_060, dz)), (holder, Bay::at(-1_060, dz))],
            "beside a frame's edges",
        );
        let crew = b.crew(0, &[holder]);
        let got = b.act(0, "part:take", crew, b.frames[k]);
        b.ok(got, "frame taken");
        let got = b.put(0, crew, slot, None);
        b.ok(got, slot);
        b.leave(0, crew);
        crews.push(crew);
    }
    crews.try_into().unwrap()
}

#[test]
fn native_unstuck_keeps_a_seated_frames_sole_holder_in_contact() {
    let mut b = Bay::serve("held-unstuck", 5);
    let crews = seated_frames(&mut b);
    let bodies = [body_of(&b.w, b.w.souls[1]), body_of(&b.w, b.w.souls[2])];
    let (before, _) = served_copy(&b.w);
    let rows = body_rows(&logged(&b.w));
    let mut initial = Vec::new();
    for k in 0..2 {
        let h = holding(
            before.tree(),
            b.w.ground,
            crews[k],
            b.frames[k],
            bodies[k],
            &rows,
        );
        assert!(
            reach_um(&h) <= sim::activity::carry::GRIP_REACH,
            "reachable before third-party walks: {h:?}"
        );
        initial.push(h);
    }
    // Identical first-beam approach to the retained frame-prefix failure. No beam is offered or lifted.
    b.walk(
        &[(0, Bay::at(-1_072, -1_547)), (3, Bay::at(-1_072, 1_547))],
        "other Souls approach the beam",
    );
    b._s.child.kill().unwrap();
    b._s.child.wait().unwrap();
    let (final_copy, _) = served_copy(&b.w);
    let parts = logged(&b.w);
    let mut copy = replica::apply::Replica::start(final_copy.header().stored()).unwrap();
    let mut rows = BTreeMap::new();
    let mut pending = Vec::new();
    let mut completed = Vec::new();
    for p in &parts {
        for e in &p.effects {
            for ev in e
                .events
                .iter()
                .flatten()
                .filter(|e| e.name.as_str() == "souls:step-aside")
            {
                let body = replica::effects::read_id(ev.fields.get(&3).unwrap()).unwrap();
                let Some(k) = bodies.iter().position(|b| *b == body) else {
                    continue;
                };
                let h = holding(copy.tree(), b.w.ground, crews[k], b.frames[k], body, &rows);
                let target = ev.fields.get(&5).unwrap().clone();
                pending.push((k, e.envelope.at, target, h));
            }
        }
        if !p.effects.is_empty() {
            copy.apply(p).unwrap();
        }
        rows.extend(body_rows(std::slice::from_ref(p)));
        pending.retain(|(k, at, target, before)| {
            let Some(pose) = rows.get(&bodies[*k]) else { return true };
            let Value::Array(v) = target else { panic!("step-aside target") };
            let int = |v: &Value| match v { Value::Uint(n) => *n as i64, Value::Nint(n) => -1 - *n as i64, _ => panic!("coordinate") };
            if pose.position != Vec3::new(int(&v[0]), int(&v[1]), int(&v[2])) { return true; }
            let after = holding(copy.tree(), b.w.ground, crews[*k], b.frames[*k], bodies[*k], &rows);
            assert_eq!(after.member, before.member);
            assert_eq!(after.grips, before.grips, "no release or reassigned contact");
            assert_eq!(after.load_pose, before.load_pose);
            assert_eq!(after.load_world, before.load_world);
            println!("HELD_UNSTUCK at={at} before={before:?} after={after:?} reach_before_um={} reach_after_um={}", reach_um(before), reach_um(&after));
            completed.push(after);
            false
        });
    }
    println!("HELD_UNSTUCK completed_holder_steps={}", completed.len());
    // #7756: not one `souls:step-aside` names a holder, done or under way (staying in reach is not enough).
    assert!(
        completed.is_empty() && pending.is_empty(),
        "a holder was stepped aside: {} done, {} under way",
        completed.len(),
        pending.len()
    );
    for (k, before) in initial.iter().enumerate() {
        let after = holding(
            final_copy.tree(),
            b.w.ground,
            crews[k],
            b.frames[k],
            bodies[k],
            &rows,
        );
        assert_eq!(after.member, before.member);
        assert_eq!(after.grips, before.grips);
        assert_eq!(after.load_pose, before.load_pose);
        assert_eq!(after.load_world, before.load_world);
        assert!(
            reach_um(&after) <= sim::activity::carry::GRIP_REACH,
            "final actual contacts: {after:?}"
        );
        println!(
            "HELD_UNSTUCK final_holder={k} reach_um={}",
            reach_um(&after)
        );
    }
}
/// The guard's named pause is separate from the unchanged arrival regression above. Recovery uses ordinary
/// clear walks, an actual unseat with a helper, and set-down; the test edits no physical facts.
#[test]
fn refused_approach_preserves_contacts_clear_walk_and_actual_release() {
    use sim::activity::carry::grips::{self, Holds};
    let mut b = Bay::serve("held-release-retry", 5);
    let crews = seated_frames(&mut b);
    let bodies = [body_of(&b.w, b.w.souls[1]), body_of(&b.w, b.w.souls[2])];
    let (before, _) = served_copy(&b.w);
    let before_walks = logged_all(&b.w);
    let rows = body_rows(&before_walks);
    let initial: Vec<_> = (0..2)
        .map(|k| {
            holding(
                before.tree(),
                b.w.ground,
                crews[k],
                b.frames[k],
                bodies[k],
                &rows,
            )
        })
        .collect();
    let approaches = [(0, Bay::at(-1_072, -1_547)), (3, Bay::at(-1_072, 1_547))];
    for (k, at) in approaches {
        b.hands[k].walk_to(b.w.ground, at);
    }
    let answers: Vec<_> = approaches
        .into_iter()
        .map(|(k, _)| socket_end(&mut b.hands[k].s))
        .collect();
    println!("HELD_RECOVERY approach_answers={answers:?}");
    // The source branch also required one answer to end `goal-unreachable`. Here #6940's spot tables give a walk sent
    // beside a holder another place, so both may arrive; what binds is below: neither holder moves off its contacts.
    for got in &answers {
        assert!(
            got.kind == 1 || (got.kind == 2 && got.reason.starts_with("goal-unreachable")),
            "{got:?}"
        );
    }
    let (paused, _) = served_copy(&b.w);
    let approach_log = logged_all(&b.w);
    let rows = body_rows(&approach_log);
    for (k, before) in initial.iter().enumerate() {
        let now = holding(
            paused.tree(),
            b.w.ground,
            crews[k],
            b.frames[k],
            bodies[k],
            &rows,
        );
        assert_eq!(now.member, before.member);
        assert_eq!(now.grips, before.grips);
        assert_eq!(now.load_pose, before.load_pose);
        assert_eq!(now.load_world, before.load_world);
        assert!(
            reach_um(&now) <= sim::activity::carry::GRIP_REACH,
            "paused contacts: {now:?}"
        );
        assert_eq!(
            rows[&bodies[k]].support,
            replica::pose::Support::Surface {
                surface: b.w.ground,
                height: 0
            }
        );
        println!(
            "HELD_RECOVERY paused_holder={k} reach_um={}",
            reach_um(&now)
        );
    }
    // #7756: the contact-preserving stance can move a holder while the walks run.
    // Each journal part publishes changed body rows for the tick of its effects.
    let mut receipts = BTreeMap::new();
    for ((k, _), got) in approaches.into_iter().zip(&answers) {
        if got.kind == 1 {
            let end = *got
                .entries
                .last()
                .expect("an arrival has a terminal effect");
            assert!(receipts.insert(end, k).is_none());
        }
    }
    let mut poses = body_rows(&before_walks);
    for part in &approach_log[before_walks.len()..] {
        poses.extend(body_rows(std::slice::from_ref(part)));
        for effect in &part.effects {
            for event in effect.events.iter().flatten() {
                if event.name.as_str() == "souls:step-aside" {
                    let body = replica::effects::read_id(&event.fields[&3]).unwrap();
                    assert!(!bodies.contains(&body), "a holder was stepped aside");
                }
            }
            let Some(k) = receipts.remove(&effect.envelope.sequence) else {
                continue;
            };
            let feet = |body| {
                let pose = poses.get(&body).expect("body pose at the arrival tick");
                assert_eq!(
                    pose.support,
                    replica::pose::Support::Surface {
                        surface: b.w.ground,
                        height: 0,
                    }
                );
                on_ground(paused.tree(), b.w.ground, pose)
            };
            let at = feet(body_of(&b.w, b.w.souls[k]));
            for body in bodies {
                let gap = plan(at, feet(body));
                assert!(
                    gap >= sim::spots::HOLDER_ROOM,
                    "Soul {k} arrived {gap} um from a holder"
                );
            }
        }
    }
    assert!(receipts.is_empty(), "missing arrival effects: {receipts:?}");
    let clear = Bay::at(-3_000, 4_000); // Existing teardown::clear destination for Soul 0.
    b.walk(
        &[(0, clear)],
        "refused walker remains free while both loads stay held",
    );
    let (still_held, _) = served_copy(&b.w);
    let rows = body_rows(&logged(&b.w));
    for (k, before) in initial.iter().enumerate() {
        let now = holding(
            still_held.tree(),
            b.w.ground,
            crews[k],
            b.frames[k],
            bodies[k],
            &rows,
        );
        assert_eq!(now.grips, before.grips);
        assert_eq!(now.member, before.member);
        assert_eq!(now.load_pose, before.load_pose);
        assert_eq!(now.load_world, before.load_world);
        assert!(reach_um(&now) <= sim::activity::carry::GRIP_REACH);
    }
    b.walk(
        &[(0, Bay::at(1_060, -1_448))],
        "unheld helper reaches the other frame edge",
    );
    let helper = body_of(&b.w, b.w.souls[0]);
    let joined = b.hands[0].act("activity:join", crews[0], BTreeMap::new());
    b.ok(joined, "helper joins; membership alone is not a grip");
    let (joined, _) = served_copy(&b.w);
    let node = joined
        .tree()
        .node(joined.tree().handle(crews[0]).unwrap())
        .unwrap();
    let contacts = Holds::read(&node.fields()[&grips::F_GRIPS]).unwrap();
    assert_eq!(contacts.phase, grips::HELD);
    assert_eq!(
        contacts.holds.iter().map(|h| h.body).collect::<Vec<_>>(),
        vec![bodies[0]]
    );
    let taken = b.act(0, "part:unseat", crews[0], b.frames[0]);
    b.ok(
        taken,
        "ordinary unseat establishes actual helper contacts and support",
    );
    let (carried, _) = served_copy(&b.w);
    let tree = carried.tree();
    let node = tree.node(tree.handle(crews[0]).unwrap()).unwrap();
    let contacts = Holds::read(&node.fields()[&grips::F_GRIPS]).unwrap();
    assert_eq!(contacts.load, b.frames[0], "same load identity");
    assert!(matches!(
        contacts.phase.as_str(),
        grips::LIFT | grips::CARRY
    ));
    assert_eq!(contacts.holds.len(), 2);
    let rows = body_rows(&logged(&b.w));
    let xform = carried_pose(tree, b.frames[0], b.w.ground).unwrap();
    assert_eq!(
        tree.node(tree.handle(b.frames[0]).unwrap())
            .unwrap()
            .parent(),
        Some(crews[0])
    );
    for body in [bodies[0], helper] {
        let contact = contacts
            .of(body)
            .expect("actual physical holder after unseat");
        let pose = rows[&body];
        assert_eq!(pose.frame.node, b.w.ground);
        assert_eq!(
            pose.support,
            replica::pose::Support::Surface {
                surface: b.w.ground,
                height: 0
            }
        );
        assert!(
            tree.links_at(crews[0])
                .iter()
                .any(|e| tree.ty(e).as_str() == replica::activity::MEMBER && e.other == body)
        );
        for hand in contact.hands {
            let at = xform.pos.plus(xform.rot.rotate(hand).unwrap()).unwrap();
            let reach = (i128::from(at.x - pose.position.x).pow(2)
                + i128::from(at.z - pose.position.z).pow(2))
            .isqrt();
            assert!(
                reach <= i128::from(sim::activity::carry::GRIP_REACH),
                "actual holder reach {reach}"
            );
        }
    }
    println!("HELD_RECOVERY actual_unseat_contacts={contacts:?}");
    let down = b.hands[0].act("carry:set-down", crews[0], BTreeMap::new());
    b.ok(down, "ordinary set-down completes physical release");
    let (released, _) = served_copy(&b.w);
    let tree = released.tree();
    let activity = tree.node(tree.handle(crews[0]).unwrap()).unwrap();
    let contacts = Holds::read(&activity.fields()[&grips::F_GRIPS]).unwrap();
    assert_eq!(contacts.phase, grips::RELEASED);
    for body in [bodies[0], helper] {
        assert!(
            tree.links_at(crews[0])
                .iter()
                .any(|e| tree.ty(e).as_str() == replica::activity::MEMBER && e.other == body),
            "release keeps ordinary membership distinct from holding"
        );
    }
    println!("HELD_RECOVERY released_contacts={contacts:?}");
    let load = tree.node(tree.handle(b.frames[0]).unwrap()).unwrap();
    assert_eq!(load.parent(), Some(b.w.ground));
    assert_eq!(load.slot(), None);
    assert_eq!(
        contacts.load, b.frames[0],
        "released contacts retain the same load identity"
    );
    let rest = load.place().expect("authoritative resting pose");
    assert_eq!(
        rest.orientation, xform.rot,
        "ordinary SetDown preserves the held orientation"
    );
    let support = replica::pose::Support::Surface {
        surface: b.w.ground,
        height: 0,
    };
    assert_eq!(rest.support, support, "native load support is the ground");
    let terrain = sim::ground::scene::Terrain::of(tree, b.w.ground).unwrap();
    let posts = sim::ground::scene::solids_under(
        tree,
        tree.handle(b.frames[0]).unwrap(),
        tree.handle(b.w.ground).unwrap(),
    )
    .unwrap();
    assert_eq!(posts.len(), 2, "both real post solids are present");
    for post in &posts {
        assert!(post.y1 > post.y0, "a real vertical post");
        for [x, z] in post.ring {
            assert_eq!(
                post.y0,
                sim::ground::scene::Terrain::ground(terrain.as_ref(), x, z, post.y0),
                "each post's complete lower face meets actual ground"
            );
        }
    }
    println!("HELD_RECOVERY supported_rest={rest:?} actual_posts={posts:?}");
    let rows = body_rows(&logged(&b.w));
    for body in [bodies[0], helper] {
        let pose = rows[&body];
        assert_eq!(pose.frame.node, b.w.ground);
        assert_eq!(
            pose.support, support,
            "both participating bodies keep native ground support"
        );
        assert_eq!(
            pose.position.y,
            sim::ground::scene::Terrain::ground(
                terrain.as_ref(),
                pose.position.x,
                pose.position.z,
                pose.position.y
            )
        );
    }
    b.hands[0].walk_to(b.w.ground, clear);
    let retried = socket_end(&mut b.hands[0].s);
    println!("HELD_RECOVERY clear_walk_after_lawful_release={retried:?}");
    b.ok(
        retried,
        "ordinary freedom after physical release; no forced-step claim",
    );
}

/// The identical seated-load prefix without the third-party approach: no holder is asked to make way.
#[test]
fn seated_sole_holders_keep_contacts_without_new_walkers() {
    let mut b = Bay::serve("held-no-walker", 5);
    let crews = seated_frames(&mut b);
    let bodies = [body_of(&b.w, b.w.souls[1]), body_of(&b.w, b.w.souls[2])];
    let (before, _) = served_copy(&b.w);
    let parts = logged(&b.w);
    let rows = body_rows(&parts);
    let held: Vec<_> = (0..2)
        .map(|k| {
            holding(
                before.tree(),
                b.w.ground,
                crews[k],
                b.frames[k],
                bodies[k],
                &rows,
            )
        })
        .collect();
    for h in &held {
        assert!(reach_um(h) <= sim::activity::carry::GRIP_REACH);
    }
    // Longer than the ordinary five-second make-way delay; do not issue a Stay or replace any hold.
    std::thread::sleep(Duration::from_secs(12));
    assert!(
        b._s.child.try_wait().unwrap().is_none(),
        "native world remains running"
    );
    b._s.child.kill().unwrap();
    b._s.child.wait().unwrap();
    let (after, _) = served_copy(&b.w);
    let later = logged(&b.w);
    let rows = body_rows(&later);
    for (k, before) in held.iter().enumerate() {
        let h = holding(
            after.tree(),
            b.w.ground,
            crews[k],
            b.frames[k],
            bodies[k],
            &rows,
        );
        assert_eq!(h.member, before.member);
        assert_eq!(h.grips, before.grips);
        assert_eq!(h.load_pose, before.load_pose);
        assert_eq!(h.load_world, before.load_world);
        assert!(reach_um(&h) <= sim::activity::carry::GRIP_REACH);
    }
    // A final body sample from the preceding Put can arrive after its receipt. Check its contacts too,
    // rather than assuming that the first available row is already the final feet position.
    let mut replay = replica::apply::Replica::start(after.header().stored()).unwrap();
    let mut sampled = BTreeMap::new();
    for (i, p) in later.iter().enumerate() {
        if !p.effects.is_empty() {
            replay.apply(p).unwrap();
        }
        sampled.extend(body_rows(std::slice::from_ref(p)));
        if i < parts.len() {
            continue;
        }
        for (k, before) in held.iter().enumerate() {
            let h = holding(
                replay.tree(),
                b.w.ground,
                crews[k],
                b.frames[k],
                bodies[k],
                &sampled,
            );
            assert_eq!(h.member, before.member);
            assert_eq!(h.grips, before.grips);
            assert_eq!(h.load_pose, before.load_pose);
            assert_eq!(h.load_world, before.load_world);
            assert!(
                reach_um(&h) <= sim::activity::carry::GRIP_REACH,
                "recorded contact: {h:?}"
            );
        }
    }
    assert!(
        !later[parts.len()..]
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .any(|e| {
                e.name.as_str() == "souls:step-aside"
                    && e.fields
                        .get(&3)
                        .and_then(|v| replica::effects::read_id(v).ok())
                        .is_some_and(|body| bodies.contains(&body))
            }),
        "no sole holder was stepped aside without a new walker"
    );
}

/// A3 (#7756), not a rack: an ordinary two-Soul carry of a timber rail taken off the open ground, held by its crew,
/// and a stranger sent to the very point its front stands on. Neither holder is stepped aside or moves, the crew's
/// contacts are unchanged, and the stranger's walk arrives at another place or ends by name.
#[test]
fn a_two_soul_carrys_holders_are_never_stepped_aside_for_a_stranger() {
    use sim::activity::carry::grips;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    // The shade's kinds: its site names the rail as a part.
    let entries = |d: &Path| {
        for f in ["shade_site", "shade_cloth", "timber_bent", "timber_rail"] {
            std::fs::copy(root.join(format!("{f}.json")), d.join(format!("{f}.json"))).unwrap();
        }
    };
    // Where its crew stands to take it: its entry's own end places along it (z), 0.4 m to the west.
    let entry =
        json::parse(&std::fs::read_to_string(root.join("timber_rail.json")).unwrap()).unwrap();
    let [back, front] = sim::activity::carry::Load::of(&entry).unwrap().places();
    let mut c = stand_crew_by("held-rail", 3, None, &entries, &mut |edit, y| {
        let at = Err((54 * M, -25 * M));
        let rail = edit(vec![super::carry_round::place(
            1,
            y.w,
            y.rules,
            "mars:timber_rail",
            at,
        )])[&1];
        Some((
            rail,
            v3(53_600_000, 0, -25 * M + front),
            v3(53_600_000, 0, -25 * M + back),
        ))
    });
    let crew = c.crew;
    let contacts = |w: &Seeded| {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let raw = t.node(t.handle(crew).unwrap()).unwrap().fields()[&grips::F_GRIPS].clone();
        // The load and each hold: its phase moves on from lift to carry meanwhile.
        let h = grips::Holds::read(&raw).expect("canonical contacts");
        (h.load, h.holds)
    };
    let held = contacts(&c.w);
    let rows = body_rows(&logged(&c.w));
    let (front, back) = (rows[&c.fb].position, rows[&c.bb].position);
    let from = logged(&c.w).len();
    c.hands[2].walk_to(c.g, front);
    let got = socket_end(&mut c.hands[2].s);
    println!("HELD_RAIL stranger to the front's point: {got:?}");
    assert!(
        got.kind == 1 || got.reason.starts_with("goal-unreachable"),
        "the stranger arrives elsewhere or ends by name: {got:?}"
    );
    let parts = logged(&c.w);
    let stepped: Vec<Id> = parts[from..]
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|e| e.name.as_str() == "souls:step-aside")
        .filter_map(|e| replica::effects::read_id(e.fields.get(&3)?).ok())
        .collect();
    assert!(
        !stepped.contains(&c.fb) && !stepped.contains(&c.bb),
        "no holder is stepped aside: {stepped:?}"
    );
    let rows = body_rows(&parts);
    assert_eq!(
        (rows[&c.fb].position, rows[&c.bb].position),
        (front, back),
        "the holders never move"
    );
    assert_eq!(contacts(&c.w), held, "the crew's contacts are unchanged");
    // The stranger arrived at another place, at least a holder's room (`spots::HOLDER_ROOM`) from each holder.
    let stranger = rows[&body_of(&c.w, c.w.souls[2])].position;
    for holder in [front, back] {
        assert!(
            plan(stranger, holder) >= sim::spots::HOLDER_ROOM,
            "the stranger ends {} um from a holder",
            plan(stranger, holder)
        );
    }
}

/// Where `pose` stands, on the ground's frame.
fn on_ground(tree: &replica::tree::Tree, ground: Id, pose: &replica::pose::Pose) -> Vec3 {
    let gh = tree.handle(ground).unwrap();
    let frame =
        sim::ground::scene::xform_to(tree, tree.handle(pose.frame.node).unwrap(), gh).unwrap();
    frame
        .pos
        .plus(frame.rot.rotate(pose.position).unwrap())
        .unwrap()
}

/// How far apart `a` and `b` are on the plan, um.
fn plan(a: Vec3, b: Vec3) -> i64 {
    i64::try_from((i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt()).unwrap()
}

// Ground geometry deliberately reads F_SLOTS only. A carried rider's published frame uses F_RIDES instead.
fn carried_pose(
    tree: &replica::tree::Tree,
    load: Id,
    ground: Id,
) -> Result<sim::ground::scene::Xform, String> {
    let node = tree
        .handle(load)
        .and_then(|h| tree.node(h))
        .ok_or("missing load")?;
    let parent = node
        .parent()
        .and_then(|p| tree.handle(p))
        .ok_or("missing rider parent")?;
    let slot = node.slot().ok_or("missing rider slot")?;
    let local = node.place().ok_or("missing rider pose")?;
    let Value::Array(rows) = tree
        .node(parent)
        .ok_or("missing rider parent")?
        .fields()
        .get(&replica::activity::F_RIDES)
        .ok_or("missing rider points")?
    else {
        return Err("malformed rider points".into());
    };
    let mm = |v: &Value| -> Result<i64, String> {
        let n = match v {
            Value::Uint(n) => i64::try_from(*n).ok(),
            Value::Nint(n) => i64::try_from(*n)
                .ok()
                .and_then(|n| n.checked_neg()?.checked_sub(1)),
            _ => None,
        };
        n.and_then(|n| n.checked_mul(1000))
            .ok_or_else(|| "invalid rider coordinate".into())
    };
    let mut offset = None;
    for row in rows {
        let Value::Array(row) = row else {
            return Err("malformed rider row".into());
        };
        let [Value::Uint(n), x, y, z] = row.as_slice() else {
            return Err("malformed rider row".into());
        };
        let point = Vec3::new(mm(x)?, mm(y)?, mm(z)?);
        if *n == slot && offset.replace(point).is_some() {
            return Err("duplicate rider slot".into());
        }
    }
    let offset = offset.ok_or("missing rider slot point")?;
    let frame =
        sim::ground::scene::xform_to(tree, parent, tree.handle(ground).ok_or("missing ground")?)?;
    let local_pos = offset.plus(local.position).map_err(|e| format!("{e:?}"))?;
    Ok(sim::ground::scene::Xform {
        pos: frame.point(local_pos)?,
        rot: frame
            .rot
            .then(local.orientation)
            .map_err(|e| format!("{e:?}"))?,
    })
}
