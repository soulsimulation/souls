//! Recorded west-recipe feed, reduced to its first seated sheet's load-sweep obstacle.
//! This does not certify the full site's private bay geometry, final support or restart.
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json;
use sim::activity::carry::{
    Fixed, HOIST_TICK, Load, between, grips::grips_of, node_bears, node_way, outline_at,
};
use worldd::assembly::{
    Carrier, Crew, Feed, PUT_REACH, Stood, fed, out_of_reach, set_in_time, walk_clear,
};

type Pose = (Vec3, Quat);

fn id(n: u64) -> Id {
    Id::new(Scope([42; 16]), n).unwrap()
}

fn recorded() -> (Load, Vec<Carrier>, Pose, Pose, Fixed, sim::mover::Surface) {
    let entry = json::parse(include_str!(
        "../../../../content/kinds/construction/plywood_sheet.json"
    ))
    .unwrap();
    let held = (Vec3::ZERO, Quat::new(1_073_741_823, 0, -37_481, 0).unwrap());
    let load = Load::of(&entry).unwrap().held_at(held.0, held.1).unwrap();
    let grips = grips_of(&entry).unwrap();
    // Journal membership record 4112 and body record 4191: only bodies 2 and 4 hold sheet 77.
    let crew = Crew {
        load: &load,
        grips: &grips,
        front: Stood {
            body: id(2),
            feet: Vec3::new(63_868_107, 0, -23_414_556),
            reach: 2_060_000,
        },
        back: Stood {
            body: id(4),
            feet: Vec3::new(61_386_308, 0, -23_454_908),
            reach: 2_060_000,
        },
        sides: &[],
    };
    // The sheet's grips author no hand pair, so its carriers are judged at their holds' middles (#7755).
    let carriers = crew.carriers(held).unwrap();
    assert_eq!(carriers.len(), 2);
    assert!(carriers.iter().all(|c| c.hands.is_none()));
    let from = (
        Vec3::new(62_627_207, 1_050_500, -23_434_732),
        Quat::new(1_073_706_310, 0, -8_732_898, 0).unwrap(),
    );
    let to = (
        Vec3::new(65_000_000, 1_991_000, -23_393_000),
        Quat::new(1_073_741_823, 0, 37_481, 0).unwrap(),
    );
    let fixed = Fixed::with_heights(
        vec![[
            [64_085_500, -25_221_500],
            [65_914_500, -25_221_500],
            [65_914_500, -24_002_500],
            [64_085_500, -24_002_500],
        ]],
        vec![[1_991_000, 2_010_000]],
    );
    // An actual flat surface certifies the carriers' level chords, separately from load clearance.
    let corners = vec![
        [55_000, 0, -30_000],
        [75_000, 0, -30_000],
        [75_000, 0, -15_000],
        [55_000, 0, -15_000],
    ];
    let surface = sim::mover::Surface::new(
        id(1),
        vec![sim::ground::Piece {
            outline: vec![corners.clone()],
            vertices: corners,
            triangles: vec![[0, 2, 1], [0, 3, 2]],
            ground: sim::gaits::Ground::Dry,
        }],
    );
    (load, carriers, from, to, fixed, surface)
}

fn check_feed(
    load: &Load,
    carriers: &[Carrier],
    from: Pose,
    to: Pose,
    fixed: &Fixed,
    surface: &sim::mover::Surface,
) -> Result<worldd::assembly::Fed, replica::effects::Refusal> {
    let clear = |_: &(), a, b| node_way(fixed, load, 0, a, b);
    let bears = |_: &(), at| node_bears(fixed, load, 0, at).unwrap();
    let walk = |_: &(), who, a, b| {
        surface
            .place(
                who,
                Frame {
                    node: id(1),
                    slot: None,
                },
                a,
                Quat::IDENTITY,
            )
            .and_then(|body| surface.check_level_chord(&body, b))
            .is_ok()
            && walk_clear(fixed, a, b, sim::ground::HUMAN_RADIUS)
    };
    fed(
        &(),
        carriers,
        from,
        to,
        &Feed {
            most: 2 * load.half_length + PUT_REACH,
            half_length: load.half_length,
            place: load.places()[1],
            clear: &clear,
            bears: &bears,
            walk: &walk,
            radius: &|_| sim::ground::HUMAN_RADIUS,
        },
    )
}

#[test]
fn recorded_feed_aligns_after_the_original_path_meets_the_first_sheet() {
    let (load, carriers, from, to, fixed, surface) = recorded();
    out_of_reach(&carriers, from).unwrap();
    let vertical = (Vec3::new(from.0.x, to.0.y, from.0.z), from.1);
    node_way(&fixed, &load, 0, from, vertical).expect("recorded vertical rise is clear");
    let blocked = node_way(&fixed, &load, 0, vertical, to).unwrap_err();
    assert_eq!(blocked.name, "part.way-blocked");
    let plan = check_feed(&load, &carriers, from, to, &fixed, &surface).expect(
        "public feed admits the aligned alternative after the original load sweep is blocked",
    );
    assert_eq!(plan.via, aligned_waypoint(from, to));
    node_way(&fixed, &load, 0, from, plan.via).expect("admitted aligned first-leg sweep");
    node_way(&fixed, &load, 0, plan.via, to).expect("admitted aligned slide sweep");
    assert!(plan.rise > 0 && plan.rise % HOIST_TICK == 0);
    for at in (0..=plan.rise).step_by(HOIST_TICK as usize) {
        out_of_reach(
            &carriers,
            between(from, plan.via, (0, plan.rise), at).unwrap(),
        )
        .expect("both actual hand contacts reach throughout the admitted aligned first leg");
    }
}

#[test]
fn target_line_and_turn_first_leg_passes_native_first_sheet_checks() {
    let (load, carriers, from, to, fixed, surface) = recorded();
    let via = aligned_waypoint(from, to);
    assert_ne!(via.0.z, from.0.z, "first leg aligns position");
    assert_ne!(via.1, from.1, "first leg aligns orientation");
    node_way(&fixed, &load, 0, from, via).expect("actual aligned rise sweep");
    node_way(&fixed, &load, 0, via, to).expect("actual aligned slide sweep");
    let d = via.0.minus(from.0).unwrap();
    let distance =
        (i128::from(d.x).pow(2) + i128::from(d.y).pow(2) + i128::from(d.z).pow(2)).isqrt();
    let rise = set_in_time(i64::try_from(distance).unwrap());
    assert!(rise > 0 && rise % HOIST_TICK == 0);
    for at in (0..=rise).step_by(HOIST_TICK as usize) {
        out_of_reach(&carriers, between(from, via, (0, rise), at).unwrap())
            .expect("both actual hand contacts stay in reach through the first leg");
    }
    let (outline, band) = outline_at(&load, via, 0).unwrap();
    assert_eq!(band[0], 1_991_000);
    assert!(outline.iter().all(|point| point[1] >= -24_002_500));
    check_feed(&load, &carriers, via, to, &fixed, &surface)
        .expect("existing native feed admits the aligned slide in this reduced geometry");
}

// Candidate only: the production API still decides whether any fallback is admitted.
fn aligned_waypoint(from: Pose, to: Pose) -> Pose {
    let axis = to.1.rotate(Vec3::new(1 << 20, 0, 0)).unwrap();
    let (dx, dz) = (i128::from(from.0.x - to.0.x), i128::from(from.0.z - to.0.z));
    let dot = dx * i128::from(axis.x) + dz * i128::from(axis.z);
    let norm = i128::from(axis.x).pow(2) + i128::from(axis.z).pow(2);
    (
        Vec3::new(
            to.0.x + (dot * i128::from(axis.x) / norm) as i64,
            to.0.y,
            to.0.z + (dot * i128::from(axis.z) / norm) as i64,
        ),
        to.1,
    )
}

#[test]
fn unobstructed_turned_feed_retains_its_native_plan_baseline() {
    let (load, carriers, from, to, _, surface) = recorded();
    let fixed = Fixed::with_heights(Vec::new(), Vec::new());
    let plan = check_feed(&load, &carriers, from, to, &fixed, &surface)
        .expect("an unobstructed turned feed remains admitted");
    assert_ne!(from.1, to.1);
    assert_eq!(plan.via, (Vec3::new(from.0.x, to.0.y, from.0.z), from.1));
    // Entire admitted native plan captured at 61565e20, before any fallback source change.
    assert_eq!((plan.rise, plan.slide), (2_400_000, 5_950_000));
    assert_eq!(
        plan.walks
            .iter()
            .map(|walk| (walk.body, walk.from, walk.to, walk.speed))
            .collect::<Vec<_>>(),
        vec![
            (
                id(2),
                Vec3::new(63_868_107, 0, -23_414_556),
                Vec3::new(66_240_900, 0, -23_372_824),
                405_669
            ),
            (
                id(4),
                Vec3::new(61_386_308, 0, -23_454_908),
                Vec3::new(63_759_101, 0, -23_413_176),
                405_669
            ),
        ]
    );
    assert!(plan.lets.is_empty(), "the admitted plan releases nobody");
    assert!(
        plan.asides.is_empty(),
        "the admitted plan steps nobody aside"
    );
}

#[test]
fn obstruction_across_both_feed_paths_remains_refused() {
    let (load, carriers, from, to, fixed, surface) = recorded();
    let mut quads = fixed.quads.clone();
    let mut heights = fixed.heights.clone();
    quads.push([
        [64_000_000, -23_550_000],
        [64_100_000, -23_550_000],
        [64_100_000, -23_200_000],
        [64_000_000, -23_200_000],
    ]);
    heights.push([1_900_000, 2_100_000]);
    let fixed = Fixed::with_heights(quads, heights);
    node_way(&fixed, &load, 0, from, from).expect("fixture starts clear");
    let vertical = (Vec3::new(from.0.x, to.0.y, from.0.z), from.1);
    let aligned = aligned_waypoint(from, to);
    assert_eq!(
        node_way(&fixed, &load, 0, vertical, to).unwrap_err().name,
        "part.way-blocked"
    );
    assert_eq!(
        node_way(&fixed, &load, 0, aligned, to).unwrap_err().name,
        "part.way-blocked"
    );
    assert_eq!(
        check_feed(&load, &carriers, from, to, &fixed, &surface)
            .unwrap_err()
            .name,
        "part.way-blocked"
    );
}

#[test]
fn a_zero_height_alignment_fallback_still_takes_time() {
    let (load, carriers, from, to, fixed, surface) = recorded();
    let from = (Vec3::new(from.0.x, to.0.y, from.0.z), from.1);
    let aligned = aligned_waypoint(from, to);
    assert_eq!(from.0.y, aligned.0.y);
    assert_ne!(from.1, aligned.1);
    assert_ne!(from.0, aligned.0);
    out_of_reach(&carriers, from).unwrap();
    node_way(&fixed, &load, 0, from, aligned).expect("zero-height alignment sweep is legal");
    node_way(&fixed, &load, 0, aligned, to).expect("aligned slide sweep is legal");
    // Current fed has no aligned fallback: this desired public contract is a meaningful RED.
    let plan = check_feed(&load, &carriers, from, to, &fixed, &surface)
        .expect("a legal zero-height alignment fallback is admitted");
    assert_eq!(plan.via, aligned);
    assert!(
        plan.rise > 0,
        "alignment or turning cannot occur in zero time"
    );
    assert_eq!(plan.rise % HOIST_TICK, 0);
    for at in (0..=plan.rise).step_by(HOIST_TICK as usize) {
        out_of_reach(
            &carriers,
            between(from, plan.via, (0, plan.rise), at).unwrap(),
        )
        .expect("both hands stay within reach during zero-height alignment");
    }
}
