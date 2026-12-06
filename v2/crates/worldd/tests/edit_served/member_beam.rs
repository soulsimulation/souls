//! #5734 A0: one beam, joined Souls, no further command.
#[test]
fn a0_beam_after_join() {
    super::member_steps::one("ms-bea", "beam_low_l");
}

/// #5955: preserve Task 4's whole plan and staging, stop at the two-frame/first-member prefix.
#[test]
fn declared_pickup_stance_canonical_prefix() {
    let mut c = super::member_steps::Case::exact_plan(
        "ms-5955",
        include_str!("member_bay_single_v1.json"),
        4,
    );
    c.join();
    c.filled_places(&["frame_2", "frame_1", "beam_1_low_l"], 90);
    c.server.child.kill().unwrap();
    c.server.child.wait().unwrap();
    // Both reads now use the same immutable journal, rather than racing the next member step.
    c.replay();
    audit_pickup_contacts(&c);
}

fn audit_pickup_contacts(c: &super::member_steps::Case) {
    use super::*;
    use sim::activity::carry::grips::{self, Holds};
    use worldd::assembly::{Carrier, out_of_reach};
    let (end, _) = served_copy(&c.w);
    let mut copy = replica::apply::Replica::start(end.header().stored()).unwrap();
    let mut bodies = BTreeMap::new();
    let mut holds = BTreeMap::<Id, Holds>::new();
    let mut samples = BTreeMap::<String, usize>::new();
    let mut paths = BTreeMap::<Id, Vec<Vec3>>::new();
    let mut last_load = BTreeMap::new();
    let mut last_feet = BTreeMap::new();
    let mut sweeps = 0;
    let mut body_segments = 0;
    let entry = json::parse(include_str!(
        "../../../../../content/kinds/construction/deck_beam.json"
    ))
    .unwrap();
    let native_load = sim::activity::carry::Load::of(&entry)
        .unwrap()
        .held_at(Vec3::ZERO, Quat::IDENTITY)
        .unwrap();
    let stock: std::collections::BTreeSet<_> = c
        .places
        .iter()
        .filter(|p| p.kind == "mars:deck_beam")
        .map(|p| c.parts[&p.name])
        .collect();
    for part in logged(&c.w) {
        copy.apply(&part).unwrap();
        if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
            for (id, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                bodies.insert(id, pose);
            }
        }
        for event in part.effects.iter().flat_map(|e| e.events.iter().flatten()) {
            if event.name.as_str() == grips::GRIPS {
                let crew = replica::effects::read_id(event.fields.get(&1).unwrap()).unwrap();
                let h = Holds::read(&Value::Map(event.fields.clone())).unwrap();
                holds.insert(crew, h);
            }
        }
        let tree = copy.tree();
        let solids: Vec<_> = c
            .places
            .iter()
            .filter(|p| p.kind == "mars:rack_upright_12ft")
            .filter_map(|p| tree.handle(c.parts[&p.name]))
            .filter(|h| tree.node(*h).unwrap().parent() == Some(c.site))
            .flat_map(|h| {
                sim::ground::scene::solids_under(tree, h, tree.handle(c.w.ground).unwrap()).unwrap()
            })
            .collect();
        let fixed = sim::activity::carry::Fixed::with_heights(
            solids.iter().map(|s| s.ring).collect(),
            solids.iter().map(|s| [s.y0, s.y1]).collect(),
        );
        for h in holds.values().filter(|h| stock.contains(&h.load)) {
            let Some(load) = tree.handle(h.load).and_then(|n| tree.node(n)) else {
                continue;
            };
            let riding = load
                .parent()
                .and_then(|n| tree.handle(n))
                .and_then(|n| tree.node(n))
                .is_some_and(|n| n.fields().contains_key(&replica::activity::F_RIDES));
            let pose = if riding {
                carried_pose(tree, h.load, c.w.ground).unwrap()
            } else {
                sim::ground::scene::xform_to(
                    tree,
                    tree.handle(h.load).unwrap(),
                    tree.handle(c.w.ground).unwrap(),
                )
                .unwrap()
            };
            paths.entry(h.load).or_default().push(pose.pos);
            if let Some(previous) = last_load.insert(h.load, (pose.pos, pose.rot)) {
                sim::activity::carry::node_way(
                    &fixed,
                    &native_load,
                    0,
                    previous,
                    (pose.pos, pose.rot),
                )
                .unwrap_or_else(|e| {
                    panic!(
                        "first recorded load/post sweep failure at seq {}: {e}",
                        part.effects.last().unwrap().envelope.sequence
                    )
                });
                sweeps += 1;
            }
            if load.parent() == Some(c.site) {
                for body in bodies.values() {
                    assert!(
                        !sim::ground::scene::cut_at(
                            tree,
                            c.w.ground,
                            h.load,
                            replica::pose::Frame {
                                node: c.site,
                                slot: load.slot()
                            },
                            load.place().unwrap().position,
                            load.place().unwrap().orientation,
                            sim::ground::HUMAN_RADIUS,
                            body.position
                        )
                        .unwrap(),
                        "a body enters the final seated member"
                    );
                }
            }
            if h.phase == grips::RELEASED || h.holds.is_empty() {
                continue;
            }
            assert!(
                matches!(
                    load.place().unwrap().support,
                    Support::Surface { .. } | Support::Slot
                ),
                "load loses support"
            );
            let carriers: Vec<_> = h
                .holds
                .iter()
                .map(|hold| {
                    let feet = bodies.get(&hold.body).expect("recorded carrier feet");
                    assert!(
                        matches!(feet.support, Support::Surface { height: 0, .. }),
                        "carrier loses ground support"
                    );
                    Carrier {
                        body: hold.body,
                        feet: feet.position,
                        reach: 2_060_000,
                        grip: hold.middle(),
                        hands: Some(hold.hands),
                    }
                })
                .collect();
            out_of_reach(&carriers, (pose.pos, pose.rot)).unwrap_or_else(|e| {
                panic!(
                    "first recorded unsafe contact at seq {} phase {}: {e}",
                    part.effects.last().unwrap().envelope.sequence,
                    h.phase
                )
            });
            for carrier in &carriers {
                if let Some(previous) = last_feet.insert(carrier.body, carrier.feet) {
                    assert!(
                        worldd::assembly::walk_clear(&fixed, previous, carrier.feet),
                        "first recorded carrier/post segment failure at seq {}",
                        part.effects.last().unwrap().envelope.sequence
                    );
                    body_segments += 1;
                }
                for place in c
                    .places
                    .iter()
                    .filter(|p| p.kind == "mars:rack_upright_12ft")
                {
                    let frame = c.parts[&place.name];
                    let Some(node) = tree.handle(frame).and_then(|n| tree.node(n)) else {
                        continue;
                    };
                    if node.parent() != Some(c.site) {
                        continue;
                    }
                    assert!(
                        !sim::ground::scene::cut_at(
                            tree,
                            c.w.ground,
                            frame,
                            replica::pose::Frame {
                                node: c.site,
                                slot: node.slot()
                            },
                            node.place().unwrap().position,
                            node.place().unwrap().orientation,
                            sim::ground::HUMAN_RADIUS,
                            carrier.feet
                        )
                        .unwrap(),
                        "carrier enters a supporting post at seq {}",
                        part.effects.last().unwrap().envelope.sequence
                    );
                }
            }
            *samples.entry(h.phase.clone()).or_default() += 1;
        }
    }
    assert!(
        samples.get(grips::CARRY).is_some_and(|n| *n > 1),
        "actual carry samples: {samples:?}"
    );
    let slot = c
        .places
        .iter()
        .find(|p| p.name == "beam_1_low_l")
        .unwrap()
        .number;
    let seated = worldd::assembly::in_slot(end.tree(), c.site, slot).unwrap();
    assert!(
        stock.contains(&seated),
        "the seated member is actual original stock"
    );
    let target = sim::ground::scene::xform_to(
        end.tree(),
        end.tree().handle(seated).unwrap(),
        end.tree().handle(c.w.ground).unwrap(),
    )
    .unwrap()
    .pos;
    let path = paths.get(&seated).expect("the original stock was carried");
    // This source retains CARRY during a set-in. Its native feed samples prove the actual two legs:
    // first a vertical move at fixed x/z, then a level slide at the final load height.
    let mut vertical = 0;
    let mut level = 0;
    for pair in path.windows(2) {
        let [a, b] = [pair[0], pair[1]];
        if a.x == b.x && a.z == b.z && a.y > b.y {
            vertical += 1;
        }
        if vertical > 0 && a.y == target.y && b.y == target.y && (a.x != b.x || a.z != b.z) {
            level += 1;
        }
    }
    assert!(
        vertical > 1 && level > 1,
        "actual two-leg feed: vertical={vertical} level={level}; target={target:?}; path={path:?}"
    );
    eprintln!("#5955 native sweeps: {sweeps} load and {body_segments} body intervals");
    eprintln!("#5955 native feed: {vertical} vertical and {level} level sample intervals");
    eprintln!("#5955 recorded contact/support/post samples: {samples:?}");
}

use super::{Id, Value, Vec3};
// Ground geometry deliberately reads F_SLOTS only. A carried rider's published frame uses F_RIDES instead.
// Observer source: #5635, 288250176a1a854a1814d14ce2a283c96f291af6.
pub(super) fn carried_pose(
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
