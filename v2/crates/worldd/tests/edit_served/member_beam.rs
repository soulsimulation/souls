// Fixture setup ends before the first parent join. No member command supplies a construction step.
use super::super::{
    member_steps::{at_child, set, work},
    member_unloaded::step_points,
};
use super::member_part::{check as audit, join, phase, reason, until};
use super::*;
use replica::activity::{Node, State};
use sim::activity::carry::{F_GOAL, F_LOAD};
use worldd::engine::steps::F_MEMBER_ACTIVITY;

fn admit_build(entries: &Path, file: &str) {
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
}

fn supported(tag: &str, shade: bool) -> (Yard, Id, Id, u64) {
    supported_with_builder(tag, shade, false)
}

fn supported_with_builder(tag: &str, shade: bool, floating: bool) -> (Yard, Id, Id, u64) {
    supported_with_setup(tag, shade, floating, |_| {})
}

fn supported_with_setup(
    tag: &str,
    shade: bool,
    floating: bool,
    before_frames: impl FnOnce(&mut Yard),
) -> (Yard, Id, Id, u64) {
    supported_for(tag, shade, floating, false, before_frames)
}

fn supported_for(
    tag: &str,
    shade: bool,
    floating: bool,
    right: bool,
    before_frames: impl FnOnce(&mut Yard),
) -> (Yard, Id, Id, u64) {
    supported_sized(tag, shade, floating, right, None, before_frames)
}

/// [`supported_for`], the world given `bodies` as its catalogue of body presets when named (#8486).
fn supported_sized(
    tag: &str,
    shade: bool,
    floating: bool,
    right: bool,
    bodies: Option<&str>,
    before_frames: impl FnOnce(&mut Yard),
) -> (Yard, Id, Id, u64) {
    let d = scratch(tag);
    let (facts, slots) = if shade {
        super::super::shade::shade_world(&d, true)
    } else {
        deck_world(&d)
    };
    let (site, file, stock, place) = if right {
        ("shade-site", "shade_site", "timber-rail-2", "rail_r")
    } else if shade {
        ("shade-site", "shade_site", "timber-rail-1", "rail_l")
    } else {
        ("deck-bay", "deck_bay", "deck-beam-low-l", "beam_low_l")
    };
    let entries = d.join("entries");
    if !right {
        admit_build(&entries, file);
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
    if right {
        things.retain(|t| t.get("id").and_then(json::Value::str) != Some("shade-cloth"));
    } else {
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
    }
    let facts = facts.to_json();
    let nodes = served_nodes(&d, &facts);
    let w = seed_entries(
        &d,
        &facts,
        7,
        ((x - 4_000) / 1000, (z - 5_000) / 1000),
        Some(&entries),
    );
    if let Some(bodies) = bodies {
        std::fs::write(w.dir.join("bodies.json"), bodies).unwrap();
    }
    if floating {
        let hash = "31".repeat(32);
        let bodies = format!(
            r#"{{"format":"souls/bodies/1","bodies":[{{"preset":"hover","hash":"{hash}","size":"standard","height":1450,"hover":1450}}]}}"#
        );
        std::fs::write(w.dir.join("bodies.json"), bodies).unwrap();
        let path = w.dir.join("world.json");
        let mut world = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
        let mut rows = world.get("souls").unwrap().arr().unwrap().to_vec();
        let json::Value::Arr(row) = &mut rows[0] else {
            panic!("first worker")
        };
        assert_eq!(row.len(), 3);
        row.push(json::Value::s("hover"));
        set(&mut world, "souls", json::Value::Arr(rows));
        std::fs::write(path, world.to_json()).unwrap();
    }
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
        before_frames(&mut y);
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
    at_child(&y.w, parent, 14);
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

fn direct_fit(y: &mut Yard, child: Id, site: Id, stock: Id, slot: u64) {
    y.ok(0, "part:take", child, Yard::part(stock), "stock taken");
    // Walk the load closer before asking for the fit. Both the Put and
    // the subsequent Leave must finish under their original requests.
    y.walk(&[(0, (-3_000, 850))], "approach the seat");
    let put = BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slot))]);
    y.hands[0].send("part:put", child, put);
}
#[test]
fn direct_child_leave_waits_for_the_fitting_commit() {
    leave_during_fit("ms-direct", false, true);
}
#[test]
fn parent_leave_waits_for_the_fitting_commit() {
    leave_during_fit("ms-parent", true, true);
}
#[test]
fn child_leave_during_joined_fit() {
    leave_during_fit("ms-auto", false, false);
}
fn leave_during_fit(tag: &str, through_parent: bool, direct: bool) {
    use worldd::engine::steps::pending_member_leave_answers;
    let (mut y, parent, child, site, stock, slot) = one_part(tag, false);
    let target = if through_parent { parent } else { child };
    if direct {
        direct_fit(&mut y, child, site, stock, slot);
    } else {
        until(&y.w, || phase(&y.w, stock, "souls:fit"));
        assert_eq!(y.hands[0].sequence, 1);
    }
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
    if direct {
        let fitted = socket_end(&mut front[0].s);
        assert_eq!(fitted.kind, 1, "{fitted:?}");
    }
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

// The refused distance is a synthetic negative control. A served take at actual stations is the positive.
#[test]
fn rail_stations_leave_both_authored_hands_in_reach() {
    use sim::activity::carry::{Load, grips};
    use worldd::assembly::{Crew, Stood, out_of_reach};
    let bytes = include_str!("../../../../../content/kinds/carpentry/timber_rail.json");
    let entry = json::parse(bytes).unwrap();
    let load = Load::of(&entry).unwrap();
    let grips = grips::grips_of(&entry).unwrap();
    let [back, front] = load.places();
    let station = |i, z| Stood {
        body: Id::new(Scope([8; 16]), i).unwrap(),
        feet: Vec3::new(0, 0, z),
        reach: 2_060_000,
    };
    let crew = Crew {
        load: &load,
        grips: &grips,
        front: station(1, front),
        back: station(2, back),
        sides: &[],
    };
    let mut carriers = crew.carriers(load.held().unwrap()).unwrap();
    assert_eq!(carriers.len(), 2);
    assert!(carriers.iter().all(|c| c.hands.is_some()));
    let held = (
        Vec3::new(0, load.carried, 0),
        Quat::from_yaw_mdeg(-90_000).unwrap(),
    );
    out_of_reach(&carriers, held).unwrap();
    assert_eq!(sim::activity::carry::GRIP_REACH, 700_000);
    let sign = carriers[0].feet.z.signum();
    let inner = carriers[0]
        .hands
        .unwrap()
        .map(|p| held.1.rotate(p).unwrap().z * sign)
        .into_iter()
        .min()
        .unwrap();
    carriers[0].feet.z = sign * (inner + 795_000);
    let r = out_of_reach(&carriers, held).unwrap_err();
    assert_eq!(r.name, "part.grip-out-of-reach");
    assert!(r.detail.contains("795 mm"), "{r:?}");
}

fn frames(y: &Yard) -> [Id; 2] {
    let mut both = [y.id("deck-frame-1"), y.id("deck-frame-2")];
    both.sort();
    both
}
#[test]
fn member_beam_after_joins() {
    let (mut y, parent, child, site, stock, slot) = one_part("ms-beam-fit", false);
    let begin = logged(&y.w).len();
    y.leave(5, child);
    assert_eq!(tree_members(&y.w, child), Some(1));
    y.leave(5, parent);
    pass(&y.w, Duration::from_secs(1));
    assert_eq!(tree_members(&y.w, parent), Some(1));
    assert_eq!(where_is(&y.w, stock).0, Some(y.w.ground));
    assert!(!phase(&y.w, stock, "souls:lift"));
    y.ok(5, "activity:join", parent, BTreeMap::new(), "rejoin");
    let both = frames(&y);
    let job = (parent, site, stock, slot);
    audit(&y, job, &[(0, 1), (5, 4)], &both, 1, begin);
    assert!(served_copy(&y.w).0.tree().handle(child).is_none());
}

#[test]
fn floating_member_takes_and_fits_the_rail_on_its_original_join() {
    let (mut y, site, stock, slot) = supported_with_builder("ms-hover-rail", true, true);
    let parent = join(&mut y, site, &[0, 5], 6);
    let front = body_of(&y.w, y.hands[0].soul);
    assert_eq!(body_at(&y.w, front).y, 1_450_000);
    let mut both = [y.id("timber-bent-1"), y.id("timber-bent-2")];
    both.sort();
    let job = (parent, site, stock, slot);
    audit(&y, job, &[(0, 1), (5, 1)], &both, 1, 0);
    assert_eq!(body_at(&y.w, front).y, 1_450_000);
}

#[test]
fn member_shade_rail_after_joins() {
    let (mut y, site, stock, slot) = supported("ms-rail-fit", true);
    // The first parent member holds a support throughout. Free members take fresh child roles.
    let held = y.hands[1].sequence + 1;
    let parent = join(&mut y, site, &[1, 0, 5], 6);
    let mut both = [y.id("timber-bent-1"), y.id("timber-bent-2")];
    both.sort();
    let job = (parent, site, stock, slot);
    audit(&y, job, &[(0, 1), (5, 1), (1, held)], &both, 1, 0);
    for part in both {
        assert_eq!(
            crews_on(&y.w, part),
            (1, 0),
            "one rail does not free either bent"
        );
    }
}

// Two fresh holders stay with the supports through the first connection.
// The second rail is the only loose part when all four workers join the parent.
#[test]
fn joined_other_rail_with_fresh_holders() {
    let (mut y, site, stock, slot) = supported_for("held-east", true, false, true, |_| {});
    let left = y.id("timber-rail-1");
    let mut both = [y.id("timber-bent-1"), y.id("timber-bent-2")];
    both.sort();
    y.walk(
        &[(2, (-1_350, -1_890)), (4, (-1_350, 1_890))],
        "beside the first rail",
    );
    let c = y.crew(2, &[4]);
    y.ok(2, "part:take", c, Yard::part(left), "take the first rail");
    y.walk(
        &[(2, (-1_750, -1_850)), (4, (-1_750, 1_850))],
        "carry the first rail clear",
    );
    let put = BTreeMap::from([(1, site.to_value()), (2, Value::Uint(y.slots["rail_l"]))]);
    y.ok(2, "part:put", c, put, "seat the first rail");
    y.leave(2, c);
    y.leave(4, c);
    y.walk(
        &[(2, (-2_500, -4_500)), (4, (-2_500, 4_500))],
        "the setup workers stand clear",
    );
    assert_eq!(y.joined(left), both);
    for id in both {
        assert_eq!(crews_on(&y.w, id), (1, 0));
    }
    assert_eq!(
        where_is(&y.w, stock),
        (Some(y.w.ground), None, y.at(1_350, 0))
    );
    let expected = [0, 5, 1, 3].map(|i| (i, y.hands[i].sequence + 1));
    let begin = logged(&y.w).len();
    let parent = join(&mut y, site, &[1, 3, 0, 5], 6);
    audit(&y, (parent, site, stock, slot), &expected, &both, 1, begin);
    assert_eq!(where_is(&y.w, left).1, Some(y.slots["rail_l"]));
    assert_eq!(y.joined(left), both);
}

#[test]
fn idle_parent_member_steps_clear_before_child_beam_lands() {
    use replica::pose::Frame;
    let (mut y, site, stock, slot) = supported("ms-beam-clear", false);
    let inside = |w: &Seeded, at| {
        let (copy, _) = served_copy(w);
        sim::ground::scene::cut_at(
            copy.tree(),
            w.ground,
            stock,
            Frame {
                node: site,
                slot: Some(slot),
            },
            Vec3::ZERO,
            Quat::IDENTITY,
            sim::ground::HUMAN_RADIUS,
            at,
        )
        .unwrap()
    };
    y.walk(&[(6, (-572, 0))], "idle worker in cut");
    let body = body_of(&y.w, y.hands[6].soul);
    let before = body_at(&y.w, body);
    assert!(inside(&y.w, before));
    let parent = join(&mut y, site, &[0, 5, 6], 2);
    let child = at_child(&y.w, parent, 20);
    let (copy, _) = served_copy(&y.w);
    let tree = copy.tree();
    let root =
        Node::from_fields(tree.node(tree.handle(parent).unwrap()).unwrap().fields()).unwrap();
    let join = root.members.iter().find(|m| m.body == body).unwrap().intent;
    let n = tree.node(tree.handle(child).unwrap()).unwrap();
    let members = Node::from_fields(n.fields()).unwrap().members;
    assert_eq!(members.len(), 2);
    assert!(members.iter().all(|m| m.body != body));
    assert!(inside(&y.w, body_at(&y.w, body)));
    assert_eq!(worldd::assembly::in_slot(tree, site, slot), None);
    let both = frames(&y);
    let job = (parent, site, stock, slot);
    audit(&y, job, &[(0, 1), (5, 1), (6, 2)], &both, 1, 0);
    let mut step = None;
    let mut landed = None;
    for e in logged(&y.w).iter().flat_map(|p| &p.effects) {
        for v in e.events.iter().flatten() {
            if v.name.as_str() == "souls:member-step" && v.fields[&2] == body.to_value() {
                assert_eq!(v.fields[&1], parent.to_value());
                assert_eq!(e.envelope.cause, replica::effects::Cause::Intent(join));
                step = Some(e.envelope.sequence);
            }
            if v.name.as_str() == "souls:carry-track"
                && v.fields[&1] == child.to_value()
                && matches!(&v.fields[&3], Value::Text(n) if n.as_str() == "souls:fitted")
            {
                landed = Some(e.envelope.sequence);
            }
        }
    }
    assert!(step.unwrap() < landed.unwrap());
    let after = body_at(&y.w, body);
    assert_ne!(before, after);
    assert!(!inside(&y.w, after));
}

#[test]
fn a_stranger_blocks_the_seat_until_walking_clear() {
    stranger(false);
}
#[test]
fn a_late_stranger_reverses_the_fit_before_a_retry() {
    stranger(true);
}
fn stranger(late: bool) {
    use sim::activity::carry::grips;
    let (mut y, site, stock, slot) = supported(if late { "ms-late" } else { "ms-stranger" }, false);
    let x = if late { -100 } else { -572 };
    y.walk(&[(6, (x, 0))], "near the empty place");
    let body = body_of(&y.w, y.hands[6].soul);
    let parent = join(&mut y, site, &[0, 5], 2);
    if late {
        until(&y.w, || phase(&y.w, stock, "souls:fit"));
        y.walk(&[(6, (-500, 0))], "step in during the fit");
    }
    let at = body_at(&y.w, body);
    let refused = || reason(&y.w, "site.occupied");
    until(&y.w, || refused().is_some());
    let (scope, detail) = refused().unwrap();
    assert_eq!(scope, parent);
    for node in [body, stock] {
        let id = replica::world_model::show(node);
        assert!(detail.contains(&id), "{detail}");
    }
    if late {
        let child = where_is(&y.w, stock).0.unwrap();
        let held = worldd::engine::holds_on(served_copy(&y.w).0.tree(), child).unwrap();
        assert_eq!(held.phase, grips::RETURN);
        let x = where_is(&y.w, child).2.x;
        pass(&y.w, Duration::from_millis(100));
        assert!(where_is(&y.w, child).2.x < x);
    }
    assert_eq!(body_at(&y.w, body), at);
    assert!(step_points(&y.w, body).is_empty());
    assert_eq!(
        worldd::assembly::in_slot(served_copy(&y.w).0.tree(), site, slot),
        None
    );
    y.walk(&[(6, (-572, -4_000))], "the stranger walks clear");
    let both = frames(&y);
    let job = (parent, site, stock, slot);
    audit(&y, job, &[(0, 1), (5, 1)], &both, 1 + usize::from(late), 0);
}

/// Two actual supports and one high beam from the shipped bay. No lower beam or other stock.
fn release_site(tag: &str) -> (Yard, Id) {
    let d = scratch(tag);
    let (facts, mut slots) = deck_world(&d);
    let (x, z) = (testworld::SITE_X, testworld::YARD_Z);
    let entries = d.join("entries");
    let mut facts = json::parse(&facts).unwrap();
    let json::Value::Obj(top) = &mut facts else {
        panic!()
    };
    let json::Value::Arr(things) = &mut top.iter_mut().find(|(k, _)| k == "things").unwrap().1
    else {
        panic!()
    };
    things.retain_mut(|t| {
        let id = t.get("id").and_then(json::Value::str).unwrap_or("");
        match id {
            "deck-bay" => {
                let rows = t.get("slots").unwrap().arr().unwrap();
                let mut high = rows[slots["beam_high_l"] as usize - 1].clone();
                set(&mut high, "n", json::Value::Int(3));
                set(
                    t,
                    "slots",
                    json::Value::Arr(vec![rows[0].clone(), rows[1].clone(), high]),
                );
                true
            }
            "deck-frame-2" => true,
            "deck-beam-high-l" => {
                set(
                    t,
                    "pose",
                    json::parse(&format!("[{},0,{z},0]", x + 400)).unwrap(),
                );
                true
            }
            _ => !["deck-beam-", "deck-frame-", "two-by-four", "plywood-sheet"]
                .iter()
                .any(|p| id.starts_with(p)),
        }
    });
    slots.insert("beam_high_l".into(), 3);
    let facts = facts.to_json();
    admit_build(&entries, "deck_bay");
    let path = entries.join("deck_bay.json");
    let mut plan = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut places = plan.get("slots").unwrap().obj().unwrap().to_vec();
    places.retain(|(n, _)| matches!(n.as_str(), "upright_a" | "upright_b" | "beam_high_l"));
    set(&mut plan, "slots", json::Value::Obj(places));
    std::fs::write(path, plan.to_json()).unwrap();
    // Only the number who must stay changes. Both carriers still raise the frame.
    let path = entries.join("rack_upright_12ft.json");
    let mut entry = json::parse(&std::fs::read_to_string(&path).unwrap()).unwrap();
    let mut state = entry.get("state").unwrap().clone();
    let mut crew = state.get("hold_crew").unwrap().clone();
    set(&mut crew, "default", json::Value::Int(1));
    set(&mut state, "hold_crew", crew);
    set(&mut entry, "state", state);
    std::fs::write(path, entry.to_json()).unwrap();
    let nodes = served_nodes(&d, &facts);
    let w = seed_entries(&d, &facts, 5, (x / 1000 - 4, z / 1000 - 5), Some(&entries));
    let (maker_id, actor) = creator(0xe3);
    static_creator(&w, maker_id);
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

    let first = y.id("deck-frame-2");

    // One already standing support, held by the first member when the parent opens.
    y.walk(&[(0, (1060, 1448)), (4, (-1060, 1448))], "far support");
    let hold = y.crew(0, &[4]);
    y.ok(0, "part:take", hold, Yard::part(first), "grip");
    y.ok(0, "part:put", hold, y.slot_in("upright_b", &[]), "seat");
    y.leave(4, hold);
    y.walk(&[(4, (-10000, -7500))], "opener clear");
    assert_eq!(tree_members(&y.w, hold), Some(1));

    let w = &y.w;
    let (_, rules) = served_copy(w);
    // Use the actual rest pose after the near frame was laid at its foot (#8234).
    let mut op = on_ground(
        w,
        &rules,
        "mars:rack_upright_12ft",
        (x * 1000 - 9468, z * 1000 - 1_506_612),
    );
    let Op::Place { at, .. } = &mut op else {
        unreachable!()
    };
    at.position.y = 38_000;
    at.orientation = Quat::new(759_249_501, -759_249_501, -973_979, -973_979).unwrap();
    let mut maker = connect_socket(&socket);
    maker
        .set_read_timeout(Some(Duration::from_secs(60)))
        .unwrap();
    let mut basis = 0;
    let second = (1..=20)
        .find_map(|seq| {
            let bytes = edit_intent(w, actor, seq, basis, op.clone());
            maker
                .write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
                .unwrap();
            maker.write_all(&bytes).unwrap();
            clock_sent(&maker, clock_of(&w.dir).as_ref(), maker_id, seq);
            let got = socket_end(&mut maker);
            basis = got.version;
            if got.reason == "edit.stale" {
                return None;
            }
            assert_eq!(got.kind, 1, "{got:?}");
            Some(got.names[&1])
        })
        .unwrap();
    (y, second)
}

fn transition(tag: &str, short: bool) {
    use super::super::member_steps::SupportRelease;
    use replica::effects::Cause;
    use sim::activity::carry::grips;
    let (mut y, second) = release_site(tag);
    let site = y.id("deck-bay");
    let first = y.id("deck-frame-2");
    let beam = y.id("deck-beam-high-l");
    let workers = if short { 3 } else { 4 };
    let sequences = y.hands.iter().map(|h| h.sequence + 1).collect::<Vec<_>>();
    let kind = pinned_activity(&y.w, "mars:carry_activity");
    let got = y.hands[4].act("activity:propose", site, BTreeMap::from([(1, kind)]));
    assert_eq!(got.kind, 1);
    let parent = created_by(&y.w, &got.entries, "mars:carry_activity@");
    for h in &mut y.hands[..workers] {
        h.send("activity:join", parent, BTreeMap::new());
    }
    for h in &mut y.hands[..workers] {
        assert_eq!(socket_end(&mut h.s).kind, 1);
    }
    let (copy, _) = served_copy(&y.w);
    let t = copy.tree();
    let members = Node::from_fields(t.node(t.handle(parent).unwrap()).unwrap().fields())
        .unwrap()
        .members;
    assert_eq!(members.len(), workers);
    let [holder, leader, spare] = [&members[0], &members[1], &members[2]];
    let w = &y.w;
    for (m, hand) in members.iter().zip(&y.hands) {
        assert_eq!(m.soul, hand.soul);
    }
    assert_eq!(holder.body, body_of(w, y.hands[0].soul));
    assert_eq!(where_is(w, first).1, Some(y.slots["upright_b"]));
    assert_eq!(crews_on(w, first), (1, 0));
    assert_eq!(where_is(w, beam).2, y.at(400, 0));
    assert_eq!(where_is(w, second).0, Some(w.ground));
    until(w, || phase(w, second, "souls:raised"));
    until(w, || reason(w, "member.crew-missing").is_some());
    until(w, || {
        logged(w).iter().flat_map(|p| &p.effects).any(|e| {
            e.events.iter().flatten().any(|v| {
                v.name.as_str() == grips::GRIPS
                    && grips::Holds::read(&Value::Map(v.fields.clone())).is_some_and(|h| {
                        h.load == second
                            && h.phase == grips::HELD
                            && h.holds.len() == 1
                            && h.holds[0].body == leader.body
                    })
            })
        })
    });
    let mut release = SupportRelease::default();
    let mut accepted = 0;
    let prefix = logged(w);
    for e in prefix.iter().flat_map(|p| &p.effects) {
        accepted += usize::from(release.observe(e, parent, &members).unwrap());
    }
    assert_eq!(accepted, usize::from(!short));
    assert_eq!(reason(w, "member.crew-missing").unwrap().0, parent);
    assert_eq!(where_is(w, second).1, Some(y.slots["upright_a"]));
    assert_eq!(crews_on(w, second), (1, 0));
    assert_eq!(crews_on(w, first), (1, 0));
    if short {
        // The third worker is free but cannot lift the beam alone.
        pass(w, Duration::from_secs(1));
        assert_eq!(where_is(w, beam).0, Some(w.ground));
        assert!(!phase(w, beam, "souls:lift"));
        assert_eq!(tree_members(w, parent), Some(3));
        y.ok(3, "activity:join", parent, BTreeMap::new(), "fourth joins");
    }
    let w = &y.w;
    until(w, || phase(w, beam, "souls:fitted"));
    let all = logged(w);
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    let after = Node::from_fields(t.node(t.handle(parent).unwrap()).unwrap().fields())
        .unwrap()
        .members;
    assert_eq!(after.len(), 4);
    assert_eq!(&after[..workers], members);
    assert!(
        y.hands
            .iter()
            .zip(sequences)
            .all(|(h, seq)| h.sequence == seq)
    );
    let mut waits = Vec::new();
    let mut walks = Vec::new();
    let mut fourth = None;
    let mut lifts = 0;
    let mut tracks = 0;
    let mut proof = SupportRelease::default();
    let mut physical_wait = false;
    let mut result = Ok(false);
    for e in all.iter().flat_map(|p| &p.effects) {
        let env = e.envelope;
        // Even if given the eventual four members, the matcher must reject a wait
        // that persisted beyond release in the short-crew control.
        if result.is_ok() {
            result = proof.observe(e, parent, &after);
            physical_wait |= result == Ok(true);
        }
        for v in e.events.iter().flatten() {
            let f = &v.fields;
            match v.name.as_str() {
                "souls:activity-joined"
                    if env.node == parent && env.actor == Actor::Soul(after[3].soul) =>
                {
                    fourth = Some(env.sequence)
                }
                "souls:member-waiting" => {
                    assert_eq!(env.node, parent);
                    assert_eq!((env.actor, env.cause), (Actor::World, Cause::World));
                    waits.push((env.sequence, f[&2].clone()));
                }
                "souls:member-step" if env.node == parent => {
                    walks.push((env.sequence, env.actor, env.cause))
                }
                "souls:carry-track"
                    if f[&2] == beam.to_value()
                        && matches!(&f[&3], Value::Text(n) if n.as_str() == "souls:lift") =>
                {
                    assert_eq!(waits.len(), 2);
                    assert!(waits[1].0 < env.sequence);
                    assert_eq!(
                        (env.actor, env.cause),
                        (Actor::Soul(spare.soul), Cause::Intent(spare.intent))
                    );
                    tracks += 1;
                }
                grips::GRIPS => {
                    let h = grips::Holds::read(&Value::Map(f.clone())).unwrap();
                    if h.load == beam && h.phase == grips::LIFT {
                        assert_eq!(
                            (env.actor, env.cause),
                            (Actor::Soul(spare.soul), Cause::Intent(spare.intent))
                        );
                        assert_eq!(waits.len(), 2);
                        assert!(waits[1].0 < env.sequence);
                        assert_eq!(
                            h.holds.iter().map(|g| g.body).collect::<Vec<_>>(),
                            [spare.body, after[3].body]
                        );
                        lifts += 1;
                    }
                }
                _ => {}
            }
        }
    }
    if !short {
        refused_finish(&all, parent, &after, first, second);
    }
    assert!(physical_wait);
    if short {
        assert_eq!(result, Err("crew wait persisted after release"));
    } else {
        result.unwrap();
    }
    assert_eq!(proof.cleared(), !short);
    let [(wait, why), (clear, empty)] = waits.as_slice() else {
        panic!("{waits:?}")
    };
    assert_eq!(*why, Value::Bytes(b"member.crew-missing".to_vec()));
    assert_eq!(*empty, Value::Bytes(vec![]));
    assert!(fourth.unwrap() < *clear);
    assert_eq!(*wait < fourth.unwrap(), short);
    for m in [spare, &after[3]] {
        assert!(walks.iter().any(|&(seq, actor, cause)| seq > *clear
            && actor == Actor::Soul(m.soul)
            && cause == Cause::Intent(m.intent)));
    }
    assert!(walks.iter().all(|(s, ..)| s < wait || s > clear));
    assert_eq!(tracks, 1);
    assert!(lifts > 0);
    let mut expected = [first, second];
    expected.sort();
    assert_eq!(y.joined(beam), expected);
    assert_eq!(where_is(w, beam).1, Some(y.slots["beam_high_l"]));
    for frame in expected {
        assert_eq!(crews_on(w, frame), (1, 0));
    }
}

// A finishing hold can stall after the part seats. Even an otherwise perfect
// release must not excuse that refusal, a substituted load or changed grips.
fn refused_finish(
    parts: &[replica::effects::Part],
    parent: Id,
    members: &[replica::activity::Member],
    first: Id,
    second: Id,
) {
    use super::super::member_steps::SupportRelease;
    use replica::effects::{Cause, Effect};
    use sim::activity::carry::grips;
    let mut state = SupportRelease::default();
    let mut landing = None;
    let mut holding = None;
    let mut raising = None;
    let mut checked = 0;
    for e in parts.iter().flat_map(|p| &p.effects) {
        let accepted = state.observe(e, parent, members).unwrap();
        for v in e.events.iter().flatten() {
            if v.name.as_str() == grips::GRIPS
                && v.fields[&2] == second.to_value()
                && matches!(&v.fields[&3], Value::Text(n) if n.as_str() == "souls:raise")
            {
                raising = Some(e.clone());
            }
            if v.name.as_str() == grips::GRIPS
                && v.fields[&2] == first.to_value()
                && matches!(&v.fields[&3], Value::Text(n) if n.as_str() == grips::HELD)
            {
                holding = Some(e.clone());
            }
            let raised = v.name.as_str() == "souls:carry-track"
                && matches!(&v.fields[&3], Value::Text(n) if n.as_str() == "souls:raised");
            if raised {
                landing = Some(e.clone());
            }
            if !raised && !accepted {
                continue;
            }
            let reject = |mut copy: Effect| {
                copy.envelope.at = e.envelope.at;
                assert!(state.clone().observe(&copy, parent, members).is_err());
            };
            let mut stalled = landing.clone().unwrap();
            stalled.envelope.actor = Actor::World;
            stalled.envelope.cause = Cause::World;
            let f = &mut stalled.events.as_mut().unwrap()[0].fields;
            f.insert(3, Value::Text(Name::new("souls:raise-held").unwrap()));
            f.insert(6, Value::Text(Name::new("souls:unreachable").unwrap()));
            reject(stalled);
            let mut lost = holding.clone().unwrap();
            lost.events.as_mut().unwrap()[0]
                .fields
                .insert(3, Value::Text(Name::new(grips::RELEASED).unwrap()));
            reject(lost);
            let mut wrong = raising.clone().unwrap();
            wrong.envelope.cause = Cause::Intent(members[2].intent);
            reject(wrong);
            let mut changed = raising.clone().unwrap();
            changed.events.as_mut().unwrap()[0]
                .fields
                .insert(2, first.to_value());
            reject(changed);
            let mut interrupted = raising.clone().unwrap();
            interrupted.events.as_mut().unwrap()[0]
                .fields
                .insert(3, Value::Text(Name::new(grips::RETURN).unwrap()));
            reject(interrupted);
            let mut replaced = holding.clone().unwrap();
            replaced.events.as_mut().unwrap()[0]
                .fields
                .insert(2, second.to_value());
            reject(replaced);
            checked += 1;
        }
    }
    assert_eq!(checked, 2);
}

#[test]
fn a_second_raise_releases_a_spare_for_the_next_placement() {
    transition("spare4", false);
}

#[test]
fn a_third_member_still_needs_a_fourth_after_the_raise() {
    transition("spare3", true);
}

#[path = "explicit_put.rs"]
mod explicit_put;

fn witness_body_poses(
    rows: &[replica::effects::Part],
    body: Id,
) -> impl Iterator<Item = (u64, replica::pose::Pose)> + '_ {
    rows.iter().flat_map(move |row| {
        let tick = match row.rest.get(&answers::TICK) {
            Some(Value::Uint(n)) => *n,
            _ => 0,
        };
        let poses = match row.rest.get(&answers::BODIES) {
            Some(Value::Array(poses)) => poses.as_slice(),
            _ => &[],
        };
        poses
            .iter()
            .filter_map(worldd::bodies::read_row)
            .filter(move |p| p.0 == body)
            .map(move |(_, pose, _)| (tick, pose))
    })
}

/// Compare actual holder chords with the beam's visible outlines from the same served log.
fn witness_material_clearance(
    rows: &[replica::effects::Part],
    (stock, crew): (Id, Id),
    load: sim::activity::carry::Load,
    [loose, seated]: [sim::ground::scene::Xform; 2],
    mut feet: BTreeMap<Id, Vec3>,
    radius: i64,
) {
    use replica::effects::{Body, Change, TransferRec};
    use sim::ground::scene::Xform;

    let bounds = |pose: Xform| {
        assert_eq!(pose.rot.rotate(v3(0, M, 0)).unwrap(), v3(0, M, 0));
        let corners = [-1, 1]
            .into_iter()
            .flat_map(|x| {
                [-1, 1].into_iter().map(move |z| {
                    let p = load
                        .middle
                        .plus(v3(x * load.half.x, 0, z * load.half.z))
                        .unwrap();
                    pose.point(p).unwrap()
                })
            })
            .collect::<Vec<_>>();
        let ends = |axis: fn(&Vec3) -> i64| {
            [
                corners.iter().map(axis).min().unwrap(),
                corners.iter().map(axis).max().unwrap(),
            ]
        };
        [ends(|p| p.x), ends(|p| p.z)]
    };
    let gap =
        |from: i64, to: i64, [lo, hi]: [i64; 2]| (from.min(to) - hi).max(lo - from.max(to)).max(0);
    let mut pose = loose;
    let mut rider = None;
    let mut smallest = i64::MAX;
    let mut samples = 0;
    let mut transfers = 0;
    for row in rows {
        let before = bounds(pose);
        let from = feet.clone();
        for effect in &row.effects {
            match &effect.body {
                Body::Transfer(TransferRec::Leave { node, pose: at, .. }) if *node == stock => {
                    transfers += 1;
                    if at.frame.node == crew {
                        rider = Some(*at);
                    } else {
                        rider = None;
                        pose = seated;
                    }
                }
                Body::Changes(changes) => {
                    for change in changes {
                        let Change::Motion(motion) = &change.change else {
                            continue;
                        };
                        let Some(rider) = rider.filter(|_| motion.node == crew) else {
                            continue;
                        };
                        let at = Xform {
                            pos: motion.pose.position,
                            rot: motion.pose.orientation,
                        };
                        pose = Xform {
                            pos: at.point(rider.position).unwrap(),
                            rot: at.rot.then(rider.orientation).unwrap(),
                        };
                        samples += 1;
                    }
                }
                _ => {}
            }
        }
        if let Some(Value::Array(poses)) = row.rest.get(&answers::BODIES) {
            for (body, at, _) in poses.iter().filter_map(worldd::bodies::read_row) {
                if let Some(p) = feet.get_mut(&body) {
                    *p = at.position;
                }
            }
        }
        let after = bounds(pose);
        let swept: [[i64; 2]; 2] =
            std::array::from_fn(|n| [before[n][0].min(after[n][0]), before[n][1].max(after[n][1])]);
        for (body, to) in &feet {
            let from = from[body];
            let dx = gap(from.x, to.x, swept[0]);
            let dz = gap(from.z, to.z, swept[1]);
            let clearance = (dx * dx + dz * dz).isqrt();
            smallest = smallest.min(clearance);
            assert!(
                clearance >= radius,
                "holder's body crosses the moving beam: clearance {clearance} µm"
            );
        }
    }
    println!(
        "beam motion samples={samples}, transfers={transfers}, holder clearance={smallest} µm"
    );
    assert!(
        samples >= 2 && transfers == 2,
        "the beam was carried and seated"
    );
}

#[test]
fn holding_approach_witness_clears_one_low_connection() {
    use replica::kinds::sizes::{Build, Size};
    use sim::activity::carry::{GRIP_REACH, Load, grips};
    use sim::ground::scene::xform_to;

    let (mut y, site, stock, slot) = supported("held-approach", false);
    pass(&y.w, Duration::from_secs(3));
    let before = logged_all(&y.w);
    assert_eq!(where_is(&y.w, stock).2, y.at(-4_000, 0));

    y.walk(
        &[(0, (-4450, 850)), (5, (-3550, -850))],
        "approach loose stock",
    );
    let waiting = logged_all(&y.w);
    let crew = y.crew(0, &[5]);
    y.ok(0, "part:take", crew, Yard::part(stock), "stock taken");
    pass(&y.w, Duration::from_secs(3));
    let arrived = logged_all(&y.w);
    pass(&y.w, Duration::from_millis(400));
    let rows = logged_all(&y.w);
    let (copy, _) = served_copy(&y.w);
    let tree = copy.tree();
    let ground = tree.handle(y.w.ground).unwrap();
    let radius = Size::Standard.radius_mm() * 1000;
    let read_load = |text| Load::of(&json::parse(text).unwrap()).unwrap();
    let beam = read_load(include_str!(
        "../../../../../content/kinds/construction/deck_beam.json"
    ));
    let frame_load = read_load(include_str!(
        "../../../../../content/kinds/construction/rack_upright_12ft.json"
    ));
    let centre = y.at(0, 0);
    let mut holders = Vec::new();
    let mut approaching = BTreeMap::new();
    let mut facings = Vec::new();
    let mut supports = Vec::new();
    let mut moved = 0;
    let mut largest_step = 0;
    for part in frames(&y) {
        let frame = tree.handle(part).unwrap();
        let pose = xform_to(tree, frame, ground).unwrap();
        let (activity, grip) = tree
            .children(frame)
            .unwrap()
            .iter()
            .find_map(|&h| {
                let activity = tree.node(h)?.id();
                Some((activity, worldd::engine::holds_on(tree, activity)?))
            })
            .expect("live standing hold");
        assert_eq!(grip.load, part);
        assert_eq!(grip.phase, grips::HELD);
        assert_eq!(grip.holds.len(), 2);
        let out = (pose.pos.z - centre.z).signum();
        for h in &grip.holds {
            let start = witness_body_poses(&waiting, h.body).last().unwrap();
            let initial = witness_body_poses(&before, h.body).last().unwrap().1;
            let finish = witness_body_poses(&rows, h.body).last().unwrap().1;
            let hands = h.hands.map(|p| pose.point(p).unwrap());
            let (_, facing) = grips::stance_for(h, Size::Standard).unwrap();
            let facing = pose.point(facing).unwrap();
            let gap = |p: Vec3| (p.z - centre.z) * out - beam.half.z;
            println!(
                "held approach {out}: initial {:?}, pre-put {:?}, gap {} -> {} µm",
                initial.position.minus(centre).unwrap(),
                finish.position.minus(centre).unwrap(),
                gap(initial.position),
                gap(finish.position)
            );
            assert_eq!(
                start.1, initial,
                "remote loose stock preserves the initial stance"
            );
            assert_eq!(
                initial.position.z, pose.pos.z,
                "holder starts in the frame plane"
            );
            assert!(gap(initial.position) < radius);
            assert!(
                gap(finish.position) >= radius,
                "space for the incoming beam and a body"
            );
            assert_eq!(
                witness_body_poses(&arrived, h.body).last().unwrap().1,
                finish,
                "the completed stance stays fixed after arrival"
            );
            let expected = sim::controller::facing_toward(finish.position, facing).unwrap();
            facings.push((finish.orientation, expected));
            let end = (hands[0].x - pose.pos.x).signum();
            assert_eq!(end * (finish.position.x - pose.pos.x), 350_000);
            assert_eq!(out * (finish.position.z - pose.pos.z), 388_000);
            let step = worldd::assembly::SET_IN_PACE * TICK_US / 1_000_000;
            let mut prev = start;
            for (tick, body) in witness_body_poses(&rows[waiting.len()..], h.body) {
                let at = body.position;
                assert_eq!(body.frame.node, y.w.ground);
                assert!(
                    matches!(body.support, Support::Surface { surface, height: 0 } if surface == y.w.ground)
                );
                assert_eq!(at.y, 0);
                for hand in hands {
                    let dx = at.x - hand.x;
                    let dz = at.z - hand.z;
                    assert!(dx * dx + dz * dz <= GRIP_REACH.pow(2));
                    assert!(hand.y - at.y <= sim::slots::standing_reach(Build::STANDARD));
                }
                let from = prev.1.position;
                let edge = |p: Vec3| end * (p.x - pose.pos.x) - frame_load.half.x;
                let face = |p: Vec3| out * (p.z - pose.pos.z) - frame_load.half.z;
                assert!(
                    edge(from).min(edge(at)) >= radius || face(from).min(face(at)) >= radius,
                    "the whole chord clears the frame edge or the outside face"
                );
                if from != at {
                    moved += 1;
                    assert!(tick > prev.0, "distinct holder poses have distinct ticks");
                    let distance = (from.x - at.x).pow(2) + (from.z - at.z).pow(2);
                    largest_step = largest_step.max(distance.isqrt());
                    assert!(distance <= (step + 1).pow(2));
                }
                prev = (tick, body);
            }
            assert_eq!(prev.1, finish);
            assert_ne!(
                initial.position, finish.position,
                "this holder rounds the frame"
            );
            approaching.insert(h.body, start.1.position);
            holders.push((h.body, finish.position));
        }
        supports.push((activity, grip));
    }
    println!("holder movement samples={moved}, largest tick step={largest_step} µm");
    assert!(moved >= 4);
    y.ok(
        0,
        "part:put",
        crew,
        BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slot))]),
        "one low connection fits",
    );
    assert_eq!(where_is(&y.w, stock).1, Some(slot));
    assert_eq!(y.joined(stock), frames(&y));
    let completed = logged_all(&y.w);
    for (body, at) in holders {
        assert_eq!(body_at(&y.w, body), at);
        for (_, pose) in witness_body_poses(&completed[rows.len()..], body) {
            assert_eq!(pose.position, at, "holders stay through the fit");
        }
    }
    let (landed, _) = served_copy(&y.w);
    let landed = landed.tree();
    for (activity, grip) in supports {
        let still_held = worldd::engine::holds_on(landed, activity).expect("support stays active");
        assert_eq!(still_held.phase, grips::HELD);
        assert_eq!(still_held.load, grip.load);
        assert_eq!(
            still_held.holds, grip.holds,
            "both hands stay on every standing support"
        );
    }
    let beam_pose = |t: &replica::tree::Tree| {
        xform_to(t, t.handle(stock).unwrap(), t.handle(y.w.ground).unwrap()).unwrap()
    };
    witness_material_clearance(
        &completed[waiting.len()..],
        (stock, crew),
        beam,
        [
            sim::ground::scene::Xform {
                pos: y.at(-4000, 0),
                rot: Quat::IDENTITY,
            },
            beam_pose(landed),
        ],
        approaching,
        radius,
    );
    for (actual, expected) in facings {
        assert_eq!(
            actual, expected,
            "the completed holder faces the frame contact"
        );
    }
}

#[test]
fn holding_approach_witness_keeps_a_blocked_holder_still_and_releases_it() {
    use replica::kinds::sizes::Size;
    use sim::activity::carry::grips;
    use sim::ground::scene::xform_to;

    let mut y = Yard::serve("held-approach-block", 4);
    let part = y.id("deck-frame-1");
    let stock = y.id("deck-beam-low-l");
    y.walk(&[(1, (1060, -1448)), (2, (-1060, -1448))], "two holders");
    let crew = y.crew(1, &[2]);
    y.ok(1, "part:take", crew, Yard::part(part), "lift");
    pass(&y.w, Duration::from_secs(2));
    y.walk(&[(0, (-960, -2160))], "stand in the way");
    let passer = body_of(&y.w, y.hands[0].soul);
    let holder = body_of(&y.w, y.hands[2].soul);
    let other = body_of(&y.w, y.hands[1].soul);
    let stayed = body_at(&y.w, passer);
    let before = body_at(&y.w, holder);
    let other_before = body_at(&y.w, other);
    assert_eq!(
        where_is(&y.w, stock),
        (Some(y.w.ground), None, y.at(-1072, 0))
    );
    let apart = (Size::Standard.radius_mm() * 2_000).pow(2);
    let separation = |at: Vec3| (at.x - stayed.x).pow(2) + (at.z - stayed.z).pow(2);
    assert!(separation(before) >= apart);
    let bend = y.at(-960, -1766);
    assert!(separation(bend) < apart);
    let start = logged_all(&y.w).len();
    let put = y.slot_in("upright_a", &[]);
    y.ok(1, "part:put", crew, put, "stand it in the plan");
    pass(&y.w, Duration::from_secs(3));
    let rows = logged_all(&y.w);
    let blocked = body_at(&y.w, holder);
    let other_after = body_at(&y.w, other);
    println!(
        "blocked holder delta {:?}; opposite holder delta {:?}",
        blocked.minus(before).unwrap(),
        other_after.minus(other_before).unwrap()
    );
    assert_ne!(
        other_after, other_before,
        "nearby stock activates the clear holder's approach"
    );
    assert_eq!(blocked, before);
    assert_eq!(body_at(&y.w, passer), stayed);
    for (body, point) in [(holder, before), (passer, stayed)] {
        for (_, pose) in witness_body_poses(&rows[start..], body) {
            assert_eq!(
                pose.position, point,
                "no motion during the refused approach"
            );
        }
    }
    let (copy, _) = served_copy(&y.w);
    let tree = copy.tree();
    let held = worldd::engine::holds_on(tree, crew).unwrap();
    assert_eq!(held.phase, grips::HELD);
    assert_eq!(held.load, part);
    assert_eq!(held.holds.len(), 2);
    let frame = xform_to(
        tree,
        tree.handle(part).unwrap(),
        tree.handle(y.w.ground).unwrap(),
    )
    .unwrap();
    let hand = held.holds.iter().find(|h| h.body == holder).unwrap();
    for at in hand.hands {
        let p = frame.point(at).unwrap();
        assert!(
            (p.x - blocked.x).pow(2) + (p.z - blocked.z).pow(2)
                <= sim::activity::carry::GRIP_REACH.pow(2)
        );
    }
    let seated = where_is(&y.w, part);
    assert_eq!(seated.0, Some(y.id("deck-bay")));
    y.leave(2, crew);
    assert_eq!(tree_members(&y.w, crew), Some(1));
    y.walk(&[(2, (-3000, -1448))], "the released holder can go");
    assert_ne!(body_at(&y.w, holder), blocked);
    assert_eq!(
        where_is(&y.w, part),
        seated,
        "the other holder preserves the support"
    );
}

/// Keep the approach obstructed through the first fit. Once the way opens,
/// a holder can otherwise move as soon as the incoming material is taken.
#[test]
fn holding_stance_blocked_fit_refuses_until_spare_releases() {
    let (mut y, site, stock, slot) = supported_with_setup("obstructed-fit", false, false, |y| {
        y.walk(&[(6, (-960, -2160))], "stand outside");
    });
    pass(&y.w, Duration::from_secs(3));
    let b = body_of(&y.w, y.hands[2].soul);
    let stayed = body_at(&y.w, b);
    let centre = y.at(0, 0);
    eprintln!("STANCE blocked worker {:?}", stayed.minus(centre).unwrap());
    let material = json::parse(include_str!(
        "../../../../../content/kinds/construction/deck_beam.json"
    ))
    .unwrap();
    let span = sim::activity::carry::Load::of(&material).unwrap().half.z;
    assert!((stayed.z - centre.z).abs() - span < sim::ground::HUMAN_RADIUS * 1000);
    assert_eq!(body_at(&y.w, b), stayed);
    y.walk(&[(0, (-4450, 850)), (5, (-3550, -850))], "pick up");
    let crew = y.crew(0, &[5]);
    y.ok(0, "part:take", crew, Yard::part(stock), "stock taken");
    pass(&y.w, Duration::from_secs(2));
    let args = BTreeMap::from([(1, site.to_value()), (2, Value::Uint(slot))]);
    assert_eq!(body_at(&y.w, b), stayed);
    let no = y.hands[0].act("part:put", crew, args.clone());
    eprintln!("STANCE denied {} {}", no.reason, no.detail);
    assert_eq!(no.reason, "site.occupied");
    assert_eq!(where_is(&y.w, stock).0, Some(crew));
    assert_eq!(body_at(&y.w, b), stayed);
    let copy = served_copy(&y.w).0;
    let t = copy.tree();
    let first = y.id("deck-frame-1");
    let holder = t
        .children(t.handle(first).unwrap())
        .unwrap()
        .iter()
        .find_map(|&h| {
            let id = t.node(h)?.id();
            worldd::engine::holds_on(t, id)?.of(b)?;
            Some(id)
        })
        .unwrap();
    y.walk(&[(6, (-5200, -4000))], "step clear after the work");
    y.leave(2, holder);
    assert_eq!(tree_members(&y.w, holder), Some(1));
    y.walk(&[(2, (-1600, -3800))], "voluntary departure");
    y.ok(0, "part:put", crew, args, "retry the same connection");
    assert_eq!(where_is(&y.w, stock).1, Some(slot));
    assert_eq!(y.joined(stock), frames(&y));
}

#[path = "clear_of_carriers.rs"]
mod clear_of_carriers;
