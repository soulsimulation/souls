//! Pre-join geometry of committed creator placements. No creator policy or staging search.
use super::*;
use sim::ground::scene::{self, Solid};

type R<T> = Result<T, String>;

fn geometry(
    tree: &replica::tree::Tree,
    ground: Id,
    stocks: &[Id],
    _footprint: &[[i64; 2]; 4],
    approaches: &[(J, J)],
) -> R<Vec<J>> {
    use sim::activity::carry::{overlap, raise::Spec};
    let gh = tree.handle(ground).ok_or("fixture ground missing")?;
    let boxes = stocks
        .iter()
        .map(|id| {
            let h = tree.handle(*id).ok_or("fixture stock missing")?;
            let b = scene::solids_under(tree, h, gh)?;
            if b.is_empty() {
                return Err("fixture stock geometry missing".into());
            }
            Ok(b)
        })
        .collect::<R<Vec<_>>>()?;
    for (i, a) in boxes.iter().enumerate() {
        for (j, b) in boxes[..i].iter().enumerate() {
            if a.iter().any(|a| {
                b.iter()
                    .any(|b| a.y0 < b.y1 && b.y0 < a.y1 && overlap(&a.ring, &b.ring))
            }) {
                return Err(format!("fixture.stock-overlap: stocks {j} and {i}"));
            }
        }
    }
    for (i, a) in boxes.iter().enumerate() {
        for &child in tree.children(gh).ok_or("fixture ground children missing")? {
            if tree.node(child).is_some_and(|n| stocks.contains(&n.id())) {
                continue;
            }
            let other = scene::Scene::of_child(tree, gh, child, None)?.solids;
            if a.iter().any(|a| {
                other
                    .iter()
                    .any(|b| a.y0 < b.y1 && b.y0 < a.y1 && overlap(&a.ring, &b.ring))
            }) {
                return Err(format!("fixture.stock-fixed-overlap: stock {i}"));
            }
        }
    }
    let mut hypotheses = Vec::new();
    for (i, (entry, slot)) in approaches.iter().enumerate() {
        sim::activity::carry::Load::of(entry).map_err(|r| format!("fixture load: {r}"))?;
        sim::activity::carry::grips::grips_of(entry).map_err(|r| format!("fixture grips: {r}"))?;
        // Stocks are direct ground children. Remove only this exact stock subtree, never equal-looking boxes.
        let mut fixed = Vec::new();
        for &child in tree.children(gh).ok_or("fixture ground children missing")? {
            if tree
                .node(child)
                .is_some_and(|n| Some(&n.id()) == stocks.get(i))
            {
                continue;
            }
            fixed.extend(scene::Scene::of_child(tree, gh, child, None)?.solids);
        }
        // This standing target is not the member controller's rotated-foot,
        // half-thickness raise lay, nor a promise about later stock positions.
        // Keep its native verdict as a hypothesis; the actual moves still have
        // their own collision, support and reach admission at execution time.
        let mut hypothesis = vec![
            ("stock", num(i as i64)),
            ("executionProved", J::Bool(false)),
        ];
        match motion::arrival(entry, slot, Spec::of(entry).is_some(), &fixed) {
            Ok(_) => hypothesis.push(("clear", J::Bool(true))),
            Err(reason) => {
                hypothesis.push(("clear", J::Bool(false)));
                hypothesis.push(("reason", text(reason.name)));
                hypothesis.push(("detail", text(reason.detail)));
            }
        }
        hypotheses.push(obj(hypothesis));
    }
    Ok(hypotheses)
}

fn read_id(v: &J) -> R<Id> {
    let bytes = replica::encode::from_hex(v.str().ok_or("fixture id missing")?)
        .map_err(|e| format!("fixture id: {e:?}"))?;
    let value = replica::encode::decode(&bytes)
        .map_err(|e| format!("fixture id: {e:?}"))?
        .value;
    replica::effects::read_id(&value).map_err(|r| r.detail)
}

fn prepared(input: &J) -> R<J> {
    let configuration = input
        .get("configuration")
        .ok_or("fixture configuration missing")?;
    let entries = configuration
        .get("entries")
        .ok_or("fixture entries missing")?;
    let mut session = observe::configure(configuration)?;
    let events = input
        .get("events")
        .and_then(J::arr)
        .ok_or("fixture capture missing")?;
    if events.is_empty() {
        return Err("fixture capture empty".into());
    }
    let mut measuring = false;
    for event in events {
        if event.get("op").and_then(J::str) == Some("measurement-start") {
            // Driver metadata, handled as in physical-observer.mjs; never a public Part.
            if session.header.is_none() || measuring || event.obj().is_none_or(|v| v.len() != 1) {
                return Err("fixture measurement boundary requires configured setup".into());
            }
            let gate = session.command(&obj(vec![("op", text("inspect"))]))?;
            if gate.get("proved") != Some(&J::Bool(true))
                || gate
                    .get("faults")
                    .and_then(J::arr)
                    .is_none_or(|v| !v.is_empty())
            {
                return Err("fixture measurement setup physical gate refused".into());
            }
            measuring = true;
        } else {
            // Unknown operations still reach the unchanged strict reader and refuse.
            session.command(event)?;
        }
    }
    let inspection = session.command(&obj(vec![("op", text("inspect"))]))?;
    if inspection.get("proved") != Some(&J::Bool(true))
        || inspection
            .get("faults")
            .and_then(J::arr)
            .is_none_or(|v| !v.is_empty())
    {
        return Err(format!(
            "fixture strict physical gate refused: {}",
            inspection.to_json()
        ));
    }
    let header = session.header.as_ref().ok_or("fixture header missing")?;
    let player = session
        .player
        .as_ref()
        .ok_or("fixture public player missing")?;
    let (tree, nodes) = observe::reconstruct(header, player.state())?;
    if nodes
        .values()
        .any(|n| n.fields.contains_key(&replica::kinds::solid::F_HELD_BOX))
    {
        return Err("fixture stored held geometry is outside ordinary preparation".into());
    }
    let ground = read_id(input.get("ground").ok_or("fixture ground missing")?)?;
    let gh = tree.handle(ground).ok_or("fixture ground missing")?;
    let scene = scene::Scene::of(&tree, ground)?;
    if !scene.open {
        return Err("fixture requires open ground".into());
    }
    if !scene.waters.is_empty() {
        return Err("fixture.water: preparation requires ground without water".into());
    }
    let fields = tree.node(gh).ok_or("fixture ground missing")?.fields();
    match (fields.get(&scene::F_TILE_SIZE), fields.get(&scene::F_TILES)) {
        (None, None) => {}
        (Some(_), Some(Value::Array(rows))) if scene.terrain.is_some() && !rows.is_empty() => {
            // Scene::of has validated every tile and its complete bilinear height grid. Zero has one
            // signed i32 little-endian encoding: certify all samples, including overwritten tile rows.
            // Native ground is zero outside the tiles. Preserve their classes and all other fields.
            for (i, row) in rows.iter().enumerate() {
                let Value::Array(row) = row else {
                    return Err("fixture.terrain-representation: tile row missing".into());
                };
                let Some(Value::Bytes(heights)) = row.get(2) else {
                    return Err("fixture.terrain-representation: height bytes missing".into());
                };
                if heights.iter().any(|b| *b != 0) {
                    return Err(format!("fixture.terrain-nonzero-height: tile row {i}"));
                }
            }
        }
        _ => {
            return Err("fixture.terrain-representation: complete validated tiles required".into());
        }
    }
    let plan_id = read_id(input.get("planId").ok_or("fixture plan id missing")?)?;
    let plan = input.get("plan").ok_or("fixture plan missing")?;
    let kind = plan
        .get("kind")
        .and_then(J::str)
        .ok_or("fixture plan kind missing")?;
    if entries.get(kind) != Some(plan) {
        return Err("fixture plan differs from bound entry".into());
    }
    let plan_node = nodes.get(&plan_id).ok_or("fixture plan node missing")?;
    if replica::world_model::plain(plan_node.kind.as_str()) != kind
        || plan_node.parent != Some(ground)
        || plan_node.slot.is_some()
    {
        return Err("fixture plan frame or kind mismatch".into());
    }
    let transform = scene::xform_to(&tree, tree.handle(plan_id).unwrap(), gh)?;
    if replica::kinds::solid::tilted(transform.rot).map_err(|e| format!("{e:?}"))?
        || transform.pos.y != 0
    {
        return Err("fixture plan requires a level ground pose".into());
    }
    let slots = plan
        .get("slots")
        .and_then(J::obj)
        .ok_or("fixture plan slots missing")?;
    let stocks = input
        .get("stocks")
        .and_then(J::arr)
        .ok_or("fixture stocks missing")?;
    if slots.is_empty() || slots.len() != stocks.len() {
        return Err("fixture stock count differs from plan".into());
    }
    let mut ids = Vec::new();
    let mut names = std::collections::BTreeSet::new();
    let mut approaches = Vec::new();
    let mut all_targets = Vec::<replica::kinds::solid::Solid>::new();
    for stock in stocks {
        let label = stock
            .get("place")
            .and_then(J::str)
            .ok_or("fixture stock place missing")?;
        if !names.insert(label) {
            return Err("fixture duplicate place".into());
        }
        let slot = slots
            .iter()
            .find(|(n, _)| n == label)
            .map(|(_, v)| v)
            .ok_or("fixture unknown place")?;
        let id = read_id(stock.get("id").ok_or("fixture stock id missing")?)?;
        if ids.contains(&id) {
            return Err("fixture duplicate stock".into());
        }
        let node = nodes.get(&id).ok_or("fixture stock node missing")?;
        let plain = replica::world_model::plain(node.kind.as_str());
        if node.parent != Some(ground)
            || node.slot.is_some()
            || !slot
                .get("kinds")
                .and_then(J::arr)
                .is_some_and(|a| a.iter().any(|k| k.str() == Some(plain)))
        {
            return Err("fixture stock is not its plan's loose ground part".into());
        }
        let entry = entries.get(plain).ok_or("fixture stock entry missing")?;
        let at = slot
            .get("at_mm")
            .and_then(J::arr)
            .filter(|a| a.len() == 3)
            .ok_or("fixture target position missing")?;
        if at.iter().any(|n| !matches!(n, J::Int(_))) {
            return Err("fixture target position must be integer millimetres".into());
        }
        let at = transform.point(vec3(slot.get("at_mm").unwrap()))?;
        // Existing arrival transport is whole-mm/yaw. Never truncate a composed pose to fit it.
        if [at.x, at.y, at.z].iter().any(|v| v % 1000 != 0) {
            return Err("fixture target is not whole millimetres".into());
        }
        let local =
            Quat::from_yaw_mdeg(int(slot.get("turn_mdeg"))).map_err(|e| format!("{e:?}"))?;
        let turn = transform.rot.then(local).map_err(|e| format!("{e:?}"))?;
        // Current plan placement is unturned. Other yaw transport needs an exact native API, not an inferred angle.
        if transform.rot != Quat::IDENTITY {
            return Err("fixture arrival requires an unturned plan frame".into());
        }
        let solids = scene::solids_for_entry(entry)?.ok_or("fixture target geometry missing")?;
        let projected =
            replica::kinds::solid::now(&BTreeMap::from([(scene::F_SOLIDS, solids)]), at, turn)?;
        if projected.is_empty() {
            return Err("fixture target geometry empty".into());
        }
        all_targets.extend(projected);
        let J::Obj(mut adapted) = slot.clone() else {
            return Err("fixture slot malformed".into());
        };
        adapted.retain(|(k, _)| k != "at_mm");
        adapted.push((
            "at_mm".into(),
            J::Arr(vec![num(at.x / 1000), num(at.y / 1000), num(at.z / 1000)]),
        ));
        approaches.push((entry.clone(), J::Obj(adapted)));
        ids.push(id);
    }
    let mut extent = [i64::MAX, i64::MAX, i64::MIN, i64::MIN];
    for s in &all_targets {
        for p in s.ring {
            extent[0] = extent[0].min(p[0]);
            extent[1] = extent[1].min(p[1]);
            extent[2] = extent[2].max(p[0]);
            extent[3] = extent[3].max(p[1]);
        }
    }
    let footprint = ground::ring(extent[0], extent[1], extent[2], extent[3]);
    let standing_arrival_hypotheses = geometry(&tree, ground, &ids, &footprint, &approaches)?;
    let stock_geometry = ids
        .iter()
        .map(|id| {
            let h = tree.handle(*id).ok_or("fixture stock missing")?;
            let pose = scene::xform_to(&tree, h, gh)?;
            let boxes = scene::solids_under(&tree, h, gh)?;
            Ok(obj(vec![
                (
                    "node",
                    text(replica::encode::to_hex(
                        &encode(&id.to_value()).map_err(|e| e.to_string())?,
                    )),
                ),
                (
                    "at_um",
                    J::Arr(
                        [pose.pos.x, pose.pos.y, pose.pos.z]
                            .into_iter()
                            .map(num)
                            .collect(),
                    ),
                ),
                (
                    "turn",
                    J::Arr(pose.rot.parts().into_iter().map(num).collect()),
                ),
                (
                    "boxes",
                    J::Arr(
                        boxes
                            .into_iter()
                            .map(|b| {
                                obj(vec![
                                    (
                                        "ring_um",
                                        J::Arr(
                                            b.ring
                                                .into_iter()
                                                .map(|p| J::Arr(p.into_iter().map(num).collect()))
                                                .collect(),
                                        ),
                                    ),
                                    ("y_um", J::Arr(vec![num(b.y0), num(b.y1)])),
                                ])
                            })
                            .collect(),
                    ),
                ),
            ]))
        })
        .collect::<R<Vec<_>>>()?;
    Ok(obj(vec![
        ("stockGeometry", J::Arr(stock_geometry)),
        (
            "standingArrivalHypotheses",
            J::Arr(standing_arrival_hypotheses),
        ),
        (
            "planFootprint_um",
            J::Arr(
                footprint
                    .into_iter()
                    .map(|p| J::Arr(p.into_iter().map(num).collect()))
                    .collect(),
            ),
        ),
        ("proved", J::Bool(true)),
        ("stocks", num(ids.len() as i64)),
        (
            "coverage",
            text(
                "committed stock envelopes; future footprint and standing arrival hypotheses reported only, not executed pickup, raise paths, whole-build routing or support faces",
            ),
        ),
        (
            "publicDigest",
            text(replica::encode::to_hex(player.digest())),
        ),
    ]))
}

pub fn check(input: &J) -> J {
    let mut result = prepared(input)
        .unwrap_or_else(|reason| obj(vec![("proved", J::Bool(false)), ("unproved", text(reason))]));
    if let J::Obj(fields) = &mut result {
        fields.push((
            "geometrySources".into(),
            obj(vec![
                (
                    "solid",
                    text(replica::encode::to_hex(&replica::ids::sha256(
                        include_bytes!("../../../../../v2/crates/replica/src/kinds/solid.rs"),
                    ))),
                ),
                (
                    "scene",
                    text(replica::encode::to_hex(&replica::ids::sha256(
                        include_bytes!("../../../../../v2/crates/sim/src/ground/scene.rs"),
                    ))),
                ),
            ]),
        ));
    }
    result
}

#[cfg(test)]
#[path = "fixture_tests.rs"]
mod tests;
