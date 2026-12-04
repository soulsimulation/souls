//! Existing native rules applied to exact committed public facts, not a sweep.
use super::*;
use sim::activity::carry::grips::{F_GRIPS, Holds, RELEASED};
use sim::ground::scene::{self, Xform};
use worldd::assembly::{Carrier, out_of_reach};

// A public projection retains each node's latest sample, not a common-time pose.
// Velocities describe those samples; advancing them is not exact physical proof.
pub(super) fn coherent_time(
    nodes: &Nodes,
    structure: &Structure,
    boundary: Option<i64>,
) -> Result<(), String> {
    use replica::pose::HandOff;
    let mut times = std::collections::BTreeSet::new();
    let mut moving = false;
    let mut missing = false;
    for (id, n) in nodes {
        let Some(Value::Map(m)) = &n.motion else {
            missing |= structure.is_part(n.kind.as_str())
                || replica::world_model::plain(n.kind.as_str()) == "souls:body";
            continue;
        };
        let value = |key| m.get(&key).cloned().ok_or("public physical motion missing");
        let sample = HandOff::from_value(&Value::Map(BTreeMap::from([
            (1, id.to_value()),
            (2, value(1)?),
            (3, value(4)?),
            (4, value(4)?),
            (5, node_pose(n)?.to_value()),
            (6, value(2)?),
            (7, value(3)?),
        ])))
        .map_err(|_| "public physical motion invalid")?;
        times.insert(sample.at);
        moving |= sample.linear != Vec3::ZERO || sample.angular != Vec3::ZERO;
    }
    if moving
        && (times.len() != 1
            || missing
            || boundary.is_none()
            || times.iter().next().copied() != boundary)
    {
        return Err(
            "public physical time alignment unproved: moving poses lack a common exact sample time"
                .into(),
        );
    }
    Ok(())
}

// F_RIDES is an activity-local offset, distinct from fixed geometry F_SLOTS.
// Only an actual carry activity naming this exact rider can supply it.
fn ride_point(
    nodes: &Nodes,
    structure: &Structure,
    parent: Id,
    child: Id,
    slot: u64,
) -> Result<Vec3, String> {
    let activity = nodes.get(&parent).ok_or("public rider parent missing")?;
    if activity.fields.contains_key(&scene::F_SLOTS) {
        return Err("public fixed slot missing or malformed".into());
    }
    if !structure.is_crew(activity.kind.as_str()) || slot != sim::activity::carry::SLOT {
        return Err("public slot missing and parent is not its carry activity".into());
    }
    let activity_state = replica::activity::Node::from_fields(&activity.fields)
        .map_err(|_| "public rider activity invalid")?;
    if activity_state.state != replica::activity::State::Started
        || !nodes
            .get(&child)
            .is_some_and(|n| structure.is_part(n.kind.as_str()))
    {
        return Err("public rider is not a started physical carry".into());
    }
    let holds = activity
        .fields
        .get(&F_GRIPS)
        .and_then(Holds::read)
        .ok_or("public rider contacts missing or invalid")?;
    if holds.load != child || holds.phase == RELEASED || holds.holds.is_empty() {
        return Err("public rider relation does not match active contacts".into());
    }
    let Some(Value::Array(rows)) = activity.fields.get(&replica::activity::F_RIDES) else {
        return Err("public activity rider offsets missing or invalid".into());
    };
    let mut found = None;
    for row in rows {
        let Value::Array(row) = row else {
            return Err("public activity rider row invalid".into());
        };
        let [Value::Uint(number), x, y, z] = row.as_slice() else {
            return Err("public activity rider row invalid".into());
        };
        let mm = |v: &Value| -> Result<i64, String> {
            let n = match v {
                Value::Uint(n) => i64::try_from(*n).ok(),
                Value::Nint(n) => i64::try_from(*n)
                    .ok()
                    .and_then(|n| n.checked_add(1))
                    .and_then(i64::checked_neg),
                _ => None,
            };
            n.and_then(|n| n.checked_mul(1000))
                .ok_or("public activity rider coordinate invalid".into())
        };
        let point = Vec3::new(mm(x)?, mm(y)?, mm(z)?);
        if *number == slot && found.replace(point).is_some() {
            return Err("public activity rider slot duplicated".into());
        }
    }
    found.ok_or("public activity rider slot missing".into())
}

fn on_ground(
    tree: &replica::tree::Tree,
    nodes: &Nodes,
    structure: &Structure,
    id: Id,
) -> Result<(Id, Xform), String> {
    let mut at = id;
    let mut chain = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    loop {
        if !seen.insert(at) {
            return Err("public physical ancestry cycle".into());
        }
        let n = nodes.get(&at).ok_or("public physical ancestor missing")?;
        if replica::world_model::plain(n.kind.as_str()) == scene::GROUND {
            let mut x = Xform::IDENTITY;
            for child in chain.iter().rev() {
                let child: &Xform = child;
                x = Xform {
                    pos: x.point(child.pos)?,
                    rot: x.rot.then(child.rot).map_err(|e| format!("{e:?}"))?,
                };
            }
            return Ok((at, x));
        }
        let p = node_pose(n)?;
        let parent = n.parent.ok_or("public physical ground missing")?;
        let parent_handle = tree
            .handle(parent)
            .ok_or("public physical ancestor missing")?;
        let point = match p.frame.slot {
            Some(slot) => match scene::slot_point(tree, parent_handle, slot) {
                Some(point) => point,
                None => ride_point(nodes, structure, parent, at, slot)?,
            },
            None => Vec3::ZERO,
        };
        chain.push(Xform {
            pos: point.plus(p.position).map_err(|e| format!("{e:?}"))?,
            rot: p.orientation,
        });
        at = parent;
    }
}

pub(super) fn check(
    tree: &replica::tree::Tree,
    nodes: &Nodes,
    structure: &Structure,
    catalogue: &skills::wear::Catalogue,
) -> Result<Vec<J>, String> {
    let mut faults = Vec::new();
    for (id, n) in nodes {
        if !structure.is_crew(n.kind.as_str()) {
            continue;
        }
        let has_load = n
            .parent
            .and_then(|id| nodes.get(&id))
            .is_some_and(|n| structure.is_part(n.kind.as_str()))
            || nodes
                .values()
                .any(|child| child.parent == Some(*id) && structure.is_part(child.kind.as_str()));
        let Some(value) = n.fields.get(&F_GRIPS) else {
            if has_load {
                return Err("public load contacts missing".into());
            }
            continue;
        };
        let holds = Holds::read(value).ok_or("public load contacts invalid")?;
        if holds.phase == RELEASED {
            continue;
        }
        let load = nodes
            .get(&holds.load)
            .ok_or("public contact load missing")?;
        if !structure.is_part(load.kind.as_str()) {
            return Err("public contact load definition missing".into());
        }
        let (ground, load_at) = on_ground(tree, nodes, structure, holds.load)?;
        if has_load && holds.holds.is_empty() {
            return Err("public load contacts empty".into());
        }
        for hold in holds.holds {
            let body = nodes.get(&hold.body).ok_or("public contact body missing")?;
            if replica::world_model::plain(body.kind.as_str()) != "souls:body" {
                return Err("public contact is not a body".into());
            }
            let build = catalogue
                .build_of(body.fields.get(&skills::wear::BODY))
                .map_err(str::to_owned)?;
            let (body_ground, feet) = on_ground(tree, nodes, structure, hold.body)?;
            if body_ground != ground {
                return Err("public contact frames have no common ground".into());
            }
            let carrier = Carrier {
                body: hold.body,
                feet: feet.pos,
                reach: sim::slots::standing_reach(build),
                grip: hold.at,
                hands: Some(hold.hands),
            };
            if let Err(r) = out_of_reach(&[carrier], (load_at.pos, load_at.rot)) {
                faults.push(obj(vec![
                    ("category", text("unsupported-part")),
                    ("reason", text(r.name)),
                    ("detail", text(r.detail)),
                ]));
            }
        }
    }
    for (part, n) in nodes {
        if !structure.is_part(n.kind.as_str()) {
            continue;
        }
        let h = tree.handle(*part).ok_or("public part missing")?;
        // Resolve the complete frame before any geometry exemption: missing
        // fixed-slot facts must never masquerade as a lawful carried relation.
        let (ground, _) = on_ground(tree, nodes, structure, *part)?;
        if scene::carried(tree, h) {
            continue;
        }
        let pose = node_pose(n)?;
        for (id, body) in nodes {
            if replica::world_model::plain(body.kind.as_str()) != "souls:body" {
                continue;
            }
            let build = catalogue
                .build_of(body.fields.get(&skills::wear::BODY))
                .map_err(str::to_owned)?;
            let (body_ground, feet) = on_ground(tree, nodes, structure, *id)?;
            if body_ground != ground {
                continue;
            }
            if scene::stands_in_at(
                tree,
                ground,
                *part,
                pose.frame,
                pose.position,
                pose.orientation,
                build.size.radius_mm(),
                feet.pos,
            )? {
                faults.push(obj(vec![
                    ("category", text("part-on-soul")),
                    ("reason", text("site.occupied")),
                    (
                        "detail",
                        text("native final-site occupancy intersects a public body"),
                    ),
                ]));
            }
        }
    }
    Ok(faults)
}
