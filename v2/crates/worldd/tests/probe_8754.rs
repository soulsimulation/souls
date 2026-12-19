//! Temporary probe for #8754 (removed before the pull request): the places of a card table set down by a doorway,
//! what moves each, and what a walk to it then answers.
use replica::ids::{Id, Scope};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json;
use sim::slots::PlaceAt;
use sim::walk::town::in_passage;

const REACHED: i64 = 300_000;

#[test]
fn probe() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = match std::env::var("PROBE_FACTS") {
        Ok(f) => std::fs::read_to_string(f).unwrap(),
        Err(_) => testworld::generate(1, 0).unwrap().text,
    };
    let im = import_eden::load(&text).unwrap();
    let ground = im.nodes["ground"];
    let names: std::collections::BTreeMap<Id, String> =
        im.nodes.iter().map(|(n, i)| (*i, n.clone())).collect();
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let doors = sim::links::Doors::new(header, im.rules, next);
    let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
    town.set_entry(Vec3::ZERO);
    let buildings = town.buildings.clone();
    let entry = json::parse(
        &std::fs::read_to_string(format!("{root}/content/kinds/games/card_table.json")).unwrap(),
    )
    .unwrap();
    let thing = Id::new(Scope([0x87; 16]), 1).unwrap();
    let slots = import_eden::body_slots_of(
        thing,
        "eden:card_table",
        &Default::default(),
        &[("eden:card_table".to_owned(), entry)],
    );
    assert_eq!(slots.len(), 4);
    let m = |v: Vec3| format!("({:.3},{:.3},{:.3})", v.x as f64 / 1e6, v.y as f64 / 1e6, v.z as f64 / 1e6);
    let mut across = 0;
    for b in &buildings {
        for l in &b.links {
            if !l.nodes.contains(&ground) || l.kind != sim::links::Kind::Doorway {
                continue;
            }
            let Some(inner) = l.ends.iter().flatten().find(|e| e.floor != ground) else { continue };
            let floor = inner.floor;
            let outer = l.ends.iter().flatten().find(|e| e.floor == ground);
            let name = names.get(&floor).cloned().unwrap_or_default();
            if let Ok(only) = std::env::var("PROBE_ONLY")
                && !name.contains(&only)
            {
                continue;
            }
            println!(
                "DOOR floor {name} place {} end {}..{} outer {:?} line {:?} width {}",
                m(b.place.pos), m(inner.a), m(inner.b),
                outer.map(|e| (m(e.a), m(e.b))),
                l.line.iter().map(|p| m(*p)).collect::<Vec<_>>(), l.width
            );
            let view = town.view();
            let mid = inner.middle();
            let y = mid.y;
            // Table spots round the door's inner end, on the floor, and the reported one.
            let mut spots = vec![];
            for i in -5..=5 {
                for j in -5..=5 {
                    let p = Vec3::new(mid.x + i * 400_000, y, mid.z + j * 400_000);
                    if view.stand_near(floor, p, 1, None).is_some() {
                        spots.push(p);
                    }
                }
            }
            if name.contains("hall") || std::env::var("PROBE_ONLY").is_ok() {
                spots.push(Vec3::new(-1_400_000, y, 3_000_000));
            }
            for at in spots {
                for yaw in [0, 90_000, 180_000, 270_000, 45_000] {
                    let turn = Quat::from_yaw_mdeg(yaw).unwrap();
                    for s in &slots {
                        let o = turn.rotate(s.at).unwrap();
                        let mut p = PlaceAt {
                            thing,
                            place: replica::moves::Place {
                                slot: s.slot, height: s.at.y,
                                stand: [s.stand.x - s.at.x, s.stand.z - s.at.z],
                            },
                            point: Vec3::new(at.x + o.x, y + o.y, at.z + o.z),
                            facing: turn, floor, more: vec![], turns: vec![],
                        };
                        let was = p.stand().unwrap();
                        let was = Vec3::new(was.x, y, was.z);
                        let pass = in_passage(&buildings, &[], ground, floor, was);
                        let stands = view.stand_near(floor, was, 1, None).is_some();
                        let sealed = view.sealed(floor, was);
                        let moved = worldd::places::stand_clear(&view, &buildings, ground, &mut p, y);
                        if !moved { continue }
                        let now = p.stand().unwrap();
                        let now = Vec3::new(now.x, y, now.z);
                        // From the thing's side: a straight reach on the floor's map, and a walk's end.
                        let from = town_body(&view, floor, at);
                        let end = from.as_ref().map(|b| view.walk_end(floor, now, REACHED, None, None, None, Some(b)));
                        let any = view.walk_end(floor, now, REACHED, None, None, None, None);
                        let refused = !matches!(end, Some(Ok(_)) | None) || any.is_err();
                        let reported = at.x == -1_400_000 && at.z == 3_000_000;
                        if refused || reported {
                            across += usize::from(refused);
                            println!(
                                "{} table {} yaw {yaw} slot {} at {}: stand {} (passage {pass}, stands {stands}, sealed {sealed}) -> {} (passage {}, stands {}, sealed {}) gap {:.3}; walk from thing {:?}; any {:?}",
                                if refused { "BAD" } else { "ok " },
                                m(at), s.slot, m(p.point), m(was), m(now),
                                in_passage(&buildings, &[], ground, floor, now),
                                view.stand_near(floor, now, 1, None).is_some(),
                                view.sealed(floor, now),
                                sim::spots::flat(was, now) as f64 / 1e6,
                                end.map(|r| r.map(|e| m(e.1))), any.map(|e| m(e.1)),
                            );
                        }
                    }
                }
            }
        }
    }
    println!("TOTAL bad {across}");
}

fn town_body(view: &sim::walk::town::View<'_>, floor: Id, at: Vec3) -> Option<sim::mover::Body> {
    let near = view.stand_near(floor, at, 1_300_000, None)?;
    view.surfaces()
        .get(&floor)?
        .place(
            Id::new(Scope([0x88; 16]), 1).unwrap(),
            Frame { node: floor, slot: None },
            near,
            Quat::IDENTITY,
        )
        .ok()
}
