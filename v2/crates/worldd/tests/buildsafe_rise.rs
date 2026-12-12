//! #8000: BUILDSAFE judges a body held in a place by that place's own rise, read off the running world. On N2's test
//! world two live bodies are held, one standing in a place on the open ground, one seated in a chair; the world steps.
//! `buildsafe::moving` hands the edit checker each one's rise (`Who::rise`), and a creator's crate over the standing
//! place's stand point, checked, planned and committed as a creator's edit is (`replica::edit::check`,
//! `sim::edit::plan_on`, `sim::edit::commit_guarded` with the live bodies), is refused `edit.would-cut-off`, naming
//! the place's thing and slot, with nothing written. The same crate three metres off commits.

use std::collections::BTreeMap;

use import_eden::Import;
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::edit::{Edit, Op, Ref, Spot, World};
use replica::effects::{Actor, fixture_bytes};
use replica::encode::{Name, Value, decode};
use replica::ids::{Id, Minter, Scope};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::tree::Rules;
use replica::world_model::Audience;
use sim::controller::Stance;
use sim::links::Doors;
use sim::slots::PlaceAt;
use sim::structure::Structure;
use sim::walk::town::Town;
use worldd::bodies::{Bodies, Placed};

const TICK: i64 = 50_000;
const M: i64 = 1_000_000;
const CHAIR: &str = include_str!("../../replica/fixtures/seats/chair.diag");

fn id(n: u64) -> Id {
    Id::new(Scope([0x80; 16]), n).unwrap()
}

/// The place to stand in (a stall's stand on the open ground) and the chair.
fn stall() -> Id {
    id(2)
}

fn chair() -> Id {
    id(3)
}

/// The bodies: one stands in the stall, one sits in the chair.
fn stander() -> Id {
    id(10)
}

fn sitter() -> Id {
    id(11)
}

/// The stall's slot 1, on the open ground west of the square; its stand point 0.9 m out along +z.
fn stall_at() -> Vec3 {
    Vec3::new(-38 * M, 0, 26 * M)
}

const STAND: i64 = 900_000;

fn chair_at() -> Vec3 {
    Vec3::new(-34 * M, 450_000, 26 * M)
}

fn humanoid() -> Family {
    let r = |n: &str, class| Resource {
        name: Name::new(n).unwrap(),
        class,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![
            r("souls:leg-left", Class::Locomotion),
            r("souls:leg-right", Class::Locomotion),
            r("souls:hand-left", Class::Manipulator),
            r("souls:hand-right", Class::Manipulator),
        ],
    }
}

/// N2's test world as a town, with the header and rules a creator's edit is checked by, and the kind of a thing with
/// solids on its open ground (what the crate is placed as).
fn town() -> (Town, Rules, replica::effects::Header, Name) {
    let w = testworld::generate(1, 0).expect("the test world");
    let Import {
        tree, rules, nodes, ..
    } = import_eden::load(&w.text).expect("the test world loads");
    let (root, ground) = (nodes["world"], nodes["ground"]);
    let header = import_eden::header(root, &rules).expect("a header");
    let gh = tree.handle(ground).expect("the ground");
    let solid = tree
        .children(gh)
        .unwrap_or_default()
        .iter()
        .filter_map(|&c| tree.node(c))
        .find(|n| n.fields().contains_key(&import_eden::F_SOLIDS))
        .map(|n| n.kind().clone())
        .expect("a thing with solids on the open ground");
    let next = tree.to_state().next;
    let town = Town::new(
        tree,
        ground,
        Doors::new(header.clone(), rules.clone(), next),
    )
    .expect("the town");
    (town, rules, header, solid)
}

/// The running world: both bodies held in their places as the log last had them, stepped a few ticks.
fn world() -> (Bodies, Rules, replica::effects::Header, Name, i64) {
    let (town, rules, header, solid) = town();
    let ground = town.ground;
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let foot = |p: Vec3, out: i64| Vec3::new(p.x, 0, p.z + out);
    let a = town.surfaces[&ground]
        .place(stander(), frame, foot(stall_at(), STAND), Quat::IDENTITY)
        .expect("the stander's foot");
    let b2 = town.surfaces[&ground]
        .place(sitter(), frame, foot(chair_at(), 600_000), Quat::IDENTITY)
        .expect("the sitter's foot");
    let held = |thing: Id, stance: Stance| {
        (
            Pose {
                frame: Frame {
                    node: thing,
                    slot: None,
                },
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            Some(stance),
        )
    };
    let placed = Placed::from([
        (stander(), held(stall(), Stance::Stand)),
        (sitter(), held(chair(), Stance::Sit)),
    ]);
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    b.add_body_at(humanoid(), a, &placed).expect("the stander");
    b.add_body_at(humanoid(), b2, &placed).expect("the sitter");
    b.add_place(PlaceAt {
        thing: stall(),
        place: Place {
            slot: 1,
            height: 0,
            stand: [0, STAND],
        },
        point: stall_at(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })
    .expect("the stall");
    let place = Place::from_value(&decode(&fixture_bytes(CHAIR).unwrap()).unwrap().value).unwrap();
    b.add_place(PlaceAt {
        thing: chair(),
        place,
        point: chair_at(),
        facing: Quat::IDENTITY,
        floor: ground,
        more: Vec::new(),
        turns: Vec::new(),
    })
    .expect("the chair");
    let refused = b.seat_placed(&placed, &Default::default(), 0);
    assert!(refused.is_empty(), "held again: {refused:?}");
    b.begin(0);
    let mut now = 0;
    for _ in 0..4 {
        now += TICK;
        b.step(now);
    }
    (b, rules, header, solid, now)
}

/// A crate 0.9 m square and 1.5 m tall, placed on the open ground at `at`.
fn crate_at(ground: Id, kind: &Name, at: Vec3) -> Op {
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let row = Value::Array([0, 0, 450, 450, 0, 0, 1_500, 5, 0].map(int).to_vec());
    Op::Place {
        name: 1,
        kind: kind.clone(),
        parent: Ref::Node(ground),
        at: Spot {
            slot: None,
            position: at,
            orientation: Quat::IDENTITY,
            support: Support::Surface {
                surface: ground,
                height: 0,
            },
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(import_eden::F_SOLIDS, Value::Array(vec![row]))]),
    }
}

/// A creator's edit of `ops` on a copy of the world's tree, judged with the live bodies on tick `now`: checked,
/// planned on the town and committed with `buildsafe::moving`'s bodies, as the clock thread commits one.
fn creator_edit(
    b: &Bodies,
    rules: &Rules,
    header: &replica::effects::Header,
    now: i64,
    ops: Vec<Op>,
) -> Result<(), replica::edit::Refused> {
    let tree = &b.town.tree;
    let mut live = Replica::restored(header.clone(), tree.frozen(), tree.next());
    let creator = id(99);
    let checked = replica::edit::check(
        Edit {
            claim: None,
            intent: id(98),
            actor: Actor::Creator(creator),
            planned: live.version(),
            ops,
        },
        &live,
        &World {
            creator,
            kinds: rules.kinds.clone(),
        },
    )?;
    let planned = sim::edit::plan_on(checked, &live, &sim::edit::safety::Known::of(&b.town))?;
    let bodies = worldd::buildsafe::judged(Vec::new(), &worldd::buildsafe::moving(b));
    let (before, version) = (live.tree().to_state(), live.version());
    let r = sim::edit::commit_guarded(
        &mut live,
        &mut Minter::new(Scope([0x81; 16])),
        &planned,
        &bodies,
        now,
        &Structure::default(),
    );
    if r.is_err() {
        assert_eq!(live.tree().to_state(), before, "nothing written");
        assert_eq!(live.version(), version);
    }
    r.map(|_| ())
}

#[test]
fn i8000_a_crate_over_a_live_standing_places_stand_point_is_refused_cut_off() {
    let (b, rules, header, solid, now) = world();
    let ground = b.town.ground;
    // Both are held in their places on the running world.
    for (body, thing) in [(stander(), stall()), (sitter(), chair())] {
        let p = b.runner.controller.body(body).expect("the body").pose;
        assert_eq!(
            (p.support, p.frame.node),
            (Support::Slot, thing),
            "{body:?} held"
        );
    }
    // The edit checker's hand-off fills each one's rise from its place: standing in the stall, seated in the chair.
    let moving = worldd::buildsafe::moving(&b);
    let rise = |body: Id| {
        moving
            .iter()
            .find(|w| w.body == body)
            .and_then(|w| w.rise)
            .unwrap_or_else(|| panic!("{body:?}'s rise: {moving:?}"))
    };
    let (s, c) = (rise(stander()), rise(sitter()));
    assert_eq!(
        (s.thing, s.slot, s.floor, s.stand, s.stood),
        (stall(), 1, ground, [0, STAND], true),
        "{s:?}"
    );
    assert_eq!(
        (c.thing, c.floor, c.point, c.stood),
        (chair(), ground, chair_at(), false),
        "{c:?}"
    );
    // A crate over the stall's stand point: the stander has no way out of its place, refused by name, the place's
    // thing and slot named.
    let p = stall_at();
    let over = crate_at(ground, &solid, Vec3::new(p.x, 0, p.z + STAND));
    let why = creator_edit(&b, &rules, &header, now, vec![over]).expect_err("refused");
    println!("{}: {}", why.name, why.detail);
    assert_eq!(why.name, "edit.would-cut-off", "{why:?}");
    assert!(
        why.detail.contains("no way out of its place in") && why.detail.contains(", slot 1,"),
        "{}",
        why.detail
    );
    // The same crate three metres off leaves both their exits: it commits.
    let clear = crate_at(ground, &solid, Vec3::new(p.x - 3 * M, 0, p.z + STAND));
    creator_edit(&b, &rules, &header, now, vec![clear]).expect("committed");
}
