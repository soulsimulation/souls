//! A join starts a build and authorizes its member's walk. The plan still has its bearing places.
use super::member_steps::{at_child, set, work};
use super::member_unloaded::{flat, step_points};
use super::*;
use replica::effects::Cause;
use sim::activity::F_MEMBER_SCOPE;

struct Build {
    w: Seeded,
    _server: Served,
    setup: Hand,
    hands: [Hand; 2],
    activity: Id,
    part: Id,
    joins: [(Id, Cause); 2],
}

fn frame_world(d: &Path) -> String {
    let (facts, _) = yard_world(d);
    let mut facts = json::parse(&facts).unwrap();
    let json::Value::Obj(top) = &mut facts else {
        panic!("facts")
    };
    let json::Value::Arr(things) = &mut top.iter_mut().find(|(k, _)| k == "things").unwrap().1
    else {
        panic!("things")
    };
    // Move one standing frame, complete with its two posts, off the yard stand and onto the open site.
    let frame = things
        .iter_mut()
        .find(|t| t.get("id").and_then(json::Value::str) == Some("yard-frame-1"))
        .unwrap();
    let json::Value::Obj(o) = frame else {
        panic!("frame")
    };
    o.retain(|(k, _)| k != "slot");
    set(frame, "parent", json::Value::Null);
    set(frame, "pose", json::parse("[65000,0,-25500,0]").unwrap());
    facts.to_json()
}

fn joined(tag: &str, shade: bool, ground: bool) -> Build {
    setup(tag, shade, ground, 1, (64, -31))
}
fn setup(tag: &str, shade: bool, ground: bool, most: i64, start: (i64, i64)) -> Build {
    setup_stock(tag, shade, ground, most, start, false)
}
fn setup_stock(
    tag: &str,
    shade: bool,
    ground: bool,
    most: i64,
    start: (i64, i64),
    only_bents: bool,
) -> Build {
    let d = scratch(tag);
    let (facts, file, site, stock) = if shade {
        (
            super::shade::shade_world(&d, true).0,
            "shade_site.json",
            "shade-site",
            "timber-bent-1",
        )
    } else {
        (frame_world(&d), "rack_bay.json", "site-bay", "yard-frame-1")
    };
    // Keep the outward sweep clear of loose parts. The third member supplies
    // the obstruction and walks away under their own command.
    let facts = if only_bents {
        let mut f = json::parse(&facts).unwrap();
        let json::Value::Obj(top) = &mut f else {
            panic!("facts")
        };
        let json::Value::Arr(things) = &mut top.iter_mut().find(|(k, _)| k == "things").unwrap().1
        else {
            panic!("things")
        };
        things.retain(|t| {
            !matches!(
                t.get("id").and_then(json::Value::str),
                Some("timber-rail-1" | "timber-rail-2" | "shade-cloth")
            )
        });
        f.to_json()
    } else {
        facts
    };
    let entries = d.join("entries");
    let carry = entries.join("carry.json");
    let mut e = json::parse(&std::fs::read_to_string(&carry).unwrap()).unwrap();
    work(&mut e, "assembly");
    std::fs::write(carry, e.to_json()).unwrap();
    let plan = entries.join(file);
    let mut e = json::parse(&std::fs::read_to_string(&plan).unwrap()).unwrap();
    set(
        &mut e,
        "children",
        json::parse(&format!(
            r#"{{"build":{{"kind":"mars:carry_activity","most":{most}}}}}"#
        ))
        .unwrap(),
    );
    std::fs::write(plan, e.to_json()).unwrap();
    let w = seed_entries(&d, &facts, 3, start, Some(&entries));
    let socket = d.join("s");
    let server = serve_clocked(&w, &socket);
    server.line("listening ", 120);
    let nodes = import_eden::load(&facts).unwrap().nodes;
    let parent = if ground { w.ground } else { nodes[site] };
    let mut setup = Hand::new(&socket, &w, w.souls[2]);
    let p = setup.act(
        "activity:propose",
        parent,
        BTreeMap::from([(1, pinned_activity(&w, "mars:carry_activity"))]),
    );
    assert_eq!(p.kind, 1, "propose {p:?}");
    let activity = created_by(&w, &p.entries, "mars:carry_activity@");
    let mut hands = [0, 1].map(|i| Hand::new(&socket, &w, w.souls[i]));
    let joins = hands.each_mut().map(|h| {
        let g = h.act("activity:join", activity, BTreeMap::new());
        assert_eq!(g.kind, 1, "join {g:?}");
        assert_eq!(h.sequence, 1);
        let cause = logged(&w)
            .iter()
            .flat_map(|p| &p.effects)
            .find(|e| {
                g.entries.contains(&e.envelope.sequence)
                    && e.envelope.node == activity
                    && e.events
                        .iter()
                        .flatten()
                        .any(|v| v.name.as_str() == "souls:activity-joined")
            })
            .expect("each Soul's join")
            .envelope
            .cause;
        assert!(matches!(cause, Cause::Intent(_)));
        if h.soul == w.souls[0] {
            pass(&w, Duration::from_millis(500));
            let (copy, _) = served_copy(&w);
            let t = copy.tree();
            let n = t.node(t.handle(activity).unwrap()).unwrap();
            assert!(
                !n.fields().contains_key(&F_MEMBER_SCOPE),
                "the other role is still empty"
            );
            assert!(step_points(&w, body_of(&w, h.soul)).is_empty());
        }
        (body_of(&w, h.soul), cause)
    });
    assert_ne!(joins[0].1, joins[1].1);
    Build {
        w,
        _server: server,
        setup,
        hands,
        activity,
        part: nodes[stock],
        joins,
    }
}

impl Build {
    fn check_walks(&self) {
        let w = &self.w;
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        let fields = t.node(t.handle(self.activity).unwrap()).unwrap().fields();
        assert_eq!(fields.get(&F_MEMBER_SCOPE), Some(&Value::Uint(1)));
        let mut starts = 0;
        let mut walked = [false; 2];
        for e in logged(w).iter().flat_map(|p| &p.effects) {
            for event in e.events.iter().flatten() {
                match event.name.as_str() {
                    "souls:activity-started" if e.envelope.node == self.activity => {
                        starts += 1;
                        assert_eq!(e.envelope.cause, self.joins[0].1);
                        assert_eq!(e.envelope.actor, Actor::Soul(self.hands[0].soul));
                    }
                    "souls:member-step" => {
                        assert_eq!(starts, 1, "the scope starts before its walks");
                        assert_eq!(event.fields[&1], self.activity.to_value());
                        let i = self
                            .joins
                            .iter()
                            .position(|(b, _)| b.to_value() == event.fields[&2])
                            .unwrap();
                        assert_eq!(
                            event.fields[&3],
                            Value::Text(Name::new("souls:walk").unwrap())
                        );
                        assert_eq!(event.fields[&4], w.ground.to_value());
                        assert_eq!(e.envelope.cause, self.joins[i].1);
                        assert_eq!(e.envelope.actor, Actor::Soul(self.hands[i].soul));
                        walked[i] = true;
                    }
                    _ => {}
                }
            }
        }
        assert_eq!(starts, 1);
        assert_eq!(walked, [true, true]);
    }
}

fn reach(b: Build, half_width: i64) {
    let w = &b.w;
    let (parent, slot, at) = where_is(w, b.part);
    assert_eq!((parent, slot), (Some(w.ground), None));
    let before = b.joins.map(|(body, _)| body_at(w, body));
    let child = at_child(w, b.activity, 12);
    b.check_walks();
    let span = half_width + sim::activity::carry::grips::HOLD_STAND;
    let stations = b
        .joins
        .map(|(body, _)| *step_points(w, body).last().expect("published destination"));
    assert_ne!(stations[0].x, stations[1].x);
    for i in 0..2 {
        let goal = stations[i];
        assert_eq!(
            ((goal.x - at.x).abs(), goal.z),
            (span, at.z),
            "beside a post"
        );
        assert!(flat(before[i], goal) > M, "starts off its station");
        let feet = body_at(w, b.joins[i].0);
        assert!(
            flat(feet, goal) <= worldd::bodies::ON_PLACE,
            "{feet:?} did not reach {goal:?}"
        );
        assert_eq!(b.hands[i].sequence, 1);
    }
    seated(&b, child, if half_width == 609_500 { 2 } else { 1 });
}

#[test]
fn member_frame() {
    reach(joined("ms-frame", false, false), 609_500);
}

#[test]
fn shade_bent_started_and_walked_to_under_the_joins() {
    reach(joined("ms-bent", true, false), 900_000);
}

#[test]
fn an_ordinary_two_soul_carry_on_open_ground_is_never_a_build_root() {
    let mut b = joined("ms-carry", false, true);
    pass(&b.w, Duration::from_secs(2));
    let g = b.hands[0].act("activity:start", b.activity, BTreeMap::new());
    assert_eq!(g.kind, 1, "only its member starts this carry {g:?}");
    pass(&b.w, Duration::from_secs(2));
    let (copy, _) = served_copy(&b.w);
    let t = copy.tree();
    let n = t.node(t.handle(b.activity).unwrap()).unwrap();
    assert_eq!(n.parent(), Some(b.w.ground));
    assert_eq!(tree_members(&b.w, b.activity), Some(2));
    assert!(!n.fields().contains_key(&F_MEMBER_SCOPE));
    assert!(
        !logged(&b.w)
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .any(|v| v.name.as_str() == "souls:member-step")
    );
}

#[test]
fn leaving_a_build_ends_the_walk_and_its_authority() {
    let mut b = joined("ms-leave-build", false, false);
    let w = &b.w;
    pass(w, Duration::from_millis(500));
    b.check_walks();
    let (body, join) = b.joins[0];
    let goal = step_points(w, body)[0];
    let g = b.hands[0].act("activity:leave", b.activity, BTreeMap::new());
    assert_eq!(g.kind, 1, "leave {g:?}");
    let end = *g.entries.iter().max().expect("accepted leave");
    pass(w, Duration::from_secs(1));
    let stopped = body_at(w, body);
    assert!(flat(stopped, goal) > M, "left in mid-walk");
    pass(w, Duration::from_secs(10));
    assert_eq!(body_at(w, body), stopped, "the member stays where it left");
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    assert!(
        !t.links_at(body)
            .iter()
            .any(|e| t.ty(e).as_str() == replica::activity::MEMBER)
    );
    for e in logged(w)
        .iter()
        .flat_map(|p| &p.effects)
        .filter(|e| e.envelope.sequence > end)
    {
        for event in e.events.iter().flatten() {
            if event.name.as_str() == "souls:member-step" {
                assert_ne!(e.envelope.cause, join);
                assert_ne!(event.fields[&2], body.to_value());
            }
            assert_ne!(event.name.as_str(), sim::activity::carry::grips::GRIPS);
        }
    }
    assert_eq!(where_is(w, b.part).0, Some(w.ground));
    let waits = || {
        logged(w)
            .iter()
            .flat_map(|p| &p.effects)
            .filter(|e| e.envelope.node == b.activity)
            .flat_map(|e| e.events.iter().flatten())
            .filter(|v| v.name.as_str() == "souls:member-waiting")
            .map(|v| v.fields[&2].clone())
            .collect::<Vec<_>>()
    };
    let missing = Value::Bytes(b"member.crew-missing".to_vec());
    assert_eq!(waits(), vec![missing.clone()], "the pause is reported once");
    let again = b.hands[0].act("activity:join", b.activity, BTreeMap::new());
    assert_eq!(
        again.kind, 1,
        "the missing role can be filled again {again:?}"
    );
    at_child(w, b.activity, 12);
    assert_eq!(
        waits(),
        vec![missing, Value::Bytes(vec![])],
        "the pause clears once"
    );
    let log = logged(w);
    let new = log
        .iter()
        .flat_map(|p| &p.effects)
        .find(|e| again.entries.contains(&e.envelope.sequence) && e.envelope.node == b.activity)
        .unwrap()
        .envelope
        .cause;
    assert_ne!(join, new);
    let resumed: Vec<_> = log
        .iter()
        .flat_map(|p| &p.effects)
        .filter(|e| {
            e.envelope.sequence > end
                && e.events.iter().flatten().any(|v| {
                    v.name.as_str() == "souls:member-step" && v.fields[&2] == body.to_value()
                })
        })
        .map(|e| e.envelope.cause)
        .collect();
    assert_eq!(resumed, vec![new], "the rejoin alone resumes a walk");
    assert!(
        flat(body_at(w, body), *step_points(w, body).last().unwrap()) <= worldd::bodies::ON_PLACE
    );
}

#[test]
fn a_second_scope_cannot_walk_the_first_crew_off_its_stations() {
    let mut b = setup("ms-two", false, false, 2, (64, -31));
    let w = &b.w;
    let parent = where_is(w, b.activity).0.unwrap();
    let p = b.setup.act(
        "activity:propose",
        parent,
        BTreeMap::from([(1, pinned_activity(w, "mars:carry_activity"))]),
    );
    assert_eq!(p.kind, 1, "another build {p:?}");
    let other = created_by(w, &p.entries, "mars:carry_activity@");
    at_child(w, b.activity, 10);
    for h in b.hands.iter_mut().rev() {
        let j = h.act("activity:join", other, BTreeMap::new());
        assert_eq!(j.kind, 1, "join in reverse order {j:?}");
    }
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let n = t.node(t.handle(other).unwrap()).unwrap();
    assert_eq!(n.parent(), Some(parent));
    for (body, _) in b.joins {
        let points = step_points(w, body);
        assert_eq!(points.len(), 1, "no walk to exchange ends {points:?}");
        assert!(flat(body_at(w, body), points[0]) <= worldd::bodies::ON_PLACE);
    }
    // A carry may now leave the pickup stations, but only under the first joins.
    pass(w, Duration::from_secs(16));
    assert_eq!(tree_members(w, other), Some(2));
    for e in logged(w).iter().flat_map(|p| &p.effects) {
        for v in e.events.iter().flatten() {
            if v.name.as_str() == "souls:member-step" {
                assert_ne!(v.fields[&1], other.to_value());
                let (_, join) = b
                    .joins
                    .iter()
                    .find(|(id, _)| id.to_value() == v.fields[&2])
                    .unwrap();
                assert_eq!(e.envelope.cause, *join);
            }
        }
    }
}

#[test]
fn a_members_own_walk_runs_to_its_end() {
    let mut b = setup("ms-ordinary", false, false, 1, (60, -28));
    let w = &b.w;
    pass(w, Duration::from_millis(250));
    let goals = b.joins.map(|(body, _)| step_points(w, body)[0]);
    let from = world_tick(w);
    let i = loop {
        let left = [0, 1].map(|i| flat(body_at(w, b.joins[i].0), goals[i]));
        if let Some(i) =
            (0..2).find(|i| left[*i] > 500_000 && left[1 - *i] <= skills::route::ON_SPOT)
        {
            break i;
        }
        assert!(
            world_since(w, from) < Duration::from_secs(12),
            "one is still walking {left:?}"
        );
        pass(w, Duration::from_millis(100));
    };
    pass(w, Duration::from_millis(250));
    assert!(
        flat(body_at(w, b.joins[i].0), goals[i]) > worldd::bodies::ON_PLACE,
        "a walk is still under way"
    );
    let h = &mut b.hands[i];
    let goal = v3(59 * M, 0, -34 * M);
    h.crew = None;
    h.walk_to(w.ground, goal);
    let got = socket_end(&mut h.s);
    assert_eq!(got.kind, 1, "the member's own walk finishes {got:?}");
    assert!(flat(body_at(w, b.joins[i].0), goal) <= worldd::bodies::ON_PLACE);
}

#[test]
fn a_leave_and_rejoin_in_one_tick_replace_the_old_walk() {
    let mut b = joined("ms-rejoin", false, false);
    let w = &b.w;
    pass(w, Duration::from_millis(500));
    let h = &mut b.hands[1];
    h.send("activity:leave", b.activity, BTreeMap::new());
    h.send("activity:join", b.activity, BTreeMap::new());
    let left = socket_end(&mut h.s);
    let rejoined = socket_end(&mut h.s);
    assert_eq!(
        (left.kind, rejoined.kind),
        (1, 1),
        "leave and return {left:?} {rejoined:?}"
    );
    at_child(w, b.activity, 10);
    let log = logged(w);
    let changed = |answer: &Got| {
        log.iter()
            .enumerate()
            .find_map(|(tick, p)| {
                p.effects
                    .iter()
                    .find(|e| {
                        answer.entries.contains(&e.envelope.sequence)
                            && e.envelope.node == b.activity
                    })
                    .map(|e| (tick, e.envelope.cause))
            })
            .unwrap()
    };
    let (tick, cause) = changed(&rejoined);
    assert_eq!(changed(&left).0, tick, "both in the same tick");
    let (body, prior) = b.joins[1];
    assert_ne!(prior, cause);
    let walks: Vec<_> =
        log.iter()
            .flat_map(|p| &p.effects)
            .filter(|e| {
                e.events.iter().flatten().any(|v| {
                    v.name.as_str() == "souls:member-step" && v.fields[&2] == body.to_value()
                })
            })
            .map(|e| e.envelope.cause)
            .collect();
    assert_eq!(walks, vec![prior, cause]);
}

#[test]
fn shipped_part_revisions_declare_public_station_distances() {
    use replica::rules::json::{Value as Json, parse};
    use worldd::engine::Stated;
    for (file, d) in [
        ("deck_beam", 850),
        ("plywood_sheet", 1264),
        ("rack_upright_12ft", 1860),
        ("stair_flight", 1595),
        ("two_by_four", 1082),
    ] {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../content/kinds/construction");
        let bytes = std::fs::read_to_string(root.join(format!("{file}.json"))).unwrap();
        let entry = parse(&bytes).unwrap();
        let text = replica::kinds::entry::entry_to_kind(&bytes).unwrap();
        let mut kinds = replica::kinds::Kinds::default();
        let names = kinds.load(&[(file, text.as_str())]);
        assert!(kinds.refused().is_empty(), "{:?}", kinds.refused());
        let full = &names[0];
        let kind = kinds.get(full.as_str()).unwrap();
        let k = entry.get("kind").and_then(Json::str).unwrap().to_owned();
        let entries = Json::Obj(vec![(k.clone(), entry)]);
        let stated = Stated::read(&entries);
        assert!(stated.unread().is_empty());
        let check = |n, name, value| {
            let f = &kind.state[&n];
            assert_eq!(f.name.as_str(), name);
            assert_eq!(f.default, Value::Uint(value));
            assert_eq!(f.audience.as_str(), "everyone");
            assert_eq!(f.unit.as_ref().unwrap().as_str(), "mm");
        };
        check(62, "member_stand_mm", d);
        if file == "rack_upright_12ft" {
            check(63, "member_raise_foot_mm", 60);
        }
        if file == "deck_beam" {
            check(64, "member_across_mm", 450);
        }
    }
}

fn seated(b: &Build, child: Id, required_holders: usize) {
    use sim::activity::carry::grips;
    let w = &b.w;
    let plan = where_is(w, b.activity).0.unwrap();
    let (_, holders) = grips_said(w, child, |p, h| {
        p == grips::HELD && h.len() == required_holders
    });
    let (copy, _) = served_copy(w);
    let tree = copy.tree();
    assert_eq!(worldd::assembly::in_slot(tree, plan, 1), Some(b.part));
    assert_eq!(where_is(w, child).0, Some(b.part));
    assert_eq!(worldd::engine::holds_on(tree, child).unwrap().load, b.part);
    let bodies = b.joins.map(|j| j.0);
    assert!(holders.iter().all(|x| bodies.contains(x)));
    assert_eq!(tree_members(w, child), Some(required_holders));
    assert!(b.hands.iter().all(|h| h.sequence == 1));
    let by = (Actor::Soul(b.hands[0].soul), b.joins[0].1);
    let (phases, crew) = super::member_steps::tracks(w, b.part, by);
    assert_eq!(crew, child);
    assert_eq!(phases, ["souls:lift", "souls:fit", "souls:fitted"]);
    assert_eq!(crews_on(w, b.part), (1, 0));
}

#[test]
fn a_held_support_keeps_its_role_while_free_members_take_the_next_job() {
    held_bent("ms-spare", false);
}

#[test]
fn a_blocked_support_leave_stops_the_next_job_until_clear() {
    held_bent("ms-block", true);
}

fn held_bent(tag: &str, leaving: bool) {
    use worldd::engine::steps::{F_MEMBER_ACTIVITY, pending_member_leave_answers};
    let mut b = setup_stock(tag, true, false, 1, (64, -31), true);
    let w = &b.w;
    let (parent, part) = (b.activity, b.part);
    let site = where_is(w, parent).0.unwrap();
    let children = || {
        let (copy, _) = served_copy(w);
        let t = copy.tree();
        t.children(t.handle(w.ground).unwrap())
            .unwrap()
            .iter()
            .filter_map(|h| t.node(*h))
            .filter(|n| n.fields().get(&F_MEMBER_ACTIVITY) == Some(&parent.to_value()))
            .map(|n| n.id())
            .collect::<Vec<_>>()
    };
    let from = world_tick(w);
    while !logged(w).iter().flat_map(|p| &p.effects).any(|e| {
        e.envelope.node != parent
            && e.events
                .iter()
                .flatten()
                .any(|v| v.name.as_str() == "souls:activity-started")
    }) {
        assert!(world_since(w, from) < Duration::from_secs(12));
        pass(w, Duration::from_millis(50));
    }
    let [child]: [_; 1] = children().try_into().unwrap();
    let ok = |got: Got| assert_eq!(got.kind, 1, "{got:?}");
    ok(b.hands[0].act("part:take", child, BTreeMap::from([(1, part.to_value())])));
    ok(b.hands[0].act(
        "part:put",
        child,
        BTreeMap::from([(1, site.to_value()), (2, Value::Uint(1))]),
    ));
    ok(b.hands[0].act("activity:leave", child, BTreeMap::new()));
    assert_eq!(where_is(w, part).0, Some(site));
    assert_eq!(tree_members(w, child), Some(1));

    let walk = |h: &mut Hand, x: i64, z: i64| {
        h.crew = None;
        h.walk_to(w.ground, v3(x * 1000, 0, z * 1000));
        ok(socket_end(&mut h.s))
    };
    walk(&mut b.setup, 65_000, -26_700);
    let n = logged(w).len();
    if leaving {
        b.hands[1].send("activity:leave", child, BTreeMap::new());
        pass(w, Duration::from_millis(50));
    }
    ok(b.setup.act("activity:join", parent, BTreeMap::new()));
    assert_eq!(tree_members(w, parent), Some(3));
    if leaving {
        pass(w, Duration::from_secs(1));
        let pending = || pending_member_leave_answers(served_copy(w).0.tree());
        let [leave]: [_; 1] = pending().try_into().unwrap();
        assert_eq!(leave.request.target, Some(Target::Node(child)));
        assert_eq!(where_is(w, part).0, Some(site));
        assert_eq!(tree_members(w, child), Some(1));
        assert!(children().is_empty());
        let events = logged(w);
        let mut waits = vec![];
        for v in events[n..]
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
        {
            assert_ne!(v.name.as_str(), "souls:member-step");
            if v.name.as_str() == "souls:member-waiting" && v.fields[&1] == child.to_value() {
                let Value::Bytes(detail) = &v.fields[&3] else {
                    panic!("leave detail")
                };
                assert!(
                    String::from_utf8_lossy(detail)
                        .contains(&replica::world_model::show(body_of(w, b.setup.soul)))
                );
                waits.push(v.fields[&2].clone());
            }
        }
        assert_eq!(waits, vec![Value::Bytes(b"laydown.no-room".to_vec())]);
        walk(&mut b.setup, 65_000, -30_500);
        let from = world_tick(w);
        while !pending().is_empty() {
            assert!(world_since(w, from) < Duration::from_secs(4));
            pass(w, Duration::from_millis(50));
        }
        assert!(pending().is_empty());
        ok(socket_end(&mut b.hands[1].s));
        assert_eq!(where_is(w, part).0, Some(w.ground));
        pass(w, Duration::from_secs(1));
        assert!(
            logged(w)[n..]
                .iter()
                .flat_map(|p| &p.effects)
                .flat_map(|e| e.events.iter().flatten())
                .any(|v| v.name.as_str() == "souls:member-step")
        );
    } else {
        let from = world_tick(w);
        while children().is_empty() {
            assert!(world_since(w, from) < Duration::from_secs(10));
            pass(w, Duration::from_millis(50));
        }
        let [next]: [_; 1] = children().try_into().unwrap();
        assert_eq!(tree_members(w, next), Some(2));
        assert_eq!(tree_members(w, child), Some(1));
        assert_eq!(where_is(w, part).0, Some(site));
        assert_eq!(where_is(w, child).0, Some(part));
    }
}

#[test]
fn an_ordinary_follow_still_runs_under_the_order_itself() {
    let (mut c, _) = stand_crew_held("ms-regular", 2, None);
    let (front, back) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let n = logged(&c.w).len();
    let (end, _) = c.led(
        v3(front.x + 3 * M, 0, front.z),
        apart_mm(front, back) * 1000,
    );
    assert_eq!(end.reason, "souls:crew-held-up");
    let mut seen = [false; 2];
    for e in logged(&c.w)[n..]
        .iter()
        .flat_map(|p| &p.effects)
        .filter(|e| e.envelope.node == c.bb)
    {
        for v in e.events.iter().flatten() {
            let i = match v.name.as_str() {
                sim::host::restart::ORDER => 0,
                sim::orders::INPUT => 1,
                _ => continue,
            };
            seen[i] = true;
            let Cause::Intent(id) = e.envelope.cause else {
                panic!("order intent")
            };
            assert_eq!(v.fields[&1], id.to_value());
        }
    }
    assert_eq!(seen, [true; 2]);
}

#[test]
fn a_direct_walk_at_admission_precedes_pickup() {
    let mut b = joined("ms-admit", false, false);
    let w = &b.w;
    at_child(w, b.activity, 12);
    let start = body_at(w, b.joins[0].0);
    let goal = v3(start.x, 0, start.z - 3 * M);
    b.hands[0].walk_to(w.ground, goal);
    let answer = socket_end(&mut b.hands[0].s);
    assert_eq!(answer.kind, 1, "{answer:?}");
    assert!(flat(body_at(w, b.joins[0].0), goal) <= worldd::bodies::ON_PLACE);
    assert_eq!(where_is(w, b.part).0, Some(w.ground));
}
