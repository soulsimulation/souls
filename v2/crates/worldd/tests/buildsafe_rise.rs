//! #8000: BUILDSAFE judges a body held in a place by that place's own rise, read off the running world. On N2's test
//! world four live bodies are held: one standing in a place on the open ground (a stall's stand), one seated in a
//! chair, one standing in the second place of a place of two (a dance floor) and one lying in a bed; the world steps.
//! `buildsafe::moving` hands the edit checker each one's rise (`Who::rise`). Creators' edits beside each, checked,
//! planned and committed as a creator's edit is (`replica::edit::check`, `sim::edit::plan_on`,
//! `sim::edit::commit_guarded` with the live bodies), are refused `edit.would-cut-off` exactly where the running world,
//! with the same edit installed, has no rise for that body (`Slots::rise_asked`), or only one onto ground the edit leaves
//! no way out of.

use std::collections::BTreeMap;

use import_eden::Import;
use replica::apply::Replica;
use replica::bodies::{Class, Family, Resource};
use replica::edit::{Edit, Op, Ref, Spot, World};
use replica::effects::Actor;
use replica::encode::{Name, Value};
use replica::ids::{Id, Minter, Scope};
use replica::moves::Place;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::tree::Rules;
use replica::world_model::Audience;
use sim::controller::Stance;
use sim::edit::safety::Who;
use sim::links::Doors;
use sim::slots::PlaceAt;
use sim::structure::Structure;
use sim::walk::town::Town;
use worldd::bodies::{Bodies, Placed};

const TICK: i64 = 50_000;
const M: i64 = 1_000_000;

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

fn dance_floor() -> Id {
    id(4)
}

fn bed() -> Id {
    id(5)
}

/// The bodies: one stands in the stall, one sits in the chair, one dances and one sleeps.
fn stander() -> Id {
    id(10)
}

fn sitter() -> Id {
    id(11)
}

fn dancer() -> Id {
    id(12)
}

fn sleeper() -> Id {
    id(13)
}

/// The stall's slot 1, on the open ground west of the square; its stand point 0.9 m out along +z.
fn stall_at() -> Vec3 {
    Vec3::new(-38 * M, 0, 26 * M)
}

const STAND: i64 = 900_000;

fn chair_at() -> Vec3 {
    Vec3::new(-34 * M, 450_000, 26 * M)
}

fn dance_at() -> Vec3 {
    Vec3::new(-38 * M, 0, 36 * M)
}

/// The dancer's place, the dance floor's second: its offset from the slot's point.
const PLACE_1: Vec3 = Vec3 {
    x: 1_500_000,
    y: 0,
    z: 0,
};

fn bed_at() -> Vec3 {
    Vec3::new(-30 * M, 500_000, 36 * M)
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

/// The running world: the bodies held in their places as the log last had them, stepped a few ticks.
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
    let on = |body: Id, at: Vec3| {
        town.surfaces[&ground]
            .place(body, frame, at, Quat::IDENTITY)
            .expect("its foot")
    };
    let c = on(dancer(), foot(dance_at(), STAND));
    let d = on(sleeper(), foot(bed_at(), 900_000));
    let held = |thing: Id, position: Vec3, stance: Stance| {
        (
            Pose {
                frame: Frame {
                    node: thing,
                    slot: None,
                },
                position,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
            Some(stance),
        )
    };
    let placed = Placed::from([
        (stander(), held(stall(), Vec3::ZERO, Stance::Stand)),
        (sitter(), held(chair(), Vec3::ZERO, Stance::Sit)),
        (dancer(), held(dance_floor(), PLACE_1, Stance::Stand)),
        (sleeper(), held(bed(), Vec3::ZERO, Stance::Lie)),
    ]);
    let mut b = Bodies::new(town, TICK).expect("the bodies");
    for body in [a, b2, c, d] {
        b.add_body_at(humanoid(), body, &placed).expect("a body");
    }
    let standing = |stand: i64, height: i64| Place {
        slot: 1,
        height,
        stand: [0, stand],
    };
    for (thing, place, point, more) in [
        (stall(), standing(STAND, 0), stall_at(), vec![]),
        (chair(), standing(600_000, 450_000), chair_at(), vec![]),
        (dance_floor(), standing(STAND, 0), dance_at(), vec![PLACE_1]),
        (bed(), standing(900_000, 500_000), bed_at(), vec![]),
    ] {
        b.add_place(PlaceAt {
            thing,
            place,
            point,
            facing: Quat::IDENTITY,
            floor: ground,
            more,
            turns: Vec::new(),
        })
        .expect("a place");
    }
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

/// A thing named `name` on the open ground at `at`, of `boxes` (mm, its frame: centre x, z, half lengths x, z, and the
/// heights of its under and top sides).
fn boxes_at(ground: Id, kind: &Name, name: u64, at: Vec3, boxes: &[[i64; 6]]) -> Op {
    let int =
        |n: i64| u64::try_from(n).map_or_else(|_| Value::Nint(n.unsigned_abs() - 1), Value::Uint);
    let rows = boxes
        .iter()
        .map(|&[x, z, hx, hz, y0, y1]| {
            Value::Array([x, z, hx, hz, 0, y0, y1, 5, 0].map(int).to_vec())
        })
        .collect();
    Op::Place {
        name,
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
        fields: BTreeMap::from([(import_eden::F_SOLIDS, Value::Array(rows))]),
    }
}

/// A creator's edit of `ops` on a copy of the world's tree, judged with `bodies` on tick `now`: checked, planned on the
/// town and committed, as the clock thread commits one. Its part.
fn creator_edit(
    b: &Bodies,
    rules: &Rules,
    header: &replica::effects::Header,
    now: i64,
    ops: Vec<Op>,
    bodies: &[Who],
) -> Result<std::sync::Arc<replica::effects::Part>, replica::edit::Refused> {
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
    let (before, version) = (live.tree().to_state(), live.version());
    let r = sim::edit::commit_guarded(
        &mut live,
        &mut Minter::new(Scope([0x81 + (version % 64) as u8; 16])),
        &planned,
        bodies,
        now,
        &Structure::default(),
    );
    if r.is_err() {
        assert_eq!(live.tree().to_state(), before, "nothing written");
        assert_eq!(live.version(), version);
    }
    r.map(|c| c.part)
}

/// The running town with `part` installed in it.
fn install(b: &mut Bodies, header: &replica::effects::Header, part: &replica::effects::Part) {
    let (ground, basis) = (b.town.ground, b.town.basis());
    let tree = b.town.tree.frozen();
    let r = Town::rebuild(tree, header, ground, &b.town.versions, &basis, part).expect("rebuilt");
    b.town.install(r, part).expect("installed");
}

/// What an edit leaves a held body: a rise onto ground with a way out, a rise onto ground that has lost its way out (shut
/// in there, as a body standing on it would be), or no rise.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum After {
    Rises,
    Penned,
    Stays,
}
use After::{Penned, Rises, Stays};

/// A thing's boxes, as [`boxes_at`] reads them.
type Boxes = Vec<[i64; 6]>;

#[test]
fn i8000_an_edit_is_judged_by_what_a_held_body_s_own_rise_does_after_it() {
    // The edit checker's hand-off fills each one's rise from its place: standing, seated, dancing at its own place, lying.
    {
        let (b, ..) = world();
        let moving = worldd::buildsafe::moving(&b);
        let rise = |body: Id| {
            let w = moving.iter().find(|w| w.body == body).expect("judged");
            assert_eq!(w.pose.support, Support::Slot, "{body:?} held");
            w.rise.clone().expect("its rise")
        };
        let d = dance_at();
        let moved = Vec3::new(d.x + PLACE_1.x, d.y, d.z);
        for (body, thing, from, here, stood) in [
            (stander(), stall(), stall_at(), stall_at(), true),
            (sitter(), chair(), chair_at(), chair_at(), false),
            (dancer(), dance_floor(), moved, moved, true),
            (sleeper(), bed(), bed_at(), bed_at(), false),
        ] {
            let r = rise(body);
            let got = (r.from.thing, r.from.point, r.here.point, r.stood, r.holds);
            assert_eq!(got, (thing, from, here, stood, false), "{body:?}");
        }
    }
    // A wall (or beam) `z` mm in front of the place, between heights `y0` and `y1`.
    let across = |z: i64, y0: i64, y1: i64| vec![[0, z, 1_000, 60, y0, y1]];
    let over = |x: i64, z: i64| vec![[x, z, 450, 450, 0, 1_500]];
    // Solid all round the place but for where it is itself: no other floor within a climb's 3 m.
    let shut: Boxes = vec![
        [0, 2_000, 3_600, 1_650, 0, 1_500],
        [0, -2_000, 3_600, 1_650, 0, 1_500],
        [2_000, 0, 1_650, 400, 0, 1_500],
        [-2_000, 0, 1_650, 400, 0, 1_500],
    ];
    // An alcove round a seat, with a post 1.1 m in front of it: it is left past the sides of the post. (Two metres tall:
    // under a table lower than a body the ground is cut whole.)
    let alcove: Boxes = vec![
        [0, 1_100, 60, 60, 0, 2_000],
        [-700, -350, 100, 450, 0, 2_000],
        [700, -350, 100, 450, 0, 2_000],
        [0, -700, 800, 100, 0, 2_000],
    ];
    // What stands already and what the edit adds, about the place's foot; and what is left the body then.
    let cases: Vec<(&str, Id, Vec3, Boxes, Boxes, After)> = vec![
        (
            "a crate over the stand point",
            stander(),
            stall_at(),
            vec![],
            over(0, 900),
            Rises,
        ),
        (
            "a crate three metres off",
            stander(),
            stall_at(),
            vec![],
            over(3_000, 900),
            Rises,
        ),
        (
            "a wall across the step",
            stander(),
            stall_at(),
            vec![],
            across(400, 0, 1_500),
            Stays,
        ),
        (
            "a beam at 1.7 m",
            stander(),
            stall_at(),
            vec![],
            across(400, 1_700, 2_300),
            Stays,
        ),
        (
            "a beam at 1.9 m",
            stander(),
            stall_at(),
            vec![],
            across(400, 1_900, 2_300),
            Rises,
        ),
        (
            "a beam at 2.1 m",
            stander(),
            stall_at(),
            vec![],
            across(400, 2_100, 2_300),
            Rises,
        ),
        (
            "a beam at 1.9 m over the stand point",
            stander(),
            stall_at(),
            vec![],
            vec![[0, 900, 450, 450, 1_900, 2_300]],
            Rises,
        ),
        (
            "a crate over the stand point",
            sitter(),
            chair_at(),
            vec![],
            over(0, 600),
            Stays,
        ),
        (
            "a wall before an alcove's chair",
            sitter(),
            chair_at(),
            alcove.clone(),
            vec![[0, 300, 600, 50, 0, 1_500]],
            Stays,
        ),
        (
            "a beam at 1.9 m before it",
            sitter(),
            chair_at(),
            alcove.clone(),
            vec![[0, 300, 600, 50, 1_900, 2_300]],
            Rises,
        ),
        (
            "a crate on its stand point",
            sitter(),
            chair_at(),
            alcove,
            vec![[0, 600, 400, 250, 0, 1_500]],
            Penned,
        ),
        (
            "a crate over its own stand point",
            dancer(),
            dance_at(),
            vec![],
            over(1_500, 900),
            Rises,
        ),
        (
            "a wall across its own step",
            dancer(),
            dance_at(),
            vec![],
            vec![[1_500, 400, 1_000, 60, 0, 1_500]],
            Stays,
        ),
        (
            "a wall across the first place's step",
            dancer(),
            dance_at(),
            vec![],
            vec![[-400, 400, 1_000, 60, 0, 1_500]],
            Rises,
        ),
        (
            "a crate over the stand point",
            sleeper(),
            bed_at(),
            vec![],
            over(0, 900),
            Rises,
        ),
        (
            "solid all round but its own place",
            sleeper(),
            bed_at(),
            vec![],
            shut,
            Penned,
        ),
        (
            "solid over its place and all round it",
            sleeper(),
            bed_at(),
            vec![],
            vec![[0, 0, 3_600, 3_600, 0, 1_500]],
            Stays,
        ),
    ];
    let mut wrong = Vec::new();
    for (what, body, at, before, edit, after) in cases {
        let (mut b, rules, header, solid, now) = world();
        let (ground, foot) = (b.town.ground, Vec3::new(at.x, 0, at.z));
        if !before.is_empty() {
            let ops = vec![boxes_at(ground, &solid, 1, foot, &before)];
            let part = creator_edit(&b, &rules, &header, now, ops, &[]).expect("it stands");
            install(&mut b, &header, &part);
        }
        let real = |b: &mut Bodies| {
            b.slots
                .rise_asked(&mut b.runner.controller, &b.town, body, now)
                .map_err(|e| e.name)
        };
        assert_eq!(real(&mut b), Ok(()), "{what}: it rises before the edit");
        let who: Vec<Who> = worldd::buildsafe::moving(&b)
            .into_iter()
            .filter(|w| w.body == body)
            .collect();
        let ops = vec![boxes_at(ground, &solid, 2, foot, &edit)];
        let judged = creator_edit(&b, &rules, &header, now, ops.clone(), &who);
        let part = creator_edit(&b, &rules, &header, now, ops, &[]).expect("nobody judged");
        install(&mut b, &header, &part);
        let real = real(&mut b);
        println!(
            "{what}, {body:?}: the world {real:?}; the judge {judged:?}",
            judged = judged.as_ref().map(|_| ())
        );
        assert_eq!(
            real.is_ok(),
            after != Stays,
            "{what}, {body:?}: the world's own rise"
        );
        match judged {
            Ok(_) if after == Rises => {}
            Err(why) if after != Rises && why.name == "edit.would-cut-off" => {
                // The place's thing and slot are named.
                assert!(
                    why.detail.contains("no way out of its place in")
                        && why.detail.contains(", slot 1,"),
                    "{}",
                    why.detail
                );
            }
            other => wrong.push(format!("{what}, {body:?}: {:?}", other.map(|_| ()))),
        }
    }
    assert!(
        wrong.is_empty(),
        "judged otherwise than the world rises: {wrong:#?}"
    );
}
