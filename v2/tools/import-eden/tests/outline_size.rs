//! An activity thing takes its size from where it is placed (#6480): one dance floor entry placed with outlines of
//! 4 by 4 m and 16 by 16 m (field 11, as a god's `place --rect` or `--size` writes it) has its floor's places laid out
//! in each box, as many as fit and at most its `most`; its slot rows (field 13) say the same count. A1, and the rows
//! the client counts free places from (A2).

use std::collections::BTreeMap;

use replica::encode::Value;
use replica::pose::{Quat, Vec3};
use replica::rules::json::{Value as Json, parse};

const KIND: &str = "eden:dance_floor";
/// The floor's slot of many places (`on_the_floor`, the entry's second) and the DJ's (`at_the_deck`, its first).
const FLOOR: u64 = 2;
const DECK: u64 = 1;
/// A standard body's clearance radius, µm (`replica::kinds::sizes::Size::Standard`).
const R: i64 = 280_000;

fn entry() -> Json {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let path = format!("{root}/content/kinds/together/dance_floor.json");
    parse(&std::fs::read_to_string(&path).expect("the dance floor")).unwrap()
}

/// A thing's fields with a `w` by `d` mm outline centred on its origin, as `place --size` writes it.
fn outline(w: i64, d: i64) -> BTreeMap<u64, Value> {
    let int = |n: i64| match u64::try_from(n) {
        Ok(u) => Value::Uint(u),
        Err(_) => Value::Nint(n.unsigned_abs() - 1),
    };
    let ring = [
        (-w / 2, -d / 2),
        (w / 2, -d / 2),
        (w / 2, d / 2),
        (-w / 2, d / 2),
    ]
    .into_iter()
    .map(|(x, z)| Value::Array(vec![int(x), int(z)]))
    .collect();
    BTreeMap::from([(import_eden::F_OUTLINE, Value::Array(ring))])
}

fn slots(fields: &BTreeMap<u64, Value>) -> Vec<import_eden::BodySlot> {
    let id = replica::ids::Id::new(replica::ids::Scope([1; 16]), 1).unwrap();
    import_eden::body_slots_of(id, KIND, fields, &[(KIND.into(), entry())])
}

/// Each place of slot `n`, in the thing's frame, µm.
fn places(s: &[import_eden::BodySlot], n: u64) -> Vec<Vec3> {
    let s = s.iter().find(|s| s.slot == n).expect("the slot");
    std::iter::once(s.at)
        .chain(
            s.more
                .iter()
                .map(|o| Vec3::new(s.at.x + o.x, s.at.y, s.at.z + o.z)),
        )
        .collect()
}

/// The capacity of row `n` of a thing's slot rows.
fn capacity(rows: &Value, n: u64) -> u64 {
    let Value::Array(rows) = rows else {
        panic!("rows")
    };
    rows.iter()
        .find_map(|r| match r {
            Value::Array(r) if r[0] == Value::Uint(n) => match r[5] {
                Value::Uint(c) => Some(c),
                _ => None,
            },
            _ => None,
        })
        .expect("the row")
}

#[test]
fn a6480_a1_one_entry_s_floor_fits_a_small_box_and_a_large_one() {
    let unplaced = places(&slots(&BTreeMap::new()), FLOOR);
    assert_eq!(
        unplaced.len(),
        120,
        "with no outline: the entry's own grid, as before"
    );
    // #6895: a square box keeps the entry's axes, so its floor's own 10 by 10 m space is stretched 4/10.8 across and
    // 4/13.8 deep (before, turned, the other way round): 11 places at 4 by 4 m.
    for (side, count) in [(4_000, 11), (16_000, 120)] {
        let fields = outline(side, side);
        let s = slots(&fields);
        let floor = places(&s, FLOOR);
        println!("{side} mm: {} places on the floor", floor.len());
        assert_eq!(floor.len(), count, "{side} mm: the places that fit");
        let half = side * 1000 / 2;
        for p in &floor {
            assert!(
                p.x.abs() + R <= half && p.z.abs() + R <= half,
                "{side} mm: a place {p:?} with its clearance inside the box"
            );
        }
        for (i, a) in floor.iter().enumerate() {
            for b in &floor[i + 1..] {
                let (dx, dz) = (i128::from(a.x - b.x), i128::from(a.z - b.z));
                assert!(
                    dx * dx + dz * dz >= i128::from(2 * R).pow(2),
                    "{side} mm: {a:?} and {b:?} a clearance apart"
                );
            }
        }
        // The first two dancers stand side by side, as far apart as the entry says.
        let (dx, dz) = (floor[1].x - floor[0].x, floor[1].z - floor[0].z);
        assert_eq!(
            dx * dx + dz * dz,
            900_000 * 900_000,
            "{side} mm: the second place beside the first"
        );
        let deck = places(&s, DECK)[0];
        assert!(
            deck.x.abs() <= half && deck.z.abs() <= half,
            "{side} mm: the DJ stands on the thing: {deck:?}"
        );
        // The rows the world writes for the placed thing say the places that fit.
        let rows = import_eden::slot_rows_on_outline(KIND, &entry(), &fields)
            .expect("rows on the outline");
        assert_eq!(
            capacity(&rows, FLOOR),
            floor.len() as u64,
            "{side} mm: the floor's row holds what fits"
        );
        assert_eq!(capacity(&rows, DECK), 1);
    }
    assert!(
        import_eden::slot_rows_on_outline(KIND, &entry(), &BTreeMap::new()).is_none(),
        "no outline: the entry's own rows"
    );
}

/// A long outline across the entry's long side turns the floor a quarter turn (its long side, z, along the box's x): the
/// dancers still face the deck, which is laid with it.
#[test]
fn a6480_a_turned_floor_s_dancers_face_its_deck() {
    let fields = outline(16_000, 4_000);
    let s = slots(&fields);
    let deck = places(&s, DECK)[0];
    let floor = s.iter().find(|s| s.slot == FLOOR).unwrap();
    for (k, yaw) in floor.facings.iter().enumerate() {
        let ahead = Quat::from_yaw_mdeg(*yaw)
            .unwrap()
            .rotate(Vec3::new(0, 0, 1_000_000))
            .unwrap();
        let at = places(&s, FLOOR)[k];
        let (to_x, to_z) = (deck.x - at.x, deck.z - at.z);
        assert!(
            i128::from(ahead.x) * i128::from(to_x) + i128::from(ahead.z) * i128::from(to_z) > 0,
            "place {k} at {at:?} faces {ahead:?}, toward the deck at {deck:?}"
        );
    }
    let rows = import_eden::slot_rows_on_outline(KIND, &entry(), &fields).unwrap();
    let Value::Array(rows) = rows else { panic!() };
    let Value::Array(row) = &rows[FLOOR as usize - 1] else {
        panic!()
    };
    assert_eq!(
        row[4],
        Value::Uint(u64::try_from(floor.facings[0]).unwrap()),
        "the row turns with its places"
    );
}

/// #6895: a square outline has no long side, so the floor keeps its own axes: the deck behind it (toward -z, as the
/// entry has it) and the dancers facing it, at the entry's own yaw.
#[test]
fn a6895_a_square_outline_keeps_the_entry_s_axes() {
    for side in [4_000, 16_000] {
        let s = slots(&outline(side, side));
        let deck = places(&s, DECK)[0];
        assert!(
            deck.x == 0 && deck.z < 0,
            "{side} mm: the deck behind the floor, not to its side: {deck:?}"
        );
        let floor = s.iter().find(|s| s.slot == FLOOR).unwrap();
        assert!(
            floor.facings.iter().all(|y| *y == 180_000),
            "{side} mm: every dancer faces the deck"
        );
    }
}

#[test]
fn a6480_an_outline_too_large_for_whole_micrometres_is_never_laid_out() {
    // A point of i64::MAX mm overflows µm; a box from the least to the greatest millimetre µm holds overflows its size.
    let most = i64::MAX / 1000;
    for (what, fields) in [
        ("a point", outline(i64::MAX, 4_000)),
        ("the box", outline(2 * most, 4_000)),
    ] {
        assert!(
            import_eden::outline_out_of_range(&fields),
            "{what}: out of range"
        );
        assert!(
            import_eden::slot_rows_on_outline(KIND, &entry(), &fields).is_none(),
            "{what}: no rows laid on it"
        );
        let s = slots(&fields);
        assert_eq!(
            places(&s, FLOOR).len(),
            120,
            "{what}: the entry's own grid, as with no outline"
        );
    }
    assert!(!import_eden::outline_out_of_range(&outline(16_000, 16_000)));
}
