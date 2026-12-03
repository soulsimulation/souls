//! #5521's first closed gate, using a synthetic ramp. No library entry is changed.

use std::collections::BTreeMap;

use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Header, Part, Rest, schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Purpose, Scope};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::tree::{Rules, Tree};
use replica::world_model::{Audience, Kind};
use sim::activity::Activities;
use sim::activity::carry::{Carry, Fixed, Load, grips};
use sim::structure::Structure;
use worldd::assembly::{Assembly, Crew, Stood};

const MM: i64 = 1000;
const RAMP: &str = r#"{
 "format":"souls-entry/1", "kind":"test:ramp", "owner":"thing",
 "state":{"hold_crew":{"n":28,"type":"int","unit":"count","default":2,"audience":{"rule":"everyone"}}},
 "links":{"joint":{"n":1,"from":"test:post","most":1,"most_per":1,"audience":{"rule":"everyone"}}},
 "points":{
   "end":{"role":"joint","connector":"end","mates":"seat","at_mm":[1000,600,0]},
   "back":{"role":"grip","at_mm":[-1000,0,0]},
   "front":{"role":"grip","at_mm":[1000,600,0]}
 },
 "geometry":{"bounds_mm":[2000,600,1000]}, "motion":{"how":"two_hands"}
}"#;
const POST: &str = r#"{
 "format":"souls-entry/1", "kind":"test:post", "owner":"thing",
 "points":{"seat":{"role":"joint","connector":"seat","mates":"end","at_mm":[0,600,0]}},
 "children":{"crew":{"kind":"test:crew","most":2}}
}"#;

fn id(n: u64) -> Id {
    Id::new(Scope([0x52; 16]), n).unwrap()
}
fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}
fn full(s: &str) -> Name {
    name(&format!("{s}@1220{}", "52".repeat(32)))
}

fn entry(held: bool) -> Json {
    let mut e = json::parse(RAMP).unwrap();
    if held {
        let Json::Obj(fields) = &mut e else {
            unreachable!()
        };
        let (_, Json::Obj(g)) = fields.iter_mut().find(|(k, _)| k == "geometry").unwrap() else {
            unreachable!()
        };
        g.push((
            "held_mm".into(),
            Json::Arr([2100, 60, 120, 1000].map(|n| Json::Int(n)).to_vec()),
        ));
    }
    e
}

fn fixture() -> (Tree, Header, Rules, Assembly, Activities) {
    let header = Header::read(
        &encode(&Value::Map(BTreeMap::from([
            (
                1,
                Value::Bytes(Hash::of(Purpose::Fixture, b"held-box-guard/1").to_bytes()),
            ),
            (2, Value::Bytes(schema_hash().to_bytes())),
            (3, Value::Bytes(id(1).scope().0.to_vec())),
            (4, id(1).to_value()),
            (5, Value::Uint(0)),
            (
                6,
                Value::Array(
                    ["eden:ground", "test:crew", "test:ramp"]
                        .map(|s| Value::Text(full(s)))
                        .to_vec(),
                ),
            ),
            (7, Value::Array(vec![])),
        ])))
        .unwrap(),
    )
    .unwrap();
    let rules = Rules {
        kinds: BTreeMap::from([
            (
                full("eden:ground").as_str().into(),
                Kind {
                    owner: "place".into(),
                    children: ["test:crew".into(), "test:ramp".into()].into(),
                    ..Kind::default()
                },
            ),
            (
                full("test:crew").as_str().into(),
                Kind {
                    owner: "activity".into(),
                    slots: BTreeMap::from([(1, ["thing".into()].into())]),
                    ..Kind::default()
                },
            ),
            (
                full("test:ramp").as_str().into(),
                Kind {
                    owner: "thing".into(),
                    ..Kind::default()
                },
            ),
        ]),
        ..Rules::default()
    };
    let mut tree = Tree::start(id(1), full("eden:ground"));
    let changes = [(id(2), "test:crew"), (id(3), "test:ramp")].map(|(node, kind)| ChangeRec {
        change: Change::Create {
            node,
            kind: full(kind),
            pose: Pose {
                frame: Frame {
                    node: id(1),
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: id(1),
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        },
        rest: Rest::new(),
    });
    let effect = Effect {
        envelope: Envelope {
            sequence: 0,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: id(1),
        },
        body: Body::Changes(changes.to_vec()),
        events: None,
        rest: Rest::new(),
    };
    let part = Part::read(
        &encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(header.hash().to_bytes())),
            (2, Value::Array(vec![effect.to_value()])),
        ])))
        .unwrap(),
    )
    .unwrap();
    tree.commit(&header, &part, &rules).unwrap();
    let entries = Json::Obj(vec![
        ("ramp".into(), entry(false)),
        ("post".into(), json::parse(POST).unwrap()),
    ]);
    let structure = Structure::from_entries(&entries);
    assert!(
        structure.is_part("test:ramp"),
        "the fixture is an assembly part"
    );
    assert!(
        structure.is_crew("test:crew"),
        "the fixture is an admitted crew"
    );
    let assembly = Assembly::new(header.clone(), rules.clone(), structure);
    let activities = Activities::new(header.clone(), rules.clone(), tree.next(), vec![]);
    (tree, header, rules, assembly, activities)
}

fn take(held: bool) -> Result<(worldd::assembly::Taken, (Vec3, Quat)), replica::effects::Refusal> {
    let (tree, _, _, assembly, activities) = fixture();
    let e = entry(held);
    let load = Load::of(&e).unwrap();
    let grips = grips::grips_of(&e).unwrap();
    let stood = |n, x| Stood {
        body: id(n),
        feet: Vec3::new(x, 0, 0),
        reach: 2_060_000,
    };
    let crew = Crew {
        load: &load,
        grips: &grips,
        front: stood(4, 1_350_000),
        back: stood(5, -1_350_000),
        sides: &[],
    };
    let before = tree.to_state();
    let answer = assembly.take_check(
        &tree,
        &activities,
        id(2),
        id(3),
        (crew.front.feet, crew.back.feet),
        id(1),
        false,
        2_060_000,
        Some(&crew),
    );
    assert_eq!(tree.to_state(), before, "admission writes nothing");
    answer
}

#[test]
fn legacy_ramp_without_a_held_box_keeps_its_take() {
    let (taken, slot) = take(false).unwrap();
    assert_eq!(slot, (Vec3::ZERO, Quat::IDENTITY));
    assert_eq!(taken.from, (Vec3::ZERO, Quat::IDENTITY));
    assert_eq!(taken.to, (Vec3::new(0, 1050 * MM, 0), Quat::IDENTITY));
}

#[test]
fn a_held_box_take_is_closed_before_any_motion_is_admitted() {
    let result = take(true);
    assert_eq!(
        result.as_ref().err().map(|r| r.name),
        Some("part.way-unproven"),
        "held_mm must not silently use an unchecked axis-aligned take"
    );
}

#[test]
fn a_preexisting_level_carry_can_still_run_set_down() {
    // A newly closed take must not strand a carry already in the world. This exercises the real
    // set-down mechanism through its final transfer, rather than merely recognizing a command name.
    let (mut tree, header, rules, _, _) = fixture();
    let load = Load::of(&entry(false)).unwrap();
    let mut carry = Carry::new(id(2), id(3), id(1), Audience::Everyone, header, rules);
    carry.load = load;
    let (front, back) = (Vec3::new(1_350_000, 0, 0), Vec3::new(-1_350_000, 0, 0));
    // Establish the old, level carry with today's lift before asking the fallback to finish it.
    let (_, lifted) = carry
        .lift(
            &mut tree,
            0,
            front,
            back,
            (Vec3::ZERO, Quat::IDENTITY),
            id(20),
        )
        .unwrap();
    carry
        .step(&mut tree, lifted, front, back, &Fixed::new(vec![]))
        .unwrap();
    // The entry gains held_mm while this already-level carry exists. Its actual pose must win.
    carry.load = Load::of(&entry(true)).unwrap();
    let (_, rested) = carry
        .set_down(&tree, lifted + 1, id(1), front, back, None, id(21))
        .unwrap();
    assert!(carry.lower(&mut tree, rested, || Ok(id(22))).unwrap());
    let load = tree.node(tree.handle(id(3)).unwrap()).unwrap();
    assert_eq!(load.parent(), Some(id(1)));
    assert_eq!(load.slot(), None);
    let pose = load.place().unwrap();
    assert_eq!(
        (pose.position, pose.orientation),
        (Vec3::ZERO, Quat::IDENTITY)
    );
    assert!(!carry.lowering());
}
