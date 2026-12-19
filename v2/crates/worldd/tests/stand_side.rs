//! #8754: a place by a doorway is used from its own side of the door. A card table pushed into a hall and set down
//! inside its front door had one stand point beyond the wall, in the doorway's clearance, where no body stands; with
//! nothing clear within a reach of that point it was kept, and a join of the free seat from outside was refused
//! `souls:no-way` ("no place to stand within 300 mm").
//!
//! N2's test world (`testworld::generate`) with one thing more, the library's card table or bench
//! (`content/kinds`), set down by a door: both sides of a door, outside doors and doors between rooms of one floor,
//! turned several ways, registered on one thread and again on eight. Each place, as a start registers it and as a set-down has it follow the thing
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

/// A bed: its headboard alone is solid, its mattress is not (#8794).
const BED: &str = r#"[[0,-1030,735,20,0,240,960,0,0]]"#;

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

/// Whether the point is in the outline (even-odd).
fn inside(ring: &[[i64; 2]], [x, z]: [i64; 2]) -> bool {
    let crossed = |k: &usize| {
        let ([ax, az], [bx, bz]) = (ring[*k], ring[(k + 1) % ring.len()]);
        (az > z) != (bz > z) && ((x - ax) * (bz - az) < (z - az) * (bx - ax)) == (bz > az)
    };
    (0..ring.len()).filter(crossed).count() % 2 == 1
}

/// What is wrong with each place of `kind` set down at `site`, with every place of it.
fn judged(kind: &str, site: Site) -> (Vec<String>, Vec<PlaceAt>) {
    let (file, solids) = match kind {
        "card_table" => ("games/card_table", TABLE),
        "bed" => ("rest/bed", BED),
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
    let (places, ..) = worldd::places::register_on(&mut town, &kinds, 1);
    // Registered again, on more threads: the same points, as after a restart and in a replay.
    let (again, ..) = worldd::places::register_on(&mut town, &kinds, 8);
    assert_eq!(places, again, "{kind} {site:?}");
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
        // The bed's stand points are 675 mm from where the body lies, its mattress no solid: nobody stands in it.
        if kind == "bed" && sim::spots::flat(to, p.point) < 674_000 {
            say("in the bed");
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
            say(&format!("a walk from outside is refused: {e}"));
        }
    }
    (wrong, places)
}

/// Every case, each in its own world, a few at a time.
fn all(cases: &[(&'static str, Site)]) -> Vec<(Vec<String>, Vec<PlaceAt>)> {
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get().min(6));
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

/// The named cases, each with every fault found.
fn none_wrong(cases: &[(&'static str, Site)]) {
    let found = all(cases);
    let wrong: Vec<_> = found.iter().flat_map(|(w, _)| w.clone()).collect();
    for ((kind, site), (_, places)) in cases.iter().zip(&found) {
        assert!(!places.is_empty(), "{kind} {site:?} offers no place");
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

const fn indoors(building: &'static str, room: &'static str, at: [i64; 2], yaw: i64) -> Site {
    Site {
        room: Some((building, room)),
        at,
        yaw,
    }
}

/// The rehearsal's table (#8646, step 31): 1.0 m inside the wall and 1.4 m to the side of the door, turned as its
/// pusher left it. One seat's stand point was beyond the wall.
#[test]
fn a_table_set_down_inside_a_door_is_joined_from_its_own_side() {
    none_wrong(&[(
        "card_table",
        indoors("hall", "hall", [-1_411, 18_996], 79_100),
    )]);
}

/// The same holds for a bench: in the doorway itself, in the corner by an outside door, and by a door between two rooms.
#[test]
fn a_bench_set_down_by_a_door_is_sat_on_from_its_own_side() {
    none_wrong(&[
        ("bench", indoors("hall", "hall", [0, 20_000], 79_100)),
        (
            "bench",
            indoors("building", "r0a", [-6_411, -4_900], 200_000),
        ),
        (
            "bench",
            indoors("building", "r0a", [-3_100, -2_100], 135_000),
        ),
        ("bench", indoors("building", "r0c", [1_900, 3_900], 135_000)),
    ]);
}

/// A door between two rooms of one floor, in a building turned 33 degrees: from either side of it, no stand point is
/// in the room beyond.
#[test]
fn a_table_by_a_door_between_two_rooms_is_joined_from_its_own_room() {
    none_wrong(&[
        (
            "card_table",
            indoors("building", "r0a", [-3_500, -2_100], 79_100),
        ),
        (
            "card_table",
            indoors("building", "r0b", [-500, -1_589], 135_000),
        ),
        (
            "card_table",
            indoors("building", "r0b", [-500, -3_900], 200_000),
        ),
        (
            "card_table",
            indoors("building", "r0c", [1_500, 3_900], 79_100),
        ),
        (
            "card_table",
            indoors("building", "r0d", [4_100, -1_589], 200_000),
        ),
    ]);
}

/// By an outside door, on either side of it: no stand point in its clearance, on a floor level with the ground beyond,
/// in the doorway itself, and in a corner with another door near.
#[test]
fn a_table_by_an_outside_door_leaves_its_doorway_clear() {
    let outdoors = |at, yaw| Site {
        room: None,
        at,
        yaw,
    };
    none_wrong(&[
        (
            "card_table",
            indoors("building", "r0a", [-5_000, -5_900], 200_000),
        ),
        (
            "card_table",
            indoors("building", "r0a", [-6_411, -4_500], 135_000),
        ),
        (
            "card_table",
            indoors("building", "r0a", [-4_100, -4_900], 135_000),
        ),
        (
            "card_table",
            indoors("building", "r0d", [6_900, 900], 79_100),
        ),
        ("card_table", outdoors([1_411, 40_800], 200_000)),
        ("card_table", outdoors([16_200, 73_411], 200_000)),
    ]);
}
