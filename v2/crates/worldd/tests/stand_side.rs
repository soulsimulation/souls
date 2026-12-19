//! #8754: a place by a doorway is used from its own side of the door. A card table pushed into a hall and set down
//! inside its front door had one stand point beyond the wall, in the doorway's clearance, where no body stands; with
//! nothing clear within a reach of that point it was kept, and a join of the free seat from outside was refused
//! `souls:no-way` ("no place to stand within 300 mm").
//!
//! N2's test world (`testworld::generate`) with one thing more, the library's card table or bench
//! (`content/kinds`), set down by a door: both sides of a door, outside doors and doors between rooms of one floor,
//! turned several ways. Each place, as a start registers it and as a set-down has it follow the thing
//! (`worldd::places::stand_clear`), has a stand point where a body stands, out of every doorway, joined to the rest of
//! the world, and in the room its thing is in (read from the facts' own outlines), and a body on the other side of the
//! door finds its walk's end there.

use replica::ids::{Id, Scope};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{self, Value as Json};
use sim::slots::PlaceAt;
use sim::walk::town::in_passage;

const TABLE: &str = r#"[[0,0,840,840,0,0,940,0,0]]"#;
const BENCH: &str =
    r#"[[-720,0,20,235,0,15,425,0,0],[720,0,20,235,0,15,425,0,0],[0,-240,772,52,0,369,871,0,0]]"#;

/// Where a thing is set down: the building and its room (none: the open ground), its place in the building's frame
/// (or the ground's), mm, and its turn, millidegrees.
#[derive(Clone, Copy, Debug)]
struct Site {
    room: Option<(&'static str, &'static str)>,
    at: [i64; 2],
    yaw: i64,
}

fn ints(v: Option<&Json>) -> Vec<i64> {
    let Some(Json::Arr(a)) = v else {
        return Vec::new();
    };
    a.iter()
        .map(|n| match n {
            Json::Int(n) => i64::try_from(*n).unwrap(),
            _ => panic!("a whole number"),
        })
        .collect()
}

/// The room's floor middle, its floor's height and its outline, in its building's frame, mm.
fn room(facts: &Json, (building, room): (&str, &str)) -> ([i64; 3], Vec<[i64; 2]>) {
    let named = |a: &Json, id: &str| a.get("id").and_then(Json::str) == Some(id);
    let things = facts.get("things").and_then(Json::arr).unwrap();
    let b = things.iter().find(|t| named(t, building)).unwrap();
    let rooms = b.get("rooms").and_then(Json::arr).unwrap();
    let r = rooms.iter().find(|r| named(r, room)).unwrap();
    let pose = ints(r.get("pose"));
    let outline = r.get("polygon").and_then(Json::arr).unwrap();
    let ring = outline.iter().map(|p| {
        let p = ints(Some(p));
        [p[0] + pose[0], p[1] + pose[2]]
    });
    ([pose[0], pose[1], pose[2]], ring.collect())
}

fn inside(ring: &[[i64; 2]], [x, z]: [i64; 2]) -> bool {
    let [x0, x1] = [
        ring.iter().map(|p| p[0]).min(),
        ring.iter().map(|p| p[0]).max(),
    ];
    let [z0, z1] = [
        ring.iter().map(|p| p[1]).min(),
        ring.iter().map(|p| p[1]).max(),
    ];
    x0 < Some(x) && Some(x) < x1 && z0 < Some(z) && Some(z) < z1
}

/// What is wrong with each place of `kind` set down at `site`, with every place of it.
fn judged(kind: &str, site: Site) -> (Vec<String>, Vec<PlaceAt>) {
    let (file, solids) = match kind {
        "card_table" => ("games/card_table", TABLE),
        _ => ("seating/bench", BENCH),
    };
    let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds");
    let entry = std::fs::read_to_string(format!("{root}/{file}.json")).unwrap();
    let mut kinds = [(format!("eden:{kind}"), json::parse(&entry).unwrap())];
    let mut facts = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let outline = site.room.map(|r| room(&facts, r));
    let [x, z] = site.at;
    let (parent, pose) = match (site.room, &outline) {
        (Some((b, r)), Some((c, _))) => (
            format!(r#""parent":"{b}","slot":{{"room":"{r}"}}"#),
            [x - c[0], 0, z - c[2]],
        ),
        _ => (r#""parent":null"#.to_owned(), [x, 0, z]),
    };
    let thing = format!(
        r#"{{"id":"it","def":"core-{kind}@1","ref":"core-{kind}@1",{parent},"pose":[{},{},{},{}],
            "scale_ppm":1000000,"name":"it","entry":"eden:{kind}","solids":{solids}}}"#,
        pose[0], pose[1], pose[2], site.yaw
    );
    let def = format!(
        r#"{{"ref":"core-{kind}@1","hash":"{}","name":"eden:{kind}","form":"point"}}"#,
        "87".repeat(32)
    );
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.push(json::parse(&def).unwrap()),
            ("things", Json::Arr(a)) => a.push(json::parse(&thing).unwrap()),
            _ => {}
        }
    }
    let im = import_eden::load(&facts.to_json()).expect("the world loads");
    // The entry's stand points clear of its own boxes, as a world is seeded.
    import_eden::clear_stand_points(&im, &mut kinds);
    let (ground, it) = (im.nodes["ground"], im.nodes["it"]);
    let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
    let next = im.tree.to_state().next;
    let doors = sim::links::Doors::new(header, im.rules, next);
    let mut town = sim::walk::town::Town::new(im.tree, ground, doors).unwrap();
    town.set_entry(Vec3::ZERO);
    let buildings = town.buildings.clone();
    let (places, ..) = worldd::places::register(&mut town, &kinds);
    let places: Vec<_> = places.into_iter().filter(|p| p.thing == it).collect();
    let view = town.view();
    // A body on the open ground at the world's entry: every door is between it and a thing indoors.
    let visitor = view.surfaces()[&ground]
        .place(
            Id::new(Scope([0x87; 16]), 1).unwrap(),
            Frame {
                node: ground,
                slot: None,
            },
            Vec3::ZERO,
            Quat::IDENTITY,
        )
        .expect("the entry is ground");
    let mut wrong = Vec::new();
    for p in &places {
        let (to, floor) = (p.walk_end().unwrap(), p.floor);
        let mut say = |what: &str| {
            wrong.push(format!(
                "{kind} {site:?} place {}: {what}, at {to:?}",
                p.place.slot
            ));
        };
        if view.stand_near(floor, to, 1, None).is_none() {
            say("no body stands there");
        }
        if in_passage(&buildings, &[], ground, floor, to) {
            say("in a doorway");
        }
        if view.sealed(floor, to) {
            say("sealed off");
        }
        if (floor == ground) != site.room.is_none() {
            say("on the other side's floor");
        }
        if let Some((_, ring)) = &outline
            && !inside(ring, [to.x / 1000, to.z / 1000])
        {
            say("not in its thing's room");
        }
        let reach = skills::form_runner::SIT_REACH;
        if let Err(e) = view.walk_end(floor, to, reach, None, None, None, Some(&visitor)) {
            say(&format!(
                "a walk from outside is refused {}: {}",
                e.name, e.detail
            ));
        }
    }
    (wrong, places)
}

/// Every case, each in its own world, a few at a time.
fn all(cases: &[(&'static str, Site)]) -> Vec<(Vec<String>, Vec<PlaceAt>)> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(12));
    let mut out = Vec::new();
    for part in cases.chunks(threads) {
        std::thread::scope(|s| {
            let jobs: Vec<_> = part
                .iter()
                .map(|&(kind, site)| s.spawn(move || judged(kind, site)))
                .collect();
            out.extend(jobs.into_iter().map(|j| j.join().expect("judged")));
        });
    }
    out
}

#[test]
fn sweep() {
    let facts = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let mut cases = Vec::new();
    for b in ["hall", "building"] {
        let things = facts.get("things").and_then(Json::arr).unwrap();
        let t = things
            .iter()
            .find(|t| t.get("id").and_then(Json::str) == Some(b))
            .unwrap();
        for o in t.get("openings").and_then(Json::arr).unwrap() {
            let at = ints(o.get("at"));
            for side in ["from", "to"] {
                let r = o.get(side).and_then(Json::str).unwrap().to_owned();
                if r == "outside" {
                    continue;
                }
                let r: &'static str = Box::leak(r.into_boxed_str());
                let (_, ring) = room(&facts, (b, r));
                let (x0, x1) = (
                    ring.iter().map(|p| p[0]).min().unwrap(),
                    ring.iter().map(|p| p[0]).max().unwrap(),
                );
                let (z0, z1) = (
                    ring.iter().map(|p| p[1]).min().unwrap(),
                    ring.iter().map(|p| p[1]).max().unwrap(),
                );
                println!(
                    "OPENING {b} {:?} {side} {r} at {at:?} width {:?} room x {x0}..{x1} z {z0}..{z1}",
                    o.get("id"),
                    o.get("width")
                );
                let clamp = |v: i64, a: i64, b: i64| v.max(a).min(b);
                let face = [clamp(at[0], x0, x1), clamp(at[1], z0, z1)];
                let n = if at[0] < x0 {
                    [1, 0]
                } else if at[0] > x1 {
                    [-1, 0]
                } else if at[1] < z0 {
                    [0, 1]
                } else {
                    [0, -1]
                };
                for d in [1_000, 1_400] {
                    for off in [-1_411, 0, 900] {
                        for yaw in [0, 79_100, 200_000] {
                            let p = [
                                face[0] + n[0] * d + n[1] * off,
                                face[1] + n[1] * d - n[0] * off,
                            ];
                            if !inside(&[[x0 + 850, z0 + 850], [x1 - 850, z1 - 850]], p) {
                                continue;
                            }
                            for kind in ["card_table", "bench"] {
                                cases.push((
                                    kind,
                                    Site {
                                        room: Some((b, r)),
                                        at: p,
                                        yaw,
                                    },
                                ));
                            }
                        }
                    }
                }
            }
        }
    }
    let (mut bad, mut places) = (0, 0);
    for ((k, s), (wrong, ps)) in cases.iter().zip(all(&cases)) {
        places += ps.len();
        if !wrong.is_empty() {
            bad += 1;
            println!("BAD {k} {s:?}");
            for w in wrong {
                println!("   {w}");
            }
        }
    }
    println!(
        "SWEEP {} cases, {places} places, {bad} cases bad",
        cases.len()
    );
}
