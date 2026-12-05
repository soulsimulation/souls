use super::*;
use replica::effects::{Header, schema_hash};

fn id(n: u64) -> Id {
    Id::new(Scope([0x39; 16]), n).unwrap()
}
fn named() -> Name {
    name(&format!("eden:thing@1220{}", "39".repeat(32)))
}
fn tree(parts: &[(Vec3, Quat, Vec<i64>)]) -> replica::tree::Tree {
    let h = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"fixture-geometry").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(id(1).scope().0.to_vec())),
            (4, id(1).to_value()),
            (5, Value::Uint(0)),
            (6, Value::Array(vec![Value::Text(named())])),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let mut tree = replica::tree::Tree::start(id(1), named());
    let changes = parts
        .iter()
        .enumerate()
        .map(|(i, (at, turn, row))| Change::Create {
            node: id(i as u64 + 2),
            kind: named(),
            audience: Audience::Everyone,
            pose: Pose {
                position: *at,
                orientation: *turn,
                ..pose(id(1), None)
            },
            fields: BTreeMap::from([(
                scene::F_SOLIDS,
                Value::Array(vec![Value::Array(
                    row.iter().copied().map(replica::sky::int).collect(),
                )]),
            )]),
        })
        .collect();
    let p =
        replica::effects::Part::of_effects(h.hash().to_bytes(), vec![effect(0, id(1), changes)])
            .unwrap();
    tree.apply(&h, &p).unwrap();
    tree
}
const FOOTPRINT: [[i64; 2]; 4] = [
    [-500_000, -500_000],
    [500_000, -500_000],
    [500_000, 500_000],
    [-500_000, 500_000],
];
fn far_footprint() -> [[i64; 2]; 4] {
    FOOTPRINT.map(|p| [p[0] + 20_000_000, p[1]])
}
fn box_row() -> Vec<i64> {
    vec![0, 0, 300, 300, 0, 0, 600]
}

#[test]
fn fixture_allows_lying_and_rotated_stock_in_an_unbuilt_plan_footprint() {
    let roll = Quat::new(759_250_125, 0, 0, 759_250_125).unwrap();
    for yaw in [0, 37_000, 90_000] {
        let turn = Quat::from_yaw_mdeg(yaw).unwrap().then(roll).unwrap();
        let mut at = Quat::from_yaw_mdeg(yaw)
            .unwrap()
            .rotate(Vec3::new(2_000_000, 0, 0))
            .unwrap();
        at.y = 100_000;
        let t = tree(&[(at, turn, vec![0, 0, 100, 150, 0, 0, 2400])]);
        // Committed pose is lying; the authored height reaches the plan even though its origin does not.
        let b =
            scene::solids_under(&t, t.handle(id(2)).unwrap(), t.handle(id(1)).unwrap()).unwrap();
        assert_eq!((b[0].y0, b[0].y1), (0, 200_000));
        assert!(sim::activity::carry::overlap(&b[0].ring, &FOOTPRINT));
        geometry(&t, id(1), &[id(2)], &FOOTPRINT, &[])
            .expect("future footprint is not committed geometry");
    }
}

#[test]
fn fixture_rejects_overlapping_committed_stocks() {
    let t = tree(&[
        (Vec3::ZERO, Quat::IDENTITY, box_row()),
        (Vec3::new(100_000, 0, 0), Quat::IDENTITY, box_row()),
    ]);
    assert!(
        geometry(&t, id(1), &[id(2), id(3)], &far_footprint(), &[])
            .unwrap_err()
            .contains("stock-overlap")
    );
}

#[test]
fn fixture_does_not_require_a_synthetic_standing_approach() {
    let entry=json::parse(r#"{"kind":"test:load","points":{"a":{"role":"grip","at_mm":[0,300,-1000]},"b":{"role":"grip","at_mm":[0,300,1000]}},"geometry":{"bounds_mm":[600,600,2000]},"motion":{"how":"two_hands"}}"#).unwrap();
    let slot = json::parse(r#"{"at_mm":[0,0,0],"turn_mdeg":0}"#).unwrap();
    let t = tree(&[
        (Vec3::new(5_000_000, 0, 0), Quat::IDENTITY, box_row()),
        (
            Vec3::ZERO,
            Quat::IDENTITY,
            vec![0, 0, 3000, 3000, 0, 0, 3000],
        ),
    ]);
    let hypotheses = geometry(
        &t,
        id(1),
        &[id(2)],
        &far_footprint(),
        &[(entry.clone(), slot.clone())],
    )
    .expect("a blocked standing hypothesis is not the member's actual pickup and raise path");
    assert_eq!(hypotheses[0].get("clear"), Some(&J::Bool(false)));
    assert_eq!(
        hypotheses[0].get("reason").and_then(J::str),
        Some("part.way-blocked")
    );
    assert_eq!(hypotheses[0].get("executionProved"), Some(&J::Bool(false)));
    let clear = tree(&[(Vec3::new(5_000_000, 0, 0), Quat::IDENTITY, box_row())]);
    geometry(&clear, id(1), &[id(2)], &far_footprint(), &[(entry, slot)])
        .expect("same approach with the blocker absent");
}

#[test]
fn fixture_reports_standing_arrival_hypotheses_separately_from_site_validity() {
    let result = check(&public_input());
    assert_eq!(result.get("proved"), Some(&J::Bool(true)));
    let hypotheses = result
        .get("standingArrivalHypotheses")
        .and_then(J::arr)
        .expect("retain the standing-only hypotheses without calling them executed paths");
    assert_eq!(hypotheses.len(), 1);
    assert_eq!(hypotheses[0].get("executionProved"), Some(&J::Bool(false)));
}

#[test]
fn standing_non_raise_arrival_reports_a_checker_limitation_without_panicking() {
    let entry = json::parse(include_str!(
        "../../../../../content/kinds/carpentry/timber_bent.json"
    ))
    .unwrap();
    let plan = json::parse(include_str!(
        "../../../../../content/kinds/construction/timber_shade.json"
    ))
    .unwrap();
    let slot = plan.get("slots").unwrap().get("bent_a").unwrap();
    assert!(sim::activity::carry::raise::Spec::of(&entry).is_none());
    let reason = motion::arrival(&entry, slot, true, &[]).unwrap_err();
    assert_eq!(reason.name, "carry.standing-arrival-unproven");
    assert!(reason.detail.contains("checker"));
    assert!(reason.detail.contains("ordinary standing take/put"));
}

#[test]
fn fixture_clear_nonoverlapping_stocks_are_not_rejected() {
    let t = tree(&[
        (Vec3::new(5_000_000, 0, 0), Quat::IDENTITY, box_row()),
        (Vec3::new(7_000_000, 0, 0), Quat::IDENTITY, box_row()),
    ]);
    geometry(&t, id(1), &[id(2), id(3)], &FOOTPRINT, &[]).unwrap();
}

#[test]
fn fixture_staged_first_frame_clears_second_frame_native_approach() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let setup = std::process::Command::new("node")
        .args([
            "--input-type=module",
            "-e",
            r#"
import {setupParts} from './tools/playtest/rack-bay/build-setup.mjs';
import {v1BuildPlan} from './tools/playtest/rack-bay/v1-build-plan.mjs';
import {makePlan, PRESETS} from './tools/playtest/rack-bay/make-plan.mjs';
import {ROW} from './tools/playtest/rack-bay/first-build.mjs';
console.log(JSON.stringify(['single_bay','two_bays','partial_deck','one_wall'].map(preset => {
  const plan = preset === 'one_wall' ? makePlan(PRESETS.one_wall) : v1BuildPlan(preset).plan;
  const first = setupParts(preset, 'fixture-ground').find(p => p.place === 'frame_1').op;
  const slot = structuredClone(plan.slots.frame_2);
  slot.at_mm[0] += ROW[0] * 1000;
  slot.at_mm[2] += ROW[1] * 1000;
  return {preset, at_mm: first.at.map(v => Math.round(v * 1000)), yaw: first.yaw, slot};
})));
"#,
        ])
        .current_dir(root)
        .output()
        .unwrap();
    assert!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let setups = json::parse(std::str::from_utf8(&setup.stdout).unwrap()).unwrap();
    let entry = json::parse(include_str!(
        "../../../../../content/kinds/construction/rack_upright_12ft.json"
    ))
    .unwrap();
    let solids = scene::solids_for_entry(&entry).unwrap().unwrap();
    for setup in setups.arr().unwrap() {
        assert_eq!(setup.get("yaw"), Some(&num(90_000)));
        let midpoint = vec3(setup.get("at_mm").unwrap());
        // Actual captured creator placement: midpoint z=5163 mm gives node z=6992 mm,
        // y=38 mm and this native quaternion. Translate that witnessed two-post pose only.
        let at = Vec3::new(midpoint.x, 38_000, midpoint.z + 1_829_000);
        let turn = Quat::new(759_250_125, -759_250_125, 0, 0).unwrap();
        let fixed = replica::kinds::solid::now(
            &BTreeMap::from([(scene::F_SOLIDS, solids.clone())]),
            at,
            turn,
        )
        .unwrap();
        assert_eq!(fixed.len(), 2, "both actual frame posts remain obstacles");
        let fixed: Vec<scene::Solid> = fixed
            .into_iter()
            .map(|s| scene::Solid {
                ring: s.ring,
                y0: s.y0,
                y1: s.y1,
                loose: replica::kinds::defined::carried_kind(&entry),
            })
            .collect();
        motion::arrival(&entry, setup.get("slot").unwrap(), true, &fixed).unwrap_or_else(|r| {
            panic!(
                "{}: {}: {}",
                setup.get("preset").unwrap().to_json(),
                r.name,
                r.detail
            )
        });
    }
}

fn public_input() -> J {
    public_input_with_body_at(Vec3::new(-4_000_000, 0, -4_000_000))
}

fn public_input_with_body_at(body_at: Vec3) -> J {
    public_input_with_fields(body_at, BTreeMap::new(), BTreeMap::new())
}

fn public_input_with_fields(
    body_at: Vec3,
    ground_fields: BTreeMap<u64, Value>,
    place_fields: BTreeMap<u64, Value>,
) -> J {
    use replica::effects::{NodeState, State};
    let entry=json::parse(r#"{"format":"souls-entry/1","kind":"test:load","owner":"thing","points":{"a":{"role":"grip","at_mm":[0,300,-1000]},"b":{"role":"grip","at_mm":[0,300,1000]}},"geometry":{"bounds_mm":[600,600,2000]},"motion":{"how":"two_hands"}}"#).unwrap();
    let plan=json::parse(r#"{"format":"souls-entry/1","kind":"test:plan","owner":"thing","slots":{"part":{"admits":"thing","kinds":["test:load"],"most":1,"at_mm":[0,0,0]}}}"#).unwrap();
    let entries = obj(vec![("test:load", entry), ("test:plan", plan.clone())]);
    let kinds = observe::load_entries(&entries).unwrap();
    let pin = |plain: &str| {
        kinds
            .admits()
            .into_keys()
            .find(|n| replica::world_model::plain(n) == plain)
            .unwrap()
    };
    let native = |plain: &str| format!("{plain}@1220{}", "39".repeat(32));
    let root = native("souls:place");
    let ground = native("eden:ground");
    let body = native("souls:body");
    let yard = native("eden:place");
    let mut state = State::start(id(1), name(&root));
    let node = |kind: &str, parent, at, fields| {
        let p = Pose {
            position: at,
            ..pose(parent, None)
        };
        let Value::Map(mut place) = p.to_value() else {
            panic!()
        };
        place.remove(&1);
        NodeState {
            kind: name(kind),
            parent: Some(parent),
            slot: None,
            audience: Audience::Everyone,
            fields,
            place: Some(Value::Map(place)),
            motion: None,
        }
    };
    state
        .nodes
        .insert(id(2), node(&ground, id(1), Vec3::ZERO, ground_fields));
    state
        .nodes
        .insert(id(3), node(&body, id(2), body_at, BTreeMap::new()));
    state.nodes.insert(
        id(4),
        node(
            &pin("test:load"),
            id(2),
            Vec3::new(5_000_000, 0, 0),
            BTreeMap::from([(
                12,
                Value::Array(vec![Value::Array(
                    vec![0, 0, 300, 1000, 0, 0, 600]
                        .into_iter()
                        .map(replica::sky::int)
                        .collect(),
                )]),
            )]),
        ),
    );
    state.nodes.insert(
        id(5),
        node(
            &pin("test:plan"),
            id(2),
            Vec3::ZERO,
            BTreeMap::from([(13, replica::kinds::defined::slots_of(&plan).unwrap())]),
        ),
    );
    let ring = [
        [-10000, -10000],
        [10000, -10000],
        [10000, 10000],
        [-10000, 10000],
    ]
    .into_iter()
    .map(|p| Value::Array(p.into_iter().map(replica::sky::int).collect()))
    .collect();
    state.nodes.insert(
        id(6),
        node(
            &yard,
            id(2),
            Vec3::ZERO,
            BTreeMap::from([(scene::F_OUTLINE, Value::Array(ring))]),
        ),
    );
    if !place_fields.is_empty() {
        let mut place_fields = place_fields;
        let water_ring = [
            [30000, 30000],
            [31000, 30000],
            [31000, 31000],
            [30000, 31000],
        ]
        .into_iter()
        .map(|p| Value::Array(p.into_iter().map(replica::sky::int).collect()))
        .collect();
        place_fields.insert(scene::F_OUTLINE, Value::Array(water_ring));
        state
            .nodes
            .insert(id(7), node(&yard, id(2), Vec3::ZERO, place_fields));
    }
    let mut pins = kinds
        .admits()
        .into_keys()
        .map(|k| Value::Text(name(&k)))
        .collect::<Vec<_>>();
    pins.extend(
        [root, ground, body, yard]
            .into_iter()
            .map(|k| Value::Text(name(&k))),
    );
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"prepared-public").to_bytes()),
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
    let baseline = replica::stream::public::baseline(&header, &state, 0).unwrap();
    let hex = |b: &[u8]| text(replica::encode::to_hex(b));
    let identity = |id: Id| hex(&encode(&id.to_value()).unwrap());
    obj(vec![
        (
            "configuration",
            obj(vec![
                ("op", text("configure")),
                ("entries", entries),
                ("catalogue", J::Null),
                ("catalogueAbsent", J::Bool(true)),
                ("entry", obj(vec![("body", identity(id(3)))])),
            ]),
        ),
        (
            "events",
            J::Arr(vec![obj(vec![
                ("op", text("baseline")),
                ("header", hex(header.stored())),
                ("baseline", hex(&baseline)),
            ])]),
        ),
        ("ground", identity(id(2))),
        ("planId", identity(id(5))),
        ("plan", plan),
        (
            "stocks",
            J::Arr(vec![obj(vec![
                ("place", text("part")),
                ("id", identity(id(4))),
            ])]),
        ),
    ])
}

fn terrain_fields(heights: Vec<u8>) -> BTreeMap<u64, Value> {
    BTreeMap::from([
        (scene::F_TILE_SIZE, Value::Uint(50_000)),
        (
            scene::F_TILES,
            Value::Array(vec![Value::Array(vec![
                Value::Uint(0),
                Value::Uint(0),
                Value::Bytes(heights),
                Value::Bytes(vec![0; 4]),
            ])]),
        ),
    ])
}

#[test]
fn fixture_accepts_valid_baked_zero_height_terrain() {
    // A complete 3 by 3 height grid, with a genuine interior sample, not recipe metadata.
    let input = public_input_with_fields(
        Vec3::new(-4_000_000, 0, -4_000_000),
        terrain_fields(vec![0; 9 * 4]),
        BTreeMap::new(),
    );
    let result = check(&input);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
}

#[test]
fn fixture_rejects_every_nonzero_interior_height_encoding() {
    for height in [1_i32, -1, 256, i32::MIN] {
        let mut heights = vec![0; 9 * 4];
        heights[4 * 4..5 * 4].copy_from_slice(&height.to_le_bytes());
        let input = public_input_with_fields(
            Vec3::new(-4_000_000, 0, -4_000_000),
            terrain_fields(heights),
            BTreeMap::new(),
        );
        let result = check(&input);
        assert_eq!(result.get("proved"), Some(&J::Bool(false)));
        assert_eq!(
            result.get("unproved").and_then(J::str),
            Some("fixture.terrain-nonzero-height: tile row 0"),
            "{}",
            result.to_json()
        );
    }
}

#[test]
fn fixture_checks_every_encoded_tile_row_even_when_native_keys_repeat() {
    let mut fields = terrain_fields(vec![0; 9 * 4]);
    let Some(Value::Array(rows)) = fields.get_mut(&scene::F_TILES) else {
        panic!()
    };
    let mut nonzero = rows[0].clone();
    let Value::Array(row) = &mut nonzero else {
        panic!()
    };
    let Value::Bytes(heights) = &mut row[2] else {
        panic!()
    };
    heights[4 * 4] = 1;
    rows.insert(0, nonzero);
    let input = public_input_with_fields(
        Vec3::new(-4_000_000, 0, -4_000_000),
        fields,
        BTreeMap::new(),
    );
    let result = check(&input);
    assert_eq!(result.get("proved"), Some(&J::Bool(false)));
    assert_eq!(
        result.get("unproved").and_then(J::str),
        Some("fixture.terrain-nonzero-height: tile row 0")
    );
}

#[test]
fn fixture_rejects_missing_and_malformed_terrain_representations() {
    let mut cases = vec![terrain_fields(vec![0; 8 * 4])];
    for missing in [scene::F_TILE_SIZE, scene::F_TILES] {
        let mut fields = terrain_fields(vec![0; 9 * 4]);
        fields.remove(&missing);
        cases.push(fields);
    }
    for tiles in [
        Value::Array(vec![]),
        Value::Uint(0),
        Value::Array(vec![Value::Uint(0)]),
    ] {
        let mut fields = terrain_fields(vec![0; 9 * 4]);
        fields.insert(scene::F_TILES, tiles);
        cases.push(fields);
    }
    let mut fields = terrain_fields(vec![0; 9 * 4]);
    fields.insert(scene::F_TILE_SIZE, Value::Bytes(vec![]));
    cases.push(fields);
    for fields in cases {
        let input = public_input_with_fields(
            Vec3::new(-4_000_000, 0, -4_000_000),
            fields,
            BTreeMap::new(),
        );
        let result = check(&input);
        assert_eq!(
            result.get("proved"),
            Some(&J::Bool(false)),
            "{}",
            result.to_json()
        );
        assert!(result.to_json().contains("terrain"), "{}", result.to_json());
    }
}

#[test]
fn fixture_rejects_actual_water_with_or_without_flat_terrain() {
    for fields in [BTreeMap::new(), terrain_fields(vec![0; 9 * 4])] {
        let input = public_input_with_fields(
            Vec3::new(-4_000_000, 0, -4_000_000),
            fields,
            BTreeMap::from([(scene::F_PLACE_OF, Value::Text(name("eden:water")))]),
        );
        let result = check(&input);
        assert_eq!(result.get("proved"), Some(&J::Bool(false)));
        assert_eq!(
            result.get("unproved").and_then(J::str),
            Some("fixture.water: preparation requires ground without water"),
            "{}",
            result.to_json()
        );
    }
}

#[test]
fn fixture_public_path_requires_the_unchanged_strict_reader_and_exact_plan() {
    let input = public_input();
    let result = check(&input);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
    let J::Obj(mut broken) = input.clone() else {
        panic!()
    };
    broken.retain(|(k, _)| k != "events");
    broken.push(("events".into(), J::Arr(vec![])));
    assert_eq!(check(&J::Obj(broken)).get("proved"), Some(&J::Bool(false)));
    let J::Obj(mut broken) = input else { panic!() };
    broken.retain(|(k, _)| k != "plan");
    broken.push(("plan".into(), obj(vec![("kind", text("test:other"))])));
    assert_eq!(check(&J::Obj(broken)).get("proved"), Some(&J::Bool(false)));
}

#[test]
fn fixture_refuses_a_malformed_part_in_the_actual_public_path() {
    let J::Obj(mut input) = public_input() else {
        panic!()
    };
    let (_, J::Arr(events)) = input.iter_mut().find(|(k, _)| k == "events").unwrap() else {
        panic!()
    };
    events.push(obj(vec![("op", text("part")), ("bytes", text("00"))]));
    assert_eq!(check(&J::Obj(input)).get("proved"), Some(&J::Bool(false)));
}

#[test]
fn fixture_rejects_stock_inside_an_unrelated_fixed_obstacle() {
    let t = tree(&[
        (Vec3::new(5_000_000, 0, 0), Quat::IDENTITY, box_row()),
        (Vec3::new(5_100_000, 0, 0), Quat::IDENTITY, box_row()),
    ]);
    assert!(
        geometry(&t, id(1), &[id(2)], &FOOTPRINT, &[])
            .unwrap_err()
            .contains("stock-fixed-overlap")
    );
}

fn append_event(input: &mut J, event: J) {
    let J::Obj(fields) = input else { panic!() };
    let (_, J::Arr(events)) = fields.iter_mut().find(|(k, _)| k == "events").unwrap() else {
        panic!()
    };
    events.push(event);
}

#[test]
fn fixture_accepts_the_exact_runtime_measurement_boundary() {
    let mut input = public_input();
    append_event(&mut input, obj(vec![("op", text("measurement-start"))]));
    let result = check(&input);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
}

#[test]
fn fixture_boundary_refuses_invalid_order_unknown_events_and_physical_faults() {
    let marker = || obj(vec![("op", text("measurement-start"))]);
    let mut duplicate = public_input();
    append_event(&mut duplicate, marker());
    append_event(&mut duplicate, marker());
    assert_eq!(check(&duplicate).get("proved"), Some(&J::Bool(false)));
    let mut early = public_input();
    let J::Obj(fields) = &mut early else { panic!() };
    let (_, J::Arr(events)) = fields.iter_mut().find(|(k, _)| k == "events").unwrap() else {
        panic!()
    };
    events.insert(0, marker());
    assert_eq!(check(&early).get("proved"), Some(&J::Bool(false)));
    for event in [
        obj(vec![("op", text("unknown"))]),
        obj(vec![
            ("op", text("measurement-start")),
            ("bytes", text("00")),
        ]),
    ] {
        let mut bad = public_input();
        append_event(&mut bad, event);
        assert_eq!(check(&bad).get("proved"), Some(&J::Bool(false)));
    }
    let mut occupied = public_input_with_body_at(Vec3::new(5_000_000, 0, 0));
    append_event(&mut occupied, marker());
    let result = check(&occupied);
    assert_eq!(result.get("proved"), Some(&J::Bool(false)));
    assert_eq!(
        result.get("unproved").and_then(J::str),
        Some("fixture measurement setup physical gate refused")
    );
}

// Synthetic unit fixture only. Runtime stock identities still come from creator receipts.
fn staged_plan_input(setup: &J) -> J {
    use replica::edit::{Edit, Op, Ref, Spot};
    use replica::effects::{NodeState, State};
    let entries = setup.get("entries").unwrap();
    let plan = setup.get("plan").unwrap();
    let kinds = observe::load_entries(entries).unwrap();
    let pin = |plain: &str| {
        kinds
            .admits()
            .into_keys()
            .find(|n| replica::world_model::plain(n) == plain)
            .unwrap()
    };
    let native = |plain: &str| format!("{plain}@1220{}", "39".repeat(32));
    let (root, ground, body, yard) = (
        native("souls:place"),
        native("eden:ground"),
        native("souls:body"),
        native("eden:place"),
    );
    let mut state = State::start(id(1), name(&root));
    let node = |kind: &str, p: Pose, fields| {
        let Value::Map(mut place) = p.to_value() else {
            panic!()
        };
        place.remove(&1);
        NodeState {
            kind: name(kind),
            parent: Some(p.frame.node),
            slot: p.frame.slot,
            audience: Audience::Everyone,
            fields,
            place: Some(Value::Map(place)),
            motion: None,
        }
    };
    state
        .nodes
        .insert(id(2), node(&ground, pose(id(1), None), BTreeMap::new()));
    state.nodes.insert(
        id(3),
        node(
            &body,
            Pose {
                position: Vec3::new(-4_000_000, 0, -4_000_000),
                ..pose(id(2), None)
            },
            BTreeMap::new(),
        ),
    );
    state.nodes.insert(
        id(5),
        node(
            &pin(plan.get("kind").unwrap().str().unwrap()),
            Pose {
                position: vec3(setup.get("planAt_mm").unwrap()),
                ..pose(id(2), None)
            },
            BTreeMap::from([(
                scene::F_SLOTS,
                replica::kinds::defined::slots_of(plan).unwrap(),
            )]),
        ),
    );
    let ring = [
        [-20000, -20000],
        [20000, -20000],
        [20000, 20000],
        [-20000, 20000],
    ]
    .into_iter()
    .map(|p| Value::Array(p.into_iter().map(replica::sky::int).collect()))
    .collect();
    state.nodes.insert(
        id(6),
        node(
            &yard,
            pose(id(2), None),
            BTreeMap::from([(scene::F_OUTLINE, Value::Array(ring))]),
        ),
    );
    let mut pins = kinds
        .admits()
        .into_keys()
        .map(|k| Value::Text(name(&k)))
        .collect::<Vec<_>>();
    pins.extend(
        [root, ground, body, yard]
            .into_iter()
            .map(|k| Value::Text(name(&k))),
    );
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"corridor-staging-unit").to_bytes()),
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
    let projection = replica::stream::public::project(&header, &state).unwrap();
    let (creator_tree, _) = observe::reconstruct(&header, &projection).unwrap();
    let mut stocks = Vec::new();
    for (i, stock) in setup
        .get("parts")
        .unwrap()
        .arr()
        .unwrap()
        .iter()
        .enumerate()
    {
        let op = stock.get("op").unwrap();
        let plain = op.get("kind").unwrap().str().unwrap();
        let entry = entries.get(plain).unwrap();
        let mut edit = Edit {
            intent: id(1000),
            actor: Actor::World,
            planned: 0,
            claim: None,
            ops: vec![Op::Place {
                name: 1,
                kind: name(&pin(plain)),
                parent: Ref::Node(id(2)),
                audience: Audience::Everyone,
                at: Spot {
                    slot: None,
                    position: vec3(op.get("at_mm").unwrap()),
                    orientation: Quat::from_yaw_mdeg(int(op.get("yaw"))).unwrap(),
                    support: Support::Surface {
                        surface: id(2),
                        height: 0,
                    },
                },
                fields: BTreeMap::from([(
                    scene::F_SOLIDS,
                    scene::solids_for_entry(entry).unwrap().unwrap(),
                )]),
            }],
        };
        // Use the actual creator placement adapter, including its native loose-frame pose.
        worldd::buildsafe::rest_as_kinds(&mut edit, entries, &creator_tree, &Default::default());
        let Op::Place {
            kind, at, fields, ..
        } = edit.ops.remove(0)
        else {
            panic!()
        };
        let stock_id = id(10 + i as u64);
        state
            .nodes
            .insert(stock_id, node(kind.as_str(), at.pose(id(2)), fields));
        stocks.push(obj(vec![
            ("place", stock.get("place").unwrap().clone()),
            (
                "id",
                text(replica::encode::to_hex(
                    &encode(&stock_id.to_value()).unwrap(),
                )),
            ),
        ]));
    }
    let baseline = replica::stream::public::baseline(&header, &state, 0).unwrap();
    let identity = |id: Id| text(replica::encode::to_hex(&encode(&id.to_value()).unwrap()));
    obj(vec![
        ("mode", text("fixture")),
        (
            "configuration",
            obj(vec![
                ("op", text("configure")),
                ("entries", entries.clone()),
                ("catalogue", J::Null),
                ("catalogueAbsent", J::Bool(true)),
                ("entry", obj(vec![("body", identity(id(3)))])),
            ]),
        ),
        (
            "events",
            J::Arr(vec![
                obj(vec![
                    ("op", text("baseline")),
                    ("header", text(replica::encode::to_hex(header.stored()))),
                    ("baseline", text(replica::encode::to_hex(&baseline))),
                ]),
                obj(vec![("op", text("measurement-start"))]),
            ]),
        ),
        ("ground", identity(id(2))),
        ("planId", identity(id(5))),
        ("plan", plan.clone()),
        ("stocks", J::Arr(stocks)),
    ])
}

#[test]
fn fixture_corridor_retains_all_31_stocks_and_native_preparation_checks() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../..");
    let setup=std::process::Command::new("node").args(["--input-type=module","-e",r#"
import {setupParts} from './tools/playtest/rack-bay/build-setup.mjs';
import {v1BuildPlan} from './tools/playtest/rack-bay/v1-build-plan.mjs';
import {libraryKinds} from './tools/entry/plan.mjs';
import {ROW} from './tools/playtest/rack-bay/first-build.mjs';
const plan=v1BuildPlan('corridor').plan, parts=setupParts('corridor','fixture-ground');
for(const {op} of parts) op.at_mm=op.at.map(v=>Math.round(v*1000));
console.log(JSON.stringify({plan,entries:Object.fromEntries(libraryKinds()),planAt_mm:[ROW[0]*1000,0,ROW[1]*1000],parts}));
"#]).current_dir(root).output().unwrap();
    assert!(
        setup.status.success(),
        "{}",
        String::from_utf8_lossy(&setup.stderr)
    );
    let setup = json::parse(std::str::from_utf8(&setup.stdout).unwrap()).unwrap();
    let input = staged_plan_input(&setup);
    assert_eq!(input.get("stocks").unwrap().arr().unwrap().len(), 31);
    let result = check(&input);
    assert_eq!(
        result.get("proved"),
        Some(&J::Bool(true)),
        "{}",
        result.to_json()
    );
    assert_eq!(
        result.get("stockGeometry").unwrap().arr().unwrap().len(),
        31
    );
}

#[test]
fn fixture_allows_the_supported_single_bay_beam_pile_inside_its_future_footprint() {
    // The normal preparation at 2976fdc7 places beam_1_low_l here before any plan part exists.
    // Actual stock/fixed overlap and native approach controls remain separate requirements.
    let at = Vec3::new(4_300_000, 0, 8_500_000);
    let entry = json::parse(include_str!(
        "../../../../../content/kinds/construction/deck_beam.json"
    ))
    .unwrap();
    let Value::Array(rows) = scene::solids_for_entry(&entry).unwrap().unwrap() else {
        panic!("native beam solids");
    };
    assert_eq!(rows.len(), 1);
    let Value::Array(row) = &rows[0] else {
        panic!("native solid row")
    };
    let row = row
        .iter()
        .map(|v| replica::sky::as_int(v).unwrap())
        .collect();
    let t = tree(&[(at, Quat::IDENTITY, row)]);
    let actual =
        scene::solids_under(&t, t.handle(id(2)).unwrap(), t.handle(id(1)).unwrap()).unwrap();
    assert_eq!(actual[0].y0, 0, "actual beam rests at ground height");
    let footprint = ground::ring(3_000_000, 7_000_000, 5_000_000, 10_000_000);
    assert!(sim::activity::carry::overlap(&actual[0].ring, &footprint));
    geometry(&t, id(1), &[id(2)], &footprint, &[])
        .expect("an empty future building footprint does not obstruct supported staged stock");
}
