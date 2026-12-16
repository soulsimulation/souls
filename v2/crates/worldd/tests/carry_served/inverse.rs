use super::*;

fn inverse_parts(dir: &Path) -> Vec<Part> {
    let bytes = std::fs::read(dir.join("log")).unwrap();
    sim::log::recover(&bytes)
        .unwrap()
        .records
        .iter()
        .filter(|record| !sim::recorder::is_input(record))
        .map(|record| Part::read(record).unwrap())
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walker_passes_the_native_outline_of_a_held_beam() {
    let d = scratch("inverse");
    let facts = world(&d);
    let socket = d.join("s");
    let (dir, souls, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 3);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, beam) = (im.nodes["ground"], im.nodes["yard-beam-4"]);
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &souls).await;
    let mut a = Soul::connect(&url, souls[0], lineage, &tokens[0]).await;
    let mut b = Soul::connect(&url, souls[1], lineage, &tokens[1]).await;
    let mut c = Soul::connect(&url, souls[2], lineage, &tokens[2]).await;
    let entry = construction("rack_beam.json");
    let bare_load = Load::of(&entry).unwrap();
    let [back, front] = bare_load.places();
    let carry = gather(&mut a, &mut b, &dir, ground, beam, &entry, beam_at(), true).await;
    a.act("carry:lift", carry, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("lifted");
    let at = Vec3::new(beam_at().x + 6 * M, 0, beam_at().z);
    a.act("eden:walk", ground, point(spot(at, front, true)))
        .await
        .expect("the crew walked east");
    let (fb, bb) = (body_of(&dir, souls[0]), body_of(&dir, souls[1]));
    together(
        &dir,
        &[fb, bb],
        &[spot(at, front, true), spot(at, back, true)],
        10,
    )
    .await;
    let slot = *moves_of(&dir, beam)
        .iter()
        .rev()
        .find(|pose| pose.frame.node == carry)
        .expect("native transfer put the beam in the carry");
    assert_eq!(slot.position.x, 0, "beam centred in its carrier frame");
    assert_eq!(slot.position.z, 0, "beam centred in its carrier frame");
    let load = bare_load.held_at(slot.position, slot.orientation).unwrap();

    for (tag, across) in [("near", at.z + 900_000), ("clear", at.z + 4 * M)] {
        let west = Vec3::new(at.x - 4 * M, 0, across);
        let goal = Vec3::new(at.x + 4 * M, 0, across);
        c.act("eden:walk", ground, point(west))
            .await
            .expect("the passer-by stages west of the beam");
        // Let the idle follower finish settling its own place after the carrier walk.
        tokio::time::sleep(Duration::from_secs(2)).await;
        let cb = body_of(&dir, souls[2]);
        let count = inverse_parts(&dir).len();
        let before = stood(&dir);
        let crossed = tokio::time::timeout(
            Duration::from_secs(60),
            c.act("eden:walk", ground, point(goal)),
        )
        .await
        .expect("the passer-by's walk ends within 60 s");
        tokio::time::sleep(Duration::from_millis(500)).await;
        crossed.expect("the passer-by gets an arrival receipt");
        let after = stood(&dir);
        let end = after[&cb];
        let short = ((end.x - goal.x) as f64).hypot((end.z - goal.z) as f64);
        assert!(short < 500_000.0, "arrived within existing tolerance");
        assert_eq!(before[&fb], after[&fb], "{tag} front remained stationary");
        assert_eq!(before[&bb], after[&bb], "{tag} back remained stationary");

        let parts = inverse_parts(&dir);
        let current = parts[..count]
            .iter()
            .flat_map(|p| p.effects.iter())
            .filter_map(|e| match &e.body {
                Body::Changes(cs) => Some(cs),
                _ => None,
            })
            .flatten()
            .filter_map(|c| match &c.change {
                Change::Motion(h) if h.node == carry => Some(h),
                _ => None,
            })
            .next_back()
            .expect("native carried pose before walking");
        let pose = &current.pose;
        assert_eq!(pose.frame.node, ground);
        let material = pose.orientation.then(load.turn).unwrap().parts();
        assert_eq!([material[1], material[3]], [0, 0], "yaw-only material");
        let (quad, band) =
            sim::activity::carry::outline_at(&load, (pose.position, pose.orientation), 0).unwrap();
        assert!(band[0] < 1_800_000 && band[1] > 220_000);
        let mut previous = before[&cb];
        let mut walker_rows = 0;
        let mut load_rows = 0;
        for part in &parts[count..] {
            for effect in &part.effects {
                if let Body::Changes(changes) = &effect.body {
                    for change in changes {
                        if let Change::Motion(h) = &change.change
                            && h.node == carry
                        {
                            assert_eq!(&h.pose, pose, "native carry pose stayed fixed");
                            load_rows += 1;
                        }
                    }
                }
            }
            if let Some(Value::Array(rows)) = part.rest.get(&answers::BODIES) {
                for (body, row, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                    if body == fb || body == bb {
                        assert_eq!(row.position, before[&body], "carrier stayed fixed");
                    } else if body == cb {
                        assert_eq!(row.frame.node, ground);
                        assert_eq!(row.position.y, 0, "flat foot plane");
                        assert!(matches!(
                            row.support,
                            replica::pose::Support::Surface { .. }
                        ));
                        clears(previous, row.position, quad, [before[&fb], before[&bb]]);
                        previous = row.position;
                        walker_rows += 1;
                    }
                }
            }
        }
        assert!(walker_rows > 1);
        assert!(load_rows > 0);
        clears(previous, end, quad, [before[&fb], before[&bb]]);
        if tag == "near" {
            c.act(
                "eden:walk",
                ground,
                point(Vec3::new(goal.x, 0, at.z + 4 * M)),
            )
            .await
            .expect("stage to the east of the clear line before returning around the beam");
        }
    }
    a.act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("the carry still held: set down");
    for s in [&mut a, &mut b] {
        s.act("activity:leave", carry, BTreeMap::new())
            .await
            .expect("each carrier leaves");
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    drop(served);
    assert!(
        broke(&dir).is_empty(),
        "never broken off: {:?}",
        broke(&dir)
    );
}

/// In this fixture the beam and its two carriers stand still. Each recorded
/// chord must stay on the outside of one material face by the walker's radius.
fn clears(a: Vec3, b: Vec3, outline: [[i64; 2]; 4], holders: [Vec3; 2]) {
    let radius = sim::ground::HUMAN_RADIUS * 1000;
    let room = i128::from(radius);
    let separated = (0..4).any(|i| {
        let [x, z] = outline[i];
        let [x1, z1] = outline[(i + 1) % 4];
        let [x2, z2] = outline[(i + 2) % 4];
        let (u, v) = (i128::from(x1 - x), i128::from(z1 - z));
        let cross = |p, q| u * i128::from(q - z) - v * i128::from(p - x);
        let inside = cross(x2, z2).signum();
        [a, b].into_iter().all(|p| {
            let distance = -inside * cross(p.x, p.z);
            distance > 0 && distance * distance >= room * room * (u * u + v * v)
        })
    });
    assert!(
        separated,
        "walk approached the held material: {a:?} to {b:?}"
    );
    let (dx, dz) = ((b.x - a.x) as f64, (b.z - a.z) as f64);
    let squared = dx * dx + dz * dz;
    for p in holders {
        let (x, z) = ((p.x - a.x) as f64, (p.z - a.z) as f64);
        let t = ((x * dx + z * dz) / squared.max(1.0)).clamp(0.0, 1.0);
        assert!(
            (x - t * dx).hypot(z - t * dz) >= (2 * radius) as f64,
            "walk approached a carrier: {p:?}"
        );
    }
}
