//! #5603: other code that looked up the open ground for a point in one 16 m square only, checked on and beside the
//! squares' lines on every side, above and below zero. Each place's verdict is in its test's comment.
//!
//! From `v2/`: `cargo test -p sim --test ground_lines -- --nocapture`.

mod common;

use std::collections::BTreeMap;

use common::town_of;
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Quat, Vec3};
use replica::world_model::Audience;
use sim::ground::scene::F_TILES;
use sim::ground::sizes::change_size;
use sim::walk::town::Town;

const M: i64 = 1_000_000;
/// Off a line, µm: 1 mm, the two ends of the map's rounding (half a millimetre) and 1 µm either side of it, and on it.
const OFFS: [i64; 11] = [-1_000, -999, -501, -500, -1, 0, 1, 499, 500, 999, 1_000];

fn empty() -> import_eden::Import {
    empty_with("")
}

/// The empty template with `things` (the JSON of its kinds and things, after the opening bracket of each: `[]` when
/// empty).
fn empty_with(things: &str) -> import_eden::Import {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read_to_string(format!("{root}/worlds/templates/empty/facts.json"))
        .expect("the empty template's facts");
    let text = if things.is_empty() {
        text
    } else {
        assert_eq!(text.matches(r#""kinds":[],"things":[]"#).count(), 1);
        text.replace(r#""kinds":[],"things":[]"#, things)
    };
    import_eden::load(&text).expect("the empty template loads")
}

/// The empty template with its terrain tile at (1, 0) (x 64 to 128 m, z 0 to 64 m) rising 1 m over its first metre in
/// x and level after (as `square_boundary`'s): square (4, 0) has no ground on the line x = 64 m, square (3, 0) has, up
/// to the line.
fn steep_past_64() -> import_eden::Import {
    steep_with("", 1)
}

/// [`steep_past_64`] with `things`, as [`empty_with`], its steep band `metres` wide (each metre rising 1 m).
fn steep_with(things: &str, metres: usize) -> import_eden::Import {
    let mut im = empty_with(things);
    let (t, _) = town_of(empty_with(things), b"steep");
    let ground = im.nodes["ground"];
    let Value::Array(mut rows) = im
        .tree
        .node(im.tree.handle(ground).unwrap())
        .unwrap()
        .fields()[&F_TILES]
        .clone()
    else {
        panic!("the tiles")
    };
    let row = rows
        .iter_mut()
        .find(|r| matches!(r, Value::Array(r) if r[0] == Value::Uint(1) && r[1] == Value::Uint(0)))
        .expect("the tile at 1, 0");
    let Value::Array(cells) = row else {
        unreachable!()
    };
    let Value::Bytes(h) = &mut cells[2] else {
        panic!("its heights")
    };
    let w = (h.len() / 4).isqrt();
    for j in 0..w {
        for i in 1..w {
            let y = 1_000 * i.min(metres) as i32;
            h[4 * (j * w + i)..4 * (j * w + i + 1)].copy_from_slice(&y.to_le_bytes());
        }
    }
    let e = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::World,
            actor: Actor::World,
            audience: Audience::Everyone,
            node: ground,
        },
        body: EffectBody::Changes(vec![ChangeRec {
            change: Change::Set {
                node: ground,
                field: F_TILES,
                to: Value::Array(rows),
                by: None,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let part = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    im.tree
        .commit(&t.doors.header, &Part::read(&part).unwrap(), &im.rules)
        .expect("the heights set");
    im
}

/// Points on and beside the squares' lines of the empty template, `d` µm past each: the ground's near edges (−128 m,
/// whose squares hold their line), a line below zero (−16 m), zero, a line above it (+16 m) and the far edges
/// (+128 m), in x, in z and at the corner where both meet. The other coordinate is 5.3 m into a square.
fn line_points(d: i64) -> Vec<(String, Vec3)> {
    let off = 5_300_000;
    let mut out = Vec::new();
    for line in [-128, -16, 0, 16, 128] {
        let l = line * M + d;
        out.push((format!("x = {line} m {d:+} µm"), Vec3::new(l, 0, off)));
        out.push((format!("z = {line} m {d:+} µm"), Vec3::new(-off, 0, l)));
        out.push((format!("corner {line} m {d:+} µm"), Vec3::new(l, 0, l)));
    }
    out
}

/// Whether the mover places a body of today's size at `at` on the open ground: where a body can stand.
fn stands(t: &Town, at: Vec3) -> bool {
    let g = t.ground;
    t.surfaces[&g]
        .place(
            common::id(1),
            Frame {
                node: g,
                slot: None,
            },
            at,
            Quat::IDENTITY,
        )
        .is_ok()
}

/// `sim/src/ground/sizes.rs`: SHOWN, fixed. A size change on the open ground looked for the body in one square, the
/// one its position truncated to the millimetre falls in. Below zero that is the square after the body's own for every
/// point less than 1 mm before a line (−0.3 mm is truncated to 0), and on a line it is only the square beyond it: a
/// body standing there was refused `size-would-not-fit` and kept its size. Now the body's own square is taken to the
/// micrometre, and on a line the squares before it too, as the mover stands it. Where no body stands (past the ground's
/// far edges, on the steep cells) the size change's own cut, which reads no terrain, may still accept: no body is there
/// to change, so only a body standing and refused is wrong.
#[test]
fn a_size_change_on_the_open_ground_finds_the_body_on_and_beside_every_line() {
    let (flat, _) = town_of(empty(), b"lines-flat");
    let (steep, _) = town_of(steep_past_64(), b"lines-steep");
    let mut wrong = Vec::new();
    let mut n = 0;
    for d in OFFS {
        let mut pts: Vec<(&Town, String, Vec3)> = line_points(d)
            .into_iter()
            .map(|(name, p)| (&flat, name, p))
            .collect();
        // The inner line x = 64 m where only the square before it has ground.
        pts.push((
            &steep,
            format!("x = 64 m, steep past it, {d:+} µm"),
            Vec3::new(64 * M + d, 0, 5_300_000),
        ));
        for (t, name, at) in pts {
            let want = stands(t, at);
            for to in [Size::Small, Size::Standard] {
                let mut build = Build::STANDARD;
                let got = change_size(
                    &t.tree,
                    t.ground,
                    t.ground,
                    common::id(2),
                    at,
                    &mut build,
                    to,
                );
                n += usize::from(want);
                if want && got.is_err() {
                    wrong.push(format!(
                        "{name} to {}: stands {want}, size change {:?}",
                        to.name(),
                        got.map_err(|e| (e.name, e.detail))
                    ));
                }
            }
        }
    }
    println!("{n} size changes checked");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The map's tolerance for a point at a piece's edge, as `sim::walk::town`'s `AT_EDGE` (20 mm): the same lookup finds
/// a walk's start and the spot a birth is judged sealed off by.
const AT_EDGE: i64 = 20;

/// `sealed_on` in `sim/src/walk/town.rs`: RULED OUT for every point the mover stands a body on, as far as this run
/// reaches. A birth is placed only where the mover's surface stands the body (`place_built`), and is then refused only
/// when the map finds the spot sealed off; where the map finds no spot it answers "not sealed". The map and the
/// surfaces come from one cut (the open ground's squares and every floor of every building the map reads), the
/// surfaces hold dry ground only, and the map's lookup (`spot_near`, the one a walk starts from) rounds a point by at
/// most half a millimetre and then takes the nearest piece within 20 mm in the point's squares, on a line in each
/// square that shares it (#5594). So every point the mover accepts has a spot where a walk starts: checked here at
/// every corner of every piece of every surface, ±1 µm to ±1 mm in x and z, and on and beside every line, on the empty
/// template, the steep line of `steep_past_64` and the test world's storeyed building (stairs, doorways, its floors).
/// "Not sealed" with no spot is reached only where no entry is known or the map has no dry ground at the entry: on
/// purpose, "never sealed when unknown".
#[test]
fn every_point_a_birth_may_stand_a_body_on_has_a_spot_a_walk_starts_from() {
    let mut wrong = Vec::new();
    let (mut checked, mut stood) = (0usize, 0usize);
    let towns = [
        ("empty", town_of(empty(), b"lines-births").0),
        ("steep", town_of(steep_past_64(), b"lines-births-steep").0),
        ("test world", common::town(b"lines-births-world").0),
    ];
    let um = [
        -1_000, -999, -501, -500, -1, 0, 1, 499, 500, 501, 999, 1_000,
    ];
    for (name, t) in &towns {
        for (&node, s) in &t.surfaces {
            let mut pts: Vec<Vec3> = Vec::new();
            for pc in s.pieces() {
                for v in &pc.vertices {
                    for dx in um {
                        for dz in um {
                            pts.push(Vec3::new(
                                i64::from(v[0]) * 1000 + dx,
                                i64::from(v[1]) * 1000,
                                i64::from(v[2]) * 1000 + dz,
                            ));
                        }
                    }
                }
            }
            if node == t.ground {
                for d in um {
                    pts.extend(line_points(d).into_iter().map(|(_, p)| p));
                    pts.push(Vec3::new(64 * M + d, 0, 5_300_000));
                }
            }
            for at in pts {
                checked += 1;
                let placed = s.place_built(
                    common::id(3),
                    Frame { node, slot: None },
                    at,
                    Quat::IDENTITY,
                    Build::STANDARD,
                );
                let Ok(body) = placed else { continue };
                stood += 1;
                let p = Vec3::new(at.x, body.pose.position.y, at.z);
                if t.map.spot_near(node, p, AT_EDGE).is_none() {
                    wrong.push(format!("{name}: {node:?} at {at:?}"));
                }
            }
        }
    }
    println!(
        "{checked} points, {stood} stand a body, {} with no spot",
        wrong.len()
    );
    assert!(stood > 0);
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A hall 6 m square (`short_floor`'s, its floor flush with its walls) at (`x`, 0, `z`) mm turned `yaw` millidegrees,
/// walled all round, whose south wall, at z = 3 m to 3.1 m in its own frame, has a 1 m doorway to the open ground in its
/// middle: its only way out.
fn hall(x: i64, z: i64, yaw: i64) -> String {
    r#""kinds":[{"ref": "core-hall@1", "hash": "aa", "name": "core:hall", "form": "point"}],"things":[
    {"id": "e_hall", "def": "core-hall@1", "ref": "core-hall@1", "parent": null, "pose": [X, 0, Z, YAW],
     "world": [X, 0, Z, YAW], "scale_ppm": 1000000, "name": "test-hall",
     "floors": [{"level": 0, "y": 0, "polygon": [[-3000, -3000], [3000, -3000], [3000, 3000], [-3000, 3000]]}],
     "rooms": [{"id": "hall", "name": "Hall", "floor": 0, "pose": [0, 0, 0, 0], "height": 2400,
                "polygon": [[-3000, -3000], [3000, -3000], [3000, 3000], [-3000, 3000]]}],
     "openings": [{"id": "door", "kind": "door", "at": [0, 3050], "yaw": 0, "width": 1000, "height": 2100, "sill": 0,
                   "level": 0, "from": "hall", "fromWall": true, "state": "always", "inRoom": [0, 0, 3050, 0]}],
     "solids": [[-1750, 3050, 1250, 50, 0, 0, 2400, 5, 0], [1750, 3050, 1250, 50, 0, 0, 2400, 5, 0],
                [0, -3050, 3100, 50, 0, 0, 2400, 5, 0], [-3050, 0, 50, 3100, 0, 0, 2400, 5, 0],
                [3050, 0, 50, 3100, 0, 0, 2400, 5, 0]]}]"#
        .replace("X", &x.to_string())
        .replace("Z", &z.to_string())
        .replace("YAW", &yaw.to_string())
}

/// The hall's doorway in `t`: its end on the open ground (µm), whether every end of a link the map read was met on a
/// piece, and whether a walk from the hall's middle reaches the open ground at `out` (µm) and comes back.
fn door_out(
    t: &Town,
    nodes: &BTreeMap<String, replica::ids::Id>,
    out: Vec3,
) -> (Option<(Vec3, Vec3)>, bool, bool) {
    let (hall, floor, g) = (nodes["e_hall"], nodes["e_hall/floor-0"], t.ground);
    let door = t
        .buildings
        .iter()
        .find(|b| b.thing == hall)
        .and_then(|b| b.links.iter().find(|l| l.kind == sim::links::Kind::Doorway))
        .expect("the doorway");
    let end = door
        .ends
        .iter()
        .flatten()
        .find(|e| e.floor == g)
        .map(|e| (e.a, e.b));
    let met = t.map.meets_elsewhere == 0;
    let (Some(a), Some(b)) = (
        t.map.spot_near(floor, Vec3::ZERO, AT_EDGE),
        t.map.spot_near(g, out, AT_EDGE),
    ) else {
        return (end, met, false);
    };
    (
        end,
        met,
        t.map.may_reach(a.piece, b.piece) && t.map.may_reach(b.piece, a.piece),
    )
}

/// How far the hall's doorway's end on the open ground lies from the hall's middle, mm: 3491 out along the way it faces
/// (its wall's outer face grown by the clearance), read from a run.
const DOOR_OUT: i64 = 3_491;

/// `end_portals` in `sim/src/routes/mod.rs`: SHOWN, fixed, on flat ground and on the steep line. A doorway's end on the
/// open ground lying on a square's line was met only in the square beyond the line; where that square has no ground
/// at it, the end had no portal (counted in `meets_elsewhere`) and the doorway led nowhere from the open ground. On
/// main 7 of these 38 halls were sealed: the 6 on flat ground whose doorway faces −x or −z with its end exactly on the
/// line at −16 m, 0 or +16 m (the square beyond, the hall's own, met no piece at the end;
/// [`a_hall_on_flat_ground_facing_back_onto_a_line_leads_out`]), and the hall facing −x onto x = 64 m of
/// `steep_past_64`. Now, when the square beyond has no ground at it, the end is met in the square before. Checked: the
/// end on a line and 1 mm either side, facing each way, on lines below zero, at zero and above it, on flat ground and
/// on the steep line: every one leads out and every end is met.
#[test]
fn a_doorways_end_on_a_squares_line_leads_out() {
    let mut wrong = Vec::new();
    let mut n = 0;
    let mut check =
        |name: String, t: &Town, nodes: &BTreeMap<String, replica::ids::Id>, outside: Vec3| {
            let (end, met, reach) = door_out(t, nodes, outside);
            n += 1;
            println!("{name}: end {end:?}, every end met {met}, leads out {reach}");
            if end.is_none() || !met || !reach {
                wrong.push(format!(
                    "{name}: end {end:?}, every end met {met}, leads out {reach}"
                ));
            }
        };
    // (yaw, whether the doorway faces along x, which way along it)
    for (yaw, along_x, out) in [
        (0, false, 1),
        (90_000, true, 1),
        (180_000, false, -1),
        (270_000, true, -1),
    ] {
        for line in [-16_000, 0, 16_000] {
            for d in [-1, 0, 1] {
                let c = line + d - out * DOOR_OUT;
                let (x, z) = if along_x { (c, 5_300) } else { (5_300, c) };
                let (t, nodes) = town_of(empty_with(&hall(x, z, yaw)), b"lines-door");
                let far = (line + out * 5_000) * 1000;
                let outside = if along_x {
                    Vec3::new(far, 0, 5_300_000)
                } else {
                    Vec3::new(5_300_000, 0, far)
                };
                check(
                    format!("yaw {yaw}, line {line} mm {d:+} mm"),
                    &t,
                    &nodes,
                    outside,
                );
            }
        }
    }
    for d in [-1, 0] {
        let (t, nodes) = town_of(
            steep_with(&hall(64_000 + d + DOOR_OUT, 5_300, 270_000), 1),
            b"lines-door-steep",
        );
        let g = t.ground;
        // The line is where the ground ends: square 4 has none on it, square 3 has.
        assert!(
            t.map
                .spot(g, Vec3::new(64 * M + 1_000, 0, 5_141_000))
                .is_none()
        );
        assert!(
            t.map
                .spot(g, Vec3::new(64 * M - 1_000, 0, 5_141_000))
                .is_some()
        );
        check(
            format!("steep past 64 m, facing -x, {d:+} mm"),
            &t,
            &nodes,
            Vec3::new(59 * M, 0, 5_300_000),
        );
    }
    println!("{n} doorways");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The flat-ground fault alone (#6014's review): a hall on the empty template whose doorway faces −x or −z with its end
/// exactly on the line at −16 m, 0 or +16 m. On main all 6 were sealed: the end met nowhere (`meets_elsewhere` 1) and
/// no walk from the hall reached the open ground. Now each leads out.
#[test]
fn a_hall_on_flat_ground_facing_back_onto_a_line_leads_out() {
    for (yaw, along_x) in [(180_000, false), (270_000, true)] {
        for line in [-16_000, 0, 16_000] {
            let c = line + DOOR_OUT;
            let (x, z) = if along_x { (c, 5_300) } else { (5_300, c) };
            let (t, nodes) = town_of(empty_with(&hall(x, z, yaw)), b"lines-door-flat");
            let far = (line - 5_000) * 1000;
            let outside = if along_x {
                Vec3::new(far, 0, 5_300_000)
            } else {
                Vec3::new(5_300_000, 0, far)
            };
            let (end, met, reach) = door_out(&t, &nodes, outside);
            assert!(
                end.is_some() && met && reach,
                "yaw {yaw}, line {line} mm: end {end:?}, every end met {met}, leads out {reach}"
            );
        }
    }
}

/// A deck 530 mm up, 4 m square (`stair_foot`'s), its middle at (`x`, 0, `z`) mm turned `yaw` millidegrees, with a
/// flight of `kind` (`stairs` or `ladder`) from the open ground up to it whose foot is 4 m from the deck's middle along
/// the deck's own x: its lower floor has no surface, so the foot is looked for on the open ground, up to 1 m out.
fn deck(x: i64, z: i64, yaw: i64, kind: &str) -> String {
    r#""kinds":[{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"}],"things":[
    {"id": "e_deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [X, 0, Z, YAW],
     "world": [X, 0, Z, YAW], "scale_ppm": 1000000, "name": "test-deck",
     "floors": [{"level": 1, "y": 530, "polygon": [[-2000, -2000], [2000, -2000], [2000, 2000], [-2000, 2000]]}],
     "stairs": [{"id": "steps", "kind": "KIND", "from": 0, "to": 1, "path": [[4000, 0], [2000, 0]], "width": 1200, "y0": 0, "y1": 530}]}]"#
        .replace("X", &x.to_string())
        .replace("Z", &z.to_string())
        .replace("YAW", &yaw.to_string())
        .replace("KIND", kind)
}

/// The deck's flight in `t`: what it is, whether every end of a link the map read was met on a piece, and whether a
/// walk from the deck reaches the open ground at `out` (µm) and comes back.
fn flight_out(
    t: &Town,
    nodes: &BTreeMap<String, replica::ids::Id>,
    out: Vec3,
) -> (String, bool, bool) {
    let g = t.ground;
    let flight = t
        .buildings
        .iter()
        .find(|b| b.thing == nodes["e_deck"])
        .and_then(|b| {
            b.links
                .iter()
                .find(|l| !matches!(l.kind, sim::links::Kind::Doorway | sim::links::Kind::Step))
        })
        .expect("the flight");
    let foot = flight.ends[0].map(|e| e.middle());
    let what = format!(
        "{:?}, foot {foot:?}, blocked {:?}",
        flight.kind, flight.blocked
    );
    let met = t.map.meets_elsewhere == 0;
    let (Some(top), true) = (flight.ends[1], flight.blocked.is_none()) else {
        return (what, met, false);
    };
    let (Some(a), Some(b)) = (
        t.map.spot_near(top.floor, top.middle(), AT_EDGE),
        t.map.spot_near(g, out, AT_EDGE),
    ) else {
        return (what, met, false);
    };
    (
        what,
        met,
        t.map.may_reach(a.piece, b.piece) && t.map.may_reach(b.piece, a.piece),
    )
}

/// The foot of a flight whose lower floor has no surface, `sim/src/links/mod.rs` (#5603's line 934): SHOWN, fixed. The
/// foot was looked for every 10 mm out along the flight, up to 1 m, in one square only, within the map's 60 mm: ground
/// just across a line, within 60 mm of the last point, was missed, the foot left where the flight starts, off the
/// ground, and the flight met nothing there (counted in `meets_elsewhere`): a deck whose stair or ladder starts 1.03 m
/// up a 2 m steep band past the line x = 64 m was cut off. Now, when no point meets the ground in its own square, the
/// squares round each point are looked in too; a foot found in its own square is where it was. Checked: stairs and
/// ladders, their foot on a line and 1 mm either side, facing each way, on lines below zero, at zero and above it, on
/// flat ground (unchanged), and the steep band.
#[test]
fn a_flights_foot_beside_a_squares_line_is_found() {
    let mut wrong = Vec::new();
    let mut n = 0;
    let mut check =
        |name: String, t: &Town, nodes: &BTreeMap<String, replica::ids::Id>, out: Vec3| {
            let (what, met, reach) = flight_out(t, nodes, out);
            n += 1;
            println!("{name}: {what}, every end met {met}, leads out {reach}");
            if !met || !reach {
                wrong.push(format!(
                    "{name}: {what}, every end met {met}, leads out {reach}"
                ));
            }
        };
    for kind in ["stairs", "ladder"] {
        // (yaw, the foot's way from the deck's middle in x and z)
        for (yaw, (fx, fz)) in [
            (0, (1, 0)),
            (90_000, (0, -1)),
            (180_000, (-1, 0)),
            (270_000, (0, 1)),
        ] {
            for line in [-16_000, 0, 16_000] {
                for d in [-1, 0, 1] {
                    let foot = |f: i64| if f == 0 { 5_300 } else { line + d };
                    let (x, z) = (foot(fx) - 4_000 * fx, foot(fz) - 4_000 * fz);
                    let (t, nodes) = town_of(empty_with(&deck(x, z, yaw, kind)), b"lines-flight");
                    let out = |f: i64| {
                        if f == 0 {
                            5_300_000
                        } else {
                            (line + 5_000 * f) * 1000
                        }
                    };
                    check(
                        format!("{kind}, yaw {yaw}, line {line} mm {d:+} mm"),
                        &t,
                        &nodes,
                        Vec3::new(out(fx), 0, out(fz)),
                    );
                }
            }
        }
        // Facing −x, its foot 1.03 m past the line x = 64 m, on a band 2 m wide too steep to stand on.
        let (t, nodes) = town_of(
            steep_with(&deck(65_030 + 4_000, 5_300, 180_000, kind), 2),
            b"lines-flight-steep",
        );
        let g = t.ground;
        assert!(t.map.spot(g, Vec3::new(65_030_000, 0, 5_300_000)).is_none());
        check(
            format!("{kind}, steep band past 64 m"),
            &t,
            &nodes,
            Vec3::new(59 * M, 0, 5_300_000),
        );
    }
    println!("{n} flights");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// A ladder narrower than a body's clearance (600 mm: its ends are single points) whose foot is exactly on the line
/// x = 64 m, the ground past it a 2 m steep band: the foot's one point lies on square 4's near line, where only square
/// 3 has ground, and is met there (`end_portals`). Fails if a single-point end is taken for a part that only touches
/// the line (fb3e22734): met nowhere, the deck cut off.
#[test]
fn a_narrow_ladders_point_foot_on_a_steep_line_is_met() {
    let ladder =
        deck(64_000 - 4_000, 5_300, 0, "ladder").replace(r#""width": 1200"#, r#""width": 600"#);
    let (t, nodes) = town_of(steep_with(&ladder, 2), b"lines-ladder-point");
    let foot = t
        .buildings
        .iter()
        .find(|b| b.thing == nodes["e_deck"])
        .and_then(|b| b.links.iter().find(|l| l.kind == sim::links::Kind::Ladder))
        .and_then(|l| l.ends[0])
        .expect("the ladder's foot");
    assert_eq!(
        (foot.a, foot.a.x),
        (foot.b, 64 * M),
        "a single point on the line"
    );
    let (what, met, reach) = flight_out(&t, &nodes, Vec3::new(56 * M, 0, 5_300_000));
    assert!(
        met && reach,
        "{what}, every end met {met}, leads out {reach}"
    );
}

/// A fence 13 m long at (`x`, 0, `z`) mm turned `yaw` millidegrees, along its own x, 100 mm thick, with a 1 m gate in
/// its middle: a doorway the open ground holds both ends of, a link of the open ground itself.
fn fence(x: i64, z: i64, yaw: i64) -> String {
    r#""kinds":[{"ref": "core-fence@1", "hash": "aa", "name": "core:fence", "form": "point"}],"things":[
    {"id": "e_fence", "def": "core-fence@1", "ref": "core-fence@1", "parent": null, "pose": [X, 0, Z, YAW],
     "world": [X, 0, Z, YAW], "scale_ppm": 1000000, "name": "test-fence",
     "openings": [{"id": "gate", "kind": "door", "at": [0, 0], "yaw": 0, "width": 1000, "height": 2100, "sill": 0,
                   "level": 0, "fromWall": true, "state": "always"}],
     "solids": [[-3500, 0, 3000, 50, 0, 0, 2400, 5, 0], [3500, 0, 3000, 50, 0, 0, 2400, 5, 0]]}]"#
        .replace("X", &x.to_string())
        .replace("Z", &z.to_string())
        .replace("YAW", &yaw.to_string())
}

/// How far each end of the fence's gate on the open ground lies from the fence's middle line, mm, read from a run.
const GATE_OUT: i64 = 441;

/// Gates (`end_portals`, a link of the open ground itself): SHOWN, fixed by the same change as doorways. On main 12 of
/// these 72 gates had an end met nowhere (`meets_elsewhere` 1): facing each way, the gate whose middle is 441 mm past
/// the line at −16 m, 0 or +16 m, its near end exactly on the line. Now the fence's gate with one
/// end on a line and 1 mm either side, facing each way, on lines below zero, at zero and above it, has both ends, is
/// not blocked and every end is met on a piece. The steep case, an end on a line where the square beyond has no ground
/// at all, cannot be built for a gate: the square beyond holds the gate's own passage there, the open ground between
/// its posts, so with no ground in it the gate has no way through at all.
#[test]
fn a_gates_end_on_a_squares_line_is_met() {
    let mut wrong = Vec::new();
    let mut n = 0;
    // (yaw, whether the gate's way through is along x)
    for (yaw, along_x) in [
        (0, false),
        (90_000, true),
        (180_000, false),
        (270_000, true),
    ] {
        for line in [-16_000, 0, 16_000] {
            for d in [-1, 0, 1] {
                for side in [-1, 1] {
                    let c = line + d + side * GATE_OUT;
                    let (x, z) = if along_x { (c, 5_300) } else { (5_300, c) };
                    let (t, _) = town_of(empty_with(&fence(x, z, yaw)), b"lines-gate");
                    let gate = t
                        .buildings
                        .iter()
                        .find(|b| b.thing == t.ground)
                        .and_then(|b| b.links.first())
                        .cloned();
                    let ends = gate.as_ref().map(|g| g.ends.map(|e| e.map(|e| e.middle())));
                    let ok = gate
                        .as_ref()
                        .is_some_and(|g| g.blocked.is_none() && g.ends.iter().all(Option::is_some))
                        && t.map.meets_elsewhere == 0;
                    n += 1;
                    let name = format!("yaw {yaw}, line {line} mm {d:+} mm, end {side:+}");
                    println!("{name}: ends {ends:?}, met {ok}");
                    if !ok {
                        wrong.push(format!(
                            "{name}: {gate:?}, ends met elsewhere {}",
                            t.map.meets_elsewhere
                        ));
                    }
                }
            }
        }
    }
    println!("{n} gates");
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// Eden's map as these fixes leave it: its counts, the link ends met nowhere, and a hash of every link's kind, ends and
/// whether it is blocked. Printed only, to compare by hand with the same run on the code before (#5603's PR).
#[test]
#[ignore = "needs the exported Eden facts file: node v2/tools/import-eden/export/export.ts"]
fn eden_links_printed() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("the exported Eden facts");
    let (t, _) = town_of(import_eden::load(&text).expect("Eden loads"), b"lines-eden");
    let mut all = String::new();
    for b in &t.buildings {
        for l in &b.links {
            all.push_str(&format!(
                "{:?} {:?} {:?} {:?}\n",
                l.id, l.kind, l.ends, l.blocked
            ));
        }
    }
    println!(
        "Eden: pieces, portals, links {:?}; ends met elsewhere {}; links hash {}",
        t.map.counts(),
        t.map.meets_elsewhere,
        replica::encode::to_hex(&replica::ids::sha256(all.as_bytes()))
    );
}
