//! Read-only physical checks of an exact public projection.
use super::*;
use replica::effects::Header;
#[path = "observe_snapshot.rs"]
mod snapshot;

pub(super) fn load_entries(entries: &J) -> Result<Kinds, String> {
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

// This is the ordinary public descriptor exported by worldd and served by
// gatewayd, not a second reconstruction of generated activity hashes.
fn served_pins(
    header: &Header,
    entries: &J,
    source: &str,
) -> Result<std::collections::BTreeSet<String>, String> {
    use replica::world_model::{parse_kinds, plain};
    let bound = |name: &str| header.kinds.iter().any(|k| k.as_str() == name);
    let kinds = match parse_kinds(source) {
        Ok(together) if together.keys().all(|k| bound(k)) => together,
        _ => {
            let mut separate = BTreeMap::new();
            for line in source.lines() {
                separate.extend(
                    parse_kinds(line).map_err(|e| format!("public kind descriptor: {e:?}"))?,
                );
            }
            separate
        }
    };
    let mut pins = std::collections::BTreeSet::new();
    for (name, kind) in &kinds {
        if !bound(name) {
            return Err("public descriptor/header pin mismatch".into());
        }
        if kind.owner == "thing"
            && plain(name) != "eden:thing"
            && entries.get(plain(name)).is_none()
        {
            return Err(format!("physical kind entry missing: {}", plain(name)));
        }
        pins.insert(name.clone());
    }
    for line in source.lines().map(str::trim) {
        if let Some(row) = line.strip_prefix("# souls-boot-activity ") {
            let fields: Vec<_> = row.split_whitespace().collect();
            let [target, activity] = fields.as_slice() else {
                return Err("public activity descriptor invalid".into());
            };
            if kinds.get(*target).is_none_or(|k| k.owner != "place") || !bound(activity) {
                return Err("public activity descriptor/header pin mismatch".into());
            }
            pins.insert((*activity).to_owned());
        }
    }
    Ok(pins)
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
pub(super) fn reconstruct(
    header: &Header,
    projection: &Value,
) -> Result<(replica::tree::Tree, Nodes), String> {
    replica::stream::public::validate_projection(header, projection).map_err(refusal)?;
    let Value::Map(m) = projection else {
        return Err("public projection is not a map".into());
    };
    // Transfers/opaque records need their actual owners and frames. Do not invent them.
    for field in [4, 8, 9] {
        if let Some(Value::Array(records)) = m.get(&field)
            && !records.is_empty()
        {
            return Err(
                "public physical records include unresolved transfer or opaque state".into(),
            );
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
        // Public bodies own body-of links to external Soul ids, not hidden nodes.
        // Preserve that exact reference; physical member/joint endpoints still need records.
        let external_soul = replica::world_model::plain(l.ty.as_str()) == "souls:body-of"
            && l.owner == End::First
            && nodes
                .get(&l.ends[0])
                .is_some_and(|n| replica::world_model::plain(n.kind.as_str()) == "souls:body");
        if !external_soul && !l.ends.iter().all(|e| seen.contains(e)) {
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

#[derive(Default)]
struct PhysicalContext<'a> {
    descriptors: Option<&'a str>,
    boundary: Option<i64>,
}

// Catalogue bytes must already match the captured public boot fingerprint.
#[cfg(test)]
fn inspect(
    header: &Header,
    projection: &Value,
    entries: &J,
    catalogue: Option<&str>,
    entry: (Id, Vec3),
) -> J {
    match physical(
        header,
        projection,
        entries,
        catalogue,
        entry,
        false,
        PhysicalContext::default(),
    ) {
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
    declared_absent: bool,
    context: PhysicalContext<'_>,
) -> Result<Vec<J>, String> {
    let catalogue = match catalogue {
        Some(bytes) => {
            skills::wear::Catalogue::read(bytes).map_err(|e| format!("body-catalogue: {e}"))?
        }
        None if declared_absent => skills::wear::Catalogue::default(),
        None => return Err("body-catalogue missing".into()),
    };
    let (tree, nodes) = reconstruct(header, projection)?;
    let kinds = load_entries(entries)?;
    let pins = match context.descriptors {
        Some(source) => served_pins(header, entries, source)?,
        None => kinds.admits().into_keys().collect(),
    };
    let structure = Structure::from_entries(entries);
    snapshot::coherent_time(&nodes, &structure, context.boundary)?;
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
        if !native && !structure.is_crew(n.kind.as_str()) && !pins.contains(n.kind.as_str()) {
            return Err(format!(
                "physical kind entry missing or revision mismatch: {}",
                n.kind.as_str()
            ));
        }
        if structure.is_part(n.kind.as_str())
            && !matches!(
                n.fields.get(&sim::ground::scene::F_SOLIDS),
                Some(Value::Array(_))
            )
        {
            return Err("public part geometry missing".into());
        }
        if (structure.is_part(n.kind.as_str()) || structure.is_assembly(n.kind.as_str()))
            && !pins.contains(n.kind.as_str())
        {
            return Err("structural kind entry revision mismatch".into());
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
    faults.extend(snapshot::check(&tree, &nodes, &structure, &catalogue)?);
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
        let illegal = match surface.place_built(id, p.frame, p.position, p.orientation, build) {
            Err(r) => Some(r),
            Ok(body) if body.pose != p => Some(replica::effects::Refusal {
                name: "body.pose-not-supported",
                detail: "public body pose or support differs from admitted surface pose".into(),
            }),
            Ok(_) => None,
        };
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

// One public player persists across samples; no full-capture replay per check.
pub(super) struct Session {
    pub(super) header: Option<Header>,
    pub(super) player: Option<replica::stream::public::PublicPlayer>,
    entries: J,
    catalogue: Option<String>,
    entry: (Id, Vec3),
    anchor: Option<Id>,
    declared_absent: bool,
    failed: bool,
    descriptors: Option<String>,
    boundary: Option<i64>,
    pending_boundary: Option<i64>,
}
impl Session {
    fn new(
        entries: J,
        catalogue: Option<String>,
        entry: (Id, Vec3),
        declared_absent: bool,
    ) -> Self {
        Self {
            header: None,
            player: None,
            entries,
            catalogue,
            entry,
            anchor: None,
            declared_absent,
            failed: false,
            descriptors: None,
            boundary: None,
            pending_boundary: None,
        }
    }
    fn verify_boundary(&mut self) -> Result<(), String> {
        self.player
            .as_mut()
            .ok_or("public baseline missing")?
            .verify()
            .map_err(refusal)?;
        if let Some(at) = self.pending_boundary.take() {
            self.boundary = Some(at);
        }
        Ok(())
    }
    pub(super) fn command(&mut self, input: &J) -> Result<J, String> {
        if self.failed {
            return Err("public observer session already failed".into());
        }
        let result = self.apply(input);
        if result.is_err() {
            self.failed = true;
            self.boundary = None;
            self.pending_boundary = None;
        }
        result
    }
    fn apply(&mut self, input: &J) -> Result<J, String> {
        let bytes = |key| {
            replica::encode::from_hex(
                input
                    .get(key)
                    .and_then(J::str)
                    .ok_or("public bytes missing")?,
            )
            .map_err(|e| format!("public bytes: {e:?}"))
        };
        match input
            .get("op")
            .and_then(J::str)
            .ok_or("public operation missing")?
        {
            "baseline" => {
                self.boundary = None;
                self.pending_boundary = None;
                let h = bytes("header")?;
                self.player = Some(
                    replica::stream::public::PublicPlayer::start(&h, &bytes("baseline")?)
                        .map_err(refusal)?,
                );
                self.header = Some(Header::read(&h).map_err(refusal)?);
            }
            "part" => {
                self.boundary = None;
                self.pending_boundary = None;
                let b = bytes("bytes")?;
                let p = self.player.as_mut().ok_or("public baseline missing")?;
                if input.get("deferred") == Some(&J::Bool(true)) {
                    self.pending_boundary = Some(p.play_deferred(&b).map_err(refusal)?.to);
                } else {
                    self.boundary = Some(p.play(&b).map_err(refusal)?.to);
                }
            }
            "verify" => self.verify_boundary()?,
            "cross" => {
                let g = bytes("generation")?;
                let d = bytes("digest")?;
                self.player
                    .as_mut()
                    .ok_or("public baseline missing")?
                    .cross(&g, &d)
                    .map_err(refusal)?;
                self.verify_boundary()?;
            }
            "inspect" => {
                self.verify_boundary()?;
                let p = self.player.as_mut().ok_or("public baseline missing")?;
                let entry = if let Some(body) = self.anchor {
                    let Value::Map(state) = p.state() else {
                        return Err("public projection missing".into());
                    };
                    let Some((_, record)) = pairs(state.get(&2).ok_or("public nodes missing")?)?
                        .into_iter()
                        .find(|(id, _)| *id == body)
                    else {
                        return Ok(obj(vec![
                            ("proved", J::Bool(false)),
                            ("faults", J::Arr(vec![])),
                            ("unproved", text("public physical anchor missing")),
                        ]));
                    };
                    let n = replica::effects::NodeState::read(&record).map_err(refusal)?;
                    let pose = node_pose(&n)?;
                    if pose.frame.slot.is_some() {
                        return Err("public setup anchor is slotted".into());
                    }
                    (pose.frame.node, pose.position)
                } else {
                    self.entry
                };
                let result = physical(
                    self.header.as_ref().ok_or("public header missing")?,
                    p.state(),
                    &self.entries,
                    self.catalogue.as_deref(),
                    entry,
                    self.declared_absent,
                    PhysicalContext {
                        descriptors: self.descriptors.as_deref(),
                        boundary: self.boundary,
                    },
                );
                return Ok(match result {
                    Ok(faults) => obj(vec![("proved", J::Bool(true)), ("faults", J::Arr(faults))]),
                    Err(reason) => obj(vec![
                        ("proved", J::Bool(false)),
                        ("faults", J::Arr(vec![])),
                        ("unproved", text(reason)),
                    ]),
                });
            }
            _ => return Err("unknown public operation".into()),
        }
        Ok(obj(vec![("accepted", J::Bool(true))]))
    }
}

pub(super) fn configure(input: &J) -> Result<Session, String> {
    if input.get("op").and_then(J::str) != Some("configure") {
        return Err("public configuration required first".into());
    }
    let entries = input
        .get("entries")
        .ok_or("public entries missing")?
        .clone();
    let catalogue = match input.get("catalogue") {
        Some(J::Str(s)) => Some(s.clone()),
        Some(J::Null) => None,
        _ => return Err("public catalogue declaration missing".into()),
    };
    let declared_absent = input.get("catalogueAbsent") == Some(&J::Bool(true));
    if catalogue.is_none() && !declared_absent {
        return Err("body-catalogue missing".into());
    }
    let entry = input.get("entry").ok_or("public entry anchor missing")?;
    if let Some(body) = entry.get("body").and_then(J::str) {
        let bytes = replica::encode::from_hex(body).map_err(|e| format!("anchor id: {e:?}"))?;
        let id = replica::effects::read_id(
            &replica::encode::decode(&bytes)
                .map_err(|e| format!("anchor id: {e:?}"))?
                .value,
        )
        .map_err(refusal)?;
        let mut session = Session::new(entries, catalogue, (id, Vec3::ZERO), declared_absent);
        session.anchor = Some(id);
        session.descriptors = input.get("descriptors").and_then(J::str).map(str::to_owned);
        return Ok(session);
    }
    let bytes = replica::encode::from_hex(
        entry
            .get("node")
            .and_then(J::str)
            .ok_or("public entry node missing")?,
    )
    .map_err(|e| format!("entry id: {e:?}"))?;
    let node = replica::effects::read_id(
        &replica::encode::decode(&bytes)
            .map_err(|e| format!("entry id: {e:?}"))?
            .value,
    )
    .map_err(refusal)?;
    let at = entry
        .get("at")
        .and_then(J::arr)
        .ok_or("public entry position missing")?;
    if at.len() != 3 {
        return Err("public entry position has three coordinates".into());
    }
    let coordinate = |v: &J| {
        if let J::Int(n) = v {
            i64::try_from(*n).map_err(|_| "entry coordinate out of range".to_owned())
        } else {
            Err("entry coordinate is not an integer".into())
        }
    };
    let at = Vec3::new(
        coordinate(&at[0])?,
        coordinate(&at[1])?,
        coordinate(&at[2])?,
    );
    Ok(Session::new(
        entries,
        catalogue,
        (node, at),
        declared_absent,
    ))
}

pub fn serve() {
    use std::io::{BufRead, Write};
    let mut session: Option<Session> = None;
    let stdin = io::stdin();
    let mut stdout = io::stdout().lock();
    for line in stdin.lock().lines() {
        let result = line
            .map_err(|e| e.to_string())
            .and_then(|line| json::parse(&line))
            .and_then(|input| {
                if let Some(session) = session.as_mut() {
                    session.command(&input)
                } else {
                    session = Some(configure(&input)?);
                    Ok(obj(vec![("accepted", J::Bool(true))]))
                }
            });
        let failed = result.is_err();
        let answer = result.unwrap_or_else(|reason| {
            obj(vec![
                ("proved", J::Bool(false)),
                ("faults", J::Arr(vec![])),
                ("unproved", text(reason)),
            ])
        });
        if writeln!(stdout, "{}", answer.to_json())
            .and_then(|_| stdout.flush())
            .is_err()
            || failed
        {
            break;
        }
    }
}

#[cfg(test)]
#[path = "observe_tests.rs"]
mod tests;
