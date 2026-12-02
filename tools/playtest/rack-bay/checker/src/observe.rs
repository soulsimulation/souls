//! Read-only physical checks of an exact public projection.
use super::*;
use replica::effects::Header;

fn load_entries(entries: &J) -> Result<Kinds, String> {
    let mut sources = Vec::new();
    for (label, entry) in entries.obj().ok_or("entries are not an object")? {
        let mut entry = entry.clone();
        if let J::Obj(fields) = &mut entry {
            fields.retain(|(k, _)| k != "forms" && k != "roles");
            if let Some((_, J::Obj(state))) = fields.iter_mut().find(|(k, _)| k == "state") {
                state.retain(|(_, f)| f.get("type").and_then(J::str) != Some("timed"));
            }
        }
        if let Ok(source) = entry_to_kind(&entry.to_json()) {
            sources.push((label.clone(), source));
        }
    }
    let mut kinds = Kinds::default();
    kinds.load(
        &sources
            .iter()
            .map(|(a, b)| (a.as_str(), b.as_str()))
            .collect::<Vec<_>>(),
    );
    Ok(kinds)
}

fn refusal(r: replica::effects::Refusal) -> String {
    format!("{}: {}", r.name, r.detail)
}

fn pairs(v: &Value) -> Result<Vec<(Id, Value)>, String> {
    let Value::Array(rows) = v else {
        return Err("public records are not pairs".into());
    };
    rows.iter()
        .map(|row| {
            let Value::Array(pair) = row else {
                return Err("public record is not a pair".into());
            };
            let [id, value] = pair.as_slice() else {
                return Err("public record pair length".into());
            };
            Ok((
                replica::effects::read_id(id).map_err(refusal)?,
                value.clone(),
            ))
        })
        .collect()
}

fn node_pose(n: &replica::effects::NodeState) -> Result<Pose, String> {
    let Some(Value::Map(mut p)) = n.place.clone() else {
        return Err("public node has no physical pose".into());
    };
    let mut frame = vec![n.parent.ok_or("public node has no parent")?.to_value()];
    if let Some(slot) = n.slot {
        frame.push(Value::Uint(slot));
    }
    p.insert(1, Value::Array(frame));
    replica::effects::read_pose(&Value::Map(p)).map_err(refusal)
}

type Nodes = BTreeMap<Id, replica::effects::NodeState>;
fn reconstruct(
    header: &Header,
    projection: &Value,
) -> Result<(replica::tree::Tree, Nodes), String> {
    replica::stream::public::validate_projection(header, projection).map_err(refusal)?;
    let Value::Map(m) = projection else {
        return Err("public projection is not a map".into());
    };
    // Transfers/opaque records need their actual owners and frames. Do not invent them.
    for field in [4, 5, 6] {
        if let Some(Value::Array(records)) = m.get(&field) {
            if !records.is_empty() {
                return Err(
                    "public physical records include unresolved transfer or opaque state".into(),
                );
            }
        }
    }
    let nodes: Nodes = pairs(m.get(&2).ok_or("public nodes missing")?)?
        .into_iter()
        .map(|(id, v)| Ok((id, replica::effects::NodeState::read(&v).map_err(refusal)?)))
        .collect::<Result<_, String>>()?;
    let root = nodes.get(&header.zone).ok_or("public root missing")?;
    let mut tree = replica::tree::Tree::start(header.zone, root.kind.clone());
    let mut changes: Vec<Change> = root
        .fields
        .iter()
        .map(|(field, to)| Change::Set {
            node: header.zone,
            field: *field,
            to: to.clone(),
            by: None,
        })
        .collect();
    let mut remaining = nodes.clone();
    remaining.remove(&header.zone);
    let mut seen = std::collections::BTreeSet::from([header.zone]);
    while !remaining.is_empty() {
        let id = *remaining
            .iter()
            .find(|(_, n)| n.parent.is_some_and(|p| seen.contains(&p)))
            .ok_or("public parent or physical frame missing")?
            .0;
        let n = remaining.remove(&id).unwrap();
        changes.push(Change::Create {
            node: id,
            kind: n.kind.clone(),
            pose: node_pose(&n)?,
            audience: n.audience,
            fields: n.fields.clone(),
        });
        seen.insert(id);
    }
    for (id, v) in pairs(m.get(&3).ok_or("public links missing")?)? {
        let l = replica::effects::LinkState::read(&v).map_err(refusal)?;
        if !l.ends.iter().all(|e| seen.contains(e)) {
            return Err("public link endpoint missing".into());
        }
        changes.push(Change::Link {
            link: id,
            ty: l.ty,
            ends: l.ends,
            owner: l.owner,
            audience: l.audience,
        });
    }
    let part = replica::effects::Part::of_effects(
        header.hash().to_bytes(),
        vec![effect(0, header.zone, changes)],
    )
    .map_err(refusal)?;
    tree.apply(header, &part).map_err(refusal)?;
    Ok((tree, nodes))
}

// Catalogue bytes must already match the captured public boot fingerprint.
fn inspect(
    header: &Header,
    projection: &Value,
    entries: &J,
    catalogue: Option<&str>,
    entry: (Id, Vec3),
) -> J {
    match physical(header, projection, entries, catalogue, entry) {
        Ok(faults) => obj(vec![("proved", J::Bool(true)), ("faults", J::Arr(faults))]),
        Err(reason) => obj(vec![
            ("proved", J::Bool(false)),
            ("faults", J::Arr(vec![])),
            ("unproved", text(reason)),
        ]),
    }
}
fn physical(
    header: &Header,
    projection: &Value,
    entries: &J,
    catalogue: Option<&str>,
    entry: (Id, Vec3),
) -> Result<Vec<J>, String> {
    let catalogue = skills::wear::Catalogue::read(catalogue.ok_or("body-catalogue missing")?)
        .map_err(|e| format!("body-catalogue: {e}"))?;
    let (tree, nodes) = reconstruct(header, projection)?;
    let kinds = load_entries(entries)?;
    let pins = kinds.admits();
    let structure = Structure::from_entries(entries);
    let mut faults = Vec::new();
    for (id, n) in &nodes {
        let plain = n.kind.as_str().split('@').next().unwrap_or("");
        // These are the engine's native record categories consumed by Scene and
        // the body resolver. Other physical kinds require their exact entry.
        let native = *id == header.zone
            || matches!(
                plain,
                "souls:body" | "souls:soul" | "souls:kind" | "eden:thing"
            )
            || [
                sim::ground::scene::GROUND,
                sim::ground::scene::FLOOR,
                sim::ground::scene::ROOM,
                sim::ground::scene::WINDOW,
                sim::ground::scene::PLACE,
                sim::ground::scene::DOORWAY,
            ]
            .contains(&plain);
        if !native && !structure.is_crew(n.kind.as_str()) && !pins.contains_key(n.kind.as_str()) {
            return Err("physical kind entry missing or revision mismatch".into());
        }
        if structure.is_part(n.kind.as_str())
            && !matches!(
                n.fields.get(&sim::ground::scene::F_SOLIDS),
                Some(Value::Array(_))
            )
        {
            return Err("public part geometry missing".into());
        }
        if structure.is_part(n.kind.as_str()) || structure.is_assembly(n.kind.as_str()) {
            if !pins.contains_key(n.kind.as_str()) {
                return Err("structural kind entry revision mismatch".into());
            }
        }
        if structure.is_assembly(n.kind.as_str()) {
            let (field, to) = n
                .fields
                .iter()
                .next()
                .ok_or("assembly has no public field for unchanged support query")?;
            let query = effect(
                1,
                *id,
                vec![Change::Set {
                    node: *id,
                    field: *field,
                    to: to.clone(),
                    by: None,
                }],
            );
            if let Err(r) = structure.check(&tree, &[query]) {
                if r.name.starts_with("support.") {
                    faults.push(obj(vec![
                        ("category", text("unsupported-part")),
                        ("reason", text(r.name)),
                        ("detail", text(r.detail)),
                    ]));
                } else {
                    return Err(refusal(r));
                }
            }
        }
    }
    let bodies = nodes
        .iter()
        .filter(|(_, n)| n.kind.as_str().starts_with("souls:body@"))
        .map(|(id, n)| {
            Ok((
                *id,
                node_pose(n)?,
                catalogue
                    .build_of(n.fields.get(&skills::wear::BODY))
                    .map_err(str::to_owned)?,
            ))
        })
        .collect::<Result<Vec<_>, String>>()?;
    if bodies.is_empty() {
        return Err("public bodies missing".into());
    }
    let ground = nodes.get(&entry.0).ok_or("public entry ground missing")?;
    if !ground.kind.as_str().starts_with("eden:ground@") {
        return Err("public entry is not open ground".into());
    }
    let doors = sim::links::Doors::new(header.clone(), replica::tree::Rules::default(), 1);
    let mut town = sim::walk::town::Town::new_on(tree.frozen(), entry.0, doors, 1)?;
    town.prepare_classes(bodies.iter().map(|(_, _, b)| b.size))?;
    for (id, p, build) in bodies {
        let surfaces = town
            .surfaces_for(build.size)
            .ok_or("body class surface missing")?;
        let anchor = surfaces.get(&entry.0).ok_or("entry surface missing")?;
        anchor
            .place_built(
                id,
                Frame {
                    node: entry.0,
                    slot: None,
                },
                entry.1,
                Quat::IDENTITY,
                build,
            )
            .map_err(|r| format!("entry anchor unproved: {}", refusal(r)))?;
        if p.frame.slot.is_some() {
            return Err("slotted body physical check unproved".into());
        }
        let surface = surfaces.get(&p.frame.node).ok_or("body surface missing")?;
        let illegal = surface
            .place_built(id, p.frame, p.position, p.orientation, build)
            .err();
        if let Some(r) = illegal {
            faults.push(obj(vec![
                ("category", text("soul-stuck")),
                ("reason", text(r.name)),
                ("detail", text(r.detail)),
            ]));
        } else if town.cut_off(entry, p.frame.node, p.position, build.size) {
            faults.push(obj(vec![
                ("category", text("soul-stuck")),
                ("reason", text("ground.enclosed")),
            ]));
        }
    }
    Ok(faults)
}

#[cfg(test)]
#[path = "observe_tests.rs"]
mod tests;
