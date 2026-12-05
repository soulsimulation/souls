//! Offline entry authoring gate; verdicts are the running world's public rules.
use replica::{
    apply::Replica,
    effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Rest, schema_hash},
    encode::{Name, Value, encode},
    ids::{Hash, Id, Minter, Purpose, Scope},
    kinds::{Kinds, entry::entry_to_kind},
    pose::{Frame, Pose, Quat, Support, Vec3},
    rules::json::{self, Value as J},
    world_model::{Audience, End},
};
use sim::structure::Structure;
use std::{
    collections::BTreeMap,
    io::{self, Read},
};
mod fixture;
mod ground;
mod motion;
mod observe;

fn obj(p: Vec<(&str, J)>) -> J {
    J::Obj(p.into_iter().map(|(k, v)| (k.into(), v)).collect())
}
fn text(s: impl Into<String>) -> J {
    J::Str(s.into())
}
fn num(n: i64) -> J {
    J::Int(n.into())
}
fn int(v: Option<&J>) -> i64 {
    match v {
        Some(J::Int(n)) => *n as i64,
        _ => 0,
    }
}
fn arr(v: &J) -> &[J] {
    v.arr().unwrap_or(&[])
}
fn vec3(v: &J) -> Vec3 {
    let a = arr(v);
    Vec3::new(
        int(a.first()) * 1000,
        int(a.get(1)) * 1000,
        int(a.get(2)) * 1000,
    )
}
fn name(s: &str) -> Name {
    Name::new(s).expect("kind name")
}
fn pose(parent: Id, slot: Option<u64>) -> Pose {
    Pose {
        frame: Frame { node: parent, slot },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: if slot.is_some() {
            Support::Slot
        } else {
            Support::Surface {
                surface: parent,
                height: 0,
            }
        },
    }
}
fn effect(seq: u64, node: Id, changes: Vec<Change>) -> Effect {
    Effect {
        envelope: Envelope {
            sequence: seq,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node,
        },
        body: Body::Changes(
            changes
                .into_iter()
                .map(|change| ChangeRec {
                    change,
                    rest: Rest::new(),
                })
                .collect(),
        ),
        events: None,
        rest: Rest::new(),
    }
}
fn create(
    node: Id,
    kind: &str,
    parent: Id,
    slot: Option<u64>,
    fields: BTreeMap<u64, Value>,
) -> Change {
    Change::Create {
        node,
        kind: name(kind),
        pose: pose(parent, slot),
        audience: Audience::Everyone,
        fields,
    }
}
fn failure(place: &str, reason: &str, detail: impl Into<String>) -> J {
    obj(vec![
        ("ok", J::Bool(false)),
        ("place", text(place)),
        ("reason", text(reason)),
        ("detail", text(detail)),
    ])
}

fn route(path: [Vec3; 2]) -> J {
    J::Arr(
        path.into_iter()
            .map(|p| J::Arr(vec![num(p.x / 1000), num(p.y / 1000), num(p.z / 1000)]))
            .collect(),
    )
}

fn check(input: &J) -> J {
    if input.get("mode").and_then(J::str) == Some("fixture") {
        return fixture::check(input);
    }
    if input.get("mode").and_then(J::str) == Some("escape") {
        return ground::escape(input);
    }
    if input.get("mode").and_then(J::str) == Some("approach") {
        return motion::check_approach(input.get("entry").unwrap(), input.get("slot").unwrap());
    }
    if input.get("mode").and_then(J::str) == Some("arrival") {
        let solids: Vec<_> = arr(input.get("walls").unwrap())
            .iter()
            .map(|wall| {
                let b = arr(wall);
                let a = |i| int(b.get(i)) * 1000;
                sim::ground::scene::Solid {
                    ring: ground::ring(a(0), a(2), a(3), a(5)),
                    y0: a(1),
                    y1: a(4),
                    loose: false,
                }
            })
            .collect();
        return match motion::arrival(
            input.get("entry").unwrap(),
            input.get("slot").unwrap(),
            false,
            &solids,
        ) {
            Ok(path) => obj(vec![("ok", J::Bool(true)), ("incomingPath", route(path))]),
            Err(r) => obj(vec![
                ("ok", J::Bool(false)),
                ("reason", text(r.name)),
                (
                    "localArrivalClear",
                    J::Bool(r.name == "carry.arrival-unproven"),
                ),
            ]),
        };
    }
    let plan = input.get("plan").expect("plan");
    let mut entries = input.get("entries").expect("entries").clone();
    let J::Obj(ref mut e) = entries else {
        panic!("entry map")
    };
    let plan_kind = plan.get("kind").and_then(J::str).expect("plan kind");
    e.retain(|(_, v)| v.get("kind").and_then(J::str) != Some(plan_kind));
    e.push(("checked-plan".into(), plan.clone()));
    let mut sources = Vec::new();
    for (label, entry) in e.iter() {
        let mut entry = entry.clone();
        if let J::Obj(ref mut fields) = entry {
            fields.retain(|(k, _)| k != "forms" && k != "roles");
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
    let full: BTreeMap<String, String> = kinds
        .admits()
        .into_keys()
        .map(|k| (replica::world_model::plain(&k).into(), k))
        .collect();
    let Some(full_plan) = full.get(plan_kind) else {
        return failure("", "entry.invalid", "plan entry was refused");
    };
    let definition = kinds.get(full_plan).unwrap();
    let slots: BTreeMap<String, u64> = definition
        .slots
        .iter()
        .filter_map(|(n, s)| Some((s.name.as_ref()?.as_str().into(), *n)))
        .collect();
    let structure = Structure::from_entries(&entries);
    let e = entries.obj().unwrap();
    let mut mint = Minter::new(Scope([0x31; 16]));
    let root = mint.mint().unwrap();
    let site = mint.mint().unwrap();
    let mut values = full
        .values()
        .map(|k| Value::Text(name(k)))
        .collect::<Vec<_>>();
    let hold = "test:hold@12200000000000000000000000000000000000000000000000000000000000000003";
    values.push(Value::Text(name(hold)));
    values.push(Value::Text(name(
        "souls:place@12200000000000000000000000000000000000000000000000000000000000000001",
    )));
    let header = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"plan-check/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (6, Value::Array(values)),
        (7, Value::Array(vec![])),
    ]));
    let mut live = Replica::start(&encode(&header).unwrap()).unwrap();
    let es = vec![effect(
        0,
        root,
        vec![create(site, full_plan, root, None, BTreeMap::new())],
    )];
    sim::commit::write_guarded(&mut live, &es, &structure).unwrap();
    let mut at = BTreeMap::<u64, Id>::new();
    let mut holds = BTreeMap::<u64, (Id, i64)>::new();
    let mut solids = Vec::new();
    let mut order = Vec::new();
    let mut steps = Vec::new();
    let mut max_crew = 0;
    let mut remaining: Vec<_> = plan.get("slots").unwrap().obj().unwrap().iter().collect();
    remaining.sort_by_key(|(place, _)| slots[place]);
    while !remaining.is_empty() {
        let waits = structure.waits(live.tree(), site).unwrap_or_default();
        let mut first_failure = None;
        let mut filled = None;
        for (index, (place, slot)) in remaining.iter().copied().enumerate() {
            let number = slots[place];
            if let Some(supports) = waits.get(&number).filter(|v| !v.is_empty()) {
                first_failure.get_or_insert_with(|| {
                    failure(
                        place,
                        "member.support-missing",
                        format!("place waits for numbered supports {supports:?}"),
                    )
                });
                continue;
            }
            // A refused candidate cannot retain minted ids, holders, obstacles or crew costs.
            // The existing guard and ground checks run on the same isolated candidate.
            let candidate = (|| -> Result<_, J> {
                let mut live = live.frozen();
                let mut mint = mint.clone();
                let mut at = at.clone();
                let mut holds = holds.clone();
                let mut solids = solids.clone();
                let mut max_crew = max_crew;
                let kind = slot
                    .get("kinds")
                    .and_then(J::arr)
                    .and_then(|a| a.first())
                    .and_then(J::str)
                    .unwrap();
                let Some(entry) = e
                    .iter()
                    .find_map(|(_, v)| (v.get("kind").and_then(J::str) == Some(kind)).then_some(v))
                else {
                    return Err(failure(place, "entry.missing", kind));
                };
                if let Err(r) = motion::reach(entry, slot, root, structure.stands(kind)) {
                    return Err(failure(place, r.name, r.detail));
                }
                let incoming_path =
                    match motion::arrival(entry, slot, structure.stands(kind), &solids) {
                        Ok(path) => path,
                        Err(r) => return Err(failure(place, r.name, r.detail)),
                    };
                let state = entry.get("state");
                let field = |key: &str| {
                    state
                        .and_then(|v| v.get(key))
                        .and_then(|v| v.get("default"))
                };
                let held = int(field("hold_crew")).max(1);
                let incoming = int(field("carry_crew")).max(held).max(2);
                let retained: i64 = holds.values().map(|(_, n)| n).sum();
                let crew = retained + incoming;
                max_crew = max_crew.max(crew);
                // The support decision is committed through exactly the same guard as a world write.
                let part = mint.mint().unwrap();
                let number = slots[place];
                let mut changes = vec![create(
                    part,
                    &full[kind],
                    site,
                    Some(number),
                    BTreeMap::new(),
                )];
                if structure.stands(kind) {
                    let act = mint.mint().unwrap();
                    changes.push(create(
                        act,
                        hold,
                        part,
                        None,
                        BTreeMap::from([(replica::activity::F_STATE, Value::Uint(2))]),
                    ));
                    for _ in 0..held {
                        let body = mint.mint().unwrap();
                        let link = mint.mint().unwrap();
                        changes.push(Change::Link {
                            link,
                            ty: name(replica::activity::MEMBER),
                            ends: [body, act],
                            owner: End::Second,
                            audience: Audience::Everyone,
                        });
                    }
                    holds.insert(number, (act, held));
                }
                for to in structure.plan_joins(plan_kind, number) {
                    if let Some(other) = at.get(&to) {
                        changes.push(Change::Link {
                            link: mint.mint().unwrap(),
                            ty: name(structure.joint_type().unwrap()),
                            ends: [part, *other],
                            owner: End::First,
                            audience: Audience::Everyone,
                        });
                    }
                }
                let es = vec![effect(live.version(), site, changes)];
                if let Err(r) = sim::commit::write_guarded(&mut live, &es, &structure) {
                    return Err(failure(place, r.name, r.detail));
                }
                at.insert(number, part);
                solids.extend(motion::solids(entry, slot));
                if ground::enclosed(&solids, root).unwrap() {
                    return Err(failure(
                        place,
                        "no-way-out",
                        "a ground component has no usable exit",
                    ));
                }
                let braced = structure.braced(live.tree(), site).unwrap_or_default();
                for released in braced {
                    if let Some((act, _)) = holds.remove(&released) {
                        let es = vec![effect(
                            live.version(),
                            act,
                            vec![Change::Remove { node: act }],
                        )];
                        if let Err(r) = sim::commit::write_guarded(&mut live, &es, &structure) {
                            return Err(failure(place, r.name, r.detail));
                        }
                    }
                }
                let step = obj(vec![
                    ("place", text(place)),
                    ("incomingCrew", num(incoming)),
                    ("incomingPath", route(incoming_path)),
                    ("retainedHolders", num(retained)),
                    ("crew", num(crew)),
                ]);

                Ok((live, mint, at, holds, solids, max_crew, step))
            })();
            match candidate {
                Ok((next_live, next_mint, next_at, next_holds, next_solids, next_max, step)) => {
                    live = next_live;
                    mint = next_mint;
                    at = next_at;
                    holds = next_holds;
                    solids = next_solids;
                    max_crew = next_max;
                    order.push(text(place));
                    steps.push(step);
                    filled = Some(index);
                    break;
                }
                Err(reason) => {
                    first_failure.get_or_insert(reason);
                }
            }
        }
        let Some(index) = filled else {
            return first_failure.expect("an unfilled place has a refusal");
        };
        remaining.remove(index);
    }
    obj(vec![
        ("ok", J::Bool(true)),
        ("order", J::Arr(order)),
        ("steps", J::Arr(steps)),
        ("maxCrew", num(max_crew)),
        ("heldAtEnd", num(holds.values().map(|(_, n)| n).sum())),
        (
            "rules",
            obj(vec![
                ("support", text("sim::structure::Structure")),
                ("escape", text("sim::ground::exits::check")),
            ]),
        ),
    ])
}
fn main() {
    if std::env::args().nth(1).as_deref() == Some("--public-stream") {
        observe::serve();
        return;
    }
    let mut input = String::new();
    io::stdin().read_to_string(&mut input).unwrap();
    let input = json::parse(&input).unwrap();
    println!("{}", check(&input).to_json());
}
