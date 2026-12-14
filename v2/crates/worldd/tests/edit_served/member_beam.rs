// Fixture setup ends before the first parent join. No member command supplies a construction step.
use super::super::{
    member_steps::{set, work},
    member_unloaded::step_points,
};
use super::*;
use replica::activity::{Node, State};
use sim::activity::carry::{F_GOAL, F_LOAD};
use worldd::engine::steps::F_MEMBER_ACTIVITY;

fn supported(tag: &str, shade: bool) -> (Yard, Id, Id, u64) {
    let d = scratch(tag);
    let (facts, slots) = if shade {
        super::super::shade::shade_world(&d, true)
    } else {
        deck_world(&d)
    };
    let (site, file, stock, place) = if shade {
        ("shade-site", "shade_site", "timber-rail-1", "rail_l")
    } else {
        ("deck-bay", "deck_bay", "deck-beam-low-l", "beam_low_l")
    };
    let entries = d.join("entries");
    for name in ["carry", file] {
        let path = entries.join(format!("{name}.json"));
        let mut e = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        if name == "carry" {
            work(&mut e, "assembly");
        } else {
            set(
                &mut e,
                "children",
                json::parse(r#"{"build":{"kind":"mars:carry_activity","most":1}}"#).unwrap(),
            );
        }
        std::fs::write(path, e.to_json()).unwrap();
    }
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let mut facts = json::parse(&facts).unwrap();
    let json::Value::Obj(top) = &mut facts else {
        panic!("facts")
    };
    let json::Value::Arr(things) = &mut top.iter_mut().find(|(k, _)| k == "things").unwrap().1
    else {
        panic!("things")
    };
    things.retain(|t| {
        let id = t.get("id").and_then(json::Value::str).unwrap_or("");
        id == stock || !(id.starts_with("deck-beam-") || id.starts_with("timber-rail-"))
    });
    let material = things
        .iter_mut()
        .find(|t| t.get("id").and_then(json::Value::str) == Some(stock))
        .unwrap();
    set(
        material,
        "pose",
        json::parse(&format!("[{},0,{z},0]", x - 4_000)).unwrap(),
    );
    let facts = facts.to_json();
    let nodes = served_nodes(&d, &facts);
    let w = seed_entries(
        &d,
        &facts,
        7,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&entries),
    );
    let socket = d.join("s");
    let server = serve_clocked(&w, &socket);
    server.line("listening ", 120);
    let hands = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let mut y = Yard {
        w,
        _s: server,
        hands,
        slots,
        nodes,
        x,
        z,
    };
    if shade {
        for (n, a, b, dz, slot) in [(1, 1, 2, -1_500, "bent_a"), (2, 3, 4, 1_500, "bent_b")] {
            y.walk(&[(a, (1_350, dz)), (b, (-1_350, dz))], "beside the posts");
            let crew = y.crew(a, &[b]);
            let bent = y.id(&format!("timber-bent-{n}"));
            y.ok(a, "part:take", crew, Yard::part(bent), "hold the bent");
            let put = BTreeMap::from([(1, y.id(site).to_value()), (2, Value::Uint(y.slots[slot]))]);
            y.ok(a, "part:put", crew, put, "seat the bent");
            y.leave(b, crew);
            y.walk(&[(b, (-2_500, 3 * dz))], "clear the approach");
        }
    } else {
        y.frames_held();
    }
    let facts = (y.id(site), y.id(stock), y.slots[place]);
    (y, facts.0, facts.1, facts.2)
}

fn one_part(tag: &str, shade: bool) -> (Yard, Id, Id, Id, Id, u64) {
    let (mut y, site, stock, slot) = supported(tag, shade);
    let kind = pinned_activity(&y.w, "mars:carry_activity");
    let proposed = y.hands[6].act("activity:propose", site, BTreeMap::from([(1, kind)]));
    assert_eq!(proposed.kind, 1, "{proposed:?}");
    let parent = created_by(&y.w, &proposed.entries, "mars:carry_activity@");
    for i in [0, 5] {
        y.ok(i, "activity:join", parent, BTreeMap::new(), "joined");
    }
    pass(&y.w, Duration::from_secs(14));
    let (copy, _) = served_copy(&y.w);
    let tree = copy.tree();
    let root = tree.node(tree.handle(parent).unwrap()).unwrap();
    let members = Node::from_fields(root.fields()).unwrap();
    assert_eq!(members.state, State::Started);
    assert_eq!(members.members.len(), 2);
    let supports = if shade {
        [("timber-bent-1", "bent_a"), ("timber-bent-2", "bent_b")]
    } else {
        [("deck-frame-1", "upright_a"), ("deck-frame-2", "upright_b")]
    };
    for (part, place) in supports {
        let (on, at, _) = where_is(&y.w, y.id(part));
        assert_eq!((on, at), (Some(site), Some(y.slots[place])));
        assert_eq!(crews_on(&y.w, y.id(part)), (1, 0), "an actual holder");
    }
    let Value::Map(waits) = waits_of(&y.w, site).expect("assembly waits") else {
        panic!("waits map")
    };
    assert_eq!(waits[&slot], Value::Array(vec![]));
    let (on, at, center) = where_is(&y.w, stock);
    assert_eq!((on, at), (Some(y.w.ground), None));
    assert_eq!(center, y.at(-4_000, 0));
    let offsets = if shade {
        let entry = json::parse(include_str!(
            "../../../../../content/kinds/carpentry/timber_rail.json"
        ))
        .unwrap();
        let [back, front] = sim::activity::carry::Load::of(&entry).unwrap().places();
        [[0, front], [0, back]]
    } else {
        [[-450_000, 850_000], [450_000, -850_000]]
    };
    for ((m, i), [dx, dz]) in members.members.iter().zip([0, 5]).zip(offsets) {
        assert_eq!(m.soul, y.hands[i].soul);
        assert_eq!(y.hands[i].sequence, 1);
        let step = *step_points(&y.w, m.body).last().expect("member's own walk");
        let feet = body_at(&y.w, m.body);
        assert_eq!(step, Vec3::new(center.x + dx, 0, center.z + dz));
        assert_eq!(feet, step, "exact working place");
        assert!(logged(&y.w).iter().flat_map(|p| &p.effects).any(|e| {
            e.envelope.cause == replica::effects::Cause::Intent(m.intent)
                && e.envelope.actor == Actor::Soul(m.soul)
                && e.events.iter().flatten().any(|ev| {
                    ev.name.as_str() == "souls:member-step"
                        && ev.fields.get(&1) == Some(&parent.to_value())
                        && ev.fields.get(&2) == Some(&m.body.to_value())
                })
        }));
    }
    let children: Vec<_> = tree
        .children(tree.handle(y.w.ground).unwrap())
        .unwrap()
        .iter()
        .filter_map(|h| tree.node(*h))
        .filter(|n| n.fields().get(&F_MEMBER_ACTIVITY) == Some(&parent.to_value()))
        .collect();
    assert_eq!(children.len(), 1);
    let child = &children[0];
    let crew = Node::from_fields(child.fields()).unwrap();
    assert_eq!(crew.state, State::Started);
    assert_eq!(crew.members.len(), 2);
    assert_eq!(
        child.fields()[&F_GOAL],
        Value::Array(vec![site.to_value(), Value::Uint(slot)])
    );
    assert_eq!(
        child.fields()[&F_LOAD],
        Value::Array(vec![stock.to_value()])
    );
    for (p, m) in members.members.iter().zip(&crew.members) {
        assert_eq!((p.soul, p.body, p.intent), (m.soul, m.body, m.intent));
    }
    (y, parent, child.id(), site, stock, slot)
}

#[test]
fn member_beam() {
    let (mut y, parent, child, ..) = one_part("member-beam", false);
    y.leave(0, parent);
    y.leave(5, parent);
    let (copy, _) = served_copy(&y.w);
    assert!(copy.tree().handle(child).is_none() && copy.tree().handle(parent).is_none());
}

#[test]
fn member_shade_rail_on_held_bents() {
    let (mut y, parent, child, ..) = one_part("member-rail", true);
    y.leave(0, child);
    for verb in ["activity:join", "activity:accept"] {
        let got = y.hands[6].act(verb, child, BTreeMap::new());
        assert_eq!(got.reason, "member.join-parent", "{got:?}");
        assert_eq!(tree_members(&y.w, child), Some(1));
    }
    assert_eq!(tree_members(&y.w, parent), Some(2));
    y.leave(0, parent);
    y.leave(5, parent);
}

#[test]
fn worker_leaving_the_parent_during_a_lift_keeps_the_parent_request() {
    use worldd::engine::steps::pending_member_leave_answers;
    let (mut y, parent, child, _, stock, _) = one_part("child-leave", false);
    y.ok(0, "part:take", child, Yard::part(stock), "stock taken");
    let body = body_of(&y.w, y.hands[5].soul);
    y.hands[5].send("activity:leave", parent, BTreeMap::new());
    pass(&y.w, Duration::from_millis(50));
    let (copy, _) = served_copy(&y.w);
    let tree = copy.tree();
    let waiting = pending_member_leave_answers(tree);
    assert_eq!(waiting.len(), 1);
    let old = &waiting[0];
    assert_eq!(old.request.target, Some(Target::Node(parent)));
    assert_eq!(old.request.actor, Actor::Soul(y.hands[5].soul));
    assert_eq!(old.request.sequence, y.hands[5].sequence);
    assert_eq!(old.body, body);
    assert_eq!(where_is(&y.w, stock).0, Some(child));
    for a in [parent, child] {
        assert_eq!(tree_members(&y.w, a), Some(2));
    }
    pass(&y.w, Duration::from_secs(4));
    let (copy, _) = served_copy(&y.w);
    assert!(pending_member_leave_answers(copy.tree()).is_empty());
    for a in [parent, child] {
        assert_eq!(tree_members(&y.w, a), Some(1));
    }
    let left = socket_end(&mut y.hands[5].s);
    assert_eq!(left.kind, 1, "{left:?}");
    assert_eq!(where_is(&y.w, stock).0, Some(y.w.ground));
}

#[test]
fn direct_child_leave_waits_for_the_fitting_commit() {
    leave_during_fit("ms-direct", false);
}
#[test]
fn parent_leave_waits_for_the_fitting_commit() {
    leave_during_fit("ms-parent", true);
}
fn leave_during_fit(tag: &str, through_parent: bool) {
    use worldd::engine::steps::pending_member_leave_answers;
    let (mut y, parent, child, site, stock, slot) = one_part(tag, false);
    let target = if through_parent { parent } else { child };
    y.ok(0, "part:take", child, Yard::part(stock), "stock taken");
    pass(&y.w, Duration::from_secs(2));
    // Walk the load closer before asking for the fit. Both the Put and
    // the subsequent Leave must finish under their original requests.
    y.walk(&[(0, (-3_000, 850))], "approach the seat");
    pass(&y.w, Duration::from_secs(1));
    let put = BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slot))]);
    y.hands[0].send("part:put", child, put);
    let w = &y.w;
    pass(w, Duration::from_millis(50));
    assert!(
        logged(w)
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .any(|ev| ev.name.as_str() == "souls:carry-track"
                && ev.fields[&2] == stock.to_value()
                && matches!(&ev.fields[&3],Value::Text(t) if t.as_str()=="souls:fit"))
    );
    let n = logged(w).len();
    let (front, others) = y.hands.split_at_mut(5);
    let h = &mut others[0];
    h.send("activity:leave", target, BTreeMap::new());
    pass(w, Duration::from_millis(50));
    let pending = pending_member_leave_answers(served_copy(w).0.tree());
    assert_eq!(pending.len(), 1);
    let old = &pending[0];
    assert_eq!(old.request.target, Some(Target::Node(target)));
    assert_eq!(old.request.actor, Actor::Soul(h.soul));
    assert_eq!(old.request.sequence, h.sequence);
    assert_eq!(old.body, body_of(w, h.soul));
    assert_eq!(tree_members(w, child), Some(2));
    assert_eq!(tree_members(w, parent), Some(2));
    let left = socket_end(&mut h.s);
    assert_eq!(left.kind, 1, "{left:?}");
    assert_eq!(
        worldd::assembly::in_slot(served_copy(w).0.tree(), site, slot),
        Some(stock)
    );
    let fitted = socket_end(&mut front[0].s);
    assert_eq!(fitted.kind, 1, "{fitted:?}");
    pass(w, Duration::from_secs(2));
    assert_eq!(
        tree_members(w, parent),
        Some(if through_parent { 1 } else { 2 })
    );
    assert!(
        !logged(w)[n..]
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| e.events.iter().flatten())
            .any(|v| v.name.as_str() == "souls:member-step")
    );
    assert!(pending_member_leave_answers(served_copy(w).0.tree()).is_empty());
    assert_eq!(
        logged(w)
            .iter()
            .flat_map(|p| &p.effects)
            .filter(|e| e.envelope.node == target
                && e.envelope.cause == replica::effects::Cause::Intent(old.intent)
                && e.events
                    .iter()
                    .flatten()
                    .any(|v| v.name.as_str() == "souls:activity-left"))
            .count(),
        1
    );
    h.s.set_nonblocking(true).unwrap();
    assert!(matches!(h.s.read(&mut [0]),Err(e) if e.kind()==std::io::ErrorKind::WouldBlock));
}

#[test]
fn a_joined_follow_names_its_own_member_and_keeps_a_distinct_order_id() {
    let (mut y, parent, child, _, stock, _) = one_part("ms-follow", false);
    y.ok(0, "part:take", child, Yard::part(stock), "stock taken");
    pass(&y.w, Duration::from_secs(2));
    let w = &y.w;
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let ms = Node::from_fields(t.node(t.handle(parent).unwrap()).unwrap().fields())
        .unwrap()
        .members;
    let start = body_at(w, ms[1].body);
    let n = logged(w).len();
    y.walk(&[(0, (-5_450, 850))], "the opener leads the working crew");
    let w = &y.w;
    pass(w, Duration::from_secs(1));
    let mut orders = Vec::new();
    let mut inputs = 0;
    for e in logged(w)[n..].iter().flat_map(|p| &p.effects) {
        for ev in e.events.iter().flatten().filter(|v| {
            matches!(
                v.name.as_str(),
                sim::host::restart::ORDER | sim::orders::INPUT
            )
        }) {
            if e.envelope.node == ms[1].body {
                if ev.name.as_str() == sim::host::restart::ORDER {
                    assert_eq!(ev.fields[&3], ms[0].body.to_value());
                    assert!(!orders.contains(&ev.fields[&1]));
                    orders.push(ev.fields[&1].clone());
                } else {
                    assert!(orders.contains(&ev.fields[&1]));
                    inputs += 1;
                }
                assert_eq!(e.envelope.actor, Actor::Soul(ms[1].soul));
                assert_eq!(
                    e.envelope.cause,
                    replica::effects::Cause::Intent(ms[1].intent)
                );
                assert_ne!(ev.fields[&1], ms[1].intent.to_value());
            }
        }
    }
    assert!(inputs > 0);
    assert_ne!(start, body_at(w, ms[1].body));
    assert_eq!(y.hands[5].sequence, 1);
    y.leave(0, child);
    pass(&y.w, Duration::from_secs(1));
    let log = logged(&y.w);
    for id in orders {
        assert_eq!(log[n..].iter().flat_map(|p|&p.effects).flat_map(|e|e.events.iter().flatten()).filter(|v|v.name.as_str()==sim::host::restart::ORDER_ENDED && v.fields[&1]==id).count(),1);
    }
}
