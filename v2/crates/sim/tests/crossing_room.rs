//! A whole body's room on a crossing between two small surfaces (#8412): a thing with a lower floor and an upper one
//! 400 mm higher, 2 m apart, joined by a flight. With nothing in the way the flight is crossed, read either way. A
//! soffit over its middle, a post beside its middle and a table across its middle each leave both ends standing
//! clear, so the building read as the towns read it today ([`Building::read_sized`]) still offers the flight; read
//! with the room check ([`Building::read_with_room`]) it is refused `link-no-room`, and so is its return, which is
//! the same link. No town reads buildings that way yet: what carries a crossing is told from what stands in its way
//! by one rule (`sim::links::swept::tops_out`), which Eden's coarse flight boxes do not all meet.

use sim::ground::HUMAN_RADIUS;
use sim::links::{Building, Kind};

/// The pair of floors and their flight, with `solids` rows (`[x, z, half x, half z, yaw, y0, y1]`, mm).
fn pair(solids: &str) -> String {
    format!(
        r#"{{
  "format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-pair@1", "hash": "aa", "name": "core:pair", "form": "point"}}],
  "things": [
    {{"id": "e_pair", "def": "core-pair@1", "ref": "core-pair@1", "parent": null, "pose": [20000, 0, 0, 0],
     "world": [20000, 0, 0, 0], "scale_ppm": 1000000, "name": "test-pair",
     "floors": [{{"level": 0, "y": 1000, "polygon": [[-3000, -1500], [0, -1500], [0, 1500], [-3000, 1500]]}},
                {{"level": 1, "y": 1400, "polygon": [[2000, -1500], [5000, -1500], [5000, 1500], [2000, 1500]]}}],
     "stairs": [{{"id": "flight", "kind": "stairs", "from": 0, "to": 1, "path": [[0, 0], [2000, 0]], "width": 1100, "y0": 1000, "y1": 1400}}],
     "solids": [{solids}]}}
  ],
  "doors": [],
  "places": [],
  "ground": {{"tileM": 2, "tiles": [{{"tx": 0, "tz": 0, "heights": "AAAAAOgDAADQBwAAAAAAAOgDAADQBwAADP7///QBAADcBQAA", "classes": "AAECAw=="}}]}},
  "bake": {{"things": 1, "doors": 0, "rooms": 0, "floors": 2, "floor surfaces": 2, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 1}},
  "byRef": {{"core-pair@1": 1}}
}}"#
    )
}

/// The flight's `blocked` and line length, read as today and read with the room check.
fn flight(solids: &str) -> [(Option<&'static str>, usize); 2] {
    let im = import_eden::load(&pair(solids)).expect("loads");
    let thing = im.nodes["e_pair"];
    let of = |b: Building| {
        let l = b
            .links
            .iter()
            .find(|l| l.kind == Kind::Stairs)
            .expect("the flight")
            .clone();
        assert!(
            l.blocked.is_some() || l.ends.iter().all(Option::is_some),
            "a flight that is crossed has both its ends"
        );
        if l.blocked.is_none() {
            // Level along each floor's edge band, rising 400 mm over the 2 m between the floors.
            let at = |k: usize| [l.line[k].x / 1000, l.line[k].y / 1000, l.line[k].z / 1000];
            assert_eq!(
                (l.line.len(), at(1), at(2)),
                (4, [0, 1000, 0], [2000, 1400, 0]),
                "the flight's line: {:?}",
                l.line
            );
        }
        (l.blocked, l.line.len())
    };
    [
        of(Building::read_sized(&im.tree, thing, None, HUMAN_RADIUS).expect("reads")),
        of(Building::read_with_room(&im.tree, thing, None, HUMAN_RADIUS).expect("reads")),
    ]
}

#[test]
fn an_open_flight_between_two_small_surfaces_is_crossed_either_way() {
    // Nothing near; then each of the refused cases below moved just out of the body's way: the soffit where the
    // head only reaches it as the body leaves it (3108 mm), the post's face 342 mm from the line, and a kerb across
    // the line whose top is 220 mm over the feet where the body first reaches it (1348 mm).
    for solids in [
        "",
        "[1000, 0, 200, 600, 0, 3108, 3200]",
        "[1000, 392, 50, 50, 0, 1000, 3500]",
        "[1000, 0, 20, 600, 0, 1000, 1348]",
        // A kerb the line comes out on top of (a step below its top where the feet pass over it) is stepped onto,
        // as a flight's own body is climbed: the rule's stated limit, a riser of up to 220 mm more than a tread.
        "[1000, 0, 20, 600, 0, 1000, 1420]",
        "[1000, 0, 200, 600, 0, 3108, 3200], [1000, 392, 50, 50, 0, 1000, 3500], \
         [1000, -392, 50, 50, 0, 1000, 3500], [1000, 0, 20, 600, 0, 1000, 1348]",
    ] {
        let [today, room] = flight(solids);
        assert_eq!(today.0, None, "crossed today");
        assert_eq!(room, today, "and with the room check, the same line");
    }
}

#[test]
fn a_soffit_a_post_and_a_table_over_the_middle_refuse_the_flight_though_its_ends_are_clear() {
    for (what, solids) in [
        // 1900 mm over the lower floor, over the flight's middle: the head, 2000 up there, meets it.
        ("a low soffit", "[1000, 0, 200, 600, 0, 2900, 3000]"),
        // The same 8 mm under where the head clears it.
        (
            "a soffit just too low",
            "[1000, 0, 200, 600, 0, 3100, 3200]",
        ),
        // Its near face 338 mm from the line: inside a standard body's 340.
        ("a post beside it", "[1000, 388, 50, 50, 0, 1000, 3500]"),
        // 750 mm high across the line.
        ("a table across it", "[1000, 0, 100, 600, 0, 1000, 1950]"),
        // A kerb whose top stands more than a step over the feet even where they pass over it (1204 mm there).
        ("a kerb too high", "[1000, 0, 20, 600, 0, 1000, 1430]"),
    ] {
        let [today, room] = flight(solids);
        assert_eq!(
            today.0, None,
            "{what}: both ends stand clear, crossed today"
        );
        assert_eq!(
            room,
            (Some("link-no-room"), 0),
            "{what}: no room for a whole body"
        );
    }
}
