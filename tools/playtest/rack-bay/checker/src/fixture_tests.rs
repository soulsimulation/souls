use super::*;
use replica::effects::{Header, schema_hash};

fn id(n: u64) -> Id { Id::new(Scope([0x39; 16]), n).unwrap() }
fn named() -> Name { name(&format!("eden:thing@1220{}", "39".repeat(32))) }
fn tree(parts: &[(Vec3, Quat, Vec<i64>)]) -> replica::tree::Tree {
    let h = Header::read(&encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(Hash::of(Purpose::Fixture, b"fixture-geometry").to_bytes())),
        (2, Value::Bytes(schema_hash().to_bytes())), (3, Value::Bytes(id(1).scope().0.to_vec())),
        (4, id(1).to_value()), (5, Value::Uint(0)),
        (6, Value::Array(vec![Value::Text(named())])), (7, Value::Array(vec![])),
    ]))).unwrap()).unwrap();
    let mut tree = replica::tree::Tree::start(id(1), named());
    let changes = parts.iter().enumerate().map(|(i, (at, turn, row))| Change::Create {
        node: id(i as u64 + 2), kind: named(), audience: Audience::Everyone,
        pose: Pose { position: *at, orientation: *turn, ..pose(id(1), None) },
        fields: BTreeMap::from([(scene::F_SOLIDS, Value::Array(vec![Value::Array(row.iter().copied().map(replica::sky::int).collect())]))]),
    }).collect();
    let p = replica::effects::Part::of_effects(h.hash().to_bytes(), vec![effect(0, id(1), changes)]).unwrap();
    tree.apply(&h, &p).unwrap();
    tree
}
const FOOTPRINT: [[i64; 2]; 4] = [[-500_000,-500_000],[500_000,-500_000],[500_000,500_000],[-500_000,500_000]];
fn far_footprint() -> [[i64;2];4] { FOOTPRINT.map(|p| [p[0]+20_000_000,p[1]]) }
fn box_row() -> Vec<i64> { vec![0,0,300,300,0,0,600] }

#[test]
fn fixture_rejects_lying_and_rotated_stock_entering_plan_footprint() {
    let roll = Quat::new(759_250_125,0,0,759_250_125).unwrap();
    for yaw in [0,37_000,90_000] {
        let turn = Quat::from_yaw_mdeg(yaw).unwrap().then(roll).unwrap();
        let at = Quat::from_yaw_mdeg(yaw).unwrap().rotate(Vec3::new(2_000_000,0,0)).unwrap();
        let t = tree(&[(at,turn,vec![0,0,100,150,0,0,2400])]);
        // Committed pose is lying; the authored height reaches the plan even though its origin does not.
        let b=scene::solids_under(&t,t.handle(id(2)).unwrap(),t.handle(id(1)).unwrap()).unwrap();
        assert_eq!((b[0].y0,b[0].y1),(-100_000,100_000));
        assert!(geometry(&t,id(1),&[id(2)],&FOOTPRINT,&[]).unwrap_err().contains("plan-footprint"));
    }
}

#[test]
fn fixture_rejects_overlapping_committed_stocks() {
    let t=tree(&[(Vec3::ZERO,Quat::IDENTITY,box_row()),(Vec3::new(100_000,0,0),Quat::IDENTITY,box_row())]);
    assert!(geometry(&t,id(1),&[id(2),id(3)],&far_footprint(),&[]).unwrap_err().contains("stock-overlap"));
}

#[test]
fn fixture_rejects_blocked_required_approach() {
    let entry=json::parse(r#"{"kind":"test:load","points":{"a":{"role":"grip","at_mm":[0,300,-1000]},"b":{"role":"grip","at_mm":[0,300,1000]}},"geometry":{"bounds_mm":[600,600,2000]},"motion":{"how":"two_hands"}}"#).unwrap();
    let slot=json::parse(r#"{"at_mm":[0,0,0],"turn_mdeg":0}"#).unwrap();
    let t=tree(&[(Vec3::new(5_000_000,0,0),Quat::IDENTITY,box_row()),(Vec3::ZERO,Quat::IDENTITY,vec![0,0,3000,3000,0,0,3000])]);
    assert!(geometry(&t,id(1),&[id(2)],&far_footprint(),&[(entry,slot)]).unwrap_err().contains("approach"));
}
