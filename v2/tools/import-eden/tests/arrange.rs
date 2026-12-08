//! A slot names its arrangement (#6479): the entries' places through `body_slots_of`, as a served world registers
//! them. A1: today's grids are byte-equal to main's (a frozen copy of main's `more_places`); A2: the audience floor's
//! rows; A4: every place a clearance from the rest and inside its space.

use replica::pose::Vec3;
use replica::rules::json::{Value as Json, parse};

fn entry(path: &str) -> Json {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    parse(&std::fs::read_to_string(format!("{root}/content/kinds/{path}")).expect(path)).unwrap()
}

fn slots(kind: &str, e: Json) -> Vec<import_eden::BodySlot> {
    let id = replica::ids::Id::new(replica::ids::Scope([1; 16]), 1).unwrap();
    import_eden::body_slots_of(id, kind, &Default::default(), &[(kind.into(), e)])
}

/// Main's `more_places` at 88c84d0, as it was before #6479 moved it into `replica::arrange`, unchanged.
fn main_more_places(
    at: Vec3,
    most: u64,
    bounds: Option<[i64; 2]>,
    apart: Option<i64>,
) -> Vec<Vec3> {
    let Some([w, d]) = bounds else {
        return Vec::new();
    };
    let r = 280 * 1000;
    let pitch = apart.map_or(2 * r, |a| a.max(2 * r));
    let row = pitch * 866_025 / 1_000_000;
    let rings: i64 = if most <= 37 { 3 } else { 24 };
    let fits = |x: i64, z: i64| (at.x + x).abs() + r <= w / 2 && (at.z + z).abs() + r <= d / 2;
    let mut grid: Vec<(i64, i64, i64)> = (-rings..=rings)
        .flat_map(|b| (-rings..=rings).map(move |a| (a, b)))
        .map(|(a, b)| {
            let ring = a.abs().max(b.abs()).max((a + b).abs());
            (ring, a * pitch + b * pitch / 2, b * row)
        })
        .filter(|&(ring, x, z)| ring > 0 && ring <= rings && fits(x, z))
        .collect();
    grid.sort_unstable();
    let take = usize::try_from(most.saturating_sub(1)).unwrap_or(usize::MAX);
    grid.into_iter()
        .take(take)
        .map(|(_, x, z)| Vec3::new(x, 0, z))
        .collect()
}

/// A1: the dance hall's 24 places and the dance floor's 120 are main's, place for place, and every other slot of
/// several places with no `arrange` in the library too; their facings are the slot's own.
#[test]
fn a1_todays_grids_are_mains() {
    for (path, kind, most, fits, apart) in [
        (
            "together/dance_hall.json",
            "eden:dance_hall",
            24,
            [5_400_000, 4_400_000],
            800_000,
        ),
        (
            "together/dance_floor.json",
            "eden:dance_floor",
            120,
            [10_000_000, 10_000_000],
            900_000,
        ),
    ] {
        let all = slots(kind, entry(path));
        let floor = all
            .iter()
            .find(|s| !s.more.is_empty())
            .expect("a slot of several");
        let main = main_more_places(Vec3::ZERO, most, Some(fits), Some(apart));
        assert_eq!(main.len() as u64, most - 1, "{kind}: main's count");
        assert_eq!(floor.more, main, "{kind}: main's places");
        assert_eq!(
            floor.facings,
            vec![180_000; most as usize],
            "{kind}: each faces the slot's way"
        );
    }
    // The pure function against main's over a spread of spaces, counts and spacings, and for a slot off the middle.
    for most in [2, 6, 24, 37, 38, 120] {
        for size in [
            [1_981_000, 2_500_000],
            [3_000_000, 12_000_000],
            [10_000_000, 10_000_000],
        ] {
            for apart in [None, Some(400_000), Some(900_000)] {
                for at in [
                    Vec3::ZERO,
                    Vec3::new(0, 100_000, -300_000),
                    Vec3::new(1_200_000, 0, 700_000),
                ] {
                    assert_eq!(
                        import_eden::more_places(at, most, Some(size), apart),
                        main_more_places(at, most, Some(size), apart),
                        "{most} in {size:?}, {apart:?} apart, at {at:?}"
                    );
                }
            }
        }
    }
}

/// A2 and A4: the audience floor's 40 places stand in rows of eight facing its stage, the front row first and each
/// row from its middle out: 2 bodies stand side by side at the front, 20 fill two rows and half the third; every one
/// faces the stage within 5 degrees, a clearance from every other, inside the floor.
#[test]
fn a2_the_audience_stands_in_rows_facing_the_stage() {
    let all = slots(
        "eden:hall_audience_floor",
        entry("hall/audience_floor.json"),
    );
    let [stage, audience] = &all[..] else {
        panic!("two body slots: {}", all.len())
    };
    assert!(
        stage.more.is_empty() && stage.facings.is_empty(),
        "the stage holds one"
    );
    assert_eq!(audience.more.len(), 39, "forty places");
    // Each place where it stands in the thing's axes: the slot's point (moved to the first place) and the others.
    let at: Vec<Vec3> = std::iter::once(audience.at)
        .chain(
            audience
                .more
                .iter()
                .map(|o| Vec3::new(audience.at.x + o.x, 0, audience.at.z + o.z)),
        )
        .collect();
    // The first place is the slot's point as the thing's slot row (field 13) gives it to the world and the page, so a
    // body held at place k is at that row's point and the offset `more[k - 1]`, where these tests put it.
    let row = match replica::kinds::defined::slots_of(&entry("hall/audience_floor.json")) {
        Some(replica::encode::Value::Array(rows)) => rows[1].clone(),
        v => panic!("the slot rows: {v:?}"),
    };
    let mm = |v: &replica::encode::Value| match v {
        replica::encode::Value::Uint(u) => *u as i64 * 1000,
        replica::encode::Value::Nint(n) => -(*n as i64 + 1) * 1000,
        v => panic!("{v:?}"),
    };
    let replica::encode::Value::Array(row) = row else {
        panic!()
    };
    assert_eq!(
        [mm(&row[1]), mm(&row[3])],
        [audience.at.x, audience.at.z],
        "the slot row's point"
    );
    // The stand point is the slot's point: a walk ends where the body stands.
    assert_eq!(
        [
            audience.stand.x - audience.at.x,
            audience.stand.z - audience.at.z
        ],
        [0, 0]
    );
    // The places and facings, for a plot of them (#6479's proof frame): x, z mm and yaw mdeg, in fill order.
    let plot: Vec<[i64; 3]> = at
        .iter()
        .zip(&audience.facings)
        .map(|(p, y)| [p.x / 1000, p.z / 1000, *y])
        .collect();
    eprintln!("audience_floor places: {plot:?}");
    let row = |p: &Vec3| (p.z + 1_500_000 + 500_000).div_euclid(1_000_000);
    // Two: the front row, side by side, 800 mm apart, either side of its middle.
    assert_eq!((row(&at[0]), row(&at[1])), (0, 0));
    assert_eq!((at[0].x - at[1].x).abs(), 800_000);
    assert_eq!(at[0].x + at[1].x, 0, "either side of the floor's middle");
    // Twenty: rows of eight, then the third's middle four.
    let rows: Vec<i64> = at[..20].iter().map(row).collect();
    assert_eq!(rows, [[0; 8].as_slice(), &[1; 8], &[2; 4]].concat());
    assert!(
        at[16..20].iter().all(|p| p.x.abs() <= 1_200_000),
        "{:?}",
        &at[16..20]
    );
    assert_eq!(at.iter().map(row).max(), Some(4), "five rows of eight");
    // Each faces the stage point (0, -3.8 m) within 5 degrees.
    for (p, yaw) in at.iter().zip(&audience.facings) {
        let want = replica::arrange::yaw_toward(-p.x, -3_800_000 - p.z, 0).unwrap();
        let d = (yaw - want).rem_euclid(360_000);
        assert!(
            d.min(360_000 - d) <= 5_000,
            "{p:?} faces {yaw}, the stage is at {want}"
        );
    }
    // A4: inside the floor (6.4 by 9 m) with a body's clearance, and a clearance from every other place.
    for (i, p) in at.iter().enumerate() {
        assert!(
            p.x.abs() + 280_000 <= 3_200_000 && p.z.abs() + 280_000 <= 4_500_000,
            "{p:?} inside"
        );
        for q in &at[..i] {
            let d2 = i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2);
            assert!(
                d2 >= 560_000i128.pow(2) - 10,
                "{p:?} and {q:?} a clearance apart"
            );
        }
    }
}

/// A3: a line from its head and facing pairs, from an entry's slot.
#[test]
fn a3_a_line_and_pairs() {
    let slot = |arrange: &str, bounds: &str| {
        parse(&format!(
            r#"{{"kind":"t:x","points":{{"by":{{"role":"stand","at_mm":[0,0,0]}},"counter":{{"role":"stand","at_mm":[0,0,3000]}}}},
            "slots":{{"s":{{"admits":"body","most":6,"at_mm":[0,0,2000],"stand":"by","arrange":{arrange}}}}},
            "geometry":{{"bounds_mm":{bounds}}}}}"#
        ))
        .unwrap()
    };
    let line = slots(
        "t:x",
        slot(
            r#"{"shape":"line","apart_mm":800,"facing":"counter"}"#,
            "[1000, 200, 7000]",
        ),
    );
    let line = &line[0];
    let want: Vec<Vec3> = (1..5).map(|k| Vec3::new(0, 0, -800_000 * k)).collect();
    assert_eq!(
        &line.more[..4],
        &want[..],
        "800 mm apart back from the head"
    );
    assert!(
        line.facings.iter().all(|y| *y == 0),
        "each faces the counter ahead: {:?}",
        line.facings
    );
    let pairs = slots(
        "t:x",
        slot(
            r#"{"shape":"pairs","apart_mm":900,"row_mm":1200}"#,
            "[3000, 200, 7000]",
        ),
    );
    let pairs = &pairs[0];
    let at: Vec<Vec3> = std::iter::once(Vec3::ZERO)
        .chain(pairs.more.iter().copied())
        .collect();
    assert_eq!(at.len(), 6, "three pairs");
    for (k, p) in at.chunks(2).enumerate() {
        assert_eq!(
            (p[0].x - p[1].x, p[0].z - p[1].z),
            (0, 1_200_000),
            "pair {k} across its gap"
        );
        assert_eq!(
            (pairs.facings[2 * k], pairs.facings[2 * k + 1]),
            (180_000, 0),
            "pair {k} face to face"
        );
    }
}
