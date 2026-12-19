//! Traces for #8412: a standard body's whole path between Chiba's walking surfaces, read against Chiba's own solids
//! in Chiba's frame (`sim::links::swept`). Two readings: each crossing's line as it is read by its ends alone
//! (`Building::read_by_ends`), sampled every 10 mm and asked whole (the geometry), and a body walked by the engine's
//! runner in the town as it is read today, sampled every tick (the movement). Prints what each met. Holds: Chiba's
//! steps and the flights between its upper levels keep a body's room; exactly four of the five approaches to the first
//! upper level that have ends do not, each passing through a partition or the presenter's box, and are
//! `link-no-room`, and read with room every walk up and down takes the fifth and meets nothing (#8413); the test
//! world's stair and ladder keep theirs. The sweeps count, for a whole world, the crossings each reading offers.
//! Needs the Mars campus's exported facts, as `chiba.rs` does:
//! `cargo test -p sim --release --test chiba_crossings -- --ignored --nocapture`.

mod common;

use common::trace::{ROOM, Tally, along};
use common::{arrived, id, stand, walk};
use import_eden::{F_DEF, F_LEVEL, FLOOR, Import};
use replica::encode::Value;
use replica::ids::Id;
use replica::pose::Vec3;
use replica::tree::{Handle, Tree};
use replica::world_model::plain;
use sim::ground::scene::{Solid, solids_under, xform_to};
use sim::host::Runner;
use sim::links::swept::met;
use sim::links::{Kind, back};
use sim::routes::Map;
use sim::walk::node_of;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs

fn mars() -> Import {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/mars-two.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export the Mars campus's facts first");
    import_eden::load(&text).expect("the Mars campus loads")
}

fn chiba(im: &Import) -> (Id, BTreeMap<i64, Id>) {
    let t = &im.tree;
    let thing = im
        .nodes
        .values()
        .copied()
        .find(|&n| {
            t.handle(n).and_then(|h| t.node(h)).is_some_and(|n| {
                matches!(n.fields().get(&F_DEF), Some(Value::Bytes(d)) if d.starts_with(b"mars-fidelity-chiba@"))
            })
        })
        .expect("Chiba");
    let mut floors = BTreeMap::new();
    for &c in t.children(t.handle(thing).unwrap()).unwrap() {
        let n = t.node(c).unwrap();
        if plain(n.kind().as_str()) == FLOOR
            && let Some(Value::Uint(l)) = n.fields().get(&F_LEVEL)
        {
            floors.insert(*l as i64, n.id());
        }
    }
    (thing, floors)
}

/// What a node is, for a reader: its kind, its definition and where it stands in its parent, mm.
fn label(t: &Tree, h: Handle) -> String {
    let n = t.node(h).unwrap();
    let def = match n.fields().get(&F_DEF) {
        Some(Value::Bytes(d)) => String::from_utf8_lossy(d).into_owned(),
        _ => String::new(),
    };
    let at = n.place().map(|p| {
        format!(
            " at ({}, {}, {})",
            p.position.x / 1000,
            p.position.y / 1000,
            p.position.z / 1000
        )
    });
    format!(
        "{} {def}{}",
        plain(n.kind().as_str()),
        at.unwrap_or_default()
    )
}

/// Chiba's solids in Chiba's frame (µm), each with the child of Chiba it belongs to ("Chiba" for its own).
fn solids(t: &Tree, chiba: Handle) -> (Vec<String>, Vec<Solid>) {
    let (mut names, mut out) = (Vec::new(), Vec::new());
    let mut of_children = Vec::new();
    for &c in t.children(chiba).unwrap() {
        for s in solids_under(t, c, chiba).unwrap() {
            of_children.push((s.ring, s.y0, s.y1));
            names.push(label(t, c));
            out.push(s);
        }
    }
    for s in solids_under(t, chiba, chiba).unwrap() {
        if !of_children.contains(&(s.ring, s.y0, s.y1)) {
            names.push("Chiba".to_string());
            out.push(s);
        }
    }
    (names, out)
}

fn mm(p: Vec3) -> [i64; 3] {
    [p.x / 1000, p.y / 1000, p.z / 1000]
}

fn um(p: [i64; 3]) -> Vec3 {
    Vec3::new(p[0] * 1000, p[1] * 1000, p[2] * 1000)
}

fn nearest(map: &Map, node: Id, x: i64, z: i64) -> [i64; 3] {
    let (pieces, ..) = map.counts();
    (0..pieces as u32)
        .filter(|&q| map.patch_of(q).node == node)
        .flat_map(|q| map.standing(q))
        .min_by_key(|p| (p[0] - x).pow(2) + (p[2] - z).pow(2))
        .expect("a standing point")
}

#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn chiba_crossings_against_chibas_solids() {
    // Read by its crossings' ends, as worlds are while `links::WHOLE_BODY` is off: the walks go through what stands
    // in the approaches (printed). Read with room: every walk takes the one approach that is clear, and meets nothing.
    for room in [false, true] {
        println!(
            "\n==== the town read {} ====",
            if room { "with room" } else { "by ends" }
        );
        chiba_trace(room);
    }
}

/// Chiba's crossings against its solids, and the walks between its levels, in a town whose buildings are read with
/// the room check (`room`) or by their crossings' ends.
fn chiba_trace(room: bool) {
    let im = mars();
    let (thing, floors) = chiba(&im);
    let level: BTreeMap<Id, i64> = floors.iter().map(|(l, f)| (*f, *l)).collect();
    let ch = im.tree.handle(thing).unwrap();
    let (names, all) = solids(&im.tree, ch);
    println!("Chiba: {} floors, {} solids", floors.len(), all.len());
    let (mut t, _) = common::town_reading(im, b"souls/chiba-crossings/1", room);

    // 1. The geometry: every crossing of Chiba that is no doorway, as its ends alone read it (Chiba read by itself:
    // its steps to the open ground are not among them), its line sampled every 10 mm, and asked whole.
    let links: Vec<sim::links::Link> =
        sim::links::Building::read_by_ends(&t.tree, thing, None, sim::ground::HUMAN_RADIUS)
            .expect("Chiba reads")
            .links
            .into_iter()
            .filter(|l| l.kind != Kind::Doorway)
            .collect();
    println!(
        "\n== lines ({} crossings that are no doorway) ==",
        links.len()
    );
    let (mut steps_met, mut steps) = (0, 0);
    for (n, l) in links.iter().enumerate() {
        let tally = along(&l.line, &all);
        let whole: Vec<usize> = met(&l.line, &all, ROOM).iter().map(|m| m.solid).collect();
        assert_eq!(
            whole,
            tally.by.keys().copied().collect::<Vec<_>>(),
            "#{n}: the whole line meets what its samples meet"
        );
        if l.kind == Kind::Step {
            steps += 1;
            steps_met += usize::from(!whole.is_empty());
            if whole.is_empty() {
                continue;
            }
        }
        // Held: above the first upper level every flight keeps a body's room, clearance and all.
        let upper = l
            .ends
            .iter()
            .all(|e| e.is_some_and(|e| level.get(&e.floor).is_some_and(|l| *l >= 1)));
        assert!(
            !upper || whole.is_empty(),
            "#{n}: a flight between upper levels meets {whole:?}"
        );
        let ends: Vec<String> = l
            .ends
            .iter()
            .map(|e| match e {
                Some(e) => match level.get(&e.floor) {
                    Some(l) => format!("level {l} at {:?}", mm(e.middle())),
                    None => "the open ground".to_string(),
                },
                None => "none".to_string(),
            })
            .collect();
        println!(
            "#{n} {:?} width {} mm, blocked {:?}, ends [{}], line {:?}",
            l.kind,
            l.width / 1000,
            l.blocked,
            ends.join(" | "),
            l.line.iter().map(|p| mm(*p)).collect::<Vec<_>>()
        );
        tally.print(&names, &all, "samples");
    }
    println!("{steps} steps, {steps_met} of them meeting a solid (printed above); the rest clear");
    assert_eq!(steps_met, 0, "every step of Chiba keeps a body's room");

    // Read with the room check, exactly four of the first upper level's five approaches are refused, and the
    // fifth and every flight above them are kept.
    let roomy =
        sim::links::Building::read_with_room(&t.tree, thing, None, sim::ground::HUMAN_RADIUS)
            .expect("Chiba reads");
    let no_room: Vec<usize> = links
        .iter()
        .enumerate()
        .filter(|(_, l)| {
            roomy
                .link(l.id)
                .is_some_and(|r| r.blocked == Some("link-no-room"))
        })
        .map(|(n, _)| n)
        .collect();
    println!("read with the room check: no room on {no_room:?}");
    for n in &no_room {
        let l = &links[*n];
        let levels: Vec<i64> = l
            .ends
            .iter()
            .flatten()
            .filter_map(|e| level.get(&e.floor).copied())
            .collect();
        assert_eq!(
            (l.kind, levels),
            (Kind::Stairs, vec![0, 1]),
            "#{n} is an approach to the first upper level"
        );
    }
    assert_eq!(
        no_room.len(),
        4,
        "four of the five approaches that have ends"
    );
    // The town reads Chiba as it was asked to: with room, the same four are refused in it; by ends, none.
    if !room {
        let shut = (t.buildings.iter())
            .filter(|b| b.thing == thing)
            .flat_map(|b| &b.links)
            .filter(|l| l.blocked == Some("link-no-room"))
            .count();
        assert_eq!(
            shut, 0,
            "read by ends, the town refuses none of Chiba's crossings for room"
        );
    }
    if room {
        for n in &no_room {
            let refused = t
                .buildings
                .iter()
                .filter(|b| b.thing == thing)
                .filter_map(|b| b.link(links[*n].id))
                .all(|l| l.blocked == Some("link-no-room"));
            assert!(refused, "#{n} is refused in the town");
        }
    }

    // 2. The movement: a standard body walked by the runner between standing points, sampled every tick.
    let f0 = floors[&0];
    let f1 = floors[&1];
    let top = floors[floors.keys().max().unwrap()];
    let map = t.map.clone();
    // Each approach on the lower level, and the first upper level's end of the flight it leads to (x, z mm).
    let approaches = [
        ("south approach", [8_400, -3_200], [8_400, -304]),
        ("north approach", [8_400, 3_550], [8_400, 1_430]),
        ("central approach", [10_800, 225], [8_330, 225]),
    ];
    let mut who = 10;
    println!("\n== walks ==");
    for (goal_name, goal_node) in [("the first upper level", f1), ("the top level", top)] {
        for (name, from, to) in approaches {
            let start = nearest(&map, f0, from[0], from[1]);
            let goal = nearest(&map, goal_node, to[0], to[1]);
            who += 1;
            let mut on = stand(&t, id(who), f0, um(start));
            let mut c = Runner::new(TICK);
            for (dir, node, at, to) in [("up", goal_node, start, goal), ("back", f0, goal, start)] {
                let began = c.ended.get(&id(who)).map_or(0, |e| e.0);
                let legs = match walk(&mut c, &mut t, on, SPEED, node, um(to)) {
                    Ok(l) => l,
                    Err(e) => {
                        println!(
                            "{name} {dir}, {at:?} to {goal_name} {to:?}: refused {}: {}",
                            e.name, e.detail
                        );
                        assert!(
                            !room,
                            "{name} {dir}: read with room, {goal_name} is reached"
                        );
                        break;
                    }
                };
                if room {
                    assert!(
                        legs.iter()
                            .filter_map(|l| l.link)
                            .all(|k| no_room.iter().all(|n| links[*n].id != k)),
                        "{name} {dir}: read with room, no walk takes a refused approach"
                    );
                }
                let crossed: Vec<String> = legs
                    .iter()
                    .filter_map(|l| l.link)
                    .map(|k| {
                        links
                            .iter()
                            .position(|l| l.id == k)
                            .map_or("a doorway".to_string(), |n| format!("#{n}"))
                    })
                    .collect();
                let mut tally = Tally::default();
                let mut refused = None;
                let mut outdoors = 0;
                for _ in 0..12_000 {
                    if c.runs.is_empty() {
                        break;
                    }
                    if let Err(e) = c.tick(&mut t) {
                        refused = Some(format!("{}: {}", e.name, e.detail));
                        break;
                    }
                    let b = *c.controller.body(id(who)).unwrap();
                    let frame = b.pose.frame.node;
                    // Read with room, a side approach is shut, and its walk may go round by the open ground.
                    assert!(
                        level.contains_key(&frame) || (room && frame == t.ground),
                        "{name} {dir}: the walk leaves Chiba's floors for {frame:?}"
                    );
                    outdoors += usize::from(frame == t.ground);
                    let h = t.tree.handle(frame).unwrap();
                    // In Chiba's own frame, from a floor of it or from the ground it stands on.
                    let at = if frame == t.ground {
                        let x = xform_to(&t.tree, ch, h).unwrap();
                        back(&x, b.pose.position).unwrap()
                    } else {
                        let x = xform_to(&t.tree, h, ch).unwrap();
                        x.point(b.pose.position).unwrap()
                    };
                    tally.add(&all, at);
                }
                on = *c.controller.body(id(who)).unwrap();
                let arrived = arrived(&c, id(who)).map(|a| (a - began) / 1000);
                println!(
                    "{name} {dir} ({goal_name}): {at:?} to {to:?} across [{}]: arrived {arrived:?} ms, refused {refused:?}, ends on level {:?} at {:?}; {} ticks, {outdoors} of them outdoors, centre inside a solid on {}",
                    crossed.join(", "),
                    level.get(&node_of(&on)),
                    mm(on.pose.position),
                    tally.samples,
                    tally.centre(),
                );
                tally.print(&names, &all, "ticks");
                if room {
                    assert!(
                        refused.is_none() && arrived.is_some(),
                        "{name} {dir}: read with room, the walk ends at {goal_name}"
                    );
                    assert!(
                        tally.by.values().all(|h| h.body == 0),
                        "{name} {dir}: read with room, the body passes through nothing"
                    );
                }
                if refused.is_some() || arrived.is_none() {
                    break;
                }
            }
        }
    }
}

/// Every crossing that is no doorway, of every building of `t` read by itself, against what the building holds: by
/// kind, how many lines the reading by ends offers, how many of those meet a solid at the centre, by the body, and
/// within its clearance, and how many the reading with room refuses (a solid in the way that does not carry the
/// line). Each refused one is printed with what is in its way. Holds that no crossing the ends refuse is offered
/// with room. Then, for the town as it was read (with the open ground), the crossings refused for room. Returns
/// the crossings refused for room, of buildings read by themselves, counted by the building's kind and definition.
fn sweep(t: &sim::walk::town::Town, what: &str) -> BTreeMap<String, usize> {
    use common::trace::{BODY, CENTRE};
    use sim::ground::HUMAN_RADIUS;
    use sim::links::Building;
    let mut by: BTreeMap<String, [usize; 5]> = BTreeMap::new();
    let mut things: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    let mut under: BTreeMap<String, usize> = BTreeMap::new();
    for b in &t.buildings {
        let Some(h) = t.tree.handle(b.thing) else {
            continue;
        };
        if b.thing == t.ground {
            continue;
        }
        let (Ok(ends), Ok(room)) = (
            Building::read_by_ends(&t.tree, b.thing, None, HUMAN_RADIUS),
            Building::read_with_room(&t.tree, b.thing, None, HUMAN_RADIUS),
        ) else {
            continue;
        };
        let all = solids_under(&t.tree, h, h).unwrap();
        for l in ends.links.iter().filter(|l| l.kind != Kind::Doorway) {
            let now = room.link(l.id).expect("the same links");
            if let Some(why) = l.blocked {
                assert_eq!(
                    now.blocked,
                    Some(why),
                    "refused by its ends, refused with room"
                );
                continue;
            }
            let e = by.entry(format!("{:?}", l.kind)).or_default();
            e[0] += 1;
            for (k, reach) in [CENTRE, BODY, ROOM].into_iter().enumerate() {
                e[k + 1] += usize::from(!sim::links::swept::clear(&l.line, &all, reach));
            }
            let of = things.entry(label(&t.tree, h).split(" at ").next().unwrap().to_string());
            let of = of.or_default();
            of[0] += 1;
            if now.blocked.is_none() {
                assert_eq!(now.line, l.line, "offered with room, on the same line");
                // The rule's stated limit, counted: a solid that carries the line and that the line also passes
                // under (the centre over its outline while the feet stand below its underside), a slab risen
                // through. Samples every 10 mm.
                let slabs = risen_through(&l.line, &all);
                if !slabs.is_empty() {
                    *under.entry(format!("{:?}", l.kind)).or_default() += 1;
                    println!(
                        "  {what}: a {:?} of {} offered with room rises through {} solid(s) that carry it: {:?}",
                        l.kind,
                        label(&t.tree, h),
                        slabs.len(),
                        slabs
                            .iter()
                            .map(|&(k, below)| (
                                k,
                                all[k].y0 / 1000,
                                all[k].y1 / 1000,
                                below / 1000
                            ))
                            .collect::<Vec<_>>()
                    );
                }
                continue;
            }
            assert_eq!(now.blocked, Some("link-no-room"));
            e[4] += 1;
            of[1] += 1;
            println!(
                "  {what}: a {:?} of {} with no room for a body: {:?}",
                l.kind,
                label(&t.tree, h),
                l.line.iter().map(|p| mm(*p)).collect::<Vec<_>>()
            );
            let way: Vec<usize> = sim::links::swept::in_the_way(&l.line, &all, ROOM)
                .iter()
                .map(|m| m.solid)
                .collect();
            let mut tally = along(&l.line, &all);
            tally.by.retain(|k, _| way.contains(k));
            tally.print(&vec![String::new(); all.len()], &all, "samples");
        }
    }
    for (kind, [lines, centre, body, room, way]) in by {
        println!(
            "{what}: {kind}: {lines} lines offered by their ends; meeting a solid of their own building: {centre} at the centre, {body} by the body, {room} within its clearance; refused for room: {way}"
        );
    }
    for (kind, lines) in &under {
        println!(
            "{what}: {kind}: {lines} lines offered with room rise through a solid that carries them (the rule's limit)"
        );
    }
    if under.is_empty() {
        println!("{what}: no line offered with room rises through a solid that carries it");
    }
    let mut refused = BTreeMap::new();
    for (thing, [lines, way]) in things {
        if way > 0 {
            println!("{what}: {thing}: {way} of {lines} crossings refused for room");
            refused.insert(thing, way);
        }
    }
    let (mut offered, mut shut) = (0, 0);
    for l in t
        .buildings
        .iter()
        .flat_map(|b| &b.links)
        .filter(|l| l.kind != Kind::Doorway)
    {
        offered += usize::from(l.blocked.is_none());
        shut += usize::from(l.blocked == Some("link-no-room"));
    }
    println!(
        "{what}: the town as read (the check {}): {offered} crossings offered, {shut} refused for room",
        if sim::links::WHOLE_BODY { "on" } else { "off" }
    );
    refused
}

/// The solids `line` meets within a body's clearance that it also passes under: for each, its index and how far
/// below its underside the feet stand at the lowest sample with the centre over its outline, µm. Samples every 10 mm.
fn risen_through(line: &[Vec3], solids: &[Solid]) -> Vec<(usize, i64)> {
    use common::trace::CENTRE;
    use sim::links::swept::clear;
    let mut out: BTreeMap<usize, i64> = BTreeMap::new();
    let hit: Vec<usize> = met(line, solids, ROOM).iter().map(|m| m.solid).collect();
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let steps = (common::dist(a, b) / 10_000).max(1);
        for n in 0..=steps {
            let p = Vec3::new(
                a.x + (b.x - a.x) * n / steps,
                a.y + (b.y - a.y) * n / steps,
                a.z + (b.z - a.z) * n / steps,
            );
            for &k in &hit {
                let s = &solids[k];
                // Over the outline, at whatever height: asked with the feet just under a step below its top.
                let over = !clear(
                    &[Vec3::new(p.x, s.y1 - 221_000, p.z)],
                    &solids[k..=k],
                    CENTRE,
                );
                if over && p.y < s.y0 {
                    let below = out.entry(k).or_default();
                    *below = (*below).max(s.y0 - p.y);
                }
            }
        }
    }
    out.into_iter().collect()
}

/// The flights offered with room on which a body meets a solid that stands higher than the line ever gets, by the
/// building, with the solid's height span (mm) and the line's highest feet. The rule lets such a solid pass when the feet come
/// within a step of its top soon enough ([`sim::links::swept::carries`]), so it cannot tell the first step of the next
/// flight, walked through at the shin, from a tread of this one. A flight's own body never stands over the floor the
/// flight arrives on, and the next flight's does (#8772).
fn over_the_line(t: &sim::walk::town::Town) -> Vec<String> {
    use sim::ground::HUMAN_RADIUS;
    let mut out = Vec::new();
    for b in &t.buildings {
        let Some(h) = t.tree.handle(b.thing).filter(|_| b.thing != t.ground) else {
            continue;
        };
        let Ok(read) =
            sim::links::Building::read_with_room(&t.tree, b.thing, None, HUMAN_RADIUS)
        else {
            continue;
        };
        let all = solids_under(&t.tree, h, h).unwrap();
        for l in (read.links.iter()).filter(|l| l.kind == Kind::Stairs && l.blocked.is_none()) {
            let top = l.line.iter().map(|p| p.y).max().unwrap_or(i64::MAX);
            for m in met(&l.line, &all, ROOM) {
                let s = &all[m.solid];
                if s.y1 > top + 1_000 {
                    let (y0, y1, top) = (s.y0 / 1000, s.y1 / 1000, top / 1000);
                    out.push(format!(
                        "{}: a solid {y0} to {y1} high on a flight up to {top}",
                        label(&t.tree, h)
                    ));
                }
            }
        }
    }
    out
}

/// **The crossings the room check refuses in our worlds** (#8412), by world and by the building's kind and
/// definition: how many, and what stands in the way. Each is a real crossing a body is walked through a solid on
/// while `links::WHOLE_BODY` is off, and each waits for its place to be fixed. The list only shrinks: the sweeps
/// below hold the check's answer equal to it, so a crossing newly refused fails them, and one whose place is fixed
/// fails them until it is taken off here. When the list is empty, `links::WHOLE_BODY` can go on.
const REFUSED: &[(&str, &str, usize, &str)] = &[(
    "the Mars campus",
    "eden:mars_fidelity_chiba mars-fidelity-chiba@2",
    4,
    "four of the approaches from the lower level to the first upper level: the south and north partitions \
         stand on one line each, the presenter's box on two",
)];

/// [`REFUSED`]'s crossings of `world`, as [`sweep`] counts them.
fn listed(world: &str) -> BTreeMap<String, usize> {
    (REFUSED.iter())
        .filter(|(w, ..)| *w == world)
        .map(|(_, building, n, _)| (building.to_string(), *n))
        .collect()
}

#[test]
fn the_test_worlds_crossings_against_their_buildings_solids() {
    let (t, _) = common::town(b"souls/crossings-sweep/1");
    assert_eq!(
        sweep(&t, "the test world"),
        listed("the test world"),
        "the test world's stair and ladder keep a standard body's room"
    );
}

#[test]
#[ignore = "needs the Mars campus's exported facts file"]
fn the_campus_crossings_against_their_buildings_solids() {
    let (t, _) = common::town_of(mars(), b"souls/crossings-sweep/2");
    assert_eq!(
        sweep(&t, "the Mars campus"),
        listed("the Mars campus"),
        "the crossings refused for room are the listed ones (`REFUSED`): none new, none fixed and still listed"
    );
}

/// The same sweep over Eden (`eden-2026.json` exported as the campus is, to `.local/import-eden/eden-2026.facts.json`).
#[test]
#[ignore = "needs Eden's exported facts file"]
fn edens_crossings_against_their_buildings_solids() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("export Eden's facts first");
    let im = import_eden::load(&text).expect("Eden loads");
    let (t, _) = common::town_of(im, b"souls/crossings-sweep/3");
    assert_eq!(
        sweep(&t, "Eden"),
        listed("Eden"),
        "the crossings refused for room are the listed ones (`REFUSED`): none new, none fixed and still listed"
    );
    let over = over_the_line(&t);
    assert!(
        over.is_empty(),
        "a body walks through what stands over the flight: {over:#?}"
    );
}
