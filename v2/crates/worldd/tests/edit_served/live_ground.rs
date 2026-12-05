//! #6022's prerequisite (#5595): a part a creator seats by a live place after startup, with no geometry of its own,
//! enters the walkers' ground as its kind's physical bounds say. A rack beam is lower than a step where it lies
//! (102 mm), so its kind gives no walk outline; seated 254 mm up in a bay it is inside a body's height, and walkers'
//! lines crossed it until a crew's carry was held up at it. Its bounds box is now prepared in the placing edit, so the
//! ground the world cuts after the edit goes round it. A box the batch gives (an empty list too) is kept as given.
use super::*;
use sim::ground::scene::xform_to;

/// A creator's place of a thing of the kind named `kind` (its full name begins so) into slot `slot` of `holder`, or on
/// the ground at (x, z) µm when `holder` is none, with `fields`, the batch's name `name`.
pub(super) fn place(
    name: u64,
    y: &Yard<'_>,
    kind: &str,
    at: Result<(Id, u64), (i64, i64)>,
    fields: BTreeMap<u64, Value>,
) -> Op {
    let kind = y
        .rules
        .kinds
        .keys()
        .find(|k| k.starts_with(&format!("{kind}@")))
        .unwrap_or_else(|| panic!("the kind {kind}"))
        .clone();
    let (parent, at) = match at {
        Ok((holder, slot)) => (
            holder,
            Spot {
                slot: Some(slot),
                position: Vec3::ZERO,
                orientation: Quat::IDENTITY,
                support: Support::Slot,
            },
        ),
        Err((x, z)) => (
            y.w.ground,
            Spot {
                slot: None,
                position: Vec3::new(x, 0, z),
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: y.w.ground,
                    height: 0,
                },
            },
        ),
    };
    Op::Place {
        name,
        kind: Name::new(&kind).unwrap(),
        parent: Ref::Node(parent),
        at,
        audience: Audience::Everyone,
        fields,
    }
}

/// A bay 6 m east of the stand, its frames and low beams seated by one live creator's place with no geometry fields,
/// and a third beam placed on the ground with an explicitly empty solids list. On the world's served copy after the
/// edit, the seated low beam has its bounds box and the walkers' ground cut from that copy stands no body across it
/// (254–356 mm up), while the bay's middle stays open; the beam given no boxes keeps none.
#[test]
fn a_low_beam_seated_live_is_in_the_walkers_ground() {
    let mut made: BTreeMap<u64, Id> = BTreeMap::new();
    let c = stand_crew_by("g6022l", 2, Some((54, -25)), &|_| {}, &mut |edit, y| {
        let bay = y.bay.unwrap();
        let none = BTreeMap::new;
        let ops = vec![
            place(
                1,
                &y,
                "mars:rack_upright",
                Ok((bay, y.slots["upright_a"])),
                none(),
            ),
            place(
                2,
                &y,
                "mars:rack_upright",
                Ok((bay, y.slots["upright_b"])),
                none(),
            ),
            place(
                3,
                &y,
                "mars:rack_beam",
                Ok((bay, y.slots["beam_low_l"])),
                none(),
            ),
            place(
                4,
                &y,
                "mars:rack_beam",
                Ok((bay, y.slots["beam_low_r"])),
                none(),
            ),
            place(
                5,
                &y,
                "mars:rack_beam",
                Err((50 * M, -30 * M)),
                BTreeMap::from([(sim::ground::scene::F_SOLIDS, Value::Array(Vec::new()))]),
            ),
        ];
        made = edit(ops);
        None
    });
    let (copy, rules) = served_copy(&c.w);
    let t = copy.tree();
    let solids = |id: Id| {
        t.node(t.handle(id).unwrap())
            .unwrap()
            .fields()
            .get(&sim::ground::scene::F_SOLIDS)
            .cloned()
    };
    let beam = made[&4];
    assert_eq!(
        where_is(&c.w, beam).0,
        c.bay,
        "the low beam is seated in the bay"
    );
    println!("the seated low beam's solids: {:?}", solids(beam));
    // The beam's middle and the bay's, on the ground's plan.
    let g = t.handle(c.w.ground).unwrap();
    let x = xform_to(t, t.handle(beam).unwrap(), g).unwrap();
    let mid = x.point(Vec3::ZERO).unwrap();
    let y = x.pos.y;
    println!("the low beam's middle {mid:?}, {y} µm up");
    assert!(
        y > 220_000 && y < sim::ground::BODY_HIGH * 1000,
        "seated inside a body's height: {y}"
    );
    let b = t.handle(c.bay.unwrap()).unwrap();
    let inside = xform_to(t, b, g).unwrap().point(Vec3::ZERO).unwrap();
    let town = committed_town(&copy, rules, c.w.ground);
    let frame = replica::pose::Frame {
        node: c.w.ground,
        slot: None,
    };
    let stand = |k: u64, p: Vec3| {
        town.surfaces[&c.w.ground]
            .place(
                Id::new(Scope([0xdd; 16]), k).unwrap(),
                frame,
                Vec3::new(p.x, 0, p.z),
                Quat::IDENTITY,
            )
            .is_ok()
    };
    println!(
        "the walkers' ground: across the low beam {}, the bay's middle {}",
        stand(1, mid),
        stand(2, inside)
    );
    assert!(stand(2, inside), "the bay's middle is open ground");
    assert!(
        !stand(1, mid),
        "no body stands across the seated low beam: walkers go round it"
    );
    assert!(
        solids(beam).is_some(),
        "the seated low beam has its bounds box"
    );
    assert_eq!(
        solids(made[&5]),
        Some(Value::Array(Vec::new())),
        "a beam placed with no boxes keeps none"
    );
}
