//! Public-state fixtures, projected and verified by the actual public player.
//! These tests intentionally await the observer implementation and compile slot.
use super::*;
use replica::effects::{LinkState, NodeState, State, schema_hash};
use replica::ids::{Hash, Purpose, Scope};
use replica::stream::public::{PublicPlayer, baseline};
use replica::world_model::End;

// This fixture declares the same catalogue schema consumed by the served world.
const CATALOGUE: &str = r#"{"format":"souls/bodies/1","bodies":[{"preset":"observer-body","hash":"1111111111111111111111111111111111111111111111111111111111111111","size":"standard","height":1750,"hover":0}]}"#;
fn body_fields() -> BTreeMap<u64, Value> {
    BTreeMap::from([(32, Value::Bytes(vec![0x11; 32]))])
}
const PLACE: &str =
    "souls:place@12200000000000000000000000000000000000000000000000000000000000000001";
const GROUND: &str =
    "eden:ground@12200000000000000000000000000000000000000000000000000000000000000002";
const BODY: &str =
    "souls:body@12200000000000000000000000000000000000000000000000000000000000000003";
const HOLD: &str =
    "mars:carry_activity@12200000000000000000000000000000000000000000000000000000000000000004";
const WALL: &str =
    "eden:thing@12200000000000000000000000000000000000000000000000000000000000000005";
fn id(n: u64) -> Id {
    Id::new(Scope([0x73; 16]), n).unwrap()
}
fn named(s: &str) -> Name {
    Name::new(s).unwrap()
}
fn pinned() -> (J, Kinds) {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../../content/kinds/construction");
    let mut entries = Vec::new();
    for file in std::fs::read_dir(root).unwrap() {
        let path = file.unwrap().path();
        if path.extension().is_none_or(|e| e != "json") {
            continue;
        }
        let entry = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
        entries.push((entry.get("kind").unwrap().str().unwrap().into(), entry));
    }
    let entries = J::Obj(entries);
    let kinds = load_entries(&entries).unwrap();
    (entries, kinds)
}
fn node(
    kind: &str,
    parent: Id,
    slot: Option<u64>,
    at: Vec3,
    fields: BTreeMap<u64, Value>,
) -> NodeState {
    let pose = Pose {
        frame: Frame { node: parent, slot },
        position: at,
        orientation: Quat::IDENTITY,
        support: if slot.is_some() {
            Support::Slot
        } else {
            Support::Surface {
                surface: parent,
                height: 0,
            }
        },
    };
    let Value::Map(mut place) = pose.to_value() else {
        panic!()
    };
    place.remove(&1);
    NodeState {
        kind: named(kind),
        parent: Some(parent),
        slot,
        audience: Audience::Everyone,
        fields,
        place: Some(Value::Map(place)),
        motion: None,
    }
}
fn capture(state: &State, kinds: &Kinds) -> (Header, Value) {
    let mut pins: Vec<_> = kinds
        .admits()
        .into_keys()
        .map(|s| Value::Text(named(&s)))
        .collect();
    pins.extend(
        state
            .nodes
            .values()
            .map(|n| Value::Text(n.kind.clone()))
            .filter(|v| !pins.contains(v))
            .collect::<Vec<_>>(),
    );
    pins.extend(
        [PLACE, GROUND, BODY, HOLD, WALL]
            .into_iter()
            .map(|s| Value::Text(named(s))),
    );
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"public-physical-observer/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(id(1).scope().0.to_vec())),
            (4, id(1).to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(pins)),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let bytes = baseline(&header, state, 0).unwrap();
    let player = PublicPlayer::start(header.stored(), &bytes).unwrap();
    (header, player.state().clone())
}
fn base() -> State {
    let mut state = State::start(id(1), named(PLACE));
    state.nodes.insert(
        id(2),
        node(GROUND, id(1), None, Vec3::ZERO, BTreeMap::new()),
    );
    state
        .nodes
        .insert(id(3), node(BODY, id(2), None, Vec3::ZERO, body_fields()));
    // Named public yard supplies actual mapped ground even before any solids exist.
    let area = "eden:place@12200000000000000000000000000000000000000000000000000000000000000006";
    let signed = |n: i64| {
        if n >= 0 {
            Value::Uint(n as u64)
        } else {
            Value::Nint((-1 - n) as u64)
        }
    };
    let ring = [
        [-10000, -10000],
        [10000, -10000],
        [10000, 20000],
        [-10000, 20000],
    ]
    .into_iter()
    .map(|p| Value::Array(p.into_iter().map(signed).collect()))
    .collect();
    state.nodes.insert(
        id(20),
        node(
            area,
            id(2),
            None,
            Vec3::ZERO,
            BTreeMap::from([(11, Value::Array(ring))]),
        ),
    );
    state
}
fn observe(state: &State, entries: &J, kinds: &Kinds) -> J {
    let (header, projection) = capture(state, kinds);
    inspect(
        &header,
        &projection,
        entries,
        Some(CATALOGUE),
        (id(2), Vec3::new(-4_000_000, 0, -4_000_000)),
    )
}
#[test]
fn public_supported_hold_and_pending_leave_remain_supported() {
    let (entries, kinds) = pinned();
    let full = |plain: &str| {
        kinds
            .admits()
            .into_keys()
            .find(|s| s.starts_with(&format!("{plain}@")))
            .unwrap()
    };
    let mut state = base();
    state.nodes.insert(
        id(4),
        node(
            &full("mars:deck_row_2"),
            id(2),
            None,
            Vec3::new(4_000_000, 0, 8_000_000),
            BTreeMap::from([(27, Value::Text(named("mars:deck_row_2")))]),
        ),
    );
    state.nodes.insert(
        id(5),
        node(
            &full("mars:rack_upright_12ft"),
            id(4),
            Some(1),
            Vec3::ZERO,
            BTreeMap::from([(12, Value::Array(vec![]))]),
        ),
    );
    state.nodes.insert(
        id(6),
        node(
            HOLD,
            id(5),
            None,
            Vec3::ZERO,
            BTreeMap::from([(replica::activity::F_STATE, Value::Uint(2))]),
        ),
    );
    for (body, link) in [(3, 7), (8, 9)] {
        if body == 8 {
            state.nodes.insert(
                id(body),
                node(BODY, id(2), None, Vec3::new(1_000_000, 0, 0), body_fields()),
            );
        }
        state.links.insert(
            id(link),
            LinkState {
                ty: named(replica::activity::MEMBER),
                ends: [id(body), id(6)],
                owner: End::Second,
                audience: Audience::Everyone,
            },
        );
    }
    // Complete public slot/contact facts for the already-admitted support fixture.
    state.nodes.get_mut(&id(4)).unwrap().fields.insert(
        13,
        Value::Array(vec![Value::Array(vec![
            Value::Uint(1),
            Value::Uint(0),
            Value::Uint(0),
            Value::Uint(0),
        ])]),
    );
    for body in [3, 8] {
        state.nodes.get_mut(&id(body)).unwrap().place = node(
            BODY,
            id(2),
            None,
            Vec3::new(4_000_000, 0, 8_000_000),
            body_fields(),
        )
        .place;
    }
    let holds = sim::activity::carry::grips::Holds {
        load: id(5),
        phase: sim::activity::carry::grips::HELD.into(),
        since: 0,
        until: None,
        holds: [3, 8]
            .into_iter()
            .map(|body| sim::activity::carry::grips::Hold {
                body: id(body),
                grip: "front".into(),
                at: Vec3::new(0, 1_000_000, 0),
                hands: [
                    Vec3::new(-100_000, 1_000_000, 0),
                    Vec3::new(100_000, 1_000_000, 0),
                ],
            })
            .collect(),
    };
    state
        .nodes
        .get_mut(&id(6))
        .unwrap()
        .fields
        .insert(6, Value::Map(holds.fields(id(6)).unwrap()));
    let (header, _) = capture(&state, &kinds);
    let structure = Structure::from_entries(&entries);
    let touch = effect(
        1,
        id(4),
        vec![Change::Set {
            node: id(4),
            field: 27,
            to: state.nodes[&id(4)].fields[&27].clone(),
            by: None,
        }],
    );
    assert!(
        structure
            .check(&fixture_tree(&state, &header), std::slice::from_ref(&touch))
            .is_ok(),
        "supported fixture must be legal before observing it"
    );
    let mut unsupported_fixture = state.clone();
    unsupported_fixture.links.clear();
    assert!(
        structure
            .check(&fixture_tree(&unsupported_fixture, &header), &[touch])
            .is_err(),
        "removing actual holders must remove support"
    );
    let result = observe(&state, &entries, &kinds);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
    assert!(result.get("faults").unwrap().arr().unwrap().is_empty());
    // A pending request is not physical state: until lowering/leave changes the
    // public hold, the same exact projection must retain the same legal verdict.
    assert_eq!(observe(&state, &entries, &kinds), result);
    state.links.clear();
    let unsupported = observe(&state, &entries, &kinds);
    assert!(
        unsupported.to_json().contains("unsupported-part"),
        "{}",
        unsupported.to_json()
    );
}
#[test]
fn public_enclosed_or_illegal_body_is_a_physical_fault() {
    let (entries, kinds) = pinned();
    let mut state = base();
    for (n, x, z, hx, hz) in [
        (10, -1000, 0, 100, 1100),
        (11, 1000, 0, 100, 1100),
        (12, 0, -1000, 1100, 100),
        (13, 0, 1000, 1100, 100),
    ] {
        let row = [x, z, hx, hz, 0, 0, 2500, 0, 0]
            .into_iter()
            .map(|n| {
                if n >= 0 {
                    Value::Uint(n as u64)
                } else {
                    Value::Nint((-1 - n) as u64)
                }
            })
            .collect();
        state.nodes.insert(
            id(n),
            node(
                WALL,
                id(2),
                None,
                Vec3::ZERO,
                BTreeMap::from([(12, Value::Array(vec![Value::Array(row)]))]),
            ),
        );
    }
    let enclosed = observe(&state, &entries, &kinds);
    assert!(
        enclosed.to_json().contains("soul-stuck"),
        "{}",
        enclosed.to_json()
    );
    state.nodes.remove(&id(13));
    let open = observe(&state, &entries, &kinds);
    assert!(
        open.get("faults").unwrap().arr().unwrap().is_empty(),
        "{}",
        open.to_json()
    );
    state.nodes.insert(
        id(3),
        node(
            BODY,
            id(2),
            None,
            Vec3::new(-1_000_000, 0, 0),
            body_fields(),
        ),
    );
    let illegal = observe(&state, &entries, &kinds);
    assert!(
        illegal.to_json().contains("soul-stuck"),
        "{}",
        illegal.to_json()
    );
}

#[test]
fn missing_or_mismatched_body_catalogue_is_unproved() {
    let (entries, kinds) = pinned();
    let mut state = base();
    let (header, projection) = capture(&state, &kinds);
    let entry = (id(2), Vec3::new(-4_000_000, 0, -4_000_000));
    let missing = inspect(&header, &projection, &entries, None, entry);
    assert_eq!(missing.get("proved"), Some(&J::Bool(false)));
    assert!(missing.to_json().contains("body-catalogue"));
    state
        .nodes
        .get_mut(&id(3))
        .unwrap()
        .fields
        .insert(32, Value::Bytes(vec![0x22; 32]));
    let mismatch = observe(&state, &entries, &kinds);
    assert_eq!(mismatch.get("proved"), Some(&J::Bool(false)));
    assert!(mismatch.to_json().contains("body-unknown"));
}

#[test]
fn absent_body_hash_uses_the_authoritative_catalogue_default() {
    let (entries, kinds) = pinned();
    let mut state = base();
    state.nodes.get_mut(&id(3)).unwrap().fields.remove(&32);
    // The implementation must call the world's Catalogue::build_of(None).
    // This is its declared default, never a hand-written size fallback.
    let observed = observe(&state, &entries, &kinds);
    assert_eq!(
        observed.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        observed.to_json()
    );
    assert!(observed.get("faults").unwrap().arr().unwrap().is_empty());
}

// Check the intended fixture against Structure independently of the observer stub.
fn fixture_tree(state: &State, header: &Header) -> replica::tree::Tree {
    let mut tree = replica::tree::Tree::start(header.zone, state.nodes[&header.zone].kind.clone());
    let mut remaining = state.nodes.clone();
    remaining.remove(&header.zone);
    let mut changes = Vec::new();
    let mut seen = std::collections::BTreeSet::from([header.zone]);
    while !remaining.is_empty() {
        let id = *remaining
            .iter()
            .find(|(_, n)| n.parent.is_some_and(|p| seen.contains(&p)))
            .unwrap()
            .0;
        let n = remaining.remove(&id).unwrap();
        let Value::Map(mut place) = n.place.unwrap() else {
            panic!()
        };
        let mut frame = vec![n.parent.unwrap().to_value()];
        if let Some(slot) = n.slot {
            frame.push(Value::Uint(slot));
        }
        place.insert(1, Value::Array(frame));
        changes.push(Change::Create {
            node: id,
            kind: n.kind,
            pose: replica::effects::read_pose(&Value::Map(place)).unwrap(),
            audience: n.audience,
            fields: n.fields,
        });
        seen.insert(id);
    }
    for (id, link) in &state.links {
        changes.push(Change::Link {
            link: *id,
            ty: link.ty.clone(),
            ends: link.ends,
            owner: link.owner,
            audience: link.audience,
        });
    }
    let part = replica::effects::Part::of_effects(
        header.hash().to_bytes(),
        vec![effect(0, header.zone, changes)],
    )
    .unwrap();
    tree.apply(header, &part).unwrap();
    tree
}

#[test]
fn missing_part_geometry_or_definition_is_unproved_not_clear() {
    let (entries, kinds) = pinned();
    let beam = kinds
        .admits()
        .into_keys()
        .find(|k| k.starts_with("mars:deck_beam@"))
        .unwrap();
    let mut state = base();
    state.nodes.insert(
        id(30),
        node(&beam, id(2), None, Vec3::ZERO, BTreeMap::new()),
    );
    let absent = observe(&state, &entries, &kinds);
    assert_eq!(
        absent.get("proved"),
        Some(&J::Bool(false)),
        "{}",
        absent.to_json()
    );
    assert!(absent.to_json().contains("part geometry missing"));
    // An explicit empty projection is a fact, not a missing field to fill in.
    state
        .nodes
        .get_mut(&id(30))
        .unwrap()
        .fields
        .insert(12, Value::Array(vec![]));
    let explicit = observe(&state, &entries, &kinds);
    assert_eq!(
        explicit.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        explicit.to_json()
    );
    let mut missing = entries.clone();
    if let J::Obj(rows) = &mut missing {
        rows.retain(|(k, _)| k != "mars:deck_beam");
    }
    let unknown = observe(&state, &missing, &kinds);
    assert_eq!(
        unknown.get("proved"),
        Some(&J::Bool(false)),
        "{}",
        unknown.to_json()
    );
    assert!(unknown.to_json().contains("kind entry"));
}

#[test]
fn incremental_public_part_changes_the_observed_body_verdict() {
    use replica::pose::{HandOff, Owner};
    use replica::stream::StreamPart;
    use replica::stream::public::{context, digest, project};
    let (entries, kinds) = pinned();
    let mut state = base();
    let row = [0, 0, 100, 100, 0, 0, 2500, 0, 0]
        .into_iter()
        .map(Value::Uint)
        .collect();
    state.nodes.insert(
        id(10),
        node(
            WALL,
            id(2),
            None,
            Vec3::ZERO,
            BTreeMap::from([(12, Value::Array(vec![Value::Array(row)]))]),
        ),
    );
    state.nodes.get_mut(&id(3)).unwrap().place =
        node(BODY, id(2), None, Vec3::new(2_000_000, 0, 0), body_fields()).place;
    state.nodes.insert(
        id(8),
        node(
            BODY,
            id(2),
            None,
            Vec3::new(-4_000_000, 0, -4_000_000),
            body_fields(),
        ),
    );
    let (header, before) = capture(&state, &kinds);
    let base = baseline(&header, &state, 0).unwrap();
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02x}")).collect::<String>();
    let mut session = configure(&obj(vec![
        ("op", text("configure")),
        ("entries", entries.clone()),
        ("catalogue", text(CATALOGUE)),
        // This fixture contains only native public categories, no imported kinds.
        ("descriptors", text("")),
        ("catalogueAbsent", J::Bool(false)),
        (
            "entry",
            obj(vec![(
                "body",
                text(hex(&encode(&id(8).to_value()).unwrap())),
            )]),
        ),
    ]))
    .unwrap();
    session
        .command(&obj(vec![
            ("op", text("baseline")),
            ("header", text(hex(header.stored()))),
            ("baseline", text(hex(&base))),
        ]))
        .unwrap();
    session.anchor = Some(id(99));
    let absent = session
        .command(&obj(vec![("op", text("inspect"))]))
        .unwrap();
    assert_eq!(absent.get("proved"), Some(&J::Bool(false)));
    assert!(
        !session.failed,
        "missing physical anchor is not stream corruption"
    );
    session.anchor = Some(id(8));
    let first = session
        .command(&obj(vec![("op", text("inspect"))]))
        .unwrap();
    assert_eq!(
        first.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        first.to_json()
    );
    assert!(first.get("faults").unwrap().arr().unwrap().is_empty());
    let p = node_pose(&node(BODY, id(2), None, Vec3::ZERO, body_fields())).unwrap();
    let part = replica::effects::Part::of_effects(
        header.hash().to_bytes(),
        vec![effect(
            0,
            id(3),
            vec![Change::Motion(HandOff {
                node: id(3),
                at: 500_000,
                from: Owner::Mover,
                to: Owner::Mover,
                pose: p,
                linear: Vec3::ZERO,
                angular: Vec3::ZERO,
            })],
        )],
    )
    .unwrap();
    state.apply(&header, &part).unwrap();
    let after = project(&header, &state).unwrap();
    let ctx = context(
        &base,
        &before,
        &after,
        state.next,
        &[],
        &[(id(3), state.next)],
    )
    .unwrap();
    let wire = StreamPart {
        number: 0,
        from: 0,
        to: 500_000,
        first: 0,
        entries: 1,
        part: part.stored().to_vec(),
        hash: Some(digest(&after).unwrap()),
        gaps: vec![],
        carried: vec![],
    };
    let Value::Map(mut encoded) = replica::encode::decode(&wire.to_bytes().unwrap())
        .unwrap()
        .value
    else {
        panic!()
    };
    encoded.insert(10, Value::Bytes(ctx));
    session
        .command(&obj(vec![
            ("op", text("part")),
            (
                "bytes",
                text(hex(&encode(&Value::Map(encoded.clone())).unwrap())),
            ),
            ("deferred", J::Bool(true)),
        ]))
        .unwrap();
    session.command(&obj(vec![("op", text("verify"))])).unwrap();
    let changed = session
        .command(&obj(vec![("op", text("inspect"))]))
        .unwrap();
    assert!(
        changed.to_json().contains("soul-stuck"),
        "{}",
        changed.to_json()
    );
    // Opt-in fixture export for the JS/native pipe smoke; these are public records only.
    if std::env::var("RACK_OBSERVER_FIXTURE").as_deref() == Ok("1") {
        println!(
            "RACK_PUBLIC_FIXTURE:{}",
            obj(vec![
                ("entries", entries),
                ("catalogue", text(CATALOGUE)),
                // This fixture contains only native public categories, no imported kinds.
                ("descriptors", text("")),
                ("anchor", text(format!("{}.8", "73".repeat(16)))),
                ("header", text(hex(header.stored()))),
                ("baseline", text(hex(&base))),
                (
                    "beforeAnchor",
                    text(hex(&{
                        let mut early = state.clone();
                        early.nodes.remove(&id(8));
                        baseline(&header, &early, 0).unwrap()
                    }))
                ),
                ("part", text(hex(&encode(&Value::Map(encoded)).unwrap()))),
            ])
            .to_json()
        );
    }
}

#[test]
fn public_body_owner_link_preserves_external_soul_without_inventing_a_node() {
    let (entries, kinds) = pinned();
    let mut state = base();
    let soul = Id::new(Scope([0x84; 16]), 1).unwrap();
    state.links.insert(
        id(40),
        LinkState {
            ty: named("souls:body-of"),
            ends: [id(3), soul],
            owner: End::First,
            audience: Audience::Everyone,
        },
    );
    let result = observe(&state, &entries, &kinds);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
    let (header, projection) = capture(&state, &kinds);
    let (tree, nodes) = reconstruct(&header, &projection).unwrap();
    assert!(!nodes.contains_key(&soul));
    assert!(tree.handle(soul).is_none());
    assert_eq!(tree.link(id(40)).unwrap().1, [id(3), soul]);
    // A missing physical member remains unproved, rather than receiving a made-up node.
    let joint = Structure::from_entries(&entries)
        .joint_type()
        .unwrap()
        .to_owned();
    for ty in [replica::activity::MEMBER, joint.as_str()] {
        state.links.get_mut(&id(40)).unwrap().ty = named(ty);
        let missing = observe(&state, &entries, &kinds);
        assert_eq!(missing.get("proved"), Some(&J::Bool(false)));
        assert!(missing.to_json().contains("public link endpoint missing"));
    }
}

// Ordinary served worlds name imported descriptors independently of the richer
// structural entry reader. Generated activity pins are explicit boot records.
fn served_fixture() -> (Header, J, String, String, String) {
    let source = "{1: \"test:yard\", 2: \"place\", 11: [\"thing\"]}\n{1: \"test:frame\", 2: \"thing\", 6: {}, 11: [\"thing\"], 19: \"fixture-definition\"}\n";
    let kinds = replica::world_model::parse_kinds(source).unwrap();
    let yard = kinds
        .keys()
        .find(|k| k.starts_with("test:yard@"))
        .unwrap()
        .clone();
    let part = kinds
        .keys()
        .find(|k| k.starts_with("test:frame@"))
        .unwrap()
        .clone();
    let activity = format!(
        "test:joined@{}",
        Hash::of(Purpose::Fixture, b"served activity")
    );
    let (mut header, _) = capture(&base(), &Kinds::default());
    header.kinds = kinds
        .keys()
        .map(|k| named(k))
        .chain([named(&activity)])
        .collect();
    let entries = json::parse(r#"{"test:frame":{"format":"souls-entry/1","kind":"test:frame","owner":"thing","geometry":{"bounds_mm":[100,100,100]}}}"#).unwrap();
    (
        header,
        entries,
        format!("{source}# souls-boot-activity {yard} {activity}\n"),
        part,
        activity,
    )
}

#[test]
fn served_generated_activity_uses_exact_public_boot_descriptor() {
    let (header, entries, descriptor, _, activity) = served_fixture();
    assert!(
        served_pins(&header, &entries, &descriptor)
            .unwrap()
            .contains(&activity)
    );
}

#[test]
fn served_structural_revision_uses_runtime_descriptor_not_entry_reader_hash() {
    let (header, entries, descriptor, part, _) = served_fixture();
    assert!(!load_entries(&entries).unwrap().admits().contains_key(&part));
    assert!(
        served_pins(&header, &entries, &descriptor)
            .unwrap()
            .contains(&part)
    );
}

#[test]
fn served_descriptor_tampering_or_missing_header_binding_is_unproved() {
    let (mut header, entries, descriptor, _, activity) = served_fixture();
    assert!(
        served_pins(
            &header,
            &entries,
            &descriptor.replace("fixture-definition", "tampered")
        )
        .is_err()
    );
    header.kinds.retain(|k| k.as_str() != activity);
    assert!(served_pins(&header, &entries, &descriptor).is_err());
}

#[test]
fn served_physical_descriptor_does_not_replace_missing_entry() {
    let (header, _, descriptor, _, _) = served_fixture();
    assert!(served_pins(&header, &J::Obj(vec![]), &descriptor).is_err());
}

#[test]
fn exact_public_body_height_and_support_are_not_repaired() {
    let (entries, kinds) = pinned();
    for y in [-1_000_000, 1_000_000] {
        let mut state = base();
        state.nodes.insert(
            id(3),
            node(BODY, id(2), None, Vec3::new(0, y, 0), body_fields()),
        );
        let result = observe(&state, &entries, &kinds);
        assert!(
            result.to_json().contains("soul-stuck"),
            "{}",
            result.to_json()
        );
    }
}

fn contact_fixture(far: i64) -> (State, J, Kinds) {
    use sim::activity::carry::grips::{F_GRIPS, HELD, Hold, Holds};
    let (entries, kinds) = pinned();
    let beam = kinds
        .admits()
        .into_keys()
        .find(|k| k.starts_with("mars:deck_beam@"))
        .unwrap();
    let mut state = base();
    state.nodes.insert(
        id(30),
        node(
            &beam,
            id(2),
            None,
            Vec3::ZERO,
            BTreeMap::from([(12, Value::Array(vec![]))]),
        ),
    );
    let holds = Holds {
        load: id(30),
        phase: HELD.into(),
        since: 0,
        until: None,
        holds: vec![Hold {
            body: id(3),
            grip: "front".into(),
            at: Vec3::new(0, 1_000_000, 0),
            hands: [
                Vec3::new(-100_000, 1_000_000, 0),
                Vec3::new(far, 1_000_000, 0),
            ],
        }],
    };
    state.nodes.insert(
        id(31),
        node(
            HOLD,
            id(30),
            None,
            Vec3::ZERO,
            BTreeMap::from([(F_GRIPS, Value::Map(holds.fields(id(31)).unwrap()))]),
        ),
    );
    (state, entries, kinds)
}
#[test]
fn snapshot_checks_both_published_contacts_without_midpoint_substitution() {
    let (state, entries, kinds) = contact_fixture(900_000);
    let result = observe(&state, &entries, &kinds);
    assert!(
        result.to_json().contains("part.grip-out-of-reach"),
        "{}",
        result.to_json()
    );
    let (mut state, entries, kinds) = contact_fixture(100_000);
    let result = observe(&state, &entries, &kinds);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
    assert!(result.get("faults").unwrap().arr().unwrap().is_empty());
    let contacts = state
        .nodes
        .get_mut(&id(31))
        .unwrap()
        .fields
        .remove(&6)
        .unwrap();
    let missing = observe(&state, &entries, &kinds);
    assert_eq!(missing.get("proved"), Some(&J::Bool(false)));
    assert!(missing.to_json().contains("public load contacts missing"));
    state
        .nodes
        .get_mut(&id(31))
        .unwrap()
        .fields
        .insert(6, contacts);
    state
        .nodes
        .get_mut(&id(31))
        .unwrap()
        .fields
        .insert(6, Value::Array(vec![]));
    assert_eq!(
        observe(&state, &entries, &kinds).get("proved"),
        Some(&J::Bool(false))
    );
}
#[test]
fn snapshot_final_part_occupancy_uses_native_body_class_radius() {
    let (mut state, entries, kinds) = contact_fixture(100_000);
    state.nodes.remove(&id(31));
    state.nodes.get_mut(&id(30)).unwrap().fields.insert(
        12,
        Value::Array(vec![Value::Array(
            [0, 0, 100, 100, 0, 0, 1000]
                .into_iter()
                .map(Value::Uint)
                .collect(),
        )]),
    );
    state.nodes.get_mut(&id(3)).unwrap().place =
        node(BODY, id(2), None, Vec3::new(400_000, 0, 0), body_fields()).place;
    let small = observe(&state, &entries, &kinds);
    assert!(
        !small.to_json().contains("part-on-soul"),
        "{}",
        small.to_json()
    );
    let (header, projection) = capture(&state, &kinds);
    let large = inspect(
        &header,
        &projection,
        &entries,
        Some(&CATALOGUE.replace("standard", "large")),
        (id(2), Vec3::new(-4_000_000, 0, -4_000_000)),
    );
    assert!(
        large.to_json().contains("part-on-soul"),
        "{}",
        large.to_json()
    );
}

#[test]
fn snapshot_contacts_follow_rotated_point_slots_and_refuse_missing_points() {
    let (mut state, entries, kinds) = contact_fixture(100_000);
    let mut parent = node(
        WALL,
        id(2),
        None,
        Vec3::new(2_000_000, 0, 3_000_000),
        BTreeMap::from([(
            13,
            Value::Array(vec![Value::Array(
                [1, 1000, 0, 0].into_iter().map(Value::Uint).collect(),
            )]),
        )]),
    );
    let mut pose = node_pose(&parent).unwrap();
    pose.orientation = Quat::from_yaw_mdeg(37_000).unwrap();
    let Value::Map(mut place) = pose.to_value() else {
        panic!()
    };
    place.remove(&1);
    parent.place = Some(Value::Map(place));
    state.nodes.insert(id(40), parent);
    let load_kind = state.nodes[&id(30)].kind.as_str().to_owned();
    state.nodes.insert(
        id(30),
        node(
            &load_kind,
            id(40),
            Some(1),
            Vec3::ZERO,
            BTreeMap::from([(12, Value::Array(vec![]))]),
        ),
    );
    let (header, _) = capture(&state, &kinds);
    let tree = fixture_tree(&state, &header);
    let at = sim::ground::scene::xform_to(
        &tree,
        tree.handle(id(30)).unwrap(),
        tree.handle(id(2)).unwrap(),
    )
    .unwrap();
    state.nodes.get_mut(&id(3)).unwrap().place =
        node(BODY, id(2), None, at.pos, body_fields()).place;
    let result = observe(&state, &entries, &kinds);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
    assert!(result.get("faults").unwrap().arr().unwrap().is_empty());
    state.nodes.remove(&id(31));
    state.nodes.get_mut(&id(40)).unwrap().fields.remove(&13);
    let missing = observe(&state, &entries, &kinds);
    assert_eq!(
        missing.get("proved"),
        Some(&J::Bool(false)),
        "{}",
        missing.to_json()
    );
    for value in [
        Value::Array(vec![]),
        Value::Array(vec![Value::Array(vec![
            Value::Uint(2),
            Value::Uint(0),
            Value::Uint(0),
            Value::Uint(0),
        ])]),
        Value::Text(named("bad")),
    ] {
        state
            .nodes
            .get_mut(&id(40))
            .unwrap()
            .fields
            .insert(13, value);
        assert_eq!(
            observe(&state, &entries, &kinds).get("proved"),
            Some(&J::Bool(false))
        );
    }
    state.nodes.get_mut(&id(40)).unwrap().fields.insert(
        13,
        Value::Array(vec![Value::Array(
            [1, 1000, 0, 0].into_iter().map(Value::Uint).collect(),
        )]),
    );
    state.nodes.get_mut(&id(30)).unwrap().fields.insert(
        12,
        Value::Array(vec![Value::Array(
            [0, 0, 100, 100, 0, 0, 1000]
                .into_iter()
                .map(Value::Uint)
                .collect(),
        )]),
    );
    assert!(
        observe(&state, &entries, &kinds)
            .to_json()
            .contains("part-on-soul")
    );
}

#[test]
fn snapshot_carried_offsets_require_actual_activity_and_exact_public_ride() {
    let (mut state, entries, kinds) = contact_fixture(100_000);
    let contacts = state.nodes[&id(31)].fields[&6].clone();
    let fields = BTreeMap::from([
        (1, Value::Uint(0)),
        (2, Value::Uint(2)),
        (3, Value::Uint(0)),
        (4, Value::Array(vec![])),
        (6, contacts),
        (
            15,
            Value::Array(vec![Value::Array(
                [1, 500, 0, 0].into_iter().map(Value::Uint).collect(),
            )]),
        ),
    ]);
    let mut crew = node(
        HOLD,
        id(2),
        None,
        Vec3::new(2_000_000, 0, 3_000_000),
        fields,
    );
    let mut pose = node_pose(&crew).unwrap();
    pose.orientation = Quat::from_yaw_mdeg(37_000).unwrap();
    let Value::Map(mut place) = pose.to_value() else {
        panic!()
    };
    place.remove(&1);
    crew.place = Some(Value::Map(place));
    state.nodes.insert(id(31), crew);
    let kind = state.nodes[&id(30)].kind.as_str().to_owned();
    state.nodes.insert(
        id(30),
        node(
            &kind,
            id(31),
            Some(1),
            Vec3::ZERO,
            BTreeMap::from([(12, Value::Array(vec![]))]),
        ),
    );
    let at = sim::ground::scene::Xform {
        pos: pose.position,
        rot: pose.orientation,
    }
    .point(Vec3::new(500_000, 0, 0))
    .unwrap();
    state.nodes.get_mut(&id(3)).unwrap().place = node(BODY, id(2), None, at, body_fields()).place;
    let good = observe(&state, &entries, &kinds);
    assert_eq!(
        good.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        good.to_json()
    );
    assert!(good.get("faults").unwrap().arr().unwrap().is_empty());
    // A second rotated point frame is resolved before the activity-local rider.
    let mut outer = node(
        WALL,
        id(2),
        None,
        Vec3::new(1_000_000, 0, -2_000_000),
        BTreeMap::from([(
            13,
            Value::Array(vec![Value::Array(
                [7, 200, 0, 0].into_iter().map(Value::Uint).collect(),
            )]),
        )]),
    );
    let mut outer_pose = node_pose(&outer).unwrap();
    outer_pose.orientation = Quat::from_yaw_mdeg(90_000).unwrap();
    let Value::Map(mut place) = outer_pose.to_value() else {
        panic!()
    };
    place.remove(&1);
    outer.place = Some(Value::Map(place));
    state.nodes.insert(id(40), outer);
    let activity = state.nodes.get_mut(&id(31)).unwrap();
    activity.parent = Some(id(40));
    activity.slot = Some(7);
    let mut nested_pose = pose;
    nested_pose.frame = Frame {
        node: id(40),
        slot: Some(7),
    };
    nested_pose.support = Support::Slot;
    let Value::Map(mut place) = nested_pose.to_value() else {
        panic!()
    };
    place.remove(&1);
    activity.place = Some(Value::Map(place));
    let nested = sim::ground::scene::Xform {
        pos: outer_pose.position,
        rot: outer_pose.orientation,
    }
    .point(Vec3::new(200_000, 0, 0).plus(at).unwrap())
    .unwrap();
    state.nodes.get_mut(&id(3)).unwrap().place =
        node(BODY, id(2), None, nested, body_fields()).place;
    let good = observe(&state, &entries, &kinds);
    assert_eq!(
        good.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        good.to_json()
    );
    assert!(good.get("faults").unwrap().arr().unwrap().is_empty());
    let mut bad = state.clone();
    let mut holds =
        sim::activity::carry::grips::Holds::read(&bad.nodes[&id(31)].fields[&6]).unwrap();
    holds.holds[0].hands[1].x = 900_000;
    bad.nodes
        .get_mut(&id(31))
        .unwrap()
        .fields
        .insert(6, Value::Map(holds.fields(id(31)).unwrap()));
    assert!(
        observe(&bad, &entries, &kinds)
            .to_json()
            .contains("part.grip-out-of-reach")
    );
    holds.load = id(40);
    bad.nodes
        .get_mut(&id(31))
        .unwrap()
        .fields
        .insert(6, Value::Map(holds.fields(id(31)).unwrap()));
    assert_eq!(
        observe(&bad, &entries, &kinds).get("proved"),
        Some(&J::Bool(false))
    );
    for value in [
        None,
        Some(Value::Text(named("bad"))),
        Some(Value::Array(vec![Value::Array(vec![Value::Uint(1)])])),
        Some(Value::Array(vec![Value::Array(vec![
            Value::Uint(1),
            Value::Text(named("bad")),
            Value::Uint(0),
            Value::Uint(0),
        ])])),
        Some(Value::Array(vec![Value::Array(
            [2, 500, 0, 0].into_iter().map(Value::Uint).collect(),
        )])),
    ] {
        let mut bad = state.clone();
        bad.nodes.get_mut(&id(31)).unwrap().fields.remove(&15);
        if let Some(v) = value {
            bad.nodes.get_mut(&id(31)).unwrap().fields.insert(15, v);
        }
        assert_eq!(
            observe(&bad, &entries, &kinds).get("proved"),
            Some(&J::Bool(false))
        );
    }
    let mut bad = state.clone();
    bad.nodes.get_mut(&id(31)).unwrap().fields.remove(&2);
    assert_eq!(
        observe(&bad, &entries, &kinds).get("proved"),
        Some(&J::Bool(false))
    );
    let mut bad = state.clone();
    bad.nodes.get_mut(&id(31)).unwrap().kind = named(WALL);
    assert_eq!(
        observe(&bad, &entries, &kinds).get("proved"),
        Some(&J::Bool(false))
    );
}

// The public projection stores each mover at its own latest sample time.
fn contact_motion(state: &mut State, kinds: &Kinds, node: Id, at: i64, x: i64) {
    use replica::pose::{HandOff, Owner};
    let (header, _) = capture(state, kinds);
    let mut pose = node_pose(state.nodes.get(&node).unwrap()).unwrap();
    pose.position.x = x;
    let part = replica::effects::Part::of_effects(
        header.hash().to_bytes(),
        vec![effect(
            state.next,
            node,
            vec![Change::Motion(HandOff {
                node,
                at,
                from: Owner::Mover,
                to: Owner::Mover,
                pose,
                linear: Vec3::new(1_000_000, 0, 0),
                angular: Vec3::ZERO,
            })],
        )],
    )
    .unwrap();
    state.apply(&header, &part).unwrap();
}
#[test]
fn staggered_public_motion_is_temporally_unproved_not_a_grip_violation() {
    let (mut state, entries, kinds) = contact_fixture(600_000);
    contact_motion(&mut state, &kinds, id(3), 0, 0);
    contact_motion(&mut state, &kinds, id(30), 50_000, 104_000);
    let result = observe(&state, &entries, &kinds);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(false)),
        "{}",
        result.to_json()
    );
    assert!(
        result
            .to_json()
            .contains("public physical time alignment unproved"),
        "{}",
        result.to_json()
    );
    assert!(!result.to_json().contains("part.grip-out-of-reach"));
}

#[test]
fn aligned_public_motion_keeps_real_grip_faults_and_supported_controls() {
    for (feet, fault) in [(0, true), (50_000, false)] {
        let (mut state, entries, kinds) = contact_fixture(600_000);
        contact_motion(&mut state, &kinds, id(3), 50_000, feet);
        contact_motion(&mut state, &kinds, id(30), 50_000, 104_000);
        let (mut session, header, base) = public_session_at(&state, &entries, &kinds);
        let part = public_contact_part(&mut state, &header, &base, 0, 0, 50_000);
        session
            .command(&obj(vec![
                ("op", text("part")),
                ("bytes", text(public_hex(&part))),
            ]))
            .unwrap();
        let result = session
            .command(&obj(vec![("op", text("inspect"))]))
            .unwrap();
        assert_eq!(
            result.get("proved"),
            Some(&J::Bool(true)),
            "{}",
            result.to_json()
        );
        assert_eq!(result.to_json().contains("part.grip-out-of-reach"), fault);
        if !fault {
            assert!(result.get("faults").unwrap().arr().unwrap().is_empty());
        }
    }
}
#[test]
fn moving_public_contact_without_a_body_sample_time_is_unproved() {
    let (mut state, entries, kinds) = contact_fixture(100_000);
    contact_motion(&mut state, &kinds, id(30), 50_000, 0);
    let result = observe(&state, &entries, &kinds);
    assert_eq!(result.get("proved"), Some(&J::Bool(false)));
    assert!(
        result
            .to_json()
            .contains("public physical time alignment unproved")
    );
}

#[test]
fn stationary_samples_keep_native_checks_despite_different_record_times() {
    let (mut state, entries, kinds) = contact_fixture(900_000);
    contact_motion(&mut state, &kinds, id(3), 0, 0);
    contact_motion(&mut state, &kinds, id(30), 50_000, 0);
    for node in [id(3), id(30)] {
        let Some(Value::Map(m)) = state.nodes.get_mut(&node).unwrap().motion.as_mut() else {
            panic!()
        };
        m.insert(2, Value::Array(vec![Value::Uint(0); 3]));
    }
    let result = observe(&state, &entries, &kinds);
    assert_eq!(result.get("proved"), Some(&J::Bool(true)));
    assert!(result.to_json().contains("part.grip-out-of-reach"));
}

#[test]
fn angular_motion_and_moving_ancestor_times_are_not_ignored() {
    let (mut state, entries, kinds) = contact_fixture(100_000);
    contact_motion(&mut state, &kinds, id(3), 0, 0);
    contact_motion(&mut state, &kinds, id(30), 50_000, 0);
    for node in [id(3), id(30)] {
        let Some(Value::Map(m)) = state.nodes.get_mut(&node).unwrap().motion.as_mut() else {
            panic!()
        };
        m.insert(
            3,
            Value::Array(vec![Value::Uint(1_000_000), Value::Uint(0), Value::Uint(0)]),
        );
        m.insert(2, Value::Array(vec![Value::Uint(0); 3]));
    }
    assert_eq!(
        observe(&state, &entries, &kinds).get("proved"),
        Some(&J::Bool(false))
    );
    contact_motion(&mut state, &kinds, id(3), 50_000, 0);
    contact_motion(&mut state, &kinds, id(2), 100_000, 0);
    let result = observe(&state, &entries, &kinds);
    assert_eq!(result.get("proved"), Some(&J::Bool(false)));
    assert!(
        result
            .to_json()
            .contains("public physical time alignment unproved")
    );
}

fn public_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}
fn public_session_at(state: &State, entries: &J, kinds: &Kinds) -> (Session, Header, Vec<u8>) {
    let (header, _) = capture(state, kinds);
    let base = baseline(&header, state, 0).unwrap();
    let mut session = Session::new(
        entries.clone(),
        Some(CATALOGUE.into()),
        (id(2), Vec3::new(-4_000_000, 0, -4_000_000)),
        false,
    );
    session
        .command(&obj(vec![
            ("op", text("baseline")),
            ("header", text(public_hex(header.stored()))),
            ("baseline", text(public_hex(&base))),
        ]))
        .unwrap();
    (session, header, base)
}
fn public_contact_part(
    state: &mut State,
    header: &Header,
    base: &[u8],
    number: u64,
    from: i64,
    to: i64,
) -> Vec<u8> {
    use replica::stream::StreamPart;
    use replica::stream::public::{context, digest, project};
    let before = project(header, state).unwrap();
    let field = state.nodes[&id(31)].fields[&6].clone();
    let part = replica::effects::Part::of_effects(
        header.hash().to_bytes(),
        vec![effect(
            state.next,
            id(31),
            vec![Change::Set {
                node: id(31),
                field: 6,
                to: field,
                by: None,
            }],
        )],
    )
    .unwrap();
    state.apply(header, &part).unwrap();
    let after = project(header, state).unwrap();
    let ctx = context(
        base,
        &before,
        &after,
        state.next,
        &[],
        &[(id(31), state.next)],
    )
    .unwrap();
    let wire = StreamPart {
        number,
        from,
        to,
        first: state.next - 1,
        entries: 1,
        part: part.stored().to_vec(),
        hash: Some(digest(&after).unwrap()),
        gaps: vec![],
        carried: vec![],
    };
    let Value::Map(mut encoded) = replica::encode::decode(&wire.to_bytes().unwrap())
        .unwrap()
        .value
    else {
        panic!()
    };
    encoded.insert(10, Value::Bytes(ctx));
    encode(&Value::Map(encoded)).unwrap()
}
#[test]
fn aligned_but_stale_moving_poses_do_not_prove_later_contact_state() {
    let (mut state, entries, kinds) = contact_fixture(600_000);
    contact_motion(&mut state, &kinds, id(3), 50_000, 50_000);
    contact_motion(&mut state, &kinds, id(30), 50_000, 104_000);
    let (mut session, header, base) = public_session_at(&state, &entries, &kinds);
    let part = public_contact_part(&mut state, &header, &base, 0, 50_000, 100_000);
    session
        .command(&obj(vec![
            ("op", text("part")),
            ("bytes", text(public_hex(&part))),
        ]))
        .unwrap();
    let result = session
        .command(&obj(vec![("op", text("inspect"))]))
        .unwrap();
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(false)),
        "{}",
        result.to_json()
    );
    assert!(
        result
            .to_json()
            .contains("public physical time alignment unproved")
    );
}

#[test]
fn moving_boundary_requires_verified_complete_part_and_resets_on_baseline() {
    let (mut state, entries, kinds) = contact_fixture(100_000);
    contact_motion(&mut state, &kinds, id(3), 50_000, 0);
    contact_motion(&mut state, &kinds, id(30), 50_000, 0);
    let (mut session, header, base) = public_session_at(&state, &entries, &kinds);
    assert_eq!(
        session
            .command(&obj(vec![("op", text("inspect"))]))
            .unwrap()
            .get("proved"),
        Some(&J::Bool(false))
    );
    let part = public_contact_part(&mut state, &header, &base, 0, 0, 50_000);
    session
        .command(&obj(vec![
            ("op", text("part")),
            ("bytes", text(public_hex(&part))),
            ("deferred", J::Bool(true)),
        ]))
        .unwrap();
    assert_eq!(session.boundary, None);
    assert_eq!(session.pending_boundary, Some(50_000));
    session.command(&obj(vec![("op", text("verify"))])).unwrap();
    assert_eq!(session.boundary, Some(50_000));
    assert_eq!(session.pending_boundary, None);
    assert_eq!(
        session
            .command(&obj(vec![("op", text("inspect"))]))
            .unwrap()
            .get("proved"),
        Some(&J::Bool(true))
    );
    let digest = session.player.as_ref().unwrap().hash().unwrap();
    session
        .command(&obj(vec![
            ("op", text("cross")),
            ("generation", text(public_hex(&[0x91; 32]))),
            ("digest", text(public_hex(&digest))),
        ]))
        .unwrap();
    assert_eq!(
        session.boundary,
        Some(50_000),
        "cross preserves only the already validated endpoint"
    );
    session
        .command(&obj(vec![
            ("op", text("baseline")),
            ("header", text(public_hex(header.stored()))),
            ("baseline", text(public_hex(&base))),
        ]))
        .unwrap();
    assert_eq!(session.boundary, None);
    assert_eq!(session.pending_boundary, None);
    assert_eq!(
        session
            .command(&obj(vec![("op", text("inspect"))]))
            .unwrap()
            .get("proved"),
        Some(&J::Bool(false))
    );
    assert!(
        session
            .command(&obj(vec![
                ("op", text("part")),
                ("bytes", text(public_hex(&part[..part.len() / 2])))
            ]))
            .is_err()
    );
    assert_eq!(session.boundary, None);
    assert_eq!(session.pending_boundary, None);
    assert!(session.failed);
}
