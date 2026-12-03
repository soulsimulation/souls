//! Existing native rules applied to exact committed public facts, not a sweep.
use super::*;
use sim::activity::carry::grips::{F_GRIPS, Holds, RELEASED};
use sim::ground::scene::{self, Xform};
use worldd::assembly::{Carrier, out_of_reach};

fn on_ground(tree: &replica::tree::Tree, id: Id) -> Result<(Id, Xform), String> {
    let start = tree.handle(id).ok_or("public physical node missing")?;
    let mut at = start;
    loop {
        let n = tree.node(at).ok_or("public physical ancestor missing")?;
        if replica::world_model::plain(n.kind().as_str()) == scene::GROUND {
            return Ok((n.id(), scene::xform_to(tree, start, at)?));
        }
        at = n
            .parent()
            .and_then(|id| tree.handle(id))
            .ok_or("public physical ground missing")?;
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
        let (ground, load_at) = on_ground(tree, holds.load)?;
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
            let (body_ground, feet) = on_ground(tree, hold.body)?;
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
        if scene::carried(tree, h) {
            continue;
        }
        let (ground, _) = on_ground(tree, *part)?;
        let pose = node_pose(n)?;
        for (id, body) in nodes {
            if replica::world_model::plain(body.kind.as_str()) != "souls:body" {
                continue;
            }
            let build = catalogue
                .build_of(body.fields.get(&skills::wear::BODY))
                .map_err(str::to_owned)?;
            let (body_ground, feet) = on_ground(tree, *id)?;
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
