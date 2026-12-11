//! The walk gate on the new engine (#7805): for one template's facts (N1's import, `v2/tools/import-eden`), per place,
//! what a world started from it leaves no Soul able to walk to or use. It judges the world exactly as `worldd serve`
//! does at its start, by the engine's own rules, never a second movement path: the walk map from the world's entry
//! (`Town::set_entry`, `View::sealed`), the places a body sits or lies (`worldd::places::register`), which body classes
//! can take each (`worldd::place_classes`), and the forms whose walk point no body reaches (`worldd::no_reach`).
//!
//! - **A place** is a root thing of the template (a thing whose parent is the world): a building, a bench on the lawn.
//!   Each thing is counted under the root it stands in, by that root's name.
//! - **unreachable**: a thing whose nearest place to stand (within [`APPROACH`] of it, `View::stand_near`) is sealed
//!   off from the entry's ground; and a form whose walk point is `not-reached` (`no_reach`).
//! - **oneWay**: a place reached one way and not back. The walk map crosses every link both ways (N4), so a place the
//!   entry reaches reaches the entry: counted for the baseline's shape, it is 0 by construction.
//! - **noRoom**: a form whose walk point has no place a body may stand within its reach (`no-place-to-stand`).
//! - **goalless**: a thing with no place a body may stand within [`APPROACH`] of it, nor on a floor it holds (a walk
//!   to a building ends inside it): no walk to it can end.
//! - **float**: a root thing standing more than [`FLOAT`] above the ground under it (its terrain, or ground cover's top).
//! - **unusable**: a seat or bed (a body slot its entry declares) the world could not place, or one no admitted body
//!   class can take, including the standard build's standing-height admission.
//!
//! A thing on a course (a ride, a punt) moves and is not judged; nor is a landform or other area the template draws
//! across the ground (its walk goal is its edge, wherever the walker stands). No kind is named here: what a kind's
//! slots and forms are, its entry says.

// The report's lookups are by name, not on a tick (K12's map ban is `sim`'s).
#![allow(clippy::disallowed_types)]

use std::collections::{BTreeMap, BTreeSet};

use replica::ids::Id;
use replica::kinds::sizes::{Build, Size};
use replica::pose::Vec3;
use replica::rules::json::{self, Value as Json};

/// How far from a thing a walk to it may end, µm: today's approach (`standableNearV1`, 16 rings of 0.25 m), as the
/// C13 sweep measures it (`worldd/tests/eden.rs`).
pub const APPROACH: i64 = 4_000_000;
/// How far from a floor's origin a walk into the thing that holds it may end, µm: anywhere on a building's floor.
pub const INSIDE: i64 = 60_000_000;
/// A root thing standing more than this above the ground under it floats, µm (the old gate's 0.3 m).
pub const FLOAT: i64 = 300_000;
/// The walk classes judged by this gate. Vertical reach uses the engine's standard admitted build for each class.
pub const CLASSES: [Size; 3] = [Size::Standard, Size::Medium, Size::Large];
/// The metrics per place, in the report's order.
pub const METRICS: [&str; 6] = [
    "unreachable",
    "oneWay",
    "noRoom",
    "goalless",
    "float",
    "unusable",
];

/// One world's walk report: per place, how many of each metric, and every item counted, each with its place.
#[derive(Debug, Default)]
pub struct Report {
    pub name: String,
    pub things: usize,
    pub roots: usize,
    pub seats: usize,
    /// By metric: `[what, place]` (a float: `[what, metres above, place]`).
    pub items: BTreeMap<&'static str, Vec<Vec<String>>>,
}

impl Report {
    fn add(&mut self, metric: &'static str, item: Vec<String>) {
        self.items.entry(metric).or_default().push(item);
    }

    /// The count of `metric` in each place.
    pub fn places(&self) -> BTreeMap<String, BTreeMap<&'static str, usize>> {
        let mut out: BTreeMap<String, BTreeMap<&'static str, usize>> = BTreeMap::new();
        for (m, items) in &self.items {
            for i in items {
                let place = i.last().cloned().unwrap_or_default();
                *out.entry(place).or_default().entry(m).or_default() += 1;
            }
        }
        out
    }

    /// The report as JSON: its totals, per place, and the items, one per line so a baseline reads as a diff.
    pub fn to_json(&self) -> String {
        let q = |s: &str| Json::Str(s.to_owned()).to_json();
        let n = |m: &str| self.items.get(m).map_or(0, Vec::len);
        let mut t = format!(
            "{{\n  \"schemaVersion\": 1,\n  \"name\": {},\n  \"totals\": {{\"things\": {}, \"roots\": {}, \"seats\": {}",
            q(&self.name),
            self.things,
            self.roots,
            self.seats
        );
        for m in METRICS {
            t += &format!(", {}: {}", q(m), n(m));
        }
        t += "},\n  \"places\": {";
        let places = self.places();
        for (k, (place, counts)) in places.iter().enumerate() {
            let c: Vec<String> = counts
                .iter()
                .map(|(m, v)| format!("{}: {v}", q(m)))
                .collect();
            t += &format!(
                "{}\n    {}: {{{}}}",
                if k == 0 { "" } else { "," },
                q(place),
                c.join(", ")
            );
        }
        t += if places.is_empty() { "}" } else { "\n  }" };
        for m in METRICS {
            let items = self.items.get(m).map_or(&[][..], Vec::as_slice);
            t += &format!(",\n  {}: [", q(m));
            for (k, i) in items.iter().enumerate() {
                let row: Vec<String> = i.iter().map(|s| q(s)).collect();
                t += &format!(
                    "{}\n    [{}]",
                    if k == 0 { "" } else { "," },
                    row.join(", ")
                );
            }
            t += if items.is_empty() { "]" } else { "\n  ]" };
        }
        t + "\n}\n"
    }
}

/// The souls-entry/1 files under `dir`, by kind, in path order (as `worldd seed` reads `content/kinds`).
pub fn read_entries(dir: &std::path::Path, out: &mut Vec<(String, Json)>) -> std::io::Result<()> {
    let mut paths: Vec<_> = std::fs::read_dir(dir)?
        .map(|e| e.map(|e| e.path()))
        .collect::<Result<_, _>>()?;
    paths.sort();
    for p in paths {
        if p.is_dir() {
            read_entries(&p, out)?;
        } else if p.extension().is_some_and(|x| x == "json") {
            let Ok(v) = json::parse(&std::fs::read_to_string(&p)?) else {
                continue;
            };
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(Json::str)
            {
                out.push((k.to_owned(), v.clone()));
            }
        }
    }
    Ok(())
}

/// A client's name for a thing's id (`<scope hex>-<n>`), as the start's facts write it.
fn id_text(id: Id) -> String {
    format!(
        "{}-{}",
        replica::encode::to_hex(&id.scope().0),
        id.counter()
    )
}

/// Walks the world template `name`'s facts (`text`) would start, with the entries `kinds` (`content/kinds`) and its
/// entry at `entry` (µm, the open ground; `world.json`'s, else the origin, as `worldd serve` takes it).
pub fn walk(
    name: &str,
    text: &str,
    mut kinds: Vec<(String, Json)>,
    entry: Vec3,
) -> Result<Report, String> {
    let im =
        import_eden::load(text).map_err(|e| format!("{name}: the facts do not load: {e:?}"))?;
    // As `worldd seed` imports the entries: each stand point clear of its own kind's solids.
    let _ = import_eden::clear_stand_points(&im, &mut kinds);
    let facts = json::parse(text).map_err(|e| format!("{name}: {e:?}"))?;
    let (world, ground) = (im.nodes["world"], im.nodes["ground"]);
    // The facts' things: each one's name, its parent's id, and whether it is an area drawn across the ground.
    let mut named: BTreeMap<String, (String, Option<String>, bool)> = BTreeMap::new();
    for t in facts.get("things").and_then(Json::arr).unwrap_or(&[]) {
        let Some(id) = t.get("id").and_then(Json::str) else {
            continue;
        };
        let label = t
            .get("name")
            .and_then(Json::str)
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        let parent = t.get("parent").and_then(Json::str).map(str::to_owned);
        let area = t
            .get("worldShape")
            .is_some_and(|v| matches!(v, Json::Bool(true)));
        named.insert(id.to_owned(), (label.to_owned(), parent, area));
    }
    let root_of = |id: &str| {
        let mut id = id.to_owned();
        for _ in 0..64 {
            match named.get(&id).and_then(|t| t.1.clone()) {
                Some(p) if named.contains_key(&p) => id = p,
                _ => break,
            }
        }
        id
    };
    // Each judged thing's node: what the report calls it and its place (its root's name).
    let mut things: BTreeMap<Id, (String, String, bool)> = BTreeMap::new();
    for (key, node) in &im.nodes {
        let Some((label, parent, area)) = named.get(key) else {
            continue;
        };
        let root = root_of(key);
        let place = named.get(&root).map_or(root.clone(), |t| t.0.clone());
        things.insert(
            *node,
            (format!("{label} {key}"), place, parent.is_none() && !*area),
        );
        if *area {
            things.remove(node);
        }
    }
    let by_text: BTreeMap<String, Id> = things.keys().map(|id| (id_text(*id), *id)).collect();
    let header = import_eden::header(world, &im.rules).map_err(|e| format!("{name}: {e:?}"))?;
    let next = im.tree.to_state().next;
    let terrain = sim::ground::scene::Terrain::of(&im.tree, ground)?;
    let mut town = sim::walk::town::Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )?;
    town.prepare_classes(CLASSES)?;
    town.set_entry(entry);

    let mut r = Report {
        name: name.to_owned(),
        things: things.len(),
        roots: things.values().filter(|t| t.2).count(),
        ..Report::default()
    };
    // The start's own judgements: the places, which classes take each, the forms whose walk point no body reaches.
    let (places, ..) = worldd::places::register(&mut town, &kinds);
    let classes = worldd::place_classes::PlaceClasses::of(&mut town, &kinds, &places);
    // Moving slots are taken at their boarding stops, not at whichever airborne point the template records.
    // These are the same stop places the running world gives Slots::run, with height over each stop's floor.
    let boarding_heights: BTreeMap<(Id, u64), i64> = worldd::places::runs(&town, &kinds, &places)
        .into_iter()
        .filter_map(|(thing, run)| {
            run.stops
                .iter()
                .map(|(_, p)| p.place.height)
                .min()
                .map(|height| ((thing, run.slot), height))
        })
        .collect();
    let mut no_reach = worldd::no_reach::NoReach::of(&mut town, &kinds);
    no_reach.places_none_take(&town.tree, &kinds, &places, &classes);
    let (slots, _) = import_eden::body_slots(&town.tree, &kinds);
    r.seats = slots.len();
    let placed: BTreeSet<(Id, u64)> = places.iter().map(|p| (p.thing, p.place.slot)).collect();
    for s in &slots {
        let Some((what, place, _)) = things.get(&s.thing) else {
            continue;
        };
        let posture = if s.lie { "lie" } else { "sit" };
        if !placed.contains(&(s.thing, s.slot)) {
            r.add(
                "unusable",
                vec![
                    format!("{what} slot {} ({posture}, not placed)", s.slot),
                    place.clone(),
                ],
            );
        } else if let Err(reason) = sim::slots::check_place_reach(
            s.thing,
            boarding_heights
                .get(&(s.thing, s.slot))
                .copied()
                .unwrap_or(s.at.y.max(0)),
            &s.holds,
            sim::slots::standing_reach(Build::STANDARD),
        ) {
            r.add(
                "unusable",
                vec![
                    format!("{what} slot {} ({posture}, {})", s.slot, reason.name),
                    place.clone(),
                ],
            );
        } else if classes.none_can(s.thing, s.slot) {
            r.add(
                "unusable",
                vec![
                    format!("{what} slot {} ({posture}, no class takes it)", s.slot),
                    place.clone(),
                ],
            );
        }
    }
    if let Json::Obj(o) = no_reach.to_json()
        && let Some((_, Json::Arr(uses))) = o.iter().find(|(k, _)| k == "uses")
    {
        for u in uses {
            let s = |k: &str| u.get(k).and_then(Json::str).unwrap_or("").to_owned();
            let Some((what, place, _)) = by_text.get(&s("thing")).and_then(|id| things.get(id))
            else {
                continue;
            };
            let item = vec![
                format!("{what} {}:{}", s("form"), s("point")),
                place.clone(),
            ];
            match s("why").as_str() {
                worldd::no_reach::NOT_REACHED => r.add("unreachable", item),
                _ => r.add("noRoom", item),
            }
        }
    }
    // Each thing's own walk goal: the nearest place a standard body may stand within the approach of it, on the floor
    // that holds it; a root thing's height above the ground under it.
    let mut judged = Vec::new();
    for (&id, (what, place, root)) in &things {
        let tree = &town.tree;
        let Some(n) = tree.handle(id).and_then(|h| tree.node(h)) else {
            continue;
        };
        if n.fields().contains_key(&replica::schedule::F_COURSE) {
            continue;
        }
        let (Some(at), Some(parent)) = (n.place(), n.parent()) else {
            continue;
        };
        if *root
            && let Some(h) = terrain
                .as_ref()
                .and_then(|t| t.height_at(at.position.x, at.position.z))
            && at.position.y - h > FLOAT
        {
            let m = (at.position.y - h) / 100_000;
            r.add(
                "float",
                vec![
                    what.clone(),
                    format!("{}.{}", m / 10, m % 10),
                    place.clone(),
                ],
            );
        }
        judged.push((id, what.clone(), place.clone(), parent, at.position));
    }
    // The floors a body stands on, each with the things it stands in (a building's floor, under its building).
    let mut floors_of: BTreeMap<Id, Vec<Id>> = BTreeMap::new();
    for &floor in town.surfaces.keys() {
        let mut up = town
            .tree
            .handle(floor)
            .and_then(|h| town.tree.node(h))
            .and_then(|n| n.parent());
        while let Some(u) = up.filter(|&u| u != ground) {
            floors_of.entry(u).or_default().push(floor);
            up = town
                .tree
                .handle(u)
                .and_then(|h| town.tree.node(h))
                .and_then(|n| n.parent());
        }
    }
    let view = town.view();
    for (id, what, place, parent, at) in judged {
        // Its goal: beside it on the floor that holds it; for a thing a body walks into (a building), on its floors.
        let mut goals: Vec<(Id, Vec3)> = view
            .on_floor(parent, at)
            .and_then(|(on, p, _)| Some((on, view.stand_near(on, p, APPROACH, None)?)))
            .into_iter()
            .collect();
        if goals.is_empty() {
            for &f in floors_of.get(&id).map_or(&[][..], Vec::as_slice) {
                goals.extend(view.stand_near(f, Vec3::ZERO, INSIDE, None).map(|p| (f, p)));
            }
        }
        if goals.is_empty() {
            r.add("goalless", vec![what, place]);
        } else if goals.iter().all(|&(on, p)| view.sealed(on, p)) {
            r.add("unreachable", vec![format!("{what} (sealed off)"), place]);
        }
    }
    for items in r.items.values_mut() {
        items.sort();
    }
    Ok(r)
}
