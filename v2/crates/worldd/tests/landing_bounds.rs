//! A landing reads all live admitted bodies, in its own frame, before changing any state.
use replica::bodies::{Class, Family, Resource, SkillShape, Want};
use replica::encode::Name;
use replica::ids::{Id, Scope};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::tree::Tree;
use sim::controller::{Controller, Part, Stance};
use sim::mover::Body;
use worldd::setdown::landing_blockers;

fn id(n: u64) -> Id {
    Id::new(Scope([93; 16]), n).unwrap()
}

fn name(s: &str) -> Name {
    Name::new(s).unwrap()
}

fn add(c: &mut Controller, who: Id, ground: Id, position: Vec3, build: Build) {
    c.add_built(
        Family {
            name: name("test:body"),
            resources: vec![Resource {
                name: name("test:legs"),
                class: Class::Locomotion,
                slot: None,
            }],
        },
        Body {
            id: who,
            height_mm: build.height_mm,
            pose: Pose {
                frame: Frame {
                    node: ground,
                    slot: None,
                },
                position,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: ground,
                    height: 0,
                },
            },
            linear: Vec3::ZERO,
            piece: 0,
            tri: 0,
        },
        build,
    )
    .unwrap();
}

const BOX: [[i64; 2]; 4] = [
    [-100_000, -100_000],
    [100_000, -100_000],
    [100_000, 100_000],
    [-100_000, 100_000],
];

#[test]
fn physical_feet_and_walk_clearance_use_each_admitted_size() {
    let ground = id(1);
    let tree = Tree::start(ground, name("test:ground"));
    let mut c = Controller::new();
    for (n, x, size) in [
        (2, 299_000, Size::Small),
        (3, 410_000, Size::Small),
        (4, 410_000, Size::Standard),
        (5, 590_000, Size::Large),
    ] {
        add(
            &mut c,
            id(n),
            ground,
            Vec3::new(x, 0, 0),
            Build {
                size,
                ..Build::STANDARD
            },
        );
    }
    let before: Vec<_> = c.ids().map(|id| *c.body(id).unwrap()).collect();
    // Below the step-over band it can still land on someone's feet.
    assert_eq!(
        landing_blockers(&tree, &c, ground, &BOX, [0, 100_000]).unwrap(),
        vec![id(2), id(5)]
    );
    // The standard body at 410 mm misses the box physically but would be off its new walk map.
    assert_eq!(
        landing_blockers(&tree, &c, ground, &BOX, [0, 600_000]).unwrap(),
        vec![id(2), id(4), id(5)]
    );
    assert_eq!(
        c.ids().map(|id| *c.body(id).unwrap()).collect::<Vec<_>>(),
        before
    );
}

#[test]
fn a_load_above_the_walk_band_still_cannot_land_in_an_admitted_tall_body() {
    let ground = id(1);
    let tree = Tree::start(ground, name("test:ground"));
    let mut c = Controller::new();
    add(
        &mut c,
        id(2),
        ground,
        Vec3::ZERO,
        Build {
            height_mm: 500,
            ..Build::STANDARD
        },
    );
    add(
        &mut c,
        id(3),
        ground,
        Vec3::ZERO,
        Build {
            height_mm: 3000,
            ..Build::STANDARD
        },
    );
    assert_eq!(
        landing_blockers(&tree, &c, ground, &BOX, [2_000_000, 2_100_000]).unwrap(),
        vec![id(3)]
    );
}

#[test]
fn a_body_resting_in_a_slot_is_checked_at_the_slots_world_position() {
    let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let ground = im.nodes["ground"];
    let hall = im.nodes["hall"];
    let slots = sim::ground::scene::slot_points(
        &im.tree,
        im.tree.handle(hall).unwrap(),
        im.tree.handle(ground).unwrap(),
    )
    .unwrap();
    let (slot, position) = slots[0];
    let mut c = Controller::new();
    add(&mut c, id(2), ground, Vec3::ZERO, Build::STANDARD);
    let driver = c
        .claim(
            id(2),
            &SkillShape {
                name: name("test:sit"),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: vec![],
                cancelled_by: vec![],
            },
        )
        .unwrap();
    c.slot_in(
        id(2),
        driver,
        Frame {
            node: hall,
            slot: Some(slot),
        },
        0,
    )
    .unwrap();
    assert_eq!(
        c.bodies().count(),
        0,
        "the seated body is in the controller's resting set"
    );
    let ring = BOX.map(|p| [p[0] + position.x, p[1] + position.z]);
    assert_eq!(
        landing_blockers(
            &im.tree,
            &c,
            ground,
            &ring,
            [position.y, position.y + 100_000]
        )
        .unwrap(),
        vec![id(2)]
    );
}

#[test]
fn a_low_landing_checks_the_admitted_length_of_a_lying_body() {
    let ground = id(1);
    let tree = Tree::start(ground, name("test:ground"));
    let mut c = Controller::new();
    add(&mut c, id(2), ground, Vec3::ZERO, Build::STANDARD);
    let ring = BOX.map(|p| [p[0], p[1] + 1_000_000]);
    let band = [0, 100_000];
    assert!(
        landing_blockers(&tree, &c, ground, &ring, band)
            .unwrap()
            .is_empty(),
        "the standing body at the same origin is clear"
    );
    let driver = c
        .claim(
            id(2),
            &SkillShape {
                name: name("test:lie"),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: vec![],
                cancelled_by: vec![],
            },
        )
        .unwrap();
    c.set(id(2), driver, Part::Stance(Stance::Lie)).unwrap();
    assert_eq!(c.input(id(2)).unwrap().stance, Stance::Lie);
    let before = *c.body(id(2)).unwrap();
    assert_eq!(
        landing_blockers(&tree, &c, ground, &ring, band).unwrap(),
        vec![id(2)],
        "the low load meets the lying body's admitted length beyond its standing radius"
    );
    assert_eq!(*c.body(id(2)).unwrap(), before);
}

#[test]
fn a_low_landing_checks_the_admitted_length_from_a_real_slot() {
    let im = import_eden::load(&testworld::generate(1, 0).unwrap().text).unwrap();
    let ground = im.nodes["ground"];
    let hall = im.nodes["hall"];
    let slots = sim::ground::scene::slot_points(
        &im.tree,
        im.tree.handle(hall).unwrap(),
        im.tree.handle(ground).unwrap(),
    )
    .unwrap();
    let (slot, position) = slots[0];
    let mut c = Controller::new();
    add(&mut c, id(2), ground, position, Build::STANDARD);
    let ring = BOX.map(|p| [p[0] + position.x, p[1] + position.z + 1_000_000]);
    let band = [position.y, position.y + 100_000];
    assert!(
        landing_blockers(&im.tree, &c, ground, &ring, band)
            .unwrap()
            .is_empty(),
        "standing at the slot's world point does not extend the body's contact reach"
    );
    let driver = c
        .claim(
            id(2),
            &SkillShape {
                name: name("test:rest"),
                claims: vec![Want::All(Class::Locomotion)],
                blocks: vec![],
                cancelled_by: vec![],
            },
        )
        .unwrap();
    c.slot_in(
        id(2),
        driver,
        Frame {
            node: hall,
            slot: Some(slot),
        },
        0,
    )
    .unwrap();
    assert_eq!(c.body(id(2)).unwrap().pose.frame.slot, Some(slot));
    let before = *c.body(id(2)).unwrap();
    assert_eq!(
        landing_blockers(&im.tree, &c, ground, &ring, band).unwrap(),
        vec![id(2)],
        "a slotted body has the existing conservative admitted-length contact reach"
    );
    assert_eq!(*c.body(id(2)).unwrap(), before);
}
