//! Held-body Unstuck counterexample (#5734, #5635), through real served commands.
//! Native socket answers exercise the installed map; snapshots are canonical log/tree facts,
//! not a claim to expose the daemon's private Town.
#![allow(dead_code, clippy::disallowed_methods)]
include!("b2_runtime/support.rs");
fn scratch(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("{tag}-{}", std::process::id()));
    std::fs::create_dir(&d).expect("a new isolated scratch folder");
    d
}

#[derive(Clone, Debug)]
struct Holding {
    body: Id,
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
        body,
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
    for h in completed {
        assert!(
            reach_um(&h) <= sim::activity::carry::GRIP_REACH,
            "Unstuck moved a canonical sole holder beyond its unchanged actual contacts: {} um > {} um; {h:?}",
            reach_um(&h),
            sim::activity::carry::GRIP_REACH
        );
    }
    assert!(pending.is_empty(), "every observed step-aside completed");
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
    let rows = body_rows(&logged(&b.w));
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
    assert!(
        answers
            .iter()
            .any(|g| g.kind == 2 && g.why.starts_with("goal-unreachable"))
    );
    for got in &answers {
        assert!(
            got.kind == 1 || (got.kind == 2 && got.why.starts_with("goal-unreachable")),
            "{got:?}"
        );
    }
    let (paused, _) = served_copy(&b.w);
    let rows = body_rows(&logged(&b.w));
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

fn v3(x: i64, y: i64, z: i64) -> Vec3 {
    Vec3::new(x, y, z)
}
struct Deck;
impl Deck {
    fn at(dx: i64, dz: i64) -> Vec3 {
        v3(
            (testworld::SITE_X + dx) * 1000,
            0,
            (testworld::YARD_Z + dz) * 1000,
        )
    }
}
fn fixtures() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../sim/src/structure/fixtures")
}

/// Each Soul named walks to its place, all at once; every walk ends there.
fn walk_all(hands: &mut [Hand], g: Id, to: &[(usize, Vec3)], what: &str) {
    for (k, p) in to {
        hands[*k].walk_to(g, *p);
    }
    for (k, _) in to {
        let got = socket_end(&mut hands[*k].s);
        assert_eq!(got.kind, 1, "{what}: Soul {}: {got:?}", k + 1);
    }
}

/// A carry crew Soul `a` offers on the open ground to `others`, who each accept.
fn crew_of_all(w: &Seeded, hands: &mut [Hand], a: usize, others: &[usize]) -> Id {
    let bodies = others
        .iter()
        .map(|o| body_of(w, w.souls[*o]).to_value())
        .collect();
    let got = hands[a].act(
        "activity:offer",
        w.ground,
        BTreeMap::from([
            (1, pinned_activity(w, "mars:carry_activity")),
            (2, Value::Text(Name::new("mars:front").unwrap())),
            (3, Value::Array(bodies)),
        ]),
    );
    assert_eq!(got.kind, 1, "offered: {got:?}");
    let made = created_by(w, &got.entries, "mars:carry_activity@");
    for o in others {
        let got = hands[*o].act("activity:accept", made, BTreeMap::new());
        assert_eq!(got.kind, 1, "Soul {} accepts: {got:?}", o + 1);
    }
    made
}

/// Where each 2x4 in the bay sits, mm from the bay's middle along z: `j2`, `j3`, `j4`.
const JOISTS_Z: [i64; 3] = [-572, -2, 578];
/// Where each sheet sits, mm from the bay's middle along z: `s1`, `s2`.
const SHEETS_Z: [i64; 2] = [-612, 607];
/// How far west of its slot the flight stands before it is set, mm: clear of the 1.8 m beams lying 1 m outside.
const FLIGHT_OFF: i64 = 800;
/// The stair slot's place in the bay, mm: its top at the sheets' west edge (x = -914), over `s1`, on `j2`'s line.
const STAIR_AT: [i64; 2] = [-2_164, -572];

/// Where the bay's five 2x4 slots are along it, mm from its middle (`j1` to `j5`), and how far east of its middle
/// each 2x4 of [`Bay::serve_fed`]'s world lies, along x, level with its slot.
const FED_Z: [i64; 5] = [-1_172, -572, -2, 578, 1_178];
const FED_PILE: i64 = 4_700;

/// N2's test world with a deck bay's parts at the site, in the test kinds `test_deck_*` (`#5258`'s sizes, with a
/// `stair` slot and a flight that hooks onto a 2x4): the bay at the site's centre, its two 12 ft frames standing loose
/// on their slots' places, its four beams lying outside their columns (the low ones 0.5 m out, the high ones 1 m),
/// the three 2x4s and the two sheets lying under their slots, and the flight standing 0.8 m west of its slot.
/// What each part is walked on and up is its kind's (`geometry.floors`, `stairs`, `ladders`): a sheet's top, the
/// flight's stair from the ground to the deck's top, each frame's ladders. Returns the facts and
/// the bay's slot numbers, by name.
/// With `fed`, five 2x4s lie east of the bay instead of three under it.
fn bay_world_with(d: &Path, fed: bool) -> (String, BTreeMap<String, u64>) {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for dir in [root.join("construction"), fixtures()] {
        for f in std::fs::read_dir(dir).unwrap() {
            let p = f.unwrap().path();
            if p.extension().is_some_and(|x| x == "json") {
                std::fs::copy(&p, entries.join(p.file_name().unwrap())).unwrap();
            }
        }
    }
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let text = std::fs::read_to_string(fixtures().join("test_deck_bay.json")).unwrap();
    let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
    let mut kinds = replica::kinds::Kinds::default();
    kinds.load(&[("test_deck_bay", kind.as_str())]);
    let def = kinds
        .admits()
        .into_keys()
        .find_map(|k| {
            kinds
                .get(&k)
                .filter(|d| d.name.as_str().starts_with("mars:test_deck_bay@"))
        })
        .expect("the bay's kind");
    let slots: Vec<(u64, String, [i64; 3])> = def
        .slots
        .iter()
        .map(|(n, s)| {
            (
                *n,
                s.name.as_ref().unwrap().as_str().to_owned(),
                s.at_mm.unwrap_or([0, 0, 0]),
            )
        })
        .collect();
    let numbers = slots.iter().map(|s| (s.1.clone(), s.0)).collect();
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let ints = |v: &[i64]| json::Value::Arr(v.iter().map(|&x| num(x)).collect());
    let refs = [
        ("testworld-test-deck-bay@1", "mars:test_deck_bay"),
        ("testworld-test-deck-frame@1", "mars:test_deck_frame"),
        ("testworld-test-deck-beam@1", "mars:test_deck_beam"),
        ("testworld-test-two-by-four@1", "mars:test_two_by_four"),
        ("testworld-test-plywood@1", "mars:test_plywood"),
        ("testworld-test-stair-flight@1", "mars:test_stair_flight"),
    ];
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let mut things: Vec<(String, usize, [i64; 4])> = vec![
        ("bay".into(), 0, [x, 0, z, 0]),
        ("frame-1".into(), 1, [x, 0, z - 1_448, 0]),
        ("frame-2".into(), 1, [x, 0, z + 1_448, 0]),
        ("beam-low-l".into(), 2, [x - 1_072, 0, z, 0]),
        ("beam-low-r".into(), 2, [x + 1_072, 0, z, 0]),
        ("beam-high-l".into(), 2, [x - 1_572, 0, z, 0]),
        ("beam-high-r".into(), 2, [x + 1_572, 0, z, 0]),
        (
            "flight".into(),
            5,
            [x + STAIR_AT[0] - FLIGHT_OFF, 0, z + STAIR_AT[1], 0],
        ),
    ];
    for (k, jz) in JOISTS_Z.iter().enumerate().filter(|_| !fed) {
        things.push((format!("joist-{}", k + 2), 3, [x, 0, z + jz, 0]));
    }
    for (k, jz) in FED_Z.iter().enumerate().filter(|_| fed) {
        things.push((format!("joist-{}", k + 1), 3, [x + FED_PILE, 0, z + jz, 0]));
    }
    for (k, sz) in SHEETS_Z.iter().enumerate() {
        things.push((format!("sheet-{}", k + 1), 4, [x, 0, z + sz, 0]));
    }
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name) in refs {
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(r)),
                        (
                            "hash".into(),
                            json::Value::s(&replica::encode::to_hex(&replica::ids::sha256(
                                format!("souls/testworld/{r}").as_bytes(),
                            ))),
                        ),
                        ("name".into(), json::Value::s(name)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) => {
                for (id, r, pose) in &things {
                    let mut t = vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(refs[*r].0)),
                        ("ref".into(), json::Value::s(refs[*r].0)),
                        ("parent".into(), json::Value::Null),
                        ("pose".into(), ints(pose)),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ];
                    if *r == 0 {
                        let rows = slots
                            .iter()
                            .map(|(n, _, at)| {
                                json::Value::Obj(vec![
                                    ("n".into(), num(*n as i64)),
                                    ("at".into(), ints(at)),
                                    ("yaw".into(), num(0)),
                                    ("capacity".into(), num(1)),
                                ])
                            })
                            .collect();
                        t.push(("slots".into(), json::Value::Arr(rows)));
                    }
                    a.push(json::Value::Obj(t));
                }
            }
            _ => {}
        }
    }
    (f.to_json(), numbers)
}

/// The deck bay's world served, its Souls each on its own connection, and its parts.
struct Bay {
    w: Seeded,
    _s: Served,
    hands: Vec<Hand>,
    slots: BTreeMap<String, u64>,
    bay: Id,
    frames: [Id; 2],
    low: [Id; 2],
    high: [Id; 2],
    joists: [Id; 3],
    /// [`Bay::serve_fed`]'s five 2x4s, `j1`'s to `j5`'s.
    fed: Vec<Id>,
    sheets: [Id; 2],
    flight: Id,
    /// The floor each sheet holds: its top.
    decks: [Id; 2],
    /// The import's rules and the world's root, for a town built afresh from the served tree (a check).
    rules: replica::tree::Rules,
    root: Id,
}

impl Bay {
    fn at(dx: i64, dz: i64) -> Vec3 {
        Deck::at(dx, dz)
    }

    fn serve(tag: &str, souls: u64) -> Bay {
        Bay::serve_with(tag, souls, false)
    }

    /// The same bay with five 2x4s lying east of it, to be fed in ([`bay_world_with`]).
    fn serve_fed(tag: &str, souls: u64) -> Bay {
        Bay::serve_with(tag, souls, true)
    }

    fn serve_with(tag: &str, souls: u64, fed: bool) -> Bay {
        let d = scratch(tag);
        let (facts, slots) = bay_world_with(&d, fed);
        let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
        let w = seed_entries(
            &d,
            &facts,
            souls,
            ((x - 4_000) / 1000, (z - 5_000) / 1000),
            Some(&d.join("entries")),
        );
        let socket = d.join("s");
        let s = serve_with(&w, &socket, None);
        s.line("listening ", 120);
        // The import with the entries, as the world's: the kinds' floors and stairs are nodes too.
        let texts: Vec<(String, String)> = std::fs::read_dir(d.join("entries"))
            .unwrap()
            .map(|f| f.unwrap().path())
            .map(|p| {
                let name = p.file_stem().unwrap().to_string_lossy().into_owned();
                (name, std::fs::read_to_string(&p).unwrap())
            })
            .collect();
        let im = import_eden::load_with(&facts, &texts).unwrap();
        let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
        let n = |k: &str| im.nodes[k];
        Bay {
            bay: n("bay"),
            frames: [n("frame-1"), n("frame-2")],
            low: [n("beam-low-l"), n("beam-low-r")],
            high: [n("beam-high-l"), n("beam-high-r")],
            joists: [n("joist-2"), n("joist-3"), n("joist-4")],
            fed: match fed {
                true => (1..=5).map(|k| n(&format!("joist-{k}"))).collect(),
                false => Vec::new(),
            },
            sheets: [n("sheet-1"), n("sheet-2")],
            flight: n("flight"),
            decks: [n("sheet-1/floor-1"), n("sheet-2/floor-1")],
            rules: im.rules.clone(),
            root: n("world"),
            w,
            _s: s,
            hands,
            slots,
        }
    }

    fn ok(&self, got: Got, what: &str) {
        println!("{what}: {got:?}");
        if got.kind != 1 {
            for l in self
                ._s
                .lines
                .try_iter()
                .filter(|l| l.starts_with("worldd:"))
            {
                println!("  {l}");
            }
            panic!("{what}: {got:?}");
        }
    }

    fn walk(&mut self, to: &[(usize, Vec3)], what: &str) {
        walk_all(&mut self.hands, self.w.ground, to, what);
    }

    fn crew(&mut self, a: usize, others: &[usize]) -> Id {
        crew_of_all(&self.w, &mut self.hands, a, others)
    }

    fn act(&mut self, k: usize, form: &str, c: Id, p: Id) -> Got {
        self.hands[k].act(form, c, BTreeMap::from([(1, p.to_value())]))
    }

    fn leave(&mut self, k: usize, c: Id) {
        let got = self.hands[k].act("activity:leave", c, BTreeMap::new());
        self.ok(got, &format!("Soul {} leaves", k + 1));
    }

    /// `part:put` into the bay's `slot`, joined to `joins` when given.
    fn put(&mut self, k: usize, c: Id, slot: &str, joins: Option<&[Id]>) -> Got {
        let mut p = BTreeMap::from([(1, self.bay.to_value()), (2, Value::Uint(self.slots[slot]))]);
        if let Some(j) = joins {
            p.insert(4, Value::Array(j.iter().map(|i| i.to_value()).collect()));
        }
        self.hands[k].act("part:put", c, p)
    }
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

fn carried_pose_fixture(rides: Option<Value>) -> (replica::tree::Tree, Id, Id) {
    use replica::effects::{Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
    use replica::pose::{Frame, Pose, Quat, Support};
    use replica::world_model::Audience;
    let mut imported = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let ground = imported.nodes["ground"];
    let id = |n| Id::new(Scope([0x4f; 16]), n).unwrap();
    let (crew, load) = (id(1), id(2));
    let full = |s: &str| Name::new(&format!("test:{s}@1220{}", "4f".repeat(32))).unwrap();
    imported.rules.kinds.insert(
        full("crew").as_str().into(),
        replica::world_model::Kind {
            owner: "activity".into(),
            slots: BTreeMap::from([(sim::activity::carry::SLOT, ["thing".into()].into())]),
            ..Default::default()
        },
    );
    imported.rules.kinds.insert(
        full("load").as_str().into(),
        replica::world_model::Kind {
            owner: "thing".into(),
            ..Default::default()
        },
    );
    let header = import_eden::header(imported.nodes["world"], &imported.rules).unwrap();
    let changes = vec![
        Change::Create {
            node: crew,
            kind: full("crew"),
            pose: Pose {
                frame: Frame {
                    node: ground,
                    slot: None,
                },
                position: Vec3::new(M, 2 * M, 3 * M),
                orientation: Quat::new(0, 0, 1 << 30, 0).unwrap(),
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: rides
                .map(|v| BTreeMap::from([(replica::activity::F_RIDES, v)]))
                .unwrap_or_default(),
        },
        Change::Create {
            node: load,
            kind: full("load"),
            pose: Pose {
                frame: Frame {
                    node: crew,
                    slot: Some(sim::activity::carry::SLOT),
                },
                position: Vec3::new(200_000, 400_000, -600_000),
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        },
    ];
    let effect = Effect {
        envelope: Envelope {
            sequence: imported.tree.next(),
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground,
        },
        body: Body::Changes(
            changes
                .into_iter()
                .map(|change| ChangeRec {
                    change,
                    rest: Rest::new(),
                })
                .collect(),
        ),
        events: None,
        rest: Rest::new(),
    };
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(header.hash().to_bytes())),
        (2, Value::Array(vec![effect.to_value()])),
    ])))
    .unwrap();
    imported
        .tree
        .apply(&header, &Part::read(&bytes).unwrap())
        .unwrap();
    (imported.tree, ground, load)
}

#[test]
fn carried_pose_uses_published_rider_points_and_the_stored_load_offset() {
    let rides = replica::activity::rides([sim::activity::carry::SLOT].into_iter());
    let (tree, ground, load) = carried_pose_fixture(rides);
    let old = sim::ground::scene::xform_to(
        &tree,
        tree.handle(load).unwrap(),
        tree.handle(ground).unwrap(),
    );
    assert_eq!(old.unwrap_err(), "a slot its parent does not have");
    let pose = carried_pose(&tree, load, ground)
        .expect("published rider points give the carried world pose");
    assert_eq!(pose.pos, Vec3::new(800_000, 2_400_000, 3_600_000));
    assert_eq!(
        pose.rot,
        replica::pose::Quat::new(0, 0, 1 << 30, 0).unwrap()
    );
}

#[test]
fn carried_pose_refuses_missing_malformed_and_duplicate_riders() {
    let Value::Array(rows) =
        replica::activity::rides([sim::activity::carry::SLOT].into_iter()).unwrap()
    else {
        unreachable!()
    };
    let mut malformed = rows.clone();
    let Value::Array(row) = &mut malformed[0] else {
        unreachable!()
    };
    row[1] = Value::Text(Name::new("test:invalid").unwrap());
    let mut overflow = rows.clone();
    let Value::Array(row) = &mut overflow[0] else {
        unreachable!()
    };
    row[1] = Value::Uint(i64::MAX as u64);
    for rides in [
        None,
        Some(Value::Array(Vec::new())),
        Some(Value::Uint(1)),
        Some(Value::Array(malformed)),
        Some(Value::Array(overflow)),
        Some(Value::Array(rows.iter().chain(&rows).cloned().collect())),
    ] {
        let (tree, ground, load) = carried_pose_fixture(rides);
        assert!(
            carried_pose(&tree, load, ground).is_err(),
            "missing, invalid or ambiguous rider data is refused"
        );
    }
}
