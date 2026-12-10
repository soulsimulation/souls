//! Startup geometry is a pure projection of admitted entries, then the same facts are recorded.
use std::collections::BTreeMap;
use std::sync::Arc;

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, TransferRec,
};
use replica::encode::{Name, Value};
use replica::ids::{Id, Scope};
use replica::kinds::defined;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::ground::scene::{F_SOLIDS, solids_for_entry};
use sim::links::Doors;
use sim::walk::town::Town;
use worldd::engine::Engine;

fn entry(width: u64) -> Json {
    json::parse(&format!(r#"{{"format":"souls-entry/1","kind":"test:crate","owner":"thing","geometry":{{"solids_mm":[[0,0,{width},400,0,0,600]]}},"motion":{{"how":"fixed"}}}}"#)).unwrap()
}

fn apply(tree: &mut Tree, header: &Header, mut effects: Vec<Effect>) {
    for (i, e) in effects.iter_mut().enumerate() {
        e.envelope.sequence = tree.next() + i as u64;
    }
    tree.apply(
        header,
        &Part::of_effects(header.hash().to_bytes(), effects).unwrap(),
    )
    .unwrap();
}

fn changes(tree: &mut Tree, header: &Header, cs: Vec<Change>) {
    let effects = cs
        .into_iter()
        .map(|change| {
            let node = match &change {
                Change::Create { pose, .. } => pose.frame.node,
                Change::Set { node, .. } | Change::Remove { node } => *node,
                _ => panic!("fixture change"),
            };
            Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node,
                },
                body: Body::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
        })
        .collect();
    apply(tree, header, effects);
}

fn fixture(
    creator: bool,
    existing: Option<Value>,
) -> (Tree, Header, replica::tree::Rules, Id, Id, Engine) {
    let mut im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let header = Header::read(&im.log.0).unwrap();
    let root = im.nodes["world"];
    let ground = im.nodes["ground"];
    let object = Id::new(Scope([97; 16]), 1).unwrap();
    let definition = Id::new(Scope([97; 16]), 2).unwrap();
    let exact = defined::read(entry(300).to_json().as_bytes(), &|_| false).unwrap();
    im.rules
        .kinds
        .insert(exact.full.clone(), exact.kind.clone());
    let pose = |parent| Pose {
        frame: Frame {
            node: parent,
            slot: None,
        },
        position: Vec3::new(-36_000_000, 0, 30_000_000),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: parent,
            height: 0,
        },
    };
    // The stored definition admits the custom kind even when its catalogue entry supplies geometry.
    changes(
        &mut im.tree,
        &header,
        vec![
            Change::Create {
                node: definition,
                kind: Name::new(&defined::kind().0).unwrap(),
                pose: pose(root),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (defined::NAME, Value::Text(Name::new(&exact.full).unwrap())),
                    (defined::ENTRY, Value::Bytes(exact.bytes.clone())),
                ]),
            },
            Change::Create {
                node: object,
                kind: Name::new(&exact.full).unwrap(),
                pose: pose(ground),
                audience: Audience::Everyone,
                fields: existing
                    .map(|v| BTreeMap::from([(F_SOLIDS, v)]))
                    .unwrap_or_default(),
            },
        ],
    );
    if !creator {
        // Keep admission but remove the stored source to exercise the admitted catalogue fallback.
        changes(
            &mut im.tree,
            &header,
            vec![Change::Set {
                node: definition,
                field: defined::ENTRY,
                to: Value::Bytes(Vec::new()),
                by: None,
            }],
        );
    }
    let engine = Engine::new(header.clone(), im.rules.clone(), vec![], Scope([98; 16]))
        .with_loads(&Arc::new(Json::Obj(vec![("crate".into(), entry(700))])));
    (im.tree, header, im.rules, ground, object, engine)
}

#[test]
fn exact_creator_entry_precedes_active_catalogue() {
    let (tree, _, _, _, object, engine) = fixture(true, None);
    let before = tree.to_state();
    let effects = engine.resting_geometry(&tree, 0).unwrap();
    assert_eq!(
        tree.to_state(),
        before,
        "projection does not change canonical facts"
    );
    assert_eq!(effects.len(), 1);
    let Body::Changes(cs) = &effects[0].body else {
        panic!("geometry change")
    };
    assert_eq!(
        cs[0].change,
        Change::Set {
            node: object,
            field: F_SOLIDS,
            to: solids_for_entry(&entry(300)).unwrap().unwrap(),
            by: None
        }
    );
}

#[test]
fn admitted_catalogue_supplies_missing_geometry_but_recorded_empty_wins() {
    let (tree, header, _, _, object, engine) = fixture(false, None);
    let mut projected = tree.frozen();
    apply(
        &mut projected,
        &header,
        engine.resting_geometry(&tree, 0).unwrap(),
    );
    assert_eq!(
        projected.node_state_of(object).unwrap().fields[&F_SOLIDS],
        solids_for_entry(&entry(700)).unwrap().unwrap()
    );
    for existing in [
        Value::Array(vec![]),
        solids_for_entry(&entry(900)).unwrap().unwrap(),
    ] {
        let (tree, _, _, _, _, engine) = fixture(true, Some(existing));
        assert!(engine.resting_geometry(&tree, 0).unwrap().is_empty());
    }
}

#[test]
fn projected_startup_map_equals_recorded_geometry_on_every_restart() {
    let (tree, header, rules, ground, _, engine) = fixture(true, None);
    let before = tree.to_state();
    let mut projected = tree.frozen();
    apply(
        &mut projected,
        &header,
        engine.resting_geometry(&tree, 0).unwrap(),
    );
    let mut recorded = tree.frozen();
    apply(
        &mut recorded,
        &header,
        engine.resting_geometry(&tree, 0).unwrap(),
    );
    let at = Vec3::new(-36_000_000, 0, 30_000_000);
    for _ in 0..20 {
        let make = |t: Tree| {
            let next = t.next();
            Town::new(t, ground, Doors::new(header.clone(), rules.clone(), next)).unwrap()
        };
        let startup = make(projected.frozen());
        let restarted = make(recorded.frozen());
        assert_eq!(startup.tree.to_state(), restarted.tree.to_state());
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let body = Id::new(Scope([99; 16]), 1).unwrap();
        assert!(
            startup.surfaces[&ground]
                .place(body, frame, at, Quat::IDENTITY)
                .is_err()
        );
        assert!(
            restarted.surfaces[&ground]
                .place(body, frame, at, Quat::IDENTITY)
                .is_err()
        );
        assert!(engine.resting_geometry(&recorded, 0).unwrap().is_empty());
    }
    assert_eq!(tree.to_state(), before);
}

#[test]
fn restored_creator_definition_needs_no_boot_catalogue_rule() {
    let (tree, header, mut rules, _, object, _) = fixture(true, None);
    rules
        .kinds
        .remove(tree.node_state_of(object).unwrap().kind.as_str());
    let engine = Engine::new(header, rules, vec![], Scope([98; 16]));
    assert_eq!(
        engine.resting_geometry(&tree, 0).unwrap().len(),
        1,
        "the exact stored definition admits a restored creator kind"
    );
}

#[test]
fn prepared_geometry_installs_when_canonical_node_is_new_to_town() {
    let (canonical, header, rules, ground, object, engine) = fixture(true, None);
    // A newly offered activity or load exists in canonical facts before its first
    // geometry-bearing part. Town has not consumed those non-map facts.
    let mut older = canonical.frozen();
    changes(&mut older, &header, vec![Change::Remove { node: object }]);
    let next = older.next();
    let mut town = Town::new(older, ground, Doors::new(header.clone(), rules, next)).unwrap();
    let mut effects = engine.resting_geometry(&canonical, 0).unwrap();
    for (k, effect) in effects.iter_mut().enumerate() {
        effect.envelope.sequence = canonical.next() + k as u64;
    }
    let part = Part::of_effects(header.hash().to_bytes(), effects).unwrap();
    let prepare = || {
        Town::rebuild(
            canonical.frozen(),
            &header,
            ground,
            &town.versions,
            &town.basis(),
            &part,
        )
        .expect("canonical map preparation succeeds")
    };
    let refused_map = prepare();
    let accepted_map = prepare();
    let before = town.tree.to_state();
    let versions = town.versions.clone();
    let next = town.doors.next;
    sim::commit::mark_clock_thread();
    let refusal = town
        .install_then(refused_map, &part, || {
            Err::<(), _>(replica::effects::Refusal {
                name: "edit.stale",
                detail: "injected canonical refusal".into(),
            })
        })
        .unwrap_err();
    assert_eq!(
        refusal.name, "edit.stale",
        "the prepared canonical node must reach the paired write"
    );
    assert_eq!(town.tree.to_state(), before);
    assert_eq!(town.versions, versions);
    assert_eq!(town.doors.next, next);
    let called = std::cell::Cell::new(false);
    town.install_then(accepted_map, &part, || {
        called.set(true);
        Ok(())
    })
    .expect("prepared map and canonical node install together");
    assert!(called.get());
    let node = town.tree.node(town.tree.handle(object).unwrap()).unwrap();
    assert_eq!(
        node.fields()[&F_SOLIDS],
        solids_for_entry(&entry(300)).unwrap().unwrap()
    );
    assert!(
        town.surfaces[&ground]
            .place(
                Id::new(Scope([99; 16]), 1).unwrap(),
                Frame {
                    node: ground,
                    slot: None
                },
                Vec3::new(-36_000_000, 0, 30_000_000),
                Quat::IDENTITY,
            )
            .is_err(),
        "the installed geometry still blocks the load's footprint"
    );
}

#[test]
fn held_transfer_installs_new_crew_and_final_load_poses() {
    let (mut canonical, header, mut rules, ground, load, engine) = fixture(true, None);
    let crew = Id::new(Scope([97; 16]), 3).unwrap();
    let kind = canonical
        .node(canonical.handle(load).unwrap())
        .unwrap()
        .kind()
        .clone();
    rules
        .kinds
        .get_mut(kind.as_str())
        .unwrap()
        .children
        .insert("test:crate".into());
    let older = canonical.frozen();
    let next = older.next();
    let mut town = Town::new(older, ground, Doors::new(header.clone(), rules, next)).unwrap();
    let pose = |parent, position| Pose {
        frame: Frame {
            node: parent,
            slot: None,
        },
        position,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: parent,
            height: 0,
        },
    };
    changes(
        &mut canonical,
        &header,
        vec![Change::Create {
            node: crew,
            kind,
            pose: pose(ground, Vec3::new(-34_000_000, 0, 30_000_000)),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
    );
    let mut effects = engine.resting_geometry(&canonical, 0).unwrap();
    // This fixture's crew has no physical boxes: only the load is solid.
    effects.retain(|e| e.envelope.node == load);
    let load_pose = pose(ground, Vec3::new(-32_000_000, 0, 30_000_000));
    let crew_pose = pose(load, Vec3::ZERO);
    for (i, node, dest) in [(4, load, load_pose), (5, crew, crew_pose)] {
        let transfer = Id::new(Scope([97; 16]), i).unwrap();
        for (at_node, body) in [
            (
                node,
                Body::Transfer(TransferRec::Leave {
                    transfer,
                    node,
                    lineage: header.lineage,
                    zone: header.zone,
                    pose: dest,
                }),
            ),
            (
                dest.frame.node,
                Body::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ),
        ] {
            effects.push(Effect {
                envelope: Envelope {
                    sequence: 0,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: at_node,
                },
                body,
                events: None,
                rest: Rest::new(),
            });
        }
    }
    for (k, effect) in effects.iter_mut().enumerate() {
        effect.envelope.sequence = canonical.next() + k as u64;
    }
    let part = Part::of_effects(header.hash().to_bytes(), effects).unwrap();
    let rebuilt = Town::rebuild(
        canonical.frozen(),
        &header,
        ground,
        &town.versions,
        &town.basis(),
        &part,
    )
    .unwrap();
    // Canonical validation proves the fixture itself admits both destination poses.
    canonical.commit(&header, &part, &town.doors.rules).unwrap();
    sim::commit::mark_clock_thread();
    town.install(rebuilt, &part)
        .expect("the retained load and fresh crew transfers install");
    for node in [load, crew] {
        assert_eq!(
            town.tree.node_state_of(node),
            canonical.node_state_of(node),
            "final pose and fields come from the retained part"
        );
    }
    assert!(
        town.surfaces[&ground]
            .place(
                Id::new(Scope([99; 16]), 1).unwrap(),
                Frame {
                    node: ground,
                    slot: None
                },
                load_pose.position,
                Quat::IDENTITY
            )
            .is_err()
    );
}

#[test]
fn existing_frame_conflict_refuses_without_repair_or_paired_write() {
    use replica::pose::{HandOff, Owner, Track};
    let (canonical, header, rules, ground, object, engine) = fixture(true, None);
    let mut older = canonical.frozen();
    let root = header.zone;
    let transfer = Id::new(Scope([97; 16]), 6).unwrap();
    let pose = Pose {
        frame: Frame {
            node: root,
            slot: None,
        },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: root,
            height: 0,
        },
    };
    let effect = |node, body| Effect {
        envelope: Envelope {
            sequence: 0,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node,
        },
        body,
        events: None,
        rest: Rest::new(),
    };
    apply(
        &mut older,
        &header,
        vec![
            effect(
                object,
                Body::Transfer(TransferRec::Leave {
                    transfer,
                    node: object,
                    lineage: header.lineage,
                    zone: header.zone,
                    pose,
                }),
            ),
            effect(
                root,
                Body::Transfer(TransferRec::Arrive {
                    transfer,
                    carried: Vec::new(),
                }),
            ),
        ],
    );
    let next = older.next();
    let mut town = Town::new(older, ground, Doors::new(header.clone(), rules, next)).unwrap();
    let mut effects = engine.resting_geometry(&canonical, 0).unwrap();
    effects.push(effect(
        object,
        Body::Changes(vec![ChangeRec {
            change: Change::Motion(HandOff {
                node: object,
                at: 0,
                from: Owner::Mover,
                to: Owner::Track(Track::Rest),
                pose: Pose {
                    frame: Frame {
                        node: ground,
                        slot: None,
                    },
                    ..pose
                },
                linear: Vec3::ZERO,
                angular: Vec3::ZERO,
            }),
            rest: Rest::new(),
        }]),
    ));
    for (k, e) in effects.iter_mut().enumerate() {
        e.envelope.sequence = canonical.next() + k as u64;
    }
    let part = Part::of_effects(header.hash().to_bytes(), effects).unwrap();
    let rebuilt = Town::rebuild(
        canonical.frozen(),
        &header,
        ground,
        &town.versions,
        &town.basis(),
        &part,
    )
    .unwrap();
    let before = town.tree.to_state();
    let versions = town.versions.clone();
    let next = town.doors.next;
    let called = std::cell::Cell::new(false);
    sim::commit::mark_clock_thread();
    let refusal = town
        .install_then(rebuilt, &part, || {
            called.set(true);
            Ok(())
        })
        .unwrap_err();
    assert_eq!(refusal.name, "frame-mismatch");
    assert!(!called.get());
    assert_eq!(town.tree.to_state(), before);
    assert_eq!(town.versions, versions);
    assert_eq!(town.doors.next, next);
}

/// #7101 review: serve projects its walk map before `added_kinds` names a start-written definition in the rules; the
/// writer is given the rules after. A kind the world's history defines is admitted by that definition either way, so
/// the walk map and the writer record the same box.
#[test]
fn a_start_written_definition_admits_its_kind_with_or_without_the_rules_naming_it() {
    let (tree, header, mut rules, _, object, named) = fixture(false, None);
    let full = tree
        .node(tree.handle(object).unwrap())
        .unwrap()
        .kind()
        .as_str()
        .to_owned();
    assert!(
        rules.kinds.remove(&full).is_some(),
        "the fixture's rules name it"
    );
    let unnamed = Engine::new(header, rules, vec![], Scope([98; 16]))
        .with_loads(&Arc::new(Json::Obj(vec![("crate".into(), entry(700))])));
    let set = |engine: &Engine| {
        let effects = engine.resting_geometry(&tree, 0).unwrap();
        assert_eq!(effects.len(), 1, "one box");
        let Body::Changes(cs) = &effects[0].body else {
            panic!("geometry change")
        };
        cs[0].change.clone()
    };
    assert_eq!(set(&unnamed), set(&named));
}
