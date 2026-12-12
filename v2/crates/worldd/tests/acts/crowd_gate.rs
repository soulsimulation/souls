//! #6523, the crowd gate: one command, one verdict, absolute bars, on Eden 2026 served in lockstep in this process.
//!
//! Eden is built from its facts (`.local/import-eden/eden-2026.facts.json`, `EDEN_FACTS`; made by
//! `v2/tools/import-eden`) with every entry in `content/kinds`, as `worldd seed` reads them (C13's stand-point repair,
//! then the import with the entries), and started with `answers::start` in lockstep: the same seed gives the same log.
//! Its bodies are standard, medium and large in the ratio 5 : 5 : 1, each placed and added with its own class's build;
//! the places to sit are registered as `worldd serve` registers them. Giants and the showcase batches are left out.
//!
//! Three scenes, ten minutes of world time each, three fixed seeds a scene:
//! - `mingle-24`: each body walks to a thing within 150 m, waits 10 to 20 s, and goes again;
//! - `event-60`: as mingle, and every 60 to 120 s a third are sent to one meetup point: the bandstand, then the dome;
//! - `indoors-12`: each body walks to a free seat in a named room (music room, cafe, library) that its class can take
//!   (the world's `souls-place-classes/1` fact, #7671), sits, rises after 20 to 40 s, and goes again.
//!
//! At the end every body is sent 5 m away, to a point a short walk reaches (#7351). The measures and their bars are [`BARS`]; a bar changes only with one line
//! saying why. Each scene prints its table and the run prints `crowd-gate: PASS` or `crowd-gate: FAIL`, with a JSON
//! report under `.local/crowd-gate/`. Run by `v2/tools/bench/crowd-gate/run.sh` (`--fast`: one seed a scene).
//!
//! The harness is #5605's (`super::crowd_5605`): its lockstep stepper `run_to`, its ladder reader `ladders` and its
//! seeded mixer `Mix`. Its other helpers are tied to its own test world (walker ids, `test:walk` intents, one radius),
//! so this file starts Eden, sends Eden's verbs and reads the bodies' rows in the ground's frame itself.
// The gate times each tick for its reported tick p99: a measure, never in the world's log.
#![allow(clippy::disallowed_methods, clippy::needless_range_loop)]

use super::crowd_5605::{Ladder, Mix, ladders, run_to};
use super::*;

use replica::effects::Effect as Eff;
use replica::encode::to_hex;
use replica::kinds::sizes::{Build, Size};
use replica::world_model::{parse_kinds, plain};
use std::path::{Path, PathBuf};

const TICK_US: i64 = 50_000;
const TPS: i64 = 1_000_000 / TICK_US;
/// Ten minutes of world time.
const SCENE_TICKS: i64 = 10 * 60 * TPS;
/// After the scene, live orders are given this long to end before the walk away is sent.
const SETTLE_TICKS: i64 = 60 * TPS;
/// The walk away's time.
const AWAY_TICKS: i64 = 60 * TPS;
/// A walk's walked length over its length at the grant uses this speed for the grant's expected time (`skills::walk`).
const SPEED_MM_S: i64 = skills::walk::SPEED / 1000;

/// The refusals measure 3 counts.
const STUCK_WORDS: [&str; 4] = [
    "goal-unreachable",
    "act.timed-out",
    "souls:no-way",
    "walk.no-ground-there",
];

/// The bars, set before the first run (#6523's table). A bar changes only with one line saying why.
#[derive(Clone, Copy)]
struct Bars {
    /// 2: the longest a body under a live order makes no progress, s.
    stall_s: i64,
    /// 3: orders ended stuck, per cent of orders.
    stuck_pct: f64,
}

fn bars(scene: &str) -> Bars {
    match scene {
        "event-60" => Bars {
            stall_s: 45,
            stuck_pct: 5.0,
        },
        _ => Bars {
            stall_s: 30,
            stuck_pct: 2.0,
        },
    }
}

/// Bar 1 waits this long past a walk's expected end for its answer.
const ANSWER_GRACE_TICKS: i64 = 20 * TPS;
/// Bar 4: pairs at rest nearer than this, µm.
const REST_APART_UM: i64 = 540_000;
/// Bar 5: a walking body's centre nearer another's than this, µm.
const WALK_APART_UM: i64 = 300_000;
/// Reported with bar 5: two bodies whose heights differ by more than this stand on two levels (#6719).
const LEVEL_APART_UM: i64 = 500_000;
/// Bar 6: walked over measured, 99 in 100 at this or less, none over [`WALK_RATIO_MAX`].
const WALK_RATIO_P99: f64 = 1.3;
const WALK_RATIO_MAX: f64 = 2.0;
/// Bar 2's progress: a body under an order has progressed once it is this far from where its stall began, µm.
const PROGRESS_UM: i64 = 250_000;
/// A body is at rest when it has not moved for this many ticks (bar 4), and a walk's hold is a stretch this long
/// without a move (bar 6's "no hold over 1 s").
const STILL_TICKS: i64 = TPS;
/// Bar 7: a stretch off the class's surface longer than this is off its legal ground; a passage is crossed sooner.
const PASSAGE_TICKS: i64 = 5 * TPS;

// ---------------------------------------------------------------------------------------------------------------
// Eden, built in this process.

/// Eden 2026 as `worldd seed` builds it, with a body kind the open ground holds, and the start's log record.
struct Eden {
    header: Header,
    rules: TreeRules,
    /// The entries as the checkers read them, the body kind given the family's forms.
    kinds: Vec<(String, Json)>,
    body_kind: String,
    root: Id,
    ground: Id,
    nodes: BTreeMap<String, Id>,
    facts: Json,
    effects: Vec<Eff>,
}

fn root_dir() -> String {
    format!("{}/../../..", env!("CARGO_MANIFEST_DIR"))
}

fn facts_file() -> String {
    std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{}/.local/import-eden/eden-2026.facts.json", root_dir()))
}

fn read_entries(dir: &Path, out: &mut Vec<(String, Json)>) {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .collect();
    paths.sort();
    for p in paths {
        if p.is_dir() {
            read_entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let Ok(v) = parse(&std::fs::read_to_string(&p).unwrap()) else {
                continue;
            };
            if v.get("format").and_then(|f| f.str()) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(|k| k.str())
            {
                out.push((k.to_owned(), v.clone()));
            }
        }
    }
}

fn eden() -> Eden {
    let text = std::fs::read_to_string(facts_file()).expect("the Eden facts file");
    let mut found = Vec::new();
    read_entries(
        Path::new(&format!("{}/content/kinds", root_dir())),
        &mut found,
    );
    import_eden::clear_stand_points(&import_eden::load(&text).expect("Eden loads"), &mut found);
    let texts: Vec<(String, String)> = found
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    let mut im = import_eden::load_with(&text, &texts).expect("Eden loads with its entries");
    // As `worldd serve` builds a world: a root kind, and a generated body kind the open ground holds.
    let root_kind = format!(
        "{{1: \"souls:place\", 2: \"place\", 11: [\"{}\"]}}",
        import_eden::GROUND
    );
    im.rules
        .kinds
        .extend(parse_kinds(&root_kind).expect("the root's kind"));
    let body =
        parse_kinds("{1: \"souls:body\", 2: \"family\", 6: {1: [\"thing\"], 2: [\"thing\"]}}")
            .expect("the body's kind");
    let body_kind = body.keys().next().cloned().unwrap();
    im.rules.kinds.extend(body);
    for (k, kind) in im.rules.kinds.iter_mut() {
        if plain(k) == import_eden::GROUND {
            kind.children.insert("body".into());
        }
    }
    let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
    let header = import_eden::header(root, &im.rules).expect("the header");
    let mut kinds = found;
    replica::kinds::entry::family_forms(&mut kinds, plain(&body_kind));
    Eden {
        header,
        rules: im.rules,
        kinds,
        body_kind,
        root,
        ground,
        nodes: im.nodes,
        facts: parse(&text).expect("facts JSON"),
        effects: im.effects,
    }
}

fn body_id(k: usize) -> Id {
    Id::new(Scope([0x65; 16]), 1 + k as u64).unwrap()
}

/// The class of body `k`: standard, medium and large in the ratio 5 : 5 : 1.
fn class_of(k: usize) -> Size {
    match k % 11 {
        0..=4 => Size::Standard,
        5..=9 => Size::Medium,
        _ => Size::Large,
    }
}

fn build_of(size: Size) -> Build {
    Build {
        size,
        ..Build::STANDARD
    }
}

fn dist(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

/// A node's point `p` in the open ground's frame, through its parents' places (a floor's frame is its building's).
fn to_ground(tree: &replica::tree::Tree, ground: Id, mut node: Id, mut p: Vec3) -> Vec3 {
    while node != ground {
        let Some(n) = tree.handle(node).and_then(|h| tree.node(h)) else {
            break;
        };
        let Some(place) = n.place() else { break };
        let r = place.orientation.rotate(p).unwrap_or(p);
        p = Vec3::new(
            r.x + place.position.x,
            r.y + place.position.y,
            r.z + place.position.z,
        );
        match n.parent() {
            Some(up) => node = up,
            None => break,
        }
    }
    p
}

/// The world as built: Eden's import and the bodies standing at `at`, one effect each.
fn start_part(e: &Eden, at: &[Vec3]) -> Vec<u8> {
    let mut effects: Vec<Value> = e.effects.iter().map(Eff::to_value).collect();
    let next = e.effects.len() as u64;
    for (k, p) in at.iter().enumerate() {
        let change = Change::Create {
            node: body_id(k),
            kind: name(&e.body_kind),
            pose: Pose {
                frame: Frame {
                    node: e.ground,
                    slot: None,
                },
                position: *p,
                orientation: Quat::IDENTITY,
                support: Support::Surface {
                    surface: e.ground,
                    height: 0,
                },
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        };
        effects.push(
            Eff {
                envelope: Envelope {
                    sequence: next + k as u64,
                    at: 0,
                    cause: Cause::World,
                    actor: Actor::World,
                    audience: Audience::Everyone,
                    node: e.ground,
                },
                body: Body::Changes(vec![ChangeRec {
                    change,
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            }
            .to_value(),
        );
    }
    encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(e.header.hash().to_bytes())),
        (2, Value::Array(effects)),
    ])))
    .unwrap()
}

/// A close pair at one tick: the two bodies, how far apart (mm), the tick.
type Close = (usize, usize, i64, i64);

/// What a scene walks to, found by name in the seeded world.
struct Places {
    /// Things on the open ground and the point a class stands at by each: `(thing, name, class -> point)`.
    things: Vec<(Id, String, BTreeMap<Size, Vec3>)>,
    /// The meetups: the bandstand (a thing), then the dome (its room, entered through its doors).
    meetups: Vec<(String, Id)>,
    /// The seats of the named rooms: `(room name, thing)`, each thing a registered place to sit.
    seats: Vec<(String, Id)>,
    /// The things with a seat a class cannot take, by the world's published fact (#7671, `souls-place-classes/1`): the
    /// thing as the fact names it, and the class's name.
    not_for: BTreeSet<(String, String)>,
}

impl Places {
    /// Whether every seat of `thing` takes a body of class `size`, as the world's fact says: a thing is offered only
    /// when whichever of its seats the sit takes, the body can walk to it.
    fn takes(&self, thing: Id, size: Size) -> bool {
        let named = format!("{}-{}", to_hex(&thing.scope().0), thing.counter());
        !self.not_for.contains(&(named, size.name().to_owned()))
    }

    /// The free seats of `room` a body of class `size` can take: not taken, and taken by its class.
    fn offered(&self, room: &str, size: Size, taken: &BTreeSet<Id>) -> Vec<Id> {
        self.seats
            .iter()
            .filter(|(r, th)| r == room && !taken.contains(th) && self.takes(*th, size))
            .map(|(_, th)| *th)
            .collect()
    }
}

/// The things with a seat a judged class cannot take, read from the world's `souls-place-classes/1` fact: each
/// listed place's thing and the classes in its `cannot`.
fn not_for(fact: &Json) -> BTreeSet<(String, String)> {
    let mut out = BTreeSet::new();
    for place in fact.get("places").and_then(Json::arr).unwrap_or(&[]) {
        let Some(thing) = place.get("thing").and_then(Json::str) else {
            continue;
        };
        for c in place.get("cannot").and_then(Json::arr).unwrap_or(&[]) {
            if let Some(c) = c.str() {
                out.insert((thing.to_owned(), c.to_owned()));
            }
        }
    }
    out
}

/// Where the bodies start: within 60 m of the bandstand, each on its class's ground and both radii from the others.
fn starts(town: &Town, ground: Id, centre: Vec3, n: usize, seed: u64) -> Vec<Vec3> {
    let mut rng = Mix(seed.wrapping_mul(6523).wrapping_add(n as u64));
    let frame = Frame {
        node: ground,
        slot: None,
    };
    let mut out: Vec<Vec3> = Vec::new();
    let mut tries = 0;
    while out.len() < n {
        tries += 1;
        assert!(tries < 200_000, "no room for {n} bodies round {centre:?}");
        let p = Vec3::new(
            centre.x - 60_000_000 + rng.below(120_000_001) as i64,
            0,
            centre.z - 60_000_000 + rng.below(120_000_001) as i64,
        );
        let size = class_of(out.len());
        let apart = |q: &Vec3, j: usize| dist(*q, p) < (size.apart_mm(class_of(j)) + 200) * 1000;
        if out.iter().enumerate().any(|(j, q)| apart(q, j)) {
            continue;
        }
        let Some(s) = town.surfaces_for(size).and_then(|s| s.get(&ground)) else {
            continue;
        };
        let Ok(b) = s.place_built(body_id(out.len()), frame, p, Quat::IDENTITY, build_of(size))
        else {
            continue;
        };
        out.push(b.pose.position);
    }
    out
}

/// A point within 6 m of `at` a body of `size` may stand on, on the open ground.
fn standing_near(town: &Town, ground: Id, size: Size, at: Vec3) -> Option<Vec3> {
    let s = town.surfaces_for(size)?.get(&ground)?;
    let frame = Frame {
        node: ground,
        slot: None,
    };
    for r in [0i64, 1_500_000, 2_500_000, 4_000_000, 6_000_000] {
        for k in 0..12u64 {
            let (c, sn) = dir12(k);
            let p = Vec3::new(at.x + r * c / 1000, 0, at.z + r * sn / 1000);
            if let Ok(b) = s.place_built(body_id(9_999), frame, p, Quat::IDENTITY, build_of(size)) {
                return Some(b.pose.position);
            }
            if r == 0 {
                break;
            }
        }
    }
    None
}

/// Twelve bearings, cosine and sine scaled by 1000.
fn dir12(k: u64) -> (i64, i64) {
    const T: [(i64, i64); 12] = [
        (1000, 0),
        (866, 500),
        (500, 866),
        (0, 1000),
        (-500, 866),
        (-866, 500),
        (-1000, 0),
        (-866, -500),
        (-500, -866),
        (0, -1000),
        (500, -866),
        (866, -500),
    ];
    T[(k % 12) as usize]
}

fn things_named(e: &Eden, pattern: &[&str]) -> Vec<(String, String)> {
    e.facts
        .get("things")
        .and_then(|t| t.arr())
        .unwrap_or(&[])
        .iter()
        .filter_map(|t| {
            let id = t.get("id")?.str()?;
            let name = t.get("name").and_then(|n| n.str()).unwrap_or("");
            pattern
                .contains(&name)
                .then(|| (id.to_owned(), name.to_owned()))
        })
        .collect()
}

fn places(e: &Eden, town: &Town, seats: &[sim::slots::PlaceAt], fact: &Json) -> Places {
    let tree = &town.tree;
    let gh = tree.handle(e.ground).expect("the ground");
    let mut names: BTreeMap<String, String> = BTreeMap::new();
    for t in e.facts.get("things").and_then(|t| t.arr()).unwrap_or(&[]) {
        if let (Some(id), Some(n)) = (
            t.get("id").and_then(|v| v.str()),
            t.get("name").and_then(|v| v.str()),
        ) {
            names.insert(id.to_owned(), n.to_owned());
        }
    }
    let by_node: BTreeMap<Id, String> = e
        .nodes
        .iter()
        .filter_map(|(k, id)| Some((*id, names.get(k)?.clone())))
        .collect();
    let mut things = Vec::new();
    for &c in tree.children(gh).unwrap_or(&[]) {
        let Some(n) = tree.node(c) else { continue };
        let Some(name) = by_node.get(&n.id()) else {
            continue;
        };
        // The land itself and the regions are not things a Soul walks to.
        if name.starts_with("land-") || name.starts_with("place-") || name.starts_with("region-") {
            continue;
        }
        let Some(p) = n.place() else { continue };
        let mut at = BTreeMap::new();
        for size in [Size::Standard, Size::Medium, Size::Large] {
            if let Some(q) = standing_near(town, e.ground, size, p.position) {
                at.insert(size, q);
            }
        }
        if !at.is_empty() {
            things.push((n.id(), name.clone(), at));
        }
    }
    let mut meetups = Vec::new();
    for (id, name) in things_named(e, &["eden-bandstand"]) {
        meetups.push((name, e.nodes[&id]));
    }
    for (id, name) in things_named(e, &["eden-dome"]) {
        let room = e
            .nodes
            .iter()
            .find(|(k, _)| k.starts_with(&format!("{id}/")) && k.contains("room"))
            .map(|(_, n)| *n);
        meetups.push((format!("{name} (inside)"), room.unwrap_or(e.nodes[&id])));
    }
    // The seats of the named rooms: registered places whose thing stands in that building.
    let rooms = things_named(e, &["int-music-room", "int-cafe", "eden-library-1"]);
    let within = |mut node: Id, building: Id| loop {
        if node == building {
            return true;
        }
        match tree
            .handle(node)
            .and_then(|h| tree.node(h))
            .and_then(|n| n.parent())
        {
            Some(up) => node = up,
            None => return false,
        }
    };
    let mut seat_list = Vec::new();
    let mut seen = BTreeSet::new();
    for (id, name) in &rooms {
        let building = e.nodes[id];
        for s in seats {
            if within(s.thing, building) && seen.insert(s.thing) {
                seat_list.push((name.clone(), s.thing));
            }
        }
    }
    Places {
        things,
        meetups,
        seats: seat_list,
        not_for: not_for(fact),
    }
}

// ---------------------------------------------------------------------------------------------------------------
// A scene's world: Eden in lockstep with its bodies.

/// Eden started in lockstep with `n` bodies: the run, the world as built (for frames), where the bodies started, what
/// the scene walks to, and a town of its own for the ground check (bar 7).
struct Served {
    run: Run,
    tree: replica::tree::Tree,
    ground: Id,
    lineage: Scope,
    at: Vec<Vec3>,
    places: Places,
    /// The town as the scene reads it (a copy of the served one): ground, and the ways a walk would take.
    check: std::cell::RefCell<Town>,
}

fn towns(e: &Eden, tree: replica::tree::Tree, next: u64) -> (Town, Town) {
    let doors = Doors::new(e.header.clone(), e.rules.clone(), next);
    Town::with_planner_classes_on(
        tree,
        e.ground,
        doors,
        sim::ground::START_THREADS,
        [Size::Standard, Size::Medium, Size::Large],
    )
    .expect("Eden's town")
}

fn serve_eden(e: &Eden, n: usize, seed: u64, tag: &str) -> Served {
    let t0 = std::time::Instant::now();
    // The import alone: the town is cut from it, as `worldd serve` cuts it from a seeded log with no bodies.
    let mut live = Replica::start(e.header.stored()).expect("a replica");
    live.apply(&Part::read(&start_part(e, &[])).unwrap())
        .expect("Eden as imported");
    let next = live.tree().next();
    let (mut town, planner) = towns(e, live.tree().frozen(), next);
    let (mut check, _) = towns(e, live.tree().frozen(), next);
    let (seats, ..) = worldd::places::register(&mut town, &e.kinds);
    worldd::places::register(&mut check, &e.kinds);
    let runs = worldd::places::runs(&town, &e.kinds, &seats);
    // The seats' body classes as `worldd serve` publishes them (#7671), the scene's seat choice read from the fact.
    let fact = worldd::place_classes::PlaceClasses::of(&mut town, &e.kinds, &seats).to_json();
    let places = places(e, &town, &seats, &fact);
    let centre = things_named(e, &["eden-bandstand"])
        .first()
        .and_then(|(id, _)| {
            let h = town.tree.handle(e.nodes[id])?;
            Some(town.tree.node(h)?.place()?.position)
        })
        .expect("the bandstand");
    let at = starts(&town, e.ground, centre, n, seed);
    println!(
        "crowd-gate {tag}: Eden built in {:.1} s: {} things to walk to, {} meetups, {} seats in the named rooms, {} places to sit",
        t0.elapsed().as_secs_f64(),
        places.things.len(),
        places.meetups.len(),
        places.seats.len(),
        seats.len()
    );

    let part = start_part(e, &at);
    let (mut log, _) = sim::log::Log::open(Mem::with(Vec::new()), 1).unwrap();
    let k = log.append(part).unwrap();
    log.wait_durable(k + 1).unwrap();
    let store = log.close();
    let ground = e.ground;
    let starts = at.clone();
    let owns: Vec<(Id, sim::slots::Footprint)> = seats
        .iter()
        .map(|p| (p.thing, p.floor))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|(thing, floor)| (thing, worldd::places::footprint(&town.tree, thing, floor)))
        .collect();
    let mut cfg = Config::new(e.header.lineage, 1);
    cfg.lockstep = true;
    cfg.measures = false;
    cfg.engine = Some((e.rules.clone(), Vec::new()));
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for (k, p) in starts.iter().enumerate() {
            let size = class_of(k);
            let s = &town.surfaces_for(size).expect("the class")[&ground];
            placed.push((
                s.place_built(body_id(k), frame, *p, Quat::IDENTITY, build_of(size))?,
                build_of(size),
            ));
        }
        let mut b = Bodies::with_planner(town, planner, TICK_US)?;
        for s in seats {
            b.add_place(s)?;
        }
        for (thing, own) in owns {
            b.slots.footprint(thing, own);
        }
        for (thing, r) in runs {
            b.slots.trip_ends(thing, r.ends.clone());
            let _ = b.slots.run(thing, r.slot, &r.course, r.stops, &r.own);
        }
        for (body, build) in placed {
            b.add_body_built(humanoid(), body, build)?;
        }
        Ok(b)
    }));
    let rules = Rules {
        kinds: std::sync::Arc::new(Json::Obj(e.kinds.clone())),
        moves: Json::Obj(Vec::new()),
    };
    let world = answers::start(live_initial(e), rules, store.clone(), cfg).expect("Eden starts");
    let path = std::env::temp_dir().join(format!("crowd-gate-{tag}-{}.sock", std::process::id()));
    Served {
        run: Run { world, store, path },
        tree: live.tree().frozen(),
        ground,
        lineage: e.header.lineage,
        at,
        places,
        check: std::cell::RefCell::new(check),
    }
}

/// The empty replica the world's log replays onto.
fn live_initial(e: &Eden) -> Replica {
    Replica::start(e.header.stored()).expect("a replica")
}

// ---------------------------------------------------------------------------------------------------------------
// Orders.

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Verb {
    Walk,
    Sit,
    Rise,
    Away,
}

/// One order a body's controller sent, and what came of it.
struct Order {
    body: usize,
    verb: Verb,
    /// Where it was sent, by name (bar 3 lists by place).
    place: String,
    seat: Option<Id>,
    sent: i64,
    rx: std::sync::mpsc::Receiver<Vec<u8>>,
    /// The walk's expected time at its grant, µs (a progress answer's field 6).
    expected_us: Option<i64>,
    /// The tick of its final answer, and the answer: done, or refused by name.
    answered: Option<(i64, Result<(), String>)>,
}

fn order_bytes(
    lineage: Scope,
    soul: Id,
    sequence: u64,
    verb: &str,
    target: Option<Id>,
    parameters: BTreeMap<u64, Value>,
) -> Vec<u8> {
    let i = Intent {
        actor: Actor::Soul(soul),
        verb: name(verb),
        target: target.map(Target::Node),
        parameters,
        sequence,
        basis: Version {
            lineage,
            zone: Id::new(lineage, 0).unwrap(),
            epoch: 1,
            sequence: 0,
        }
        .to_value(),
        // A day of world time: the world's own act deadline ends a walk, never the harness's expiry.
        expiry: 86_400_000_000,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    encode(&i.to_value()).unwrap()
}

/// A progress answer's expected time, µs (`answers::EXPECTED`).
fn expected_in(frame: &[u8]) -> Option<i64> {
    let Value::Map(m) = decode(frame).ok()?.value else {
        return None;
    };
    let Some(Value::Map(a)) = m.get(&2) else {
        return None;
    };
    match a.get(&answers::EXPECTED) {
        Some(Value::Uint(us)) => Some(*us as i64),
        _ => None,
    }
}

struct Sender<'a> {
    s: &'a Served,
    seq: Vec<u64>,
    orders: Vec<Order>,
}

impl Sender<'_> {
    #[allow(clippy::too_many_arguments)]
    fn send(
        &mut self,
        tick: i64,
        body: usize,
        verb: Verb,
        place: String,
        target: Option<Id>,
        params: BTreeMap<u64, Value>,
        seat: Option<Id>,
    ) -> usize {
        self.seq[body] += 1;
        let word = match verb {
            Verb::Walk | Verb::Away => "eden:walk",
            Verb::Sit => "eden:sit",
            Verb::Rise => "eden:rise",
        };
        let (tx, rx) = std::sync::mpsc::channel();
        let bytes = order_bytes(
            self.s.lineage,
            body_id(body),
            self.seq[body],
            word,
            target,
            params,
        );
        self.s
            .run
            .world
            .events
            .send(answers::Event::ArrivalAt {
                tick,
                bytes,
                reply: tx,
            })
            .unwrap();
        self.orders.push(Order {
            body,
            verb,
            place,
            seat,
            sent: tick,
            rx,
            expected_us: None,
            answered: None,
        });
        self.orders.len() - 1
    }

    /// Reads every open order's answers after tick `t`; the orders answered now.
    fn read(&mut self, t: i64) -> Vec<usize> {
        let mut now = Vec::new();
        for (k, o) in self.orders.iter_mut().enumerate() {
            if o.answered.is_some() {
                continue;
            }
            for f in o.rx.try_iter() {
                if answers::progress_of(&f).is_some() {
                    if o.expected_us.is_none() {
                        o.expected_us = expected_in(&f);
                    }
                    continue;
                }
                let (_, a) = answer_in(&f);
                o.answered = Some((t, a.map(|_| ())));
                now.push(k);
            }
        }
        now
    }
}

// ---------------------------------------------------------------------------------------------------------------
// The scenes.

#[derive(Clone, Copy, Debug)]
enum Doing {
    /// Waiting until a tick, then the next order.
    Idle(i64),
    /// Under an order (its index).
    Busy(usize),
    /// Sitting on a seat until a tick.
    Seated(i64, Id),
}

/// The bodies' last known point in the ground's frame, as the scene's orders left them (where each was sent last).
fn pick_thing(places: &Places, size: Size, from: Vec3, rng: &mut Mix) -> Option<(String, Vec3)> {
    let near: Vec<(&String, Vec3)> = places
        .things
        .iter()
        .filter_map(|(_, n, at)| {
            let p = *at.get(&size)?;
            let d = dist(p, from);
            (5_000_000..=150_000_000).contains(&d).then_some((n, p))
        })
        .collect();
    if near.is_empty() {
        return None;
    }
    let (n, p) = near[rng.below(near.len() as u64) as usize];
    Some((n.clone(), p))
}

/// What one scene run measured.
#[derive(Default)]
struct Measured {
    seed: u64,
    orders: usize,
    /// Bar 1: Souls with an order unanswered 20 s past its expected end, and Souls that could not walk 5 m away.
    unanswered: Vec<(usize, String, i64)>,
    not_away: Vec<(usize, String, i64)>,
    /// Bar 2: the longest stall under a live order, ticks, its body, place and tick.
    stall: (i64, usize, String, i64),
    /// Bar 3: stuck endings, by place: (place, word, body, tick).
    stuck: Vec<(String, String, usize, i64)>,
    /// Bar 4: pairs at rest nearer than 540 mm: (a, b, mm, tick).
    rest_pairs: Vec<(usize, usize, i64, i64)>,
    /// Bar 5: pair-ticks with a walking body's centre within 300 mm of another's, and the first; not a body under a
    /// sit or rise order, nor a walker squeezing past a still body one radius and slack off (E16, #6719).
    walk_close: usize,
    walk_close_first: Option<Close>,
    /// Reported (#6719): bar 5's pair-ticks by what the two bodies were doing, and the first of each.
    walk_close_kinds: BTreeMap<&'static str, (usize, Close)>,
    /// The traced pair's first walking tick under 300 mm ([`pair_traced`]), when it never came to rest so near.
    pair_close: Option<i64>,
    /// Bar 6: walked over measured for each done walk with no hold over 1 s, and the worst.
    ratios: Vec<f64>,
    worst_ratio: (f64, usize, String, i64),
    /// Bar 7: sunk, walked out, ticks off a class's ground (and the first).
    sunk: Vec<(usize, i64)>,
    walk_outs: usize,
    off_ground: usize,
    /// Reported: every tick off the class's surface, passages included.
    off_ticks_all: usize,
    off_first: Option<(usize, i64, Vec3)>,
    /// Bar 8: the digest of the log and the world's state at the end.
    digest: String,
    /// Reported: pairs nearer than their two radii, at rest (distinct pairs) and walking (pair-ticks).
    radii_rest: usize,
    radii_walk: usize,
    sits: BTreeMap<String, (usize, usize)>,
    sit_refusals: BTreeMap<String, usize>,
    tick_p99_ms: f64,
    first_move_p50_s: f64,
    first_move_p95_s: f64,
    faults: u64,
    panicked: u64,
}

fn run_scene(e: &Eden, scene: &str, seed: u64) -> Measured {
    let n = match scene {
        "mingle-24" => 24,
        "event-60" => 60,
        "indoors-12" => 12,
        other => panic!("no scene {other}"),
    };
    let tag = format!("{scene}-{seed}");
    let s = serve_eden(e, n, seed, &tag);
    let mut rng = Mix(seed.wrapping_mul(0x6523).wrapping_add(n as u64));
    let mut tx = Sender {
        s: &s,
        seq: vec![0; n],
        orders: Vec::new(),
    };
    let mut doing: Vec<Doing> = (0..n).map(|k| Doing::Idle(1 + (k as i64 % 20))).collect();
    let mut was: Vec<Vec3> = s.at.clone();
    let mut taken: BTreeSet<Id> = BTreeSet::new();
    let mut room_turn: Vec<usize> = (0..n).collect();
    let mut next_meetup = (60 + rng.below(61) as i64) * TPS;
    let mut meetup_k = 0usize;
    let mut tick_ns: Vec<u128> = Vec::new();
    let mut last: Option<answers::Ran> = None;
    let rooms: Vec<String> = {
        let mut r: Vec<String> = s.places.seats.iter().map(|(n, _)| n.clone()).collect();
        r.dedup();
        r
    };
    let wait =
        |rng: &mut Mix, lo: i64, hi: i64| (lo + rng.below((hi - lo + 1) as u64) as i64) * TPS;

    for t in 1..=SCENE_TICKS + SETTLE_TICKS {
        let ordering = t <= SCENE_TICKS;
        // The meetup: a third of the crowd sent to one point.
        if ordering && scene == "event-60" && t >= next_meetup && !s.places.meetups.is_empty() {
            let (mname, node) = s.places.meetups[meetup_k % s.places.meetups.len()].clone();
            meetup_k += 1;
            next_meetup = t + wait(&mut rng, 60, 120);
            let mut all: Vec<usize> = (0..n).collect();
            for i in (1..all.len()).rev() {
                all.swap(i, rng.below(i as u64 + 1) as usize);
            }
            for &k in all.iter().take(n / 3) {
                let o = tx.send(
                    t,
                    k,
                    Verb::Walk,
                    mname.clone(),
                    Some(node),
                    BTreeMap::new(),
                    None,
                );
                doing[k] = Doing::Busy(o);
            }
        }
        for k in 0..n {
            match doing[k] {
                Doing::Idle(at) if ordering && at <= t => {
                    let size = class_of(k);
                    if scene == "indoors-12" {
                        // The next room in turn, and a free seat in it its class can take (#7671).
                        let room = &rooms[room_turn[k] % rooms.len().max(1)];
                        room_turn[k] += 1;
                        let free = s.places.offered(room, size, &taken);
                        if free.is_empty() {
                            doing[k] = Doing::Idle(t + 2 * TPS);
                            continue;
                        }
                        let seat = free[rng.below(free.len() as u64) as usize];
                        taken.insert(seat);
                        let o = tx.send(
                            t,
                            k,
                            Verb::Walk,
                            room.clone(),
                            Some(seat),
                            BTreeMap::new(),
                            Some(seat),
                        );
                        doing[k] = Doing::Busy(o);
                    } else {
                        match pick_thing(&s.places, size, was[k], &mut rng) {
                            Some((place, p)) => {
                                was[k] = p;
                                let o = tx.send(
                                    t,
                                    k,
                                    Verb::Walk,
                                    place,
                                    Some(s.ground),
                                    point(p),
                                    None,
                                );
                                doing[k] = Doing::Busy(o);
                            }
                            None => doing[k] = Doing::Idle(t + 5 * TPS),
                        }
                    }
                }
                Doing::Seated(until, seat) if until <= t => {
                    let o = tx.send(
                        t,
                        k,
                        Verb::Rise,
                        "rise".into(),
                        None,
                        BTreeMap::new(),
                        Some(seat),
                    );
                    doing[k] = Doing::Busy(o);
                }
                _ => {}
            }
        }
        let started = std::time::Instant::now();
        last = Some(run_to(&s.run, t));
        tick_ns.push(started.elapsed().as_nanos());
        for o in tx.read(t) {
            let (body, verb, seat) = (tx.orders[o].body, tx.orders[o].verb, tx.orders[o].seat);
            // Only the body's latest order moves it on (a meetup replaces a walk).
            if !matches!(doing[body], Doing::Busy(x) if x == o) {
                continue;
            }
            let ok = matches!(tx.orders[o].answered, Some((_, Ok(()))));
            doing[body] = match (scene, verb, ok) {
                // A walk to a seat that ends after the scene sits no more: all stand when sent away (#6718: one sat
                // three ticks before, and its away was refused for its sit).
                ("indoors-12", Verb::Walk, true) if seat.is_some() && ordering => {
                    let place = tx.orders[o].place.clone();
                    let o2 = tx.send(t + 1, body, Verb::Sit, place, seat, BTreeMap::new(), seat);
                    Doing::Busy(o2)
                }
                // After the scene, a body that sits rises at once, so all stand when sent away.
                ("indoors-12", Verb::Sit, true) if !ordering => Doing::Seated(t + 1, seat.unwrap()),
                ("indoors-12", Verb::Sit, true) => {
                    Doing::Seated(t + wait(&mut rng, 20, 40), seat.unwrap())
                }
                ("indoors-12", Verb::Rise, _) | ("indoors-12", _, false) => {
                    if let Some(th) = seat {
                        taken.remove(&th);
                    }
                    Doing::Idle(t + 2 * TPS)
                }
                _ => Doing::Idle(t + wait(&mut rng, 10, 20)),
            };
        }
        // After the scene, seated bodies rise so all can be sent away.
        if t == SCENE_TICKS {
            for k in 0..n {
                if let Doing::Seated(_, seat) = doing[k] {
                    let o = tx.send(
                        t + 1,
                        k,
                        Verb::Rise,
                        "rise".into(),
                        None,
                        BTreeMap::new(),
                        Some(seat),
                    );
                    doing[k] = Doing::Busy(o);
                }
            }
        }
    }

    // The walk away: every body to a point 5 to 10 m from where it stands that a walk of at most AWAY_WAY reaches, by
    // the town's own route search: on the open ground if it can, else on the floor it stands on (#7351). A point a
    // straight line puts 5 m off but only a long way round reaches asks the Soul for more than "5 m away". Each point
    // keeps the two classes' distance apart ([`Size::apart_mm`]) from the points the bodies before it were sent to,
    // where one does (#7469: bodies standing in a column 0.7 m apart, each sent 5 m the same way, were sent to points
    // nearer than a large body and its neighbour keep apart; the large one's walk ended short of its point).
    let here = here_all(&s);
    let mut sent_to: Vec<(Id, Vec3, Size)> = Vec::new();
    let stands = here_rows(&s);
    let t_away = SCENE_TICKS + SETTLE_TICKS + 1;
    let mut away_from = Vec::new();
    let mut away_orders = Vec::new();
    for k in 0..n {
        away_from.push(here[k]);
        let size = class_of(k);
        let (node, local) = stands[k].unwrap_or((s.ground, here[k]));
        let rings = |at: Vec3| {
            (0..12)
                .flat_map(|b| [5_000_000i64, 7_000_000, 10_000_000].map(move |r| (b, r)))
                .map(move |(b, r)| {
                    let (c, sn) = dir12(b);
                    Vec3::new(at.x + r * c / 1000, at.y, at.z + r * sn / 1000)
                })
        };
        let mut check = s.check.borrow_mut();
        let ground_here = Vec3::new(here[k].x, 0, here[k].z);
        let on_floor = (node != s.ground)
            .then(|| rings(local).map(move |p| (node, p)))
            .into_iter()
            .flatten();
        let candidates: Vec<(Id, Vec3)> = rings(ground_here)
            .map(|p| (s.ground, p))
            .chain(on_floor)
            .collect();
        let apart = |&(on, p): &(Id, Vec3)| {
            sent_to
                .iter()
                .all(|&(o, q, z)| o != on || dist(p, q) >= size.apart_mm(z) * 1000)
        };
        let reaches = |check: &mut Town, &(on, p): &(Id, Vec3)| {
            way_len(check, &s.tree, s.ground, size, (node, local), on, p)
                .is_some_and(|w| w <= AWAY_WAY)
        };
        let to = candidates
            .iter()
            .filter(|c| apart(c))
            .find(|c| reaches(&mut check, c))
            .or_else(|| candidates.iter().find(|c| reaches(&mut check, c)))
            .copied()
            // None a short walk reaches (or no route search from where it stands): the first point on the open
            // ground, as before, apart from those sent before it where one is, and the bar says how that walk ended.
            .or_else(|| {
                let ground = |p: &Vec3| on_ground(&check, s.ground, size, *p);
                rings(ground_here)
                    .filter(|p| apart(&(s.ground, *p)))
                    .find(ground)
                    .or_else(|| rings(ground_here).find(ground))
                    .map(|p| (s.ground, p))
            });
        drop(check);
        if let Some((on, p)) = to {
            sent_to.push((on, p, size));
        }
        match to {
            Some((on, p)) => away_orders.push(Some(tx.send(
                t_away,
                k,
                Verb::Away,
                "5 m away".into(),
                Some(on),
                point(p),
                None,
            ))),
            None => away_orders.push(None),
        }
    }
    for t in t_away..=t_away + AWAY_TICKS {
        let started = std::time::Instant::now();
        last = Some(run_to(&s.run, t));
        tick_ns.push(started.elapsed().as_nanos());
        tx.read(t);
    }
    let there = here_all(&s);
    let mut m = measure(&s, &tx.orders, seed);
    for k in 0..n {
        let moved = dist(there[k], away_from[k]);
        let ok = away_orders[k]
            .map(|o| matches!(tx.orders[o].answered, Some((_, Ok(())))))
            .unwrap_or(false);
        if !ok || moved < 4_000_000 {
            let why = match away_orders[k].map(|o| &tx.orders[o].answered) {
                None => "no open ground 5 to 10 m away".to_owned(),
                Some(None) => "no answer".to_owned(),
                Some(Some((_, Err(w)))) => w.clone(),
                Some(Some((_, Ok(())))) => format!("done, moved {} mm", moved / 1000),
            };
            m.not_away.push((k, why, t_away));
        }
    }
    tick_ns.sort_unstable();
    m.tick_p99_ms = tick_ns[(tick_ns.len() * 99 / 100).min(tick_ns.len() - 1)] as f64 / 1e6;
    let log = s.run.store.0.lock().unwrap().bytes.clone();
    let last = last.expect("ran");
    m.digest = format!(
        "{}-{}",
        &to_hex(&Hash::of(Purpose::Fixture, &log).to_bytes())[..16],
        &to_hex(&last.state)[..16]
    );
    m.faults = last.faults;
    m.panicked = last.panicked;
    s.run.world.stop();
    m
}

/// Where each body stands now in the ground's frame: its last row, or where it started.
fn here_all(s: &Served) -> Vec<Vec3> {
    tracks(s)
        .iter()
        .enumerate()
        .map(|(k, t)| t.last().map_or(s.at[k], |r| r.at))
        .collect()
}

fn on_ground(town: &Town, ground: Id, size: Size, p: Vec3) -> bool {
    let frame = Frame {
        node: ground,
        slot: None,
    };
    town.surfaces_for(size)
        .and_then(|s| s.get(&ground))
        .is_some_and(|s| {
            s.place_built(body_id(9_998), frame, p, Quat::IDENTITY, build_of(size))
                .is_ok()
        })
}

/// The longest way, µm, the scene's walk away may take to its point 5 to 10 m off (#7351): a few steps round what
/// stands between, never a long way round.
const AWAY_WAY: i64 = 15_000_000;

/// Each body's last node and point there (the frame it stands in), from the log; None for one not in it yet.
fn here_rows(s: &Served) -> Vec<Option<(Id, Vec3)>> {
    tracks(s)
        .iter()
        .map(|t| t.last().map(|r| (r.frame, r.local)))
        .collect()
}

/// The length, µm, of the way a body of `size` standing at `from` (node, point in its frame) walks to `to` (µm,
/// node `on`'s frame), by the town's own route search ([`sim::walk::town::View::plan`]): each leg's point in the
/// ground's frame, a leg before the first link in `from`'s node, after it in `on`'s. None when no way reaches it, or
/// when the body cannot stand at `from` or at `to`.
fn way_len(
    town: &mut Town,
    tree: &replica::tree::Tree,
    ground: Id,
    size: Size,
    from: (Id, Vec3),
    on: Id,
    to: Vec3,
) -> Option<i64> {
    let stand = |town: &Town, node: Id, p: Vec3| {
        town.surfaces_for(size)?
            .get(&node)?
            .place_built(
                body_id(9_997),
                Frame { node, slot: None },
                p,
                Quat::IDENTITY,
                build_of(size),
            )
            .ok()
    };
    stand(town, on, to)?;
    let body = stand(town, from.0, from.1)?;
    let legs = town.view_for_size(size).ok()?.plan(&body, on, to).ok()?;
    let (mut node, mut at, mut len) = (from.0, to_ground(tree, ground, from.0, from.1), 0i64);
    for leg in legs {
        let next = to_ground(tree, ground, node, leg.to);
        len += dist(at, next);
        at = next;
        if leg.link.is_some() {
            node = on;
        }
    }
    Some(len + dist(at, to_ground(tree, ground, on, to)))
}

// ---------------------------------------------------------------------------------------------------------------
// The log, read once.

/// One body row: the tick, where in the ground's frame, its frame and point there, and whether it sat.
#[derive(Clone, Copy)]
struct Row {
    tick: i64,
    at: Vec3,
    frame: Id,
    local: Vec3,
    seated: bool,
}

/// Every body's rows from the log, in order, each in the ground's frame (#6189: moves are added up there, never in
/// the frame the body stands in).
fn tracks(s: &Served) -> Vec<Vec<Row>> {
    let log = s.run.store.0.lock().unwrap().bytes.clone();
    let n = s.at.len();
    let mut out: Vec<Vec<Row>> = vec![Vec::new(); n];
    let index = |b: Id| -> Option<usize> {
        let c = b.counter() as usize;
        (b.scope() == Scope([0x65; 16]) && c >= 1 && c <= n).then(|| c - 1)
    };
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        let p = Part::read(&rec).unwrap();
        let tick = match p.rest.get(&answers::TICK) {
            Some(Value::Uint(t)) => *t as i64,
            _ => continue,
        };
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                let Some(k) = index(b) else { continue };
                let at = to_ground(&s.tree, s.ground, pose.frame.node, pose.position);
                out[k].push(Row {
                    tick,
                    at,
                    frame: pose.frame.node,
                    local: pose.position,
                    seated: pose.frame.slot.is_some(),
                });
            }
        }
    }
    out
}

/// The events named `word` on the bodies: (body, tick).
fn events_named(s: &Served, word: &str) -> Vec<(usize, i64)> {
    let log = s.run.store.0.lock().unwrap().bytes.clone();
    let n = s.at.len();
    let mut out = Vec::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            for v in e.events.iter().flatten() {
                if v.name.as_str() != word {
                    continue;
                }
                let body = v
                    .fields
                    .get(&1)
                    .and_then(|x| replica::effects::read_id(x).ok())
                    .unwrap_or(e.envelope.node);
                let k = (0..n).find(|k| body_id(*k) == body).unwrap_or(usize::MAX);
                out.push((k, e.envelope.at / TICK_US));
            }
        }
    }
    out
}

/// Every event on body `k` from tick `from` to `to`: (tick, name, its fields).
fn events_on(s: &Served, k: usize, from: i64, to: i64) -> Vec<(i64, String, String)> {
    let log = s.run.store.0.lock().unwrap().bytes.clone();
    let mut out = Vec::new();
    for rec in recover(&log).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let t = e.envelope.at / TICK_US;
            if t < from || t > to {
                continue;
            }
            for v in e.events.iter().flatten() {
                let body = v
                    .fields
                    .get(&1)
                    .and_then(|x| replica::effects::read_id(x).ok())
                    .unwrap_or(e.envelope.node);
                if body == body_id(k) {
                    out.push((t, v.name.as_str().to_owned(), format!("{:?}", v.fields)));
                }
            }
        }
    }
    out
}

/// `CROWD_GATE_PAIR=<seed>:<a>:<b>`: the seed, and the two bodies whose rest apart (bar 4) is traced.
fn pair_traced() -> Option<(u64, usize, usize)> {
    let v = std::env::var("CROWD_GATE_PAIR").ok()?;
    let mut it = v.split(':').map(|x| x.parse::<u64>().ok());
    Some((it.next()??, it.next()?? as usize, it.next()?? as usize))
}

fn measure(s: &Served, orders: &[Order], seed: u64) -> Measured {
    let n = s.at.len();
    let tr = tracks(s);
    let end = SCENE_TICKS + SETTLE_TICKS + AWAY_TICKS + 1;
    let mut m = Measured {
        seed,
        orders: orders.len(),
        ..Measured::default()
    };
    // Where each body stood at a tick: its last row at or before it.
    let at_tick = |k: usize, t: i64| -> (Vec3, bool) {
        let rows = &tr[k];
        match rows.partition_point(|r| r.tick <= t) {
            0 => (s.at[k], false),
            i => (rows[i - 1].at, rows[i - 1].seated),
        }
    };
    let mut first_moves = Vec::new();
    for o in orders {
        let k = o.body;
        let size = class_of(k);
        let stop = o.answered.as_ref().map_or(end, |(t, _)| *t);
        // Bar 1: an answer within 20 s of the walk's expected end.
        if matches!(o.verb, Verb::Walk) {
            let due =
                o.sent + o.expected_us.map_or(120 * TPS, |us| us / TICK_US) + ANSWER_GRACE_TICKS;
            if o.answered.as_ref().is_none_or(|(t, _)| *t > due) && due < end {
                let late = match &o.answered {
                    Some((t, a)) => format!("{} answered {a:?} at tick {t}", o.place),
                    None => format!("{} never answered", o.place),
                };
                m.unanswered.push((
                    k,
                    format!(
                        "{late}, expected {:?} s",
                        o.expected_us.map(|u| u / 1_000_000)
                    ),
                    o.sent,
                ));
            }
        }
        // Bar 2: the longest stall under the order.
        let rows: Vec<&Row> = tr[k]
            .iter()
            .filter(|r| r.tick > o.sent && r.tick <= stop)
            .collect();
        let (mut anchor, mut anchor_t) = (at_tick(k, o.sent).0, o.sent);
        let mut worst = 0;
        for r in &rows {
            if dist(r.at, anchor) >= PROGRESS_UM {
                worst = worst.max(r.tick - anchor_t);
                anchor = r.at;
                anchor_t = r.tick;
            }
        }
        worst = worst.max(stop - anchor_t);
        // A seated body's stillness is not a stall; a sit or rise ends at once.
        if matches!(o.verb, Verb::Walk | Verb::Away) && worst > m.stall.0 {
            m.stall = (worst, k, o.place.clone(), anchor_t);
        }
        if let Some(r) = rows.first() {
            first_moves.push(r.tick - o.sent);
        }
        // Bar 3: stuck endings.
        if let Some((t, Err(w))) = &o.answered {
            if STUCK_WORDS.contains(&w.as_str()) {
                m.stuck.push((o.place.clone(), w.clone(), k, *t));
            }
            if o.verb == Verb::Sit {
                *m.sit_refusals
                    .entry(format!("{} {w}", size.name()))
                    .or_default() += 1;
            }
        }
        if o.verb == Verb::Sit {
            let e = m.sits.entry(size.name().to_owned()).or_default();
            e.0 += 1;
            if matches!(o.answered, Some((_, Ok(())))) {
                e.1 += 1;
            }
        }
        // Bar 6: walked over measured, for a done walk with no hold over 1 s.
        if matches!(o.verb, Verb::Walk | Verb::Away)
            && matches!(o.answered, Some((_, Ok(()))))
            && let Some(us) = o.expected_us
            && !rows.is_empty()
        {
            let held = rows.windows(2).any(|w| w[1].tick - w[0].tick > STILL_TICKS);
            let measured = us * SPEED_MM_S / 1000;
            if !held && measured > 1_000_000 {
                let mut prev = at_tick(k, o.sent).0;
                let mut walked = 0i64;
                for r in &rows {
                    walked += dist(r.at, prev);
                    prev = r.at;
                }
                let ratio = walked as f64 / measured as f64;
                m.ratios.push(ratio);
                if ratio > m.worst_ratio.0 {
                    m.worst_ratio = (ratio, k, o.place.clone(), o.sent);
                }
            }
        }
    }
    first_moves.sort_unstable();
    if !first_moves.is_empty() {
        m.first_move_p50_s = first_moves[first_moves.len() / 2] as f64 / TPS as f64;
        m.first_move_p95_s = first_moves[first_moves.len() * 95 / 100] as f64 / TPS as f64;
    }
    // Bars 4 and 5, and the radii pairs: tick by tick over the ticks with rows.
    // Each body's orders by the tick sent, to the tick answered: what it is doing at a tick is the order it was sent
    // by then and that is not yet answered (#6719); a body that rose, or whose sit was refused, does nothing until its
    // next order.
    let mut sent: Vec<Vec<(i64, i64, Verb)>> = vec![Vec::new(); n];
    for o in orders {
        let until = o.answered.as_ref().map_or(end, |(t, _)| *t);
        sent[o.body].push((o.sent, until, o.verb));
    }
    for v in &mut sent {
        v.sort_by_key(|(t, _, _)| *t);
    }
    let doing = |k: usize, t: i64| -> Option<Verb> {
        let v = &sent[k];
        v.partition_point(|(s, _, _)| *s <= t)
            .checked_sub(1)
            .filter(|&i| t < v[i].1)
            .map(|i| v[i].2)
    };
    let mut ticks: BTreeSet<i64> = tr.iter().flatten().map(|r| r.tick).collect();
    ticks.insert(end);
    let mut idx = vec![0usize; n];
    let mut pos: Vec<Vec3> = s.at.clone();
    let mut seated = vec![false; n];
    let mut frame: Vec<Option<Id>> = vec![None; n];
    let mut moved_at = vec![0i64; n];
    let mut rest_seen: BTreeSet<(usize, usize)> = BTreeSet::new();
    let mut radii_rest: BTreeSet<(usize, usize)> = BTreeSet::new();
    for &t in &ticks {
        let mut moving = vec![false; n];
        for k in 0..n {
            while idx[k] < tr[k].len() && tr[k][idx[k]].tick <= t {
                let r = tr[k][idx[k]];
                if r.tick == t && dist(r.at, pos[k]) > 0 {
                    moving[k] = true;
                    moved_at[k] = t;
                }
                pos[k] = r.at;
                seated[k] = r.seated;
                frame[k] = Some(r.frame);
                idx[k] += 1;
            }
        }
        for a in 0..n {
            for b in a + 1..n {
                if seated[a] || seated[b] {
                    continue;
                }
                let d = dist(pos[a], pos[b]);
                let radii = (class_of(a).radius_mm() + class_of(b).radius_mm()) * 1000;
                let still = t - moved_at[a] >= STILL_TICKS && t - moved_at[b] >= STILL_TICKS;
                if still && !moving[a] && !moving[b] {
                    if d < REST_APART_UM && rest_seen.insert((a, b)) {
                        m.rest_pairs.push((a, b, d / 1000, t));
                    }
                    if d < radii {
                        radii_rest.insert((a, b));
                    }
                }
                if moving[a] || moving[b] {
                    if d < WALK_APART_UM {
                        // #6719: two left out of bar 5, as a seated body is. A body under a sit or rise order (the
                        // seat's own move passes close by design), and a walker squeezing past a still body one
                        // radius and slack off (E16's shoulder turn, so one standing in the only way never walls it).
                        let rising = [a, b]
                            .iter()
                            .any(|&k| matches!(doing(k, t), Some(Verb::Sit | Verb::Rise)));
                        // The squeeze as the walk keeps it: the walker's room and slack (`skills::route`), past a
                        // body still for [`STILL_TICKS`] (a walker's one-tick pause is no still body).
                        let still_one = if moving[a] { b } else { a };
                        let squeezing = moving[a] != moving[b]
                            && t - moved_at[still_one] >= STILL_TICKS
                            && d >= skills::route::ROOM + skills::route::SLACK;
                        if pair_traced().is_some_and(|p| (p.1.min(p.2), p.1.max(p.2)) == (a, b)) {
                            m.pair_close.get_or_insert(t);
                        }
                        if !rising && !squeezing {
                            m.walk_close += 1;
                            m.walk_close_first.get_or_insert((a, b, d / 1000, t));
                        }
                        let kind = if (pos[a].y - pos[b].y).abs() > LEVEL_APART_UM {
                            "on two levels"
                        } else if [a, b]
                            .iter()
                            .any(|&k| matches!(doing(k, t), Some(Verb::Sit | Verb::Rise)))
                        {
                            "one sitting down or rising"
                        } else if moving[a] && moving[b] {
                            "both walking"
                        } else {
                            "walking by one standing"
                        };
                        let kind = match (frame[a] == frame[b], kind) {
                            (_, "one sitting down or rising") => {
                                "one sitting down or rising (left out)"
                            }
                            (true, "walking by one standing") if squeezing => {
                                "walking by one standing, the squeeze (left out)"
                            }
                            (false, "walking by one standing") if squeezing => {
                                "walking by one standing, in two frames, the squeeze (left out)"
                            }
                            (true, k) => k,
                            (false, "both walking") => "both walking, in two frames",
                            (false, "walking by one standing") => {
                                "walking by one standing, in two frames"
                            }
                            (false, k) => k,
                        };
                        m.walk_close_kinds
                            .entry(kind)
                            .or_insert((0, (a, b, d / 1000, t)))
                            .0 += 1;
                    }
                    if d < radii {
                        m.radii_walk += 1;
                    }
                }
            }
        }
    }
    m.radii_rest = radii_rest.len();
    // #6718: a probe (nothing measured reads it). The traced pair's orders, events and rows before it came to rest.
    if let Some((_, a, b)) = pair_traced().filter(|p| p.0 == seed) {
        let t0 = m
            .rest_pairs
            .iter()
            .find(|p| (p.0, p.1) == (a.min(b), a.max(b)))
            .map_or(m.pair_close.unwrap_or(end), |p| p.3);
        for k in [a, b] {
            for o in orders.iter().filter(|o| o.body == k && o.sent <= t0 + 20) {
                println!(
                    "pair {seed}:{k} order {:?} to {} sent {} answered {:?}",
                    o.verb, o.place, o.sent, o.answered
                );
            }
            for (t, name, fields) in events_on(s, k, t0 - 600, t0 + 20) {
                println!("pair {seed}:{k} tick {t} event {name} {fields}");
            }
        }
        for r in tr[a]
            .iter()
            .chain(tr[b].iter())
            .filter(|r| r.tick >= t0 - 600 && r.tick <= t0 + 20)
        {
            let k = if tr[a].iter().any(|x| std::ptr::eq(x, r)) {
                a
            } else {
                b
            };
            println!(
                "pair {seed}:{k} tick {} at ({}, {}, {}) frame {:?} seated {}",
                r.tick,
                r.at.x / 1000,
                r.at.y / 1000,
                r.at.z / 1000,
                r.frame,
                r.seated
            );
        }
        println!("pair {seed}:{a}:{b} at rest from tick {t0}");
    }
    // `CROWD_GATE_TRACE=rest` prints each pair at rest too near (bar 4) with each body's last orders before it, and
    // where both stood over the 20 s before it, each second.
    if std::env::var("CROWD_GATE_TRACE").ok().as_deref() == Some("rest") {
        for &(a, b, mm, t) in &m.rest_pairs {
            println!(
                "trace rest seed {seed}: bodies {a} and {b} at rest {mm} mm apart at tick {t}"
            );
            for k in [a, b] {
                let last: Vec<_> = orders
                    .iter()
                    .filter(|o| o.body == k && o.sent <= t)
                    .collect();
                for o in last.iter().rev().take(2) {
                    println!(
                        "trace rest seed {seed}: body {k} ({}) order {:?} to {} sent {} answered {:?}",
                        class_of(k).name(),
                        o.verb,
                        o.place,
                        o.sent,
                        o.answered
                    );
                }
            }
            let at = |k: usize, u: i64| {
                tr[k]
                    .iter()
                    .take_while(|r| r.tick <= u)
                    .last()
                    .map(|r| r.at)
            };
            for u in (t - 400..=t).step_by(TPS as usize) {
                if let (Some(p), Some(q)) = (at(a, u), at(b, u)) {
                    println!(
                        "trace rest seed {seed}: tick {u}: {a} at ({}, {}), {b} at ({}, {}), {} mm",
                        p.x / 1000,
                        p.z / 1000,
                        q.x / 1000,
                        q.z / 1000,
                        dist(p, q) / 1000
                    );
                }
            }
        }
    }
    // Bar 7: sunk bodies, walk-outs, and rows off the class's ground (a seated body and a row on no surface of the
    // class's are not judged).
    m.sunk = events_named(s, "walk.body-sunk");
    m.walk_outs = ladders(&s.run, 0)
        .iter()
        .filter(|(b, _)| b.scope() == Scope([0x65; 16]))
        .map(|(_, l): (&Id, &Ladder)| l.walk_out as usize)
        .sum();
    // Off the class's ground: a stretch of rows off every surface the class stands on, longer than a passage's
    // crossing. A step, a ramp or a stair's flight is a passage, which the class's surface leaves out, and a body
    // crosses one in a few seconds; the harness has no reader of passages, so a shorter stretch is reported only.
    for (k, rows) in tr.iter().enumerate() {
        let size = class_of(k);
        let check = s.check.borrow();
        let surfaces = check.surfaces_for(size);
        let mut off_since: Option<(i64, Vec3)> = None;
        let close = |since: Option<(i64, Vec3)>, t: i64, m: &mut Measured| {
            if let Some((t0, at)) = since {
                m.off_ticks_all += (t - t0) as usize;
                if t - t0 > PASSAGE_TICKS {
                    m.off_ground += (t - t0) as usize;
                    m.off_first.get_or_insert((k, t0, at));
                }
            }
        };
        for r in rows {
            let off = !r.seated
                && surfaces.and_then(|x| x.get(&r.frame)).is_some_and(|sf| {
                    let frame = Frame {
                        node: r.frame,
                        slot: None,
                    };
                    sf.place_built(
                        body_id(9_997),
                        frame,
                        r.local,
                        Quat::IDENTITY,
                        build_of(size),
                    )
                    .is_err()
                });
            match (off, off_since) {
                (true, None) => off_since = Some((r.tick, r.at)),
                (false, Some(_)) => {
                    close(off_since.take(), r.tick, &mut m);
                }
                _ => {}
            }
        }
        close(off_since, end, &mut m);
        // #7512: `CROWD_GATE_TRACE=<seed>:<body>` prints that body's orders and its rows round its first stretch off its
        // class's ground (a probe; nothing measured reads it).
        if std::env::var("CROWD_GATE_TRACE").ok().as_deref() == Some(&format!("{seed}:{k}")) {
            for o in orders.iter().filter(|o| o.body == k) {
                println!(
                    "trace {seed}:{k} order {:?} to {} sent {} answered {:?}",
                    o.verb, o.place, o.sent, o.answered
                );
            }
            let first = m.off_first.filter(|f| f.0 == k).map(|f| f.1);
            // The frames it stood in while off its class's ground: each one's kind and parent's kind.
            let frames: BTreeSet<Id> = rows
                .iter()
                .filter(|r| first.is_some_and(|t0| r.tick >= t0 && r.tick <= t0 + 160))
                .map(|r| r.frame)
                .collect();
            for f in frames {
                let tree = &check.tree;
                let node = tree.handle(f).and_then(|h| tree.node(h));
                let parent = node
                    .as_ref()
                    .and_then(|n| n.parent())
                    .and_then(|p| tree.handle(p))
                    .and_then(|h| tree.node(h));
                println!(
                    "trace {seed}:{k} frame {:?}: kind {:?}, parent kind {:?}",
                    f,
                    node.as_ref().map(|n| n.kind().as_str().to_owned()),
                    parent.map(|n| n.kind().as_str().to_owned())
                );
            }
            for r in rows
                .iter()
                .filter(|r| first.is_some_and(|t0| r.tick >= t0 - 200 && r.tick <= t0 + 160))
            {
                println!(
                    "trace {seed}:{k} tick {} frame {:?} local ({}, {}, {}) seated {}",
                    r.tick,
                    r.frame,
                    r.local.x / 1000,
                    r.local.y / 1000,
                    r.local.z / 1000,
                    r.seated
                );
            }
        }
    }
    m
}

// ---------------------------------------------------------------------------------------------------------------
// The verdict.

/// One bar's line: its number, what, the measured value, the bar, and the FAILs' places, seeds and ticks.
struct Line {
    bar: u8,
    what: &'static str,
    value: String,
    limit: String,
    pass: bool,
    fails: Vec<String>,
}

fn json_str(s: &str) -> String {
    Json::Str(s.to_owned()).to_json()
}

fn judge(scene: &str, runs: &[Measured], digests: &[(u64, String, String)]) -> Vec<Line> {
    let b = bars(scene);
    let at = |m: &Measured, body: usize, place: &str, tick: i64| {
        format!(
            "seed {} body {body} ({}) at {place}, tick {tick}",
            m.seed,
            class_of(body).name()
        )
    };
    let mut lines = Vec::new();
    // 1
    let mut fails = Vec::new();
    for m in runs {
        let mut souls = BTreeSet::new();
        for (k, place, t) in &m.unanswered {
            if souls.insert(*k) {
                fails.push(format!("no answer: {}", at(m, *k, place, *t)));
            }
        }
        for (k, why, t) in &m.not_away {
            fails.push(format!(
                "not 5 m away ({why}): {}",
                at(m, *k, "its end", *t)
            ));
        }
    }
    lines.push(Line {
        bar: 1,
        what: "Souls unanswered 20 s past the walk's end, or not walked 5 m away",
        value: fails.len().to_string(),
        limit: "0".into(),
        pass: fails.is_empty(),
        fails,
    });
    // 2
    let worst = runs.iter().max_by_key(|m| m.stall.0);
    let stall_s = worst.map_or(0.0, |m| m.stall.0 as f64 / TPS as f64);
    let pass = stall_s <= b.stall_s as f64;
    lines.push(Line {
        bar: 2,
        what: "longest time under a live order with no progress, s",
        value: format!("{stall_s:.1}"),
        limit: format!("{}", b.stall_s),
        pass,
        fails: match (pass, worst) {
            (false, Some(m)) => vec![format!(
                "stalled {stall_s:.1} s: {}",
                at(m, m.stall.1, &m.stall.2, m.stall.3)
            )],
            _ => Vec::new(),
        },
    });
    // 3
    let orders: usize = runs.iter().map(|m| m.orders).sum();
    let stuck: Vec<String> = runs
        .iter()
        .flat_map(|m| m.stuck.iter().map(move |(p, w, k, t)| (m, p, w, k, t)))
        .map(|(m, p, w, k, t)| format!("{w}: {}", at(m, *k, p, *t)))
        .collect();
    let pct = 100.0 * stuck.len() as f64 / orders.max(1) as f64;
    let mut by_place: BTreeMap<String, usize> = BTreeMap::new();
    for m in runs {
        for (p, w, ..) in &m.stuck {
            *by_place.entry(format!("{p} ({w})")).or_default() += 1;
        }
    }
    let pass = pct <= b.stuck_pct;
    lines.push(Line {
        bar: 3,
        what: "orders ended stuck (goal-unreachable, timed out, no way, no ground), % of orders",
        value: format!("{pct:.2} ({} of {orders})", stuck.len()),
        limit: format!("{}", b.stuck_pct),
        pass,
        fails: if pass {
            Vec::new()
        } else {
            by_place
                .iter()
                .map(|(p, c)| format!("{c} at {p}"))
                .chain(stuck.into_iter().take(10))
                .collect()
        },
    });
    // 4
    let fails: Vec<String> = runs
        .iter()
        .flat_map(|m| {
            m.rest_pairs.iter().map(move |(a, c, mm, t)| {
                format!(
                    "bodies {a} and {c} at rest {mm} mm apart: seed {}, tick {t}",
                    m.seed
                )
            })
        })
        .collect();
    lines.push(Line {
        bar: 4,
        what: "pairs at rest with centres under 540 mm",
        value: fails.len().to_string(),
        limit: "0".into(),
        pass: fails.is_empty(),
        fails,
    });
    // 5
    let count: usize = runs.iter().map(|m| m.walk_close).sum();
    lines.push(Line {
        bar: 5,
        what: "pair-ticks with a walking body's centre under 300 mm from another's (not a body sitting down or rising, nor a walker squeezing past a still body one radius and slack off)",
        value: count.to_string(),
        limit: "0".into(),
        pass: count == 0,
        fails: runs
            .iter()
            .filter_map(|m| {
                let (a, c, mm, t) = m.walk_close_first?;
                Some(format!(
                    "{} pair-ticks, the first bodies {a} and {c} {mm} mm apart: seed {}, tick {t}",
                    m.walk_close, m.seed
                ))
            })
            .collect(),
    });
    // 6
    let mut ratios: Vec<f64> = runs.iter().flat_map(|m| m.ratios.iter().copied()).collect();
    ratios.sort_by(f64::total_cmp);
    let p99 = ratios
        .get((ratios.len() * 99 / 100).min(ratios.len().saturating_sub(1)))
        .copied()
        .unwrap_or(0.0);
    let max = ratios.last().copied().unwrap_or(0.0);
    let pass = p99 <= WALK_RATIO_P99 && max <= WALK_RATIO_MAX;
    let worst = runs
        .iter()
        .max_by(|a, c| a.worst_ratio.0.total_cmp(&c.worst_ratio.0));
    lines.push(Line {
        bar: 6,
        what: "walked over measured at the grant, done walks with no hold over 1 s: p99 / max",
        value: format!("{p99:.2} / {max:.2} ({} walks)", ratios.len()),
        limit: format!("{WALK_RATIO_P99} / {WALK_RATIO_MAX}"),
        pass,
        fails: match (pass, worst) {
            (false, Some(m)) => vec![format!(
                "worst {:.2}: {}",
                m.worst_ratio.0,
                at(m, m.worst_ratio.1, &m.worst_ratio.2, m.worst_ratio.3)
            )],
            _ => Vec::new(),
        },
    });
    // 7
    let mut fails = Vec::new();
    let mut total = 0;
    for m in runs {
        total += m.sunk.len() + m.walk_outs + m.off_ground;
        for (k, t) in &m.sunk {
            fails.push(format!(
                "walk.body-sunk: seed {} body {k}, tick {t}",
                m.seed
            ));
        }
        if m.walk_outs > 0 {
            fails.push(format!("{} walk-outs: seed {}", m.walk_outs, m.seed));
        }
        if let Some((k, t, p)) = m.off_ground.gt(&0).then_some(m.off_first).flatten() {
            fails.push(format!(
                "{} ticks off the class's ground, the first body {k} ({}) at ({}, {}) mm: seed {}, tick {t}",
                m.off_ground,
                class_of(k).name(),
                p.x / 1000,
                p.z / 1000,
                m.seed
            ));
        }
    }
    lines.push(Line {
        bar: 7,
        what: "bodies sunk, walk-outs, ticks off the class's legal ground",
        value: total.to_string(),
        limit: "0".into(),
        pass: total == 0,
        fails,
    });
    // 8
    let fails: Vec<String> = digests
        .iter()
        .filter(|(_, a, c)| a != c)
        .map(|(seed, a, c)| format!("seed {seed}: {a} then {c}"))
        .collect();
    lines.push(Line {
        bar: 8,
        what: "the same seed run twice gives the same digest",
        value: if digests.is_empty() {
            "not run".into()
        } else {
            digests
                .iter()
                .map(|(s, a, _)| format!("seed {s} {a}"))
                .collect::<Vec<_>>()
                .join(", ")
        },
        limit: "same".into(),
        pass: fails.is_empty(),
        fails,
    });
    lines
}

fn reported(runs: &[Measured]) -> String {
    let mut sits: BTreeMap<String, (usize, usize)> = BTreeMap::new();
    let mut refused: BTreeMap<String, usize> = BTreeMap::new();
    for m in runs {
        for (k, (a, b)) in &m.sits {
            let e = sits.entry(k.clone()).or_default();
            e.0 += a;
            e.1 += b;
        }
        for (k, c) in &m.sit_refusals {
            *refused.entry(k.clone()).or_default() += c;
        }
    }
    let mut close: BTreeMap<&str, (usize, String)> = BTreeMap::new();
    for m in runs {
        for (k, (c, (a, b, mm, t))) in &m.walk_close_kinds {
            let e = close.entry(*k).or_insert_with(|| {
                (
                    0,
                    format!("bodies {a} and {b} {mm} mm, seed {}, tick {t}", m.seed),
                )
            });
            e.0 += c;
        }
    }
    let close: Vec<String> = close
        .iter()
        .map(|(k, (c, first))| format!("{k} {c} (first {first})"))
        .collect();
    let p99 = runs.iter().map(|m| m.tick_p99_ms).fold(0.0, f64::max);
    let fm50 = runs.iter().map(|m| m.first_move_p50_s).fold(0.0, f64::max);
    let fm95 = runs.iter().map(|m| m.first_move_p95_s).fold(0.0, f64::max);
    format!(
        "  reported: ticks off the class's surface, passages included {}; pairs nearer than their two radii at rest {} (pairs), walking {} (pair-ticks); sits asked/sat by class {:?}, refused {:?}; tick p99 {p99:.2} ms; order to first move p50 {fm50:.2} s, p95 {fm95:.2} s; faults {}, panicked {}; bar 5's pair-ticks by kind: {}",
        runs.iter().map(|m| m.off_ticks_all).sum::<usize>(),
        runs.iter().map(|m| m.radii_rest).sum::<usize>(),
        runs.iter().map(|m| m.radii_walk).sum::<usize>(),
        sits,
        refused,
        runs.iter().map(|m| m.faults).sum::<u64>(),
        runs.iter().map(|m| m.panicked).sum::<u64>(),
        close.join("; "),
    )
}

/// The gate: every scene over its seeds (`CROWD_GATE_SEEDS`, 3; `--fast` gives 1), the first seed of each run twice
/// for bar 8. Prints a table per scene and `crowd-gate: PASS` or `crowd-gate: FAIL`; writes JSON to
/// `CROWD_GATE_OUT` (`.local/crowd-gate/`). Run by `v2/tools/bench/crowd-gate/run.sh`.
#[test]
#[ignore = "the crowd gate: needs Eden's facts; run by v2/tools/bench/crowd-gate/run.sh"]
fn crowd_gate() {
    let seeds: u64 = std::env::var("CROWD_GATE_SEEDS")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(3);
    let scenes: Vec<String> = std::env::var("CROWD_GATE_SCENES")
        .map(|s| s.split(',').map(str::to_owned).collect())
        .unwrap_or_else(|_| vec!["mingle-24".into(), "event-60".into(), "indoors-12".into()]);
    let out = PathBuf::from(
        std::env::var("CROWD_GATE_OUT")
            .unwrap_or_else(|_| format!("{}/.local/crowd-gate", root_dir())),
    );
    std::fs::create_dir_all(&out).unwrap();
    let e = eden();
    println!(
        "crowd-gate: Eden 2026 from its facts with {} entries; bodies standard : medium : large = 5 : 5 : 1; giants and the showcase batches are not in version 1",
        e.kinds.len()
    );
    let _ = e.root;
    let mut all_pass = true;
    let mut json_scenes = Vec::new();
    for scene in &scenes {
        let mut runs = Vec::new();
        let mut digests = Vec::new();
        for seed in 0..seeds {
            if pair_traced().is_some_and(|p| p.0 != seed) {
                continue;
            }
            let t0 = std::time::Instant::now();
            let m = run_scene(&e, scene, seed);
            println!(
                "crowd-gate {scene} seed {seed}: {} orders, digest {}, {:.0} s",
                m.orders,
                m.digest,
                t0.elapsed().as_secs_f64()
            );
            if seed == 0 && pair_traced().is_none() {
                let again = run_scene(&e, scene, seed);
                digests.push((seed, m.digest.clone(), again.digest.clone()));
            }
            runs.push(m);
        }
        let lines = judge(scene, &runs, &digests);
        println!("crowd-gate {scene} ({} seeds):", runs.len());
        println!(
            "  {:>3} | {:<6} | {:<34} | {:<10} | what",
            "bar", "result", "measured", "bar value"
        );
        for l in &lines {
            println!(
                "  {:>3} | {:<6} | {:<34} | {:<10} | {}",
                l.bar,
                if l.pass { "PASS" } else { "FAIL" },
                l.value,
                l.limit,
                l.what
            );
            for f in l.fails.iter().take(12) {
                println!("      FAIL {f}");
            }
            all_pass &= l.pass;
        }
        println!("{}", reported(&runs));
        let bars_json: Vec<String> = lines
            .iter()
            .map(|l| {
                format!(
                    "{{\"bar\": {}, \"what\": {}, \"measured\": {}, \"limit\": {}, \"pass\": {}, \"fails\": [{}]}}",
                    l.bar,
                    json_str(l.what),
                    json_str(&l.value),
                    json_str(&l.limit),
                    l.pass,
                    l.fails.iter().map(|f| json_str(f)).collect::<Vec<_>>().join(", ")
                )
            })
            .collect();
        json_scenes.push(format!(
            "{{\"scene\": {}, \"seeds\": {}, \"bars\": [{}], \"reported\": {}}}",
            json_str(scene),
            runs.len(),
            bars_json.join(", "),
            json_str(reported(&runs).trim())
        ));
    }
    let verdict = if all_pass { "PASS" } else { "FAIL" };
    let report = format!(
        "{{\"format\": \"souls-crowd-gate/1\", \"verdict\": \"{verdict}\", \"scenes\": [{}]}}\n",
        json_scenes.join(", ")
    );
    std::fs::write(out.join("crowd-gate.json"), report).unwrap();
    println!("crowd-gate: {verdict}");
}

/// A smoke run for the harness itself: one short mingle (`CROWD_GATE_SMOKE_TICKS`).
#[test]
#[ignore = "needs Eden's facts"]
fn crowd_gate_smoke() {
    let e = eden();
    let s = serve_eden(&e, 11, 0, "smoke");
    let mut tx = Sender {
        s: &s,
        seq: vec![0; 11],
        orders: Vec::new(),
    };
    let mut rng = Mix(1);
    for k in 0..11 {
        if let Some((place, p)) = pick_thing(&s.places, class_of(k), s.at[k], &mut rng) {
            tx.send(1, k, Verb::Walk, place, Some(s.ground), point(p), None);
        }
    }
    if let Some((name, node)) = s.places.meetups.get(1).cloned() {
        tx.send(1, 0, Verb::Walk, name, Some(node), BTreeMap::new(), None);
    }
    if let Some((room, seat)) = s.places.seats.first().cloned() {
        tx.send(
            1,
            1,
            Verb::Walk,
            room,
            Some(seat),
            BTreeMap::new(),
            Some(seat),
        );
    }
    for t in 1..=1_200 {
        run_to(&s.run, t);
        tx.read(t);
    }
    for o in &tx.orders {
        println!(
            "smoke body {} ({}) {:?} to {}: expected {:?} us, answered {:?}",
            o.body,
            class_of(o.body).name(),
            o.verb,
            o.place,
            o.expected_us,
            o.answered
        );
    }
    let tr = tracks(&s);
    for (k, rows) in tr.iter().enumerate() {
        let frame = rows.last().map(|r| r.frame);
        let known = frame
            .and_then(|f| s.tree.handle(f))
            .and_then(|h| s.tree.node(h))
            .map(|n| {
                (
                    n.kind().as_str().to_owned(),
                    n.parent(),
                    n.place().map(|p| p.position),
                )
            });
        println!(
            "smoke body {k}: {} rows, last {:?} frame {:?} {known:?}",
            rows.len(),
            rows.last().map(|r| (r.tick, r.at, r.local)),
            frame.map(replica::world_model::show)
        );
    }
    s.run.world.stop();
}

/// #7671: a cafe seat a large body cannot take (indoors-12 seed 1 sent one to such a seat, `cd:8450` in the facts of
/// 10 Dec, and its sit was refused `souls:no-way`: no place for the large class to stand within a sit's reach of its
/// stand point) is not offered to a large body, by the world's published fact (`souls-place-classes/1`), and is offered
/// to a medium and a standard one. Found by what the fact says, not by id: an export of Eden numbers its things anew.
/// Also how long the start's judging takes on Eden.
#[test]
#[ignore = "needs Eden's facts"]
fn a_seat_a_class_cannot_take_is_not_offered_to_it() {
    let e = eden();
    let mut live = Replica::start(e.header.stored()).expect("a replica");
    live.apply(&Part::read(&start_part(&e, &[])).unwrap())
        .expect("Eden as imported");
    let next = live.tree().next();
    let (mut town, _) = towns(&e, live.tree().frozen(), next);
    let (seats, ..) = worldd::places::register(&mut town, &e.kinds);
    let t0 = std::time::Instant::now();
    let judged = worldd::place_classes::PlaceClasses::of(&mut town, &e.kinds, &seats);
    println!(
        "place classes judged for {} places in {} ms",
        seats.len(),
        t0.elapsed().as_millis()
    );
    let one = worldd::place_classes::PlaceClasses::of_on(&mut town, &e.kinds, &seats, 1);
    assert_eq!(
        one.to_json().to_json(),
        judged.to_json().to_json(),
        "the same fact on one thread"
    );
    let fact = judged.to_json();
    let p = places(&e, &town, &seats, &fact);
    let show = replica::world_model::show;
    let none = BTreeSet::new();
    let offered = |room: &str, size: Size, seat: Id| p.offered(room, size, &none).contains(&seat);
    let cafe: Vec<Id> = p
        .seats
        .iter()
        .filter(|(r, th)| r == "int-cafe" && !offered(r, Size::Large, *th))
        .map(|(_, th)| *th)
        .collect();
    println!(
        "cafe seats not offered to a large body: {}",
        cafe.iter()
            .map(|th| show(*th))
            .collect::<Vec<_>>()
            .join(", ")
    );
    assert!(
        !cafe.is_empty(),
        "every cafe seat is offered to a large body"
    );
    for seat in cafe {
        assert!(
            offered("int-cafe", Size::Medium, seat),
            "a medium body is not offered {}",
            show(seat)
        );
        assert!(
            offered("int-cafe", Size::Standard, seat),
            "a standard body is not offered {}",
            show(seat)
        );
    }
    let left = |size: Size| p.seats.iter().filter(|(_, th)| !p.takes(*th, size)).count();
    println!(
        "seats of the named rooms not offered: large {}, medium {}, standard {} of {}",
        left(Size::Large),
        left(Size::Medium),
        left(Size::Standard),
        p.seats.len()
    );
}

/// #7688: how long judging the place classes again takes after a god's edit that moves a building on Eden (the cafe,
/// 1 m east), as the edit checker's thread runs it ([`worldd::place_classes::PlaceClasses::edited`] on a town with the
/// edit installed, as the running world installs it), and how many places it judged again.
#[test]
#[ignore = "needs Eden's facts"]
fn place_classes_after_a_building_moves() {
    use replica::effects::{
        Actor as A, Body as B, Cause, Change, ChangeRec, Effect, Envelope, Rest,
    };
    let e = eden();
    let mut live = Replica::start(e.header.stored()).expect("a replica");
    live.apply(&Part::read(&start_part(&e, &[])).unwrap())
        .expect("Eden as imported");
    let next = live.tree().next();
    let (mut town, _) = towns(&e, live.tree().frozen(), next);
    let (seats, ..) = worldd::places::register(&mut town, &e.kinds);
    let mut fact = worldd::place_classes::PlaceClasses::of(&mut town, &e.kinds, &seats);
    let (cafe, _) = things_named(&e, &["int-cafe"]).remove(0);
    let thing = e.nodes[&cafe];
    let n = town.tree.node(town.tree.handle(thing).unwrap()).unwrap();
    let place = n.place().unwrap();
    let from = Frame {
        node: n.parent().unwrap(),
        slot: n.slot(),
    };
    let pose = Pose {
        frame: from,
        position: Vec3::new(
            place.position.x + 1_000_000,
            place.position.y,
            place.position.z,
        ),
        orientation: place.orientation,
        support: place.support,
    };
    let who = |k: u64| Id::new(Scope([0x7c; 16]), k).unwrap();
    let effect = Effect {
        envelope: Envelope {
            sequence: town.doors.next,
            at: 0,
            cause: Cause::Intent(who(1)),
            actor: A::Creator(who(2)),
            audience: Audience::Everyone,
            node: thing,
        },
        body: B::Changes(vec![ChangeRec {
            change: Change::Reparent {
                node: thing,
                from,
                pose,
            },
            rest: Rest::new(),
        }]),
        events: None,
        rest: Rest::new(),
    };
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(town.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![effect.to_value()])),
    ])))
    .unwrap();
    let p = Part::read(&bytes).unwrap();
    let mut base = town.tree.frozen();
    let (header, versions, basis) = (
        town.doors.header.clone(),
        town.versions.clone(),
        town.basis(),
    );
    let r =
        Town::rebuild_on(&mut base, &header, town.ground, &versions, &basis, &p).expect("rebuilt");
    println!("the cafe moved 1 m: ground built whole {}", r.whole());
    town.install(r, &p)
        .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
    let t0 = std::time::Instant::now();
    let changed = fact.edited(&mut town, &e.kinds, &seats, &BTreeSet::from([thing]));
    println!(
        "place classes judged again after the cafe moved: {} ms for {} places; changed {changed}",
        t0.elapsed().as_millis(),
        seats.len()
    );
    let fresh = worldd::place_classes::PlaceClasses::of(&mut town, &e.kinds, &seats)
        .to_json()
        .to_json();
    assert_eq!(fact.to_json().to_json(), fresh, "as a start would judge it");
}

/// #6525: a walk across the commons from its north-west corner to the south lawn, served, by a body of each class. It
/// goes by the west footpath, through points on the way (legs with no link); the ladder takes a point passed as a leg
/// done, so each walk arrives (before, each was ended `goal-unreachable` some 20 s in, measured from the first point).
#[test]
#[ignore = "needs Eden's facts"]
fn a_walk_across_the_commons_by_the_footpath_arrives() {
    let e = eden();
    for k in [0usize, 5, 10] {
        let s = serve_eden(&e, 11, 0, "commons");
        let mut tx = Sender {
            s: &s,
            seq: vec![0; 11],
            orders: Vec::new(),
        };
        let a = Vec3::new(-23_000_000, 0, -22_000_000);
        let b = Vec3::new(-16_000_000, 0, 62_000_000);
        tx.send(
            1,
            k,
            Verb::Walk,
            "start".into(),
            Some(s.ground),
            point(a),
            None,
        );
        for t in 1..=1_200 {
            run_to(&s.run, t);
            tx.read(t);
        }
        tx.send(
            1_201,
            k,
            Verb::Walk,
            "lawn".into(),
            Some(s.ground),
            point(b),
            None,
        );
        for t in 1_201..=3_200 {
            run_to(&s.run, t);
            tx.read(t);
        }
        s.run.world.stop();
        for o in &tx.orders {
            println!(
                "{} body {k}: {} answered {:?}",
                class_of(k).name(),
                o.place,
                o.answered
            );
            assert!(
                matches!(o.answered, Some((_, Ok(())))),
                "{} body to {}: {:?}",
                class_of(k).name(),
                o.place,
                o.answered
            );
        }
    }
}
