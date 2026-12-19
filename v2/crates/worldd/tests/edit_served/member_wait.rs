//! #8717: why a joined build waits is a published fact. A put refused because the way is not clear states what it
//! was tested against, where the refusal is made: a thing at rest (the thing, and no body) or the body in the way
//! (never the carrier who would have walked). The reason and that fact are in the build's `souls:member-waiting`
//! and on the build's own node, which is what a member's `look` reads.
use super::member_bay::{field, number, pinned, place, slot_kind, staging};
use super::member_unloaded::flat;
use super::*;
use replica::effects::{Body, Change, read_id};
use replica::rules::json::Value as J;
use sim::activity::F_MEMBER_WAIT;
use worldd::assembly::in_slot;

/// A thing nobody carries stands beside the place, where the carrier who walks the part in has to pass.
#[test]
fn a_put_stopped_by_a_thing_at_rest_says_the_thing_and_no_body() {
    waits(Blocker::Thing);
}

/// A body that is no member of the build stands where that carrier has to pass, and later walks away.
#[test]
fn a_put_stopped_by_a_body_says_that_body_and_the_wait_ends_when_it_goes() {
    waits(Blocker::Body);
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Blocker {
    Thing,
    Body,
}

/// One published wait, as read from the event or from the node's field.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
struct Wait {
    name: String,
    words: String,
    /// 0: things at rest; 1: a body.
    tested: Option<u64>,
    body: Option<Id>,
    thing: Option<Id>,
    loose: bool,
}

fn wait_of(f: &BTreeMap<u64, Value>) -> Wait {
    let text = |k: u64| match f.get(&k) {
        Some(Value::Bytes(b)) => String::from_utf8(b.clone()).unwrap(),
        None => String::new(),
        other => panic!("field {k}: {other:?}"),
    };
    let id = |k: u64| f.get(&k).map(|v| read_id(v).unwrap());
    Wait {
        name: text(2),
        words: text(3),
        tested: match f.get(&4) {
            Some(Value::Uint(n)) => Some(*n),
            None => None,
            other => panic!("field 4: {other:?}"),
        },
        body: id(5),
        thing: id(6),
        loose: f.get(&7) == Some(&Value::Uint(1)),
    }
}

fn waits(blocker: Blocker) {
    use std::fs;
    let d = scratch(match blocker {
        Blocker::Thing => "member-wait-thing",
        Blocker::Body => "member-wait-body",
    });
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..");
    let kinds = root.join("content/kinds");
    let plan = pinned(
        &kinds.join("construction/deck_single.json"),
        "25b40358da65b4dfdf6399146e89ae2353ba07c4364900533e7a4f65f3443d1f",
    );
    let slots = plan.get("slots").unwrap().obj().unwrap();
    let target = number(slots, "joist_1_1");
    let entries = d.join("entries");
    fs::create_dir(&entries).unwrap();
    for group in ["construction", "carpentry"] {
        for entry in fs::read_dir(kinds.join(group)).unwrap() {
            let entry = entry.unwrap();
            if entry.path().extension().is_some_and(|ext| ext == "json") {
                fs::copy(entry.path(), entries.join(entry.file_name())).unwrap();
            }
        }
    }
    fs::copy(
        kinds.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &testworld::generate(1, 0).unwrap().text,
        6,
        (x / 1000 - 4, z / 1000 - 5),
        Some(&entries),
    );
    let author = creator(0xe7);
    static_creator(&w, author.0);
    let socket = d.join("s");
    let server = serve_clocked(&w, &socket);
    server.line("listening ", 120);

    let point = |dx, dz| Vec3::new(x * 1000 + dx, 0, z * 1000 + dz);
    let mut opener = Hand::new(&socket, &w, w.souls[4]);
    opener.walk_to(w.ground, point(-10_000_000, -7_500_000));
    assert_eq!(socket_end(&mut opener.s).kind, 1);
    let mut crew = [0, 1, 2, 3].map(|n| Hand::new(&socket, &w, w.souls[n]));
    let (_, rules) = served_copy(&w);
    let ground = |kind, dx, dz| on_ground(&w, &rules, kind, ((x + dx) * 1000, (z + dz) * 1000));
    // The six places a first joist rests on are filled; its stock lies beside them.
    let mut ops = vec![ground(field(&plan, "kind"), 0, 0)];
    for (i, (_, slot)) in slots.iter().take(6).enumerate() {
        let mut op = ground(slot_kind(slot), 0, 0);
        let Op::Place {
            name, parent, at, ..
        } = &mut op
        else {
            unreachable!()
        };
        *name = i as u64 + 2;
        *parent = Ref::New(1);
        at.slot = Some(i as u64 + 1);
        at.position = Vec3::ZERO;
        at.support = Support::Slot;
        ops.push(op);
    }
    let rows = staging(slots, &root, true);
    let (_, dx, _, yaw) = rows.iter().find(|row| row.0 == "joist_1_1").unwrap();
    let mut joist = ground("mars:two_by_four", *dx, 1178);
    let Op::Place { name, at, .. } = &mut joist else {
        unreachable!()
    };
    *name = target + 1;
    at.orientation = Quat::from_yaw_mdeg(*yaw).unwrap();
    ops.push(joist);
    // Where the carrier who walks the part in passes: a body stood here is in its way (`member_bay`'s idle worker).
    let pass_at = (1_020_000, -850_000);
    let thing_dx: i64 = std::env::var("MEMBER_WAIT_THING_DX")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(1_750);
    if blocker == Blocker::Thing {
        let mut thing = ground("mars:pallet_crates", thing_dx, pass_at.1 / 1000);
        let Op::Place { name, .. } = &mut thing else {
            unreachable!()
        };
        *name = target + 2;
        ops.push(thing);
    }
    let ids = place(&w, &socket, author, &ops);
    let site = ids[&1];
    let stock = ids[&(target + 1)];
    let thing = (blocker == Blocker::Thing).then(|| ids[&(target + 2)]);

    // The two carriers at the stock's ends, a third member clear of the work, and the fourth Soul: with a thing in the
    // way it stands off to the west; else it stands in the way and never joins.
    let stands = [
        point(959_500, 1_448_000),
        point(-959_500, -1_448_000),
        point(1_022_000, 850_000),
        match blocker {
            Blocker::Thing => point(-2_480_000, -850_000),
            Blocker::Body => point(pass_at.0, pass_at.1),
        },
    ];
    for (hand, at) in crew.iter_mut().zip(stands) {
        hand.walk_to(w.ground, at);
    }
    for hand in &mut crew {
        let got = socket_end(&mut hand.s);
        assert_eq!(got.kind, 1, "ordinary starting walk: {got:?}");
    }
    let bodies = crew.each_ref().map(|hand| body_of(&w, hand.soul));
    for (body, at) in bodies.into_iter().zip(stands) {
        assert!(flat(body_at(&w, body), at) <= sim::orders::ARRIVED);
    }
    // An actor that has nothing to do with the build: the opener walks up and down for as long as the build waits.
    let far = [
        point(-10_000_000, -7_500_000),
        point(-10_000_000, -4_500_000),
    ];
    let opener_body = body_of(&w, opener.soul);

    let pin = pinned_activity(&w, "mars:carry_activity");
    let got = opener.act("activity:propose", site, BTreeMap::from([(1, pin)]));
    assert_eq!(got.kind, 1, "{got:?}");
    let parent = created_by(&w, &got.entries, "mars:carry_activity@");
    let mut cursor = logged_all(&w).len();
    let joiners = match blocker {
        Blocker::Thing => 4,
        Blocker::Body => 3,
    };
    for hand in crew.iter_mut().take(joiners) {
        hand.send("activity:join", parent, BTreeMap::new());
    }
    for hand in crew.iter_mut().take(joiners) {
        assert_eq!(socket_end(&mut hand.s).kind, 1);
    }
    let joined = |tree: &replica::tree::Tree| {
        let node = tree.node(tree.handle(parent).unwrap()).unwrap();
        replica::activity::Node::from_fields(node.fields())
            .unwrap()
            .members
    };
    assert_eq!(joined(served_copy(&w).0.tree()).len(), joiners);
    // What a member's `look` reads: the field on the build's own node.
    let looked = |tree: &replica::tree::Tree| {
        let node = tree.node(tree.handle(parent).unwrap()).unwrap();
        match node.fields().get(&F_MEMBER_WAIT) {
            Some(Value::Map(f)) if f.is_empty() => None,
            Some(Value::Map(f)) => Some(wait_of(f)),
            None => None,
            other => panic!("the wait's field: {other:?}"),
        }
    };
    assert_eq!(looked(served_copy(&w).0.tree()), None);

    let stranger = bodies[3];
    let mut said: Vec<Wait> = Vec::new();
    let mut blocked: Option<Wait> = None;
    let mut blocked_at = 0;
    let mut cleared = false;
    let mut fitted = false;
    let mut walked = 0usize;
    let mut left = false;
    let mut away = false;
    let mut remaining = 90_000u64;
    while remaining > 0 {
        pass(&w, Duration::from_millis(250));
        remaining = remaining.saturating_sub(250);
        let rows = logged_all(&w);
        for part in &rows[cursor..] {
            for e in &part.effects {
                for (n, event) in e.events.iter().flatten().enumerate() {
                    let f = &event.fields;
                    match event.name.as_str() {
                        "souls:member-waiting" if e.envelope.node == parent => {
                            assert_eq!(read_id(&f[&1]).unwrap(), parent);
                            let wait = wait_of(f);
                            // The same record is written on the build's node in the same effect.
                            let Body::Changes(changes) = &e.body else {
                                panic!("a wait's effect")
                            };
                            let kept = event.changes.iter().find_map(|k| {
                                match &changes[*k as usize].change {
                                    Change::Set {
                                        node,
                                        field: F_MEMBER_WAIT,
                                        to: Value::Map(to),
                                        ..
                                    } if *node == parent => Some(to.clone()),
                                    _ => None,
                                }
                            });
                            let kept = kept.unwrap_or_else(|| panic!("event {n} keeps no field: {e:?}"));
                            if wait.name.is_empty() {
                                assert!(kept.is_empty(), "{kept:?}");
                                cleared |= blocked.is_some();
                            } else {
                                assert_eq!(wait_of(&kept), wait);
                            }
                            eprintln!("wait at {}: {wait:?}", e.envelope.at);
                            if wait.name == "part.way-blocked" && blocked.is_none() {
                                blocked = Some(wait.clone());
                                blocked_at = world_tick(&w);
                            }
                            said.push(wait);
                        }
                        "souls:carry-track" if read_id(&f[&2]).unwrap() == stock => {
                            if let Value::Text(phase) = &f[&3] {
                                eprintln!("track at {}: {}", e.envelope.at, phase.as_str());
                                fitted |= phase.as_str() == "souls:fitted";
                            }
                        }
                        _ => {}
                    }
                }
            }
        }
        cursor = rows.len();
        // The unrelated actor keeps walking: each walk it is given ends, whatever the build does.
        if flat(body_at(&w, opener_body), far[walked % 2]) <= sim::orders::ARRIVED {
            walked += 1;
            opener.walk_to(w.ground, far[walked % 2]);
        }
        let Some(wait) = &blocked else { continue };
        let live = served_copy(&w).0;
        if !cleared {
            // While it waits, the build's node says why, as the event did.
            if let Some(now) = looked(live.tree()) {
                assert_eq!(said.last(), Some(&now));
            }
        }
        let waited = world_since(&w, blocked_at);
        if waited < Duration::from_secs(3) {
            continue;
        }
        match blocker {
            Blocker::Thing => {
                assert_eq!(looked(live.tree()).as_ref(), Some(wait), "{said:?}");
                assert_eq!(wait.tested, Some(0), "tested against things at rest: {wait:?}");
                assert_eq!(wait.thing, thing, "{wait:?}");
                assert_eq!(wait.body, None, "no body is named as the cause: {wait:?}");
                assert!(!wait.loose, "nobody carries it away: {wait:?}");
                let it = replica::world_model::show(thing.unwrap());
                assert!(wait.words.contains(&it), "{wait:?}");
                assert!(wait.words.contains("no body"), "{wait:?}");
                // Leave is accepted during the wait: the third member, who holds nothing, is out at once.
                if !left {
                    let got = crew[2].act("activity:leave", parent, BTreeMap::new());
                    assert_eq!(got.kind, 1, "{got:?}");
                    assert!(
                        !joined(served_copy(&w).0.tree())
                            .iter()
                            .any(|m| m.body == bodies[2])
                    );
                    left = true;
                }
                if waited >= Duration::from_secs(8) {
                    break;
                }
            }
            Blocker::Body => {
                if !away {
                    assert_eq!(looked(live.tree()).as_ref(), Some(wait), "{said:?}");
                    assert_eq!(wait.tested, Some(1), "tested against a body: {wait:?}");
                    assert_eq!(wait.body, Some(stranger), "the body in the way: {wait:?}");
                    assert_eq!(wait.thing, None, "{wait:?}");
                    assert!(
                        !bodies[..2].contains(&wait.body.unwrap()),
                        "never the carrier who would have walked"
                    );
                    let it = replica::world_model::show(stranger);
                    assert!(wait.words.ends_with(&format!("needs room to pass {it}")), "{wait:?}");
                    // The body in the way walks off by its own Soul's command; nothing else moved it.
                    assert!(flat(body_at(&w, stranger), stands[3]) <= sim::orders::ARRIVED);
                    crew[3].walk_to(w.ground, point(1_020_000, -6_500_000));
                    assert_eq!(socket_end(&mut crew[3].s).kind, 1);
                    away = true;
                }
                if fitted {
                    break;
                }
            }
        }
    }
    let blocked = blocked.unwrap_or_else(|| panic!("the put was never refused for its way: {said:?}"));
    assert!(walked >= 2, "the unrelated actor kept walking: {walked} walks");
    // Until #8719 lands, the wait's event is not one an activity's members are told wherever they stand: a member
    // reads the reason from the build's node. This line goes with that change.
    assert!(!replica::activity::TO_MEMBERS.contains(&"souls:member-waiting"));
    // A replay of the log stands where the world does: the same state hash, the wait's field in it.
    pass(&w, Duration::from_millis(50));
    let clock = clock_of(&w.dir).expect("a world on the test clock");
    let world = clock.lock().unwrap().state;
    let live = served_copy(&w).0;
    let replayed = replica::hash::state_hash(live.tree()).unwrap().to_bytes();
    assert!(
        replayed.ends_with(&world),
        "the replay's state {replayed:02x?} is the world's {world:02x?}"
    );
    match blocker {
        Blocker::Thing => {
            assert!(left && !fitted);
            assert_eq!(looked(live.tree()), Some(blocked));
            assert_eq!(in_slot(live.tree(), site, target), None);
            // Nothing was moved to make room: the thing is where the creator put it.
            assert_eq!(where_is(&w, thing.unwrap()).0, Some(w.ground));
        }
        Blocker::Body => {
            assert!(away && cleared && fitted, "{said:?}");
            assert_eq!(looked(live.tree()), None, "the field is empty once the work goes on");
            assert_eq!(in_slot(live.tree(), site, target), Some(stock));
        }
    }
}
