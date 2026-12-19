//! Traces for #8412: a standard body's whole path between Chiba's walking surfaces, read against Chiba's own solids
//! in Chiba's frame (`sim::links::swept`). Two readings: each crossing's line as it is read by its ends alone
//! (`Building::read_by_ends`), sampled every 10 mm and asked whole (the geometry), and a body walked by the engine's
//! runner in the town as it is read today, sampled every tick (the movement). Prints what each met. Holds: Chiba's
//! steps and the flights between its upper levels keep a body's room; exactly the five approaches to the first
//! upper level that have ends do not, each passing through a partition or a table, and are `link-no-room`; the test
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
use sim::links::Kind;
use sim::links::swept::met;
use sim::routes::Map;
use sim::walk::node_of;
use std::collections::{BTreeMap, BTreeSet};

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
    // in the approaches (printed). Read with room: no walk is planned up or down.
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

    // Read with the room check, exactly the first upper level's five approaches are refused, and every flight
    // above them is kept.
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
    assert_eq!(no_room.len(), 5, "all five approaches that have ends");
    // The town reads Chiba as it was asked to: with room, the same five are refused in it; by ends, none.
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
                        break;
                    }
                };
                if room {
                    panic!(
                        "{name} {dir}: read with room, no walk between the lower level and {goal_name} is \
                         planned through what stands in every approach"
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
                    assert!(
                        level.contains_key(&frame),
                        "the walk stays on Chiba's floors"
                    );
                    let x = xform_to(&t.tree, t.tree.handle(frame).unwrap(), ch).unwrap();
                    tally.add(&all, x.point(b.pose.position).unwrap());
                }
                on = *c.controller.body(id(who)).unwrap();
                let arrived = arrived(&c, id(who)).map(|a| (a - began) / 1000);
                println!(
                    "{name} {dir} ({goal_name}): {at:?} to {to:?} across [{}]: arrived {arrived:?} ms, refused {refused:?}, ends on level {:?} at {:?}; {} ticks, centre inside a solid on {}",
                    crossed.join(", "),
                    level.get(&node_of(&on)),
                    mm(on.pose.position),
                    tally.samples,
                    tally.centre(),
                );
                tally.print(&names, &all, "ticks");
                if refused.is_some() || arrived.is_none() {
                    break;
                }
            }
        }
    }
    // The way back is the same link: read with room, a body standing on the first upper level, or on the top one,
    // is given no walk down to the lower level either. It stays where it stands, on its level's own ground.
    if room {
        for (name, node) in [("the first upper level", f1), ("the top level", top)] {
            let from = nearest(&map, node, 8_400, 300);
            let to = nearest(&map, f0, 10_800, 225);
            who += 1;
            let on = stand(&t, id(who), node, um(from));
            let mut c = Runner::new(TICK);
            match walk(&mut c, &mut t, on, SPEED, f0, um(to)) {
                Ok(_) => {
                    panic!("a walk down from {name} is planned through an approach with no room")
                }
                Err(e) => println!(
                    "down from {name} {from:?} to the lower level {to:?}: refused {}: {}",
                    e.name, e.detail
                ),
            }
        }
    }
}

/// Every crossing that is no doorway, of every building of `t` read by itself, against what the building holds: by
/// kind, how many lines the reading by ends offers, how many of those meet a solid at the centre, by the body, and
/// within its clearance, and how many the reading with room refuses (a solid in the way that does not carry the
/// line). Each refused one is printed with what is in its way. Holds that no crossing the ends refuse is offered
/// with room. Then, for the town as it was read (with the open ground), the crossings refused for room. Returns
/// the crossings refused for room, of buildings read by themselves: each as its building's label and its line's two
/// ends in the building's frame, mm.
fn sweep(t: &sim::walk::town::Town, what: &str) -> BTreeSet<String> {
    use common::trace::{BODY, CENTRE};
    use sim::ground::HUMAN_RADIUS;
    use sim::links::Building;
    let mut by: BTreeMap<String, [usize; 5]> = BTreeMap::new();
    let mut things: BTreeMap<String, [usize; 2]> = BTreeMap::new();
    let mut under: BTreeMap<String, usize> = BTreeMap::new();
    let mut refused = BTreeSet::new();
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
            let crossing = format!(
                "{}: {:?} to {:?}",
                label(&t.tree, h),
                l.line.first().map(|p| mm(*p)),
                l.line.last().map(|p| mm(*p))
            );
            println!("REFUSED-ROW     ({what:?}, {crossing:?}),");
            assert!(refused.insert(crossing), "two crossings of one name");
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
    for (thing, [lines, way]) in things {
        if way > 0 {
            println!("{what}: {thing}: {way} of {lines} crossings refused for room");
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

/// **The crossings the room check refuses in our worlds** (#8412), each by its world, its building (kind,
/// definition and where it stands, mm) and its line's two ends in the building's frame, mm. Each is a real crossing
/// a body is walked through a solid on while `links::WHOLE_BODY` is off, and each waits for its place to be fixed.
/// The list only shrinks: the sweeps below hold the check's answer equal to it, so a crossing newly refused fails
/// them, and one whose place is fixed fails them until it is taken off here. When the list is empty,
/// `links::WHOLE_BODY` can go on. What stands in the way:
///
/// - Chiba (the Mars campus): the south and north partitions, the projector table and the box beside it stand on
///   every approach from the lower level to the first upper level (#8413).
/// - Eden's cottages: the flight's top corner lies on the end wall's face, half the body in the wall.
/// - Eden's towers and lighthouse: each flight's arrival passes through the first block of the next flight up.
const REFUSED: &[(&str, &str)] = &[
    (
        "Eden",
        "eden:cottage core-cottage@3 at (-60915, 0, -81575): Some([-130, 100, -1630]) to Some([2730, 3500, -1595])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (-66317, 0, -117544): Some([-130, 100, -1630]) to Some([2730, 3500, -1595])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (-87904, 0, -82262): Some([-130, 100, -1630]) to Some([2730, 3500, -1595])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (178111, 48, 18221): Some([-100, 100, -1857]) to Some([2551, 2900, -1822])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (181517, 9, -70769): Some([198, 100, -1507]) to Some([2402, 2900, -1472])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (249907, 7319, -49157): Some([-89, 100, -1309]) to Some([2562, 2900, -1274])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (251929, 8256, -1584): Some([101, 100, -1801]) to Some([2501, 2900, -1767])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (263118, 1420, 120278): Some([-1407, 100, -756]) to Some([1243, 2800, -721])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (263188, 1476, 114088): Some([-1143, 100, -630]) to Some([1493, 2800, -595])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (269069, 1400, 127180): Some([423, 100, -962]) to Some([2173, 2800, -927])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (277211, 1946, 114004): Some([158, 100, -630]) to Some([2442, 2800, -595])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (291267, 2907, 107292): Some([315, 100, -909]) to Some([2035, 2800, -874])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (297918, 2348, 99759): Some([376, 100, -901]) to Some([2224, 2800, -866])",
    ),
    (
        "Eden",
        "eden:cottage core-cottage@3 at (298582, 2593, 113080): Some([305, 100, -880]) to Some([2055, 2800, -845])",
    ),
    (
        "Eden",
        "eden:lighthouse core-lighthouse@3 at (96000, 100, 188000): Some([-1148, 5300, 919]) to Some([-1456, 7900, -34])",
    ),
    (
        "Eden",
        "eden:lighthouse core-lighthouse@3 at (96000, 100, 188000): Some([-292, 2700, 1455]) to Some([-1148, 5300, 919])",
    ),
    (
        "Eden",
        "eden:lighthouse core-lighthouse@3 at (96000, 100, 188000): Some([734, 100, 1343]) to Some([-292, 2700, 1455])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-1000, 0, -78000): Some([-210, 3100, 1048]) to Some([-827, 6100, 662])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-1000, 0, -78000): Some([-827, 6100, 662]) to Some([-1049, 9100, -24])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-1000, 0, -78000): Some([532, 100, 973]) to Some([-210, 3100, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-161018, 0, -198570): Some([532, 100, 973]) to Some([-210, 3100, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-165000, 0, -185000): Some([-389, 3100, 1939]) to Some([-1530, 6100, 1224])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-165000, 0, -185000): Some([973, 100, 1781]) to Some([-389, 3100, 1939])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-168982, 0, -171430): Some([532, 100, 973]) to Some([-210, 3100, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-178570, 0, -188982): Some([532, 100, 973]) to Some([-210, 3100, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-88000, 0, -158000): Some([-210, 2700, 1048]) to Some([-827, 5300, 662])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-88000, 0, -158000): Some([-827, 5300, 662]) to Some([-1049, 7900, -24])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (-88000, 0, -158000): Some([532, 100, 973]) to Some([-210, 2700, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (114000, 0, 73000): Some([-210, 3100, 1048]) to Some([-827, 6100, 662])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (114000, 0, 73000): Some([-827, 6100, 662]) to Some([-1049, 9100, -24])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (114000, 0, 73000): Some([532, 100, 973]) to Some([-210, 3100, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (69000, 0, 20000): Some([-210, 2900, 1048]) to Some([-827, 5700, 662])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (69000, 0, 20000): Some([532, 100, 973]) to Some([-210, 2900, 1048])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (82600, 9810, -150000): Some([-210, 3100, 1048]) to Some([-827, 6100, 662])",
    ),
    (
        "Eden",
        "eden:tower core-tower@3 at (82600, 9810, -150000): Some([532, 100, 973]) to Some([-210, 3100, 1048])",
    ),
    (
        "the Mars campus",
        "eden:mars_fidelity_chiba mars-fidelity-chiba@1 at (-14643, 0, -28174): Some([10255, 374, 1425]) to Some([8330, 743, 1425])",
    ),
    (
        "the Mars campus",
        "eden:mars_fidelity_chiba mars-fidelity-chiba@1 at (-14643, 0, -28174): Some([10510, 374, 225]) to Some([8330, 743, 225])",
    ),
    (
        "the Mars campus",
        "eden:mars_fidelity_chiba mars-fidelity-chiba@1 at (-14643, 0, -28174): Some([10510, 374, 825]) to Some([8330, 743, 825])",
    ),
    (
        "the Mars campus",
        "eden:mars_fidelity_chiba mars-fidelity-chiba@1 at (-14643, 0, -28174): Some([8400, 374, -2600]) to Some([8400, 743, -304])",
    ),
    (
        "the Mars campus",
        "eden:mars_fidelity_chiba mars-fidelity-chiba@1 at (-14643, 0, -28174): Some([8400, 374, 3050]) to Some([8400, 743, 1430])",
    ),
];

/// [`REFUSED`]'s crossings of `world`, as [`sweep`] names them.
fn listed(world: &str) -> BTreeSet<String> {
    (REFUSED.iter())
        .filter(|(w, _)| *w == world)
        .map(|(_, crossing)| crossing.to_string())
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
}
