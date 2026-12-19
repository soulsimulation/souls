//! #8717: why a joined build waits is a published fact. The reason is in the build's `souls:member-waiting` and on
//! the build's own node, which is what a member's `look` reads, and it goes when the work goes on. A put refused
//! because a body is in the way states that body, where the refusal is made: never the carrier who would have walked.
//! A thing at rest beside the same way is refused earlier, by the walk the feed plans, with another name: that refusal
//! states the thing and no body. A build stopped before its put, a body where its crew would carry the part to, says why
//! too.
use super::member_bay::{field, number, pinned, place, slot_kind, staging};
use super::member_unloaded::flat;
use super::*;
use replica::effects::{Body, Change, read_id};
use sim::activity::F_MEMBER_WAIT;
use worldd::assembly::in_slot;

/// A thing nobody carries stands beside the way of the carrier who walks the part in. The feed finds no ground for that
/// walk and the put is refused as out of reach, the feed's own refusal inside its words: its name and words are as
/// they were, and it states that it was tested against what is at rest, which thing, and no body. The reason is on the
/// build's node while it waits, and Leave is accepted. After a restart the node's field is what the world says then, or
/// empty: never what it said before.
#[test]
fn a_put_stopped_by_a_thing_at_rest_says_the_thing_and_no_body() {
    let clear = waits("member-wait-clear-a", None);
    waits("member-wait-thing", Some((Blocker::Thing, clear)));
}

/// #8717 part 1b. A thing that cannot be carried away stands beside the way of the carrier who walks the part in. The
/// put is refused for it, and the test says which refusal that is. Ten seconds of world time on, the world asks the
/// ordinary set-down: the part rests on the ground, nobody holds it, the place is passed over and the build's node
/// says so with the same reason and fact. It is not taken up again while the thing stands. When the creator takes
/// the thing away the place is tried again and the part is seated.
#[test]
fn a_build_stopped_for_good_sets_its_part_down_and_goes_on_when_the_thing_is_gone() {
    let clear = waits("member-wait-clear-d", None);
    waits("member-wait-fixed", Some((Blocker::Fixed, clear)));
}

/// #8717 part 1b, a leave in that wait. Asked before the ten seconds are up, the leaver's own step sets the part down
/// and the place is not passed over. Asked as the world's set-down begins, the leave is answered when the load rests
/// and the place is passed over as decided.
#[test]
fn a_carrier_who_leaves_a_build_stopped_for_good_is_let_go_with_the_part_at_rest() {
    let clear = waits("member-wait-clear-e", None);
    waits("member-wait-fixed-leave", Some((Blocker::Fixed, clear)));
    waits(
        "member-wait-fixed-leave-late",
        Some((Blocker::Fixed, clear)),
    );
}

/// #8717 part 1b, the set-down is refused. A body stands under the held part when the ten seconds are up: the part stays
/// in its crew's hands, and the build says that refusal, once, with the body it names and no fact of its own. Once the
/// body has walked off the same ask goes through: the part rests and the place is passed over.
#[test]
fn a_set_down_refused_for_a_body_is_the_builds_wait_until_the_body_goes() {
    let clear = waits("member-wait-clear-f", None);
    waits("member-wait-fixed-refused", Some((Blocker::Fixed, clear)));
}

/// #8717 part 1b, a carrier asks to leave while that set-down is refused: its crew says the same reason, the leave is
/// answered once the body has gone and the part rests, and the place is not passed over.
#[test]
fn a_carrier_who_leaves_while_the_set_down_is_refused_is_told_why_and_let_go() {
    let clear = waits("member-wait-clear-g", None);
    waits(
        "member-wait-fixed-refused-leave",
        Some((Blocker::Fixed, clear)),
    );
}

/// #8717 part 1b, a restart at each stage: while the ten seconds are counted, while the part is on its way down, and
/// after the place is passed over. The count and the passed-over places are not kept over it: the build finds the same
/// reason again, counts once more, sets the part down and passes the place over, and goes on when the thing is gone.
#[test]
fn a_restart_at_any_stage_of_that_wait_costs_one_more_count() {
    let clear = waits("member-wait-clear-h", None);
    for tag in [
        "member-wait-fixed-restart-count",
        "member-wait-fixed-restart-lowering",
        "member-wait-fixed-restart-passed",
    ] {
        waits(tag, Some((Blocker::Fixed, clear)));
    }
}

/// A body that is no member of the build stands beside that way, and later walks off. A member who holds nothing
/// leaves during the wait.
#[test]
fn a_put_stopped_by_a_body_says_that_body_and_the_wait_ends_when_it_goes() {
    let clear = waits("member-wait-clear-b", None);
    waits("member-wait-body", Some((Blocker::Body, clear)));
}

/// A body that is no member stands where a carrier of the lifted part would come to stand as its crew brings the part
/// to where it goes in from. That carrier never gets to its place and the put is never asked; the build says so within
/// 30 s of world time of the lift, on its own node as any other wait, the reason alone, and the carrier goes on.
#[test]
fn a_build_stopped_on_its_approach_says_why() {
    let nowhere = Way {
        from: Vec3::ZERO,
        to: Vec3::ZERO,
        other: Vec3::ZERO,
    };
    waits("member-wait-approach", Some((Blocker::Approach, nowhere)));
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Blocker {
    Thing,
    /// A thing that cannot be carried away.
    Fixed,
    Body,
    Approach,
}

/// Where the carrier who walks the part in walked, in the same build with nothing in the way: from where it stood as
/// the part's set-in began to where it stood as the part was seated; and where the other carrier stood then.
#[derive(Clone, Copy, Debug)]
struct Way {
    from: Vec3,
    to: Vec3,
    other: Vec3,
}

impl Way {
    /// The point `off` µm to the side of the way's middle, on the side farther from the other carrier: clear of
    /// where the crew comes from and of where the part goes.
    fn beside(&self, off: i64) -> Vec3 {
        let (dx, dz) = (self.to.x - self.from.x, self.to.z - self.from.z);
        let len = ((dx as f64).hypot(dz as f64)).max(1.0);
        let at = |sign: i64| {
            let px = (-(dz as f64) / len * (off * sign) as f64).round() as i64;
            let pz = ((dx as f64) / len * (off * sign) as f64).round() as i64;
            Vec3::new(
                (self.from.x + self.to.x) / 2 + px,
                0,
                (self.from.z + self.to.z) / 2 + pz,
            )
        };
        let (a, b) = (at(1), at(-1));
        if flat(a, self.other) >= flat(b, self.other) {
            a
        } else {
            b
        }
    }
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

fn waits(tag: &str, blocked_by: Option<(Blocker, Way)>) -> Way {
    use std::fs;
    let blocker = blocked_by.map(|b| b.0);
    let d = scratch(tag);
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
    fs::write(entries.join("yard_block.json"), BLOCK).unwrap();
    fs::copy(
        kinds.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let w = seed_entries(
        &d,
        &testworld::generate(1, std::env::var("WAIT_THINGS").map_or(0, |v| v.parse().unwrap()))
            .unwrap()
            .text,
        6,
        (x / 1000 - 4, z / 1000 - 5),
        Some(&entries),
    );
    let author = creator(0xe7);
    static_creator(&w, author.0);
    let refused = tag.contains("-refused");
    if refused {
        short_soul(&w, 5);
    }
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
    // The thing, a metre by 1.2 m, its nearer face 150 mm from the carrier's way: clear of the part, which slides along
    // that way, and nearer than a body's radius. The body, 520 mm from it: clear of the part, within a body's room.
    let beside = blocked_by.map(|(b, way)| {
        way.beside(match b {
            Blocker::Thing | Blocker::Fixed => 750_000,
            Blocker::Body | Blocker::Approach => 520_000,
        })
    });
    eprintln!("{tag}: {blocked_by:?} beside {beside:?}");
    if let (Some(b @ (Blocker::Thing | Blocker::Fixed)), Some(at)) = (blocker, beside) {
        let mut thing = ground(
            match b {
                Blocker::Fixed => "yard:block",
                _ => "mars:pallet_crates",
            },
            (at.x - x * 1000) / 1000,
            (at.z - z * 1000) / 1000,
        );
        let Op::Place { name, .. } = &mut thing else {
            unreachable!()
        };
        *name = target + 2;
        ops.push(thing);
    }
    let ids = place(&w, &socket, author, &ops);
    let site = ids[&1];
    let stock = ids[&(target + 1)];
    let thing =
        matches!(blocker, Some(Blocker::Thing | Blocker::Fixed)).then(|| ids[&(target + 2)]);

    // The two carriers at the stock's ends and two more members clear of the work.
    let stands = [
        point(959_500, 1_448_000),
        point(-959_500, -1_448_000),
        point(1_022_000, 850_000),
        point(-2_480_000, -850_000),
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
    // The body in the way is no member: a sixth Soul walks there before anyone joins.
    let mut stranger_hand = Hand::new(&socket, &w, w.souls[5]);
    let stranger_at = match (blocker, beside) {
        (Some(Blocker::Body), Some(at)) => at,
        // Where the crew's second carrier would come to stand with the part lifted.
        (Some(Blocker::Approach), _) => point(1_020_000, -850_000),
        // Clear of the crew's way, and near enough to come under the held part before the ten seconds are up.
        _ if refused => point(2_400_000, 2_600_000),
        _ => point(-10_000_000, -2_000_000),
    };
    stranger_hand.walk_to(w.ground, stranger_at);
    let got = socket_end(&mut stranger_hand.s);
    assert_eq!(got.kind, 1, "the stranger's walk: {got:?}");
    let stranger = body_of(&w, stranger_hand.soul);
    assert!(flat(body_at(&w, stranger), stranger_at) <= sim::orders::ARRIVED);
    let stood = body_at(&w, stranger);
    let joiners = 4;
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

    let mut feet = bodies.map(|id| body_at(&w, id));
    let mut fit_from: Option<[Vec3; 4]> = None;
    let mut said: Vec<Wait> = Vec::new();
    let mut blocked: Option<Wait> = None;
    let mut blocked_at = 0;
    let mut cleared = false;
    let mut fitted = false;
    let mut walked = 0usize;
    let mut left = false;
    let mut away = false;
    let mut lifted_at = None;
    let mut seen: BTreeMap<(String, bool), usize> = BTreeMap::new();
    let mut remaining = 60_000u64;
    while remaining > 0 {
        pass(&w, Duration::from_millis(250));
        remaining = remaining.saturating_sub(250);
        let rows = logged_all(&w);
        for part in &rows[cursor..] {
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (id, p, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if let Some(i) = bodies.iter().position(|body| *body == id) {
                        feet[i] = p.position;
                    }
                }
            }
            for e in &part.effects {
                for (n, event) in e.events.iter().flatten().enumerate() {
                    let f = &event.fields;
                    if lifted_at.is_some() {
                        let on = e.envelope.node == parent;
                        *seen
                            .entry((event.name.as_str().to_owned(), on))
                            .or_default() += 1;
                    }
                    match event.name.as_str() {
                        "souls:member-waiting" if e.envelope.node != parent => {
                            eprintln!(
                                "{tag}: a wait on another node at {}: {:?}",
                                e.envelope.at,
                                wait_of(f)
                            );
                        }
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
                            let kept =
                                kept.unwrap_or_else(|| panic!("event {n} keeps no field: {e:?}"));
                            if wait.name.is_empty() {
                                assert!(kept.is_empty(), "{kept:?}");
                                cleared |= blocked.is_some();
                            } else {
                                assert_eq!(wait_of(&kept), wait);
                            }
                            eprintln!("{tag}: wait at {}: {wait:?}", e.envelope.at);
                            if !wait.name.is_empty()
                                && wait.name != "member.crew-missing"
                                && blocked.is_none()
                            {
                                blocked = Some(wait.clone());
                                blocked_at = world_tick(&w);
                            }
                            said.push(wait);
                        }
                        "souls:carry-track" if read_id(&f[&2]).unwrap() == stock => {
                            if let Value::Text(phase) = &f[&3] {
                                eprintln!(
                                    "{tag}: track at {}: {} feet {:?} {:?}",
                                    e.envelope.at,
                                    phase.as_str(),
                                    feet[0],
                                    feet[1]
                                );
                                if phase.as_str() == "souls:fit" {
                                    fit_from.get_or_insert(feet);
                                }
                                if phase.as_str() == "souls:lifted" {
                                    lifted_at.get_or_insert(world_tick(&w));
                                }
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
        if blocker.is_none() && fitted {
            break;
        }
        if blocker == Some(Blocker::Approach)
            && blocked.is_none()
            && let Some(at) = lifted_at
        {
            remaining = remaining.max(250);
            assert!(
                world_since(&w, at) < Duration::from_secs(30),
                "{tag}: the part is lifted, 30 s on it is not seated and the build has said nothing: {seen:?}"
            );
        }
        let Some(wait) = &blocked else { continue };
        let Some(blocker) = blocker else { continue };
        let waited = world_since(&w, blocked_at);
        if waited < Duration::from_secs(3) || (away && !fitted) {
            continue;
        }
        if fitted {
            break;
        }
        if left {
            if waited >= Duration::from_secs(8) {
                break;
            }
            continue;
        }
        // While it waits, the build's node says why, as the event did.
        let live = served_copy(&w).0;
        match blocker {
            Blocker::Thing => {
                assert_eq!(looked(live.tree()).as_ref(), Some(wait), "{said:?}");
                assert_eq!(wait.name, "part.out-of-reach", "{wait:?}");
                assert!(wait.words.contains("not fed from here"), "{wait:?}");
                assert_eq!(wait.tested, Some(0), "tested against what rests: {wait:?}");
                assert_eq!((wait.body, wait.thing), (None, thing), "{wait:?}");
                // Leave is accepted during the wait: the third member, who holds nothing, is out at once.
                let got = crew[2].act("activity:leave", parent, BTreeMap::new());
                assert_eq!(got.kind, 1, "{got:?}");
                assert!(
                    !joined(served_copy(&w).0.tree())
                        .iter()
                        .any(|m| m.body == bodies[2])
                );
                left = true;
            }
            Blocker::Body => {
                assert_eq!(looked(live.tree()).as_ref(), Some(wait), "{said:?}");
                assert_eq!(wait.name, "part.way-blocked", "{wait:?}");
                assert_eq!(wait.tested, Some(1), "tested against a body: {wait:?}");
                assert_eq!(wait.body, Some(stranger), "the body in the way: {wait:?}");
                assert_eq!(wait.thing, None, "{wait:?}");
                assert!(
                    !bodies[..2].contains(&wait.body.unwrap()),
                    "never the carrier who would have walked"
                );
                let it = replica::world_model::show(stranger);
                assert!(
                    wait.words.ends_with(&format!("needs room to pass {it}")),
                    "{wait:?}"
                );
                // Leave is accepted during this wait too: the third member, who holds nothing, is out at once.
                let got = crew[2].act("activity:leave", parent, BTreeMap::new());
                assert_eq!(got.kind, 1, "{got:?}");
                assert!(
                    !joined(served_copy(&w).0.tree())
                        .iter()
                        .any(|m| m.body == bodies[2])
                );
                // The body in the way walks off by its own Soul's command; nothing else moved it.
                assert_eq!(body_at(&w, stranger), stood);
                stranger_hand.walk_to(w.ground, point(-10_000_000, -2_000_000));
                assert_eq!(socket_end(&mut stranger_hand.s).kind, 1);
                away = true;
            }
            Blocker::Fixed => {
                assert_eq!(looked(live.tree()).as_ref(), Some(wait), "{said:?}");
                // Which refusal it got: the feed's, for the walk beside the part, with the thing and "cannot be
                // carried away".
                assert_eq!(wait.name, "part.out-of-reach", "{wait:?}");
                assert!(wait.words.contains("part.feed-unborne"), "{wait:?}");
                assert_eq!(wait.tested, Some(0), "{wait:?}");
                assert_eq!((wait.body, wait.thing, wait.loose), (None, thing, false));
                assert_ne!(where_is(&w, stock).0, Some(w.ground), "the crew holds it");
                let passed_over =
                    || looked(served_copy(&w).0.tree()).filter(|w| w.words.starts_with("place "));
                let member = |n: usize| {
                    joined(served_copy(&w).0.tree())
                        .iter()
                        .any(|m| m.body == bodies[n])
                };
                if tag.ends_with("-leave") {
                    // A carrier asks to leave in the wait, before the ten seconds are up: its own safe step sets the
                    // part down, the count stops and the place is not passed over.
                    assert!(waited < Duration::from_secs(8), "{waited:?}");
                    crew[0].send("activity:leave", parent, BTreeMap::new());
                    let from = world_tick(&w);
                    while where_is(&w, stock).0 != Some(w.ground) || member(0) {
                        assert_eq!(passed_over(), None, "{tag}: not passed over");
                        assert!(
                            world_since(&w, from) < Duration::from_secs(30),
                            "{tag}: the leaver sets the part down and is out: {:?}, member {}",
                            where_is(&w, stock),
                            member(0)
                        );
                        pass(&w, Duration::from_millis(250));
                    }
                    assert_eq!(passed_over(), None, "{tag}: not passed over");
                    eprintln!(
                        "{tag}: down and out {:?} after the leave was asked",
                        world_since(&w, from)
                    );
                    return blocked_by.expect("a blocked build").1;
                }
                if tag.ends_with("-leave-late") {
                    // A carrier asks to leave as the world's set-down begins: no second one is asked, the leave is
                    // answered when the load rests, and the place is passed over as decided. With three members the
                    // build then waits for a fourth, so what it said is read as it goes.
                    let mut decided = passed_over();
                    while decided.is_none() {
                        assert!(
                            world_since(&w, blocked_at) < Duration::from_secs(25),
                            "{tag}: the world's set-down begins: {:?}",
                            looked(served_copy(&w).0.tree())
                        );
                        pass(&w, Duration::from_millis(100));
                        decided = passed_over();
                    }
                    let held = where_is(&w, stock).0 != Some(w.ground);
                    assert!(held, "{tag}: the part is on its way down");
                    crew[0].send("activity:leave", parent, BTreeMap::new());
                    let from = world_tick(&w);
                    while where_is(&w, stock).0 != Some(w.ground) || member(0) || decided.is_none()
                    {
                        decided = decided.or_else(&passed_over);
                        assert!(
                            world_since(&w, from) < Duration::from_secs(30),
                            "{tag}: the part rests, the leaver is out, the place is passed over: {:?}, member {}, {:?}",
                            where_is(&w, stock),
                            member(0),
                            looked(served_copy(&w).0.tree())
                        );
                        pass(&w, Duration::from_millis(250));
                    }
                    eprintln!(
                        "{tag}: asked while the part was {}; at rest and out {:?} later; said {decided:?}",
                        if held { "still held" } else { "already down" },
                        world_since(&w, from)
                    );
                    return blocked_by.expect("a blocked build").1;
                }
                if refused {
                    // A body not of the crew comes to stand between its carriers, 250 mm to the side of the part that
                    // the thing is not on: less than a body's radius, so the part would come down on it.
                    let (f, k) = (body_at(&w, bodies[0]), body_at(&w, bodies[1]));
                    let (x, z) = ((f.x + k.x) / 2, (f.z + k.z) / 2);
                    let off = 250_000 * (z - beside.expect("the thing's place").z).signum();
                    stranger_hand.walk_to(w.ground, Vec3::new(x, 0, z + off));
                    let got = socket_end(&mut stranger_hand.s);
                    assert_eq!(got.kind, 1, "the stranger's walk: {got:?}");
                    assert!(
                        world_since(&w, blocked_at) < Duration::from_secs(9),
                        "it stands there before the ten seconds are up"
                    );
                    let stood = body_at(&w, stranger);
                    while world_since(&w, blocked_at) < Duration::from_secs(16) {
                        pass(&w, Duration::from_millis(250));
                        assert_ne!(where_is(&w, stock).0, Some(w.ground), "the crew holds it");
                        assert_eq!(passed_over(), None, "{tag}: not passed over while held");
                    }
                    let it = replica::world_model::show(stranger);
                    let now = looked(served_copy(&w).0.tree()).expect("the build waits");
                    eprintln!("{tag}: the set-down is refused: {now:?}");
                    assert_eq!(now.name, replica::edit::BURIES, "{now:?}");
                    assert!(now.words.contains(&it), "{now:?}");
                    // The refusal names the body in its words; nothing states what a set-down was tested against.
                    assert_eq!((now.tested, now.body, now.thing), (None, None, None));
                    let said = waits_since(&w, cursor, parent);
                    assert_eq!(
                        said.iter().filter(|(_, w)| *w == now).count(),
                        1,
                        "said once, not on every pass: {said:?}"
                    );
                    assert_eq!(body_at(&w, stranger), stood, "the body was not moved");
                    let leaver = tag.ends_with("-leave");
                    if leaver {
                        let before = logged_all(&w).len();
                        crew[0].send("activity:leave", parent, BTreeMap::new());
                        pass(&w, Duration::from_secs(2));
                        let told: Vec<_> = logged_all(&w)[before..]
                            .iter()
                            .flat_map(|p| p.effects.iter())
                            .flat_map(|e| e.events.iter().flatten())
                            .filter(|e| e.name.as_str() == "souls:set-down-waiting")
                            .cloned()
                            .collect();
                        eprintln!("{tag}: told after the leave was asked: {told:?}");
                        assert_eq!(told.len(), 1, "said once on the crew: {told:?}");
                        assert_eq!(
                            (told[0].fields.get(&3), told[0].fields.get(&5)),
                            (
                                Some(&Value::Bytes(replica::edit::BURIES.as_bytes().to_vec())),
                                Some(&Value::Array(vec![stranger.to_value()]))
                            ),
                            "the same reason, naming the same body"
                        );
                        assert!(member(0), "its leave waits");
                        assert_ne!(where_is(&w, stock).0, Some(w.ground), "the crew holds it");
                    }
                    // The body walks off by its own Soul's command.
                    stranger_hand.walk_to(w.ground, stranger_at);
                    let from = world_tick(&w);
                    let mut decided = None;
                    while where_is(&w, stock).0 != Some(w.ground)
                        || (leaver && member(0))
                        || (!leaver && decided.is_none())
                    {
                        assert!(
                            world_since(&w, from) < Duration::from_secs(30),
                            "{tag}: the body goes and the part comes down: {:?}, {:?}",
                            where_is(&w, stock),
                            looked(served_copy(&w).0.tree())
                        );
                        pass(&w, Duration::from_millis(250));
                        decided = decided.or_else(&passed_over);
                    }
                    assert_eq!(decided.is_none(), leaver, "{tag}: {decided:?}");
                    eprintln!(
                        "{tag}: down {:?} after the body was sent off; said {decided:?}",
                        world_since(&w, from)
                    );
                    return blocked_by.expect("a blocked build").1;
                }
                if let Some((_, stage)) = tag.split_once("-restart-") {
                    let down = || where_is(&w, stock).0 == Some(w.ground);
                    while match stage {
                        "count" => false,
                        "lowering" => passed_over().is_none(),
                        _ => passed_over().is_none() || !down(),
                    } {
                        assert!(
                            world_since(&w, blocked_at) < Duration::from_secs(25),
                            "{tag}: the stage is reached: {:?}",
                            looked(served_copy(&w).0.tree())
                        );
                        pass(&w, Duration::from_millis(50));
                    }
                    // Which stage it was stopped at, as the stopped world's log has it.
                    let tick = world_tick(&w);
                    drop(server);
                    assert_eq!(
                        (passed_over().is_some(), down()),
                        match stage {
                            "count" => (false, false),
                            "lowering" => (true, false),
                            _ => (true, true),
                        },
                        "{tag}: stopped at its stage"
                    );
                    drop((crew, opener, stranger_hand));
                    let before = logged_all(&w).len();
                    CLOCKS.lock().unwrap().remove(&w.dir);
                    CLOCKED.lock().unwrap().remove(&socket);
                    let mut server = super::deck_kinds::member_part::restart_on_time(&w, tick);
                    server.line("listening ", 120);
                    // The same reason again, then one more count, the part down and the place passed over. What the
                    // node said before the restart proves nothing: only what the world has said since.
                    let start = Instant::now();
                    let (first, passed) = loop {
                        let said = waits_since(&w, before, parent);
                        let over = |w: &Wait| w.words.starts_with("place ");
                        let first = said.iter().find(|(_, s)| s.name == wait.name && !over(s));
                        let passed = said.iter().find(|(_, s)| over(s));
                        if let (Some(first), Some(passed)) = (first, passed)
                            && down()
                        {
                            break (first.clone(), passed.clone());
                        }
                        assert!(
                            start.elapsed() < Duration::from_secs(120),
                            "{tag}: passed over again after the restart: down {}, {said:?}",
                            down()
                        );
                        std::thread::sleep(Duration::from_millis(250));
                    };
                    let count = Duration::from_micros((passed.0 - first.0).try_into().unwrap());
                    eprintln!(
                        "{tag}: after the restart refused again, {count:?} later passed over: {:?}",
                        passed.1
                    );
                    assert!(count >= Duration::from_secs(10), "{count:?}");
                    assert!(count < Duration::from_secs(20), "one more count: {count:?}");
                    assert!(passed.1.words.ends_with(&first.1.words), "{passed:?}");
                    assert_eq!((passed.1.tested, passed.1.thing), (Some(0), thing));
                    // It goes on when the thing is gone, as without the restart.
                    edit_more(
                        &w,
                        &w.dir.with_file_name("r"),
                        author,
                        &[Op::Remove {
                            node: Ref::Node(thing.unwrap()),
                        }],
                    );
                    let start = Instant::now();
                    while in_slot(served_copy(&w).0.tree(), site, target) != Some(stock) {
                        assert!(
                            start.elapsed() < Duration::from_secs(120),
                            "{tag}: the part is seated once the thing is gone: {:?}, {:?}",
                            where_is(&w, stock),
                            looked(served_copy(&w).0.tree())
                        );
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    eprintln!("{tag}: seated {:?} after the thing went", start.elapsed());
                    server.child.kill().unwrap();
                    server.child.wait().unwrap();
                    let live = served_copy(&w).0;
                    assert_eq!(joined(live.tree()).len(), joiners, "no member lost or made");
                    replayed_state(&w, &live);
                    return blocked_by.expect("a blocked build").1;
                }
                // Ten seconds from the first refusal, and the lowering: the part rests on the ground and the build
                // says its place is passed over, with the same name and fact.
                let passed = loop {
                    pass(&w, Duration::from_millis(250));
                    let now = looked(served_copy(&w).0.tree());
                    let down = where_is(&w, stock).0 == Some(w.ground);
                    eprintln!(
                        "{tag}: {:?} on: part in {:?}, {:?}",
                        world_since(&w, blocked_at),
                        where_is(&w, stock).0,
                        now.as_ref().map(|w| (&w.name, w.words.len()))
                    );
                    if down
                        && let Some(now) = now.clone()
                        && now.words.starts_with("place ")
                    {
                        break now;
                    }
                    assert!(
                        world_since(&w, blocked_at) < Duration::from_secs(25),
                        "{tag}: the part is set down and its place passed over: down {down}, {now:?}"
                    );
                };
                let after = world_since(&w, blocked_at);
                eprintln!(
                    "{tag}: set down and passed over {after:?} after the refusal: {passed:?}"
                );
                assert!(after >= Duration::from_secs(10), "{after:?}");
                assert!(passed.words.contains("is passed over until"), "{passed:?}");
                assert!(passed.words.ends_with(&wait.words), "{passed:?}");
                assert_eq!(
                    (&passed.name, passed.tested, passed.thing, passed.loose),
                    (&wait.name, Some(0), thing, false)
                );
                // While the thing stands the part is not taken up again.
                for _ in 0..60 {
                    pass(&w, Duration::from_millis(250));
                    assert_eq!(where_is(&w, stock).0, Some(w.ground));
                }
                assert_eq!(looked(served_copy(&w).0.tree()), Some(passed));
                // The creator takes the thing away: nothing else is told to the build.
                edit_more(
                    &w,
                    &socket,
                    author,
                    &[Op::Remove {
                        node: Ref::Node(thing.unwrap()),
                    }],
                );
                away = true;
            }
            Blocker::Approach => {
                assert_eq!(looked(live.tree()).as_ref(), Some(wait), "{said:?}");
                assert_eq!(wait.name, "member.crew-settling", "{wait:?}");
                // The reason alone: what keeps the carrier from its place is not tested, so no fact and no body.
                assert_eq!(wait.tested, None, "{wait:?}");
                assert_eq!((wait.body, wait.thing), (None, None), "{wait:?}");
                assert!(!wait.words.contains(&replica::world_model::show(stranger)));
                // The crew still holds its part. This body's own walk off is refused `goal-unreachable` from where it
                // stands by the carrier (seen on #8717), so how the wait ends is not shown here.
                assert_eq!(body_at(&w, stranger), stood);
                // A carrier asks to leave: nothing more is asked of its crew, and the build stops saying that the
                // crew is settling.
                crew[1].send("activity:leave", parent, BTreeMap::new());
                let from = world_tick(&w);
                loop {
                    pass(&w, Duration::from_millis(250));
                    let now = looked(served_copy(&w).0.tree());
                    if now
                        .as_ref()
                        .is_none_or(|w| w.name != "member.crew-settling")
                    {
                        eprintln!("{tag}: after a carrier asked to leave: {now:?}");
                        break;
                    }
                    assert!(
                        world_since(&w, from) < Duration::from_secs(10),
                        "{tag}: a carrier asked to leave and the build still says {now:?}"
                    );
                }
                break;
            }
        }
    }
    assert!(
        walked >= 2,
        "the unrelated actor kept walking: {walked} walks"
    );
    let live = served_copy(&w).0;
    let Some(blocker) = blocker else {
        // Nothing in the way: the build never waits for its way, and the part is seated.
        assert!(
            fitted,
            "{tag}: the part is seated with nothing in the way: {said:?}"
        );
        assert!(
            said.iter().all(|w| w.name != "part.way-blocked"),
            "{said:?}"
        );
        assert_eq!(in_slot(live.tree(), site, target), Some(stock));
        let from = fit_from.expect("the set-in began");
        let walker = usize::from(flat(from[1], feet[1]) > flat(from[0], feet[0]));
        let way = Way {
            from: from[walker],
            to: feet[walker],
            other: feet[1 - walker],
        };
        eprintln!("{tag}: carrier {walker} walked {way:?}");
        assert!(
            flat(way.from, way.to) >= 500_000,
            "a walk beside the part: {way:?}"
        );
        replayed_state(&w, &live);
        return way;
    };
    let blocked =
        blocked.unwrap_or_else(|| panic!("{tag}: the put was never refused for its way: {said:?}"));
    eprintln!("{tag}: after the lift: {seen:?}");
    // Until #8719 lands, the wait's event is not one an activity's members are told wherever they stand: a member
    // reads the reason from the build's node. This line goes with that change.
    assert!(!replica::activity::TO_MEMBERS.contains(&"souls:member-waiting"));
    match blocker {
        Blocker::Thing => {
            assert!(left && !fitted);
            assert_eq!(looked(live.tree()), Some(blocked));
            assert_eq!(in_slot(live.tree(), site, target), None);
            // Nothing was moved to make room: the thing is where the creator put it.
            assert_eq!(where_is(&w, thing.unwrap()).0, Some(w.ground));
            replayed_state(&w, &live);
            // A restart with the field set. What the node says afterwards is what the world said after it started
            // again (the same reason, found again, or none): the world says one or the other within a minute.
            let before = logged_all(&w).len();
            let asked = crew.each_ref().map(|h| h.sequence);
            drop((crew, opener, stranger_hand, server));
            CLOCKS.lock().unwrap().remove(&w.dir);
            CLOCKED.lock().unwrap().remove(&socket);
            let server = serve_with(&w, &d.join("r"), None);
            server.line("listening ", 120);
            let started = std::time::Instant::now();
            let mut again: Option<Option<Wait>> = None;
            let mut settled = 0;
            while settled < 8 {
                assert!(
                    started.elapsed() < Duration::from_secs(60),
                    "{tag}: a minute after the restart the wait was neither said again nor emptied: {:?}",
                    looked(served_copy(&w).0.tree())
                );
                std::thread::sleep(Duration::from_millis(250));
                for part in &logged_all(&w)[before..] {
                    for e in &part.effects {
                        for event in e.events.iter().flatten() {
                            if event.name.as_str() == "souls:member-waiting"
                                && e.envelope.node == parent
                            {
                                let wait = wait_of(&event.fields);
                                again = Some((!wait.name.is_empty()).then_some(wait));
                            }
                        }
                    }
                }
                settled += usize::from(again.is_some());
            }
            eprintln!("{tag}: after the restart: {again:?}");
            assert_eq!(looked(served_copy(&w).0.tree()), again.unwrap());
            // Then every member leaves. Once none is left, the build is gone from the world or its node says no wait.
            let mut hands = Vec::new();
            for (n, sequence) in asked.into_iter().enumerate() {
                let mut hand = Hand::new(&d.join("r"), &w, w.souls[n]);
                hand.sequence = sequence;
                hand.send("activity:leave", parent, BTreeMap::new());
                hands.push(hand);
            }
            let build = || {
                let live = served_copy(&w).0;
                let tree = live.tree();
                tree.handle(parent)
                    .map(|_| (joined(tree).len(), looked(tree)))
            };
            let from = std::time::Instant::now();
            while build().is_some_and(|(members, _)| members > 0) {
                assert!(
                    from.elapsed() < Duration::from_secs(90),
                    "{tag}: every member left: {:?}",
                    build()
                );
                std::thread::sleep(Duration::from_millis(250));
            }
            std::thread::sleep(Duration::from_millis(500));
            let after = build();
            eprintln!("{tag}: after the last member left: {after:?}");
            assert!(
                after.as_ref().is_none_or(|(_, wait)| wait.is_none()),
                "{after:?}"
            );
            return blocked_by.expect("a blocked build").1;
        }
        Blocker::Fixed => {
            assert!(away && fitted, "{said:?}");
            assert_eq!(in_slot(live.tree(), site, target), Some(stock));
        }
        Blocker::Approach => {
            assert!(!fitted);
            assert!(
                looked(live.tree()).is_none_or(|w| w.name != "member.crew-settling"),
                "{blocked:?}"
            );
        }
        Blocker::Body => {
            assert!(away && cleared && fitted, "{said:?}");
            // The field was emptied as the work went on (read with the event that said so, above). The build has
            // since gone on to its next place, and may wait there for stock: never again for this way.
            assert!(
                looked(live.tree()).is_none_or(|w| w.name != "part.way-blocked"),
                "{said:?}"
            );
            assert_eq!(in_slot(live.tree(), site, target), Some(stock));
        }
    }
    replayed_state(&w, &live);
    blocked_by.expect("a blocked build").1
}

/// What the world has said of `build`'s wait in the log's parts from `from` on, each with its world time.
fn waits_since(w: &Seeded, from: usize, build: Id) -> Vec<(i64, Wait)> {
    logged_all(w)[from..]
        .iter()
        .flat_map(|p| p.effects.iter())
        .filter(|e| e.envelope.node == build)
        .flat_map(|e| {
            let words = e.events.iter().flatten();
            words
                .filter(|v| v.name.as_str() == "souls:member-waiting")
                .map(|v| (e.envelope.at, wait_of(&v.fields)))
        })
        .collect()
}

/// Soul `n` (0-based) wears a body 700 mm tall, from the ordinary body catalogue: it walks under a part held at the
/// hands, where a set-down would still bury it.
fn short_soul(w: &Seeded, n: usize) {
    let bodies = format!(
        r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"short","hash":"{}","size":"standard","height":700,"hover":0}}]}}"#,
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
    let json::Value::Arr(row) = &mut rows[n] else {
        panic!("a soul's row")
    };
    assert_eq!(row.len(), 3);
    row.push(json::Value::s("short"));
    std::fs::write(file, meta.to_json()).unwrap();
}

/// A thing the size of the pallet of crates that no crew can carry: it has no grip, no take and no carrying crew.
const BLOCK: &str = r#"{"format": "souls-entry/1", "kind": "yard:block", "owner": "thing",
  "geometry": {"bounds_mm": [1000, 1100, 1200]},
  "motion": {"how": "fixed"}, "loose": {"ever": true}, "text": {"card": "card"}, "card": {"text": "card"}}"#;

/// A later edit by the creator who staged the world (`place` used the first sequences).
fn edit_more(w: &Seeded, socket: &Path, author: (Id, Actor), ops: &[Op]) {
    let mut maker = connect_socket(socket);
    maker
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut basis = 0;
    for seq in 100..=120 {
        let bytes = edit_batch_intent(w, author.1, seq, basis, ops.to_vec());
        maker
            .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        maker.write_all(&bytes).unwrap();
        clock_sent(&maker, clock_of(&w.dir).as_ref(), author.0, seq);
        let got = socket_end(&mut maker);
        if got.reason == "edit.stale" {
            basis = got.version;
            continue;
        }
        assert_eq!(got.kind, 1, "a later edit {got:?}");
        return;
    }
    panic!("stale creator edits")
}

/// A replay of the log stands where the world does (K18): the zone's state hash worked out from the replayed tree,
/// the wait's field in it, and the bodies as the log's ticks last had them, is the one the world wrote with its last
/// tick.
fn replayed_state(w: &Seeded, live: &replica::apply::Replica) {
    let rows = logged_all(w);
    let mut poses = BTreeMap::new();
    let mut said = None;
    for part in &rows {
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (id, p, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                poses.insert(id, p);
            }
        }
        if let Some(Value::Bytes(state)) = part.rest.get(&answers::STATE) {
            said = Some(state.clone());
        }
    }
    let poses: Vec<_> = poses.into_iter().collect();
    let tree = live
        .tree()
        .state_hashes_whole()
        .expect("the replayed tree's hashes");
    let replayed = answers::state_hash(&tree, &poses);
    assert_eq!(
        Some(replayed.to_vec()),
        said,
        "the replay's state is the world's: {} bodies",
        poses.len()
    );
}
