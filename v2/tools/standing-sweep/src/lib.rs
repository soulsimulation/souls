//! The standing sweep (#8468): for one world's facts (a template's export, `v2/tools/import-eden`, with any plans
//! applied, `plans.mjs`), every standing place and whether a body of each class handed into it is let out again by
//! the world's own rule for a body that stood (#8451, `sim::slots::Slots::lets_out`). A hand into a standing
//! place the rule would never let out of is refused `place-no-stand-point`, so a place no class can take is a role
//! nobody can take.
//!
//! - **A standing place** is a slot a thing's entry declares that admits a body with no posture, or `stand`: a
//!   wardrobe's, a stage's spot, a balloon's rider, a lectern's speaker.
//! - The places are registered as `worldd serve` registers them at its start (`worldd::places::register`), with their
//!   things' footprints and lines of holds as serve gives them, on each class's own ground (`Town::prepare_classes`).
//! - Each place of a slot of several (its `most`) is judged on its own; a slot a class takes in some places and not
//!   others says how many.
//! - **Usable is proved, never assumed** (#8644). A class takes a place only where it has a surface of the place's
//!   floor, the rule lets it out, and a walk of the class there ends within reach: the world's own published place
//!   classes (`worldd::place_classes`, the fact a client reads) do not name it. A class with no surface of the floor
//!   is never counted as taking it (the world's hand-in passes over such a place, so the rule alone proves nothing
//!   there), nor is a class the rule lets out but no walk of it reaches.
//!
//! No kind is named here: what a kind's slots are, its entry says.

// The report's lookups are by name, not on a tick (K12's map ban is `sim`'s).
#![allow(clippy::disallowed_types)]

use std::collections::BTreeMap;

use replica::ids::{Id, Scope};
use replica::kinds::sizes::{Build, Size};
use replica::rules::json::{self, Value as Json};
use sim::controller::Stance;
use replica::pose::Vec3;
use sim::slots::PlaceAt;

/// The classes judged, smallest first.
pub const CLASSES: [Size; 5] = Size::ALL;

/// What a class finds at one standing slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Let out of every place of the slot.
    Takes,
    /// Let out of `k` of the slot's `of` places.
    Some(u32, u32),
    /// Let out of none: every hand in is refused `place-no-stand-point`.
    None,
    /// Let out, but no walk of the class ends within reach of a place it is let out of: the world's published place
    /// classes name the class (`worldd::place_classes`), and its walk there is refused `souls:no-way`.
    NoWalk,
    /// The class has no surface of the slot's floor: the world judges no rise there, and lets it in. Unusable, never
    /// a pass: nothing a body of the class stands on is there.
    NoFloor,
}

impl Verdict {
    fn word(self) -> String {
        match self {
            Verdict::Takes => "takes".into(),
            Verdict::Some(k, of) => format!("{k} of {of}"),
            Verdict::None => "none".into(),
            Verdict::NoWalk => "no walk".into(),
            Verdict::NoFloor => "no floor".into(),
        }
    }
    /// Whether a body of this class can take the slot at all: let out of at least one of its places and walked to.
    /// Never for a class with no floor there (#8644).
    pub fn takes(self) -> bool {
        matches!(self, Verdict::Takes | Verdict::Some(..))
    }

    /// The verdict for one class at a slot of `most` places: `floor` whether the class has a surface of the slot's
    /// floor, `out` how many of its places let the class out, `walks` whether a walk of the class ends within reach of
    /// a place that lets it out (the world's place classes do not name it).
    pub fn of(floor: bool, out: u32, most: u32, walks: bool) -> Verdict {
        match (floor, out, walks) {
            (false, ..) => Verdict::NoFloor,
            (true, 0, _) => Verdict::None,
            (true, _, false) => Verdict::NoWalk,
            (true, k, true) if k >= most => Verdict::Takes,
            (true, k, true) => Verdict::Some(k, most),
        }
    }
}

/// One standing slot and what each class finds there.
#[derive(Clone, Debug)]
pub struct Row {
    /// The thing's name and facts id.
    pub thing: String,
    /// The root it stands in, by name.
    pub place: String,
    /// The thing's entry.
    pub kind: String,
    /// The slot's name in the entry, and its number.
    pub slot: String,
    pub n: u64,
    /// How many bodies it holds.
    pub most: u32,
    /// By class, in [`CLASSES`]' order.
    pub classes: Vec<Verdict>,
    /// By class: whether the point a walk to take one of its places aims at ([`sim::slots::PlaceAt::walk_end_of`],
    /// standing) is ground on the class's walk map, so a walk there is not refused `destination-gone` for want of one
    /// (`sim::walk::town::View::on_map`).
    pub end_on_map: Vec<bool>,
    /// The slot's point on its floor, mm in the floor's frame (the world's on open ground, else its room's).
    pub at: [i64; 3],
}

/// A seat or bed: its root, thing, kind and slot, and by class whether a body is let out (`None`: no floor).
pub type SeatRow = (String, String, String, u64, Vec<Option<bool>>);

/// One world's sweep.
#[derive(Debug, Default)]
pub struct Report {
    pub name: String,
    /// Standing slots the entries declare on the world's things, and how many of them the world registered.
    pub declared: usize,
    pub rows: Vec<Row>,
    /// Declared standing slots the world placed no place for (no floor under it, or past the thing's own slots).
    pub unplaced: Vec<[String; 4]>,
    /// The seats and beds in the roots asked for (`seats_in`), each with whether a body of each class sat (or lain)
    /// in its first place is let out again, by the same entry rule (`None`: no floor for the class):
    /// `[place, thing, kind, slot, [classes]]`.
    pub seats: Vec<SeatRow>,
}

impl Report {
    /// The slots no class takes.
    pub fn none_take(&self) -> impl Iterator<Item = &Row> {
        self.rows
            .iter()
            .filter(|r| r.classes.iter().all(|v| !v.takes()))
    }
    /// The slots some classes take and others do not, or some take in only some of their places.
    pub fn some_take(&self) -> impl Iterator<Item = &Row> {
        self.rows.iter().filter(|r| {
            r.classes.iter().any(|v| v.takes()) && r.classes.iter().any(|v| *v != Verdict::Takes)
        })
    }

    /// The report as JSON: the counts per class, then the rows any class finds short, one per line.
    pub fn to_json(&self) -> String {
        let q = |s: &str| Json::Str(s.to_owned()).to_json();
        let mut t = format!(
            "{{\n  \"schemaVersion\": 1,\n  \"name\": {},\n  \"declared\": {},\n  \"registered\": {},\n  \"classes\": {{",
            q(&self.name),
            self.declared,
            self.rows.len()
        );
        for (k, size) in CLASSES.iter().enumerate() {
            let n =
                |f: &dyn Fn(Verdict) -> bool| self.rows.iter().filter(|r| f(r.classes[k])).count();
            t += &format!(
                "{}\n    {}: {{\"takes\": {}, \"some\": {}, \"none\": {}, \"noWalk\": {}, \"noFloor\": {}}}",
                if k == 0 { "" } else { "," },
                q(size.name()),
                n(&|v| v == Verdict::Takes),
                n(&|v| matches!(v, Verdict::Some(..))),
                n(&|v| v == Verdict::None),
                n(&|v| v == Verdict::NoWalk),
                n(&|v| v == Verdict::NoFloor)
            );
        }
        t += "\n  },\n  \"noneTake\": [";
        let row = |r: &Row| {
            let c: Vec<String> = r.classes.iter().map(|v| q(&v.word())).collect();
            let ends: Vec<&str> = r
                .end_on_map
                .iter()
                .map(|&b| if b { "true" } else { "false" })
                .collect();
            format!(
                "[{}, {}, {}, {}, {}, [{}], [{}, {}, {}], [{}]]",
                q(&r.place),
                q(&r.thing),
                q(&r.kind),
                q(&r.slot),
                r.most,
                c.join(", "),
                r.at[0],
                r.at[1],
                r.at[2],
                ends.join(", ")
            )
        };
        let list = |rows: Vec<&Row>| {
            let mut s = String::new();
            for (k, r) in rows.iter().enumerate() {
                s += &format!("{}\n    {}", if k == 0 { "" } else { "," }, row(r));
            }
            s + if rows.is_empty() { "]" } else { "\n  ]" }
        };
        t += &list(self.none_take().collect());
        t += ",\n  \"someTake\": [";
        t += &list(self.some_take().collect());
        t += ",\n  \"unplaced\": [";
        for (k, u) in self.unplaced.iter().enumerate() {
            let c: Vec<String> = u.iter().map(|s| q(s)).collect();
            t += &format!("{}\n    [{}]", if k == 0 { "" } else { "," }, c.join(", "));
        }
        t += if self.unplaced.is_empty() {
            "]"
        } else {
            "\n  ]"
        };
        if !self.seats.is_empty() {
            t += ",\n  \"seats\": [";
            for (k, (place, thing, kind, n, by)) in self.seats.iter().enumerate() {
                let c: Vec<String> = by
                    .iter()
                    .map(|b| {
                        q(match b {
                            Some(true) => "rises",
                            Some(false) => "none",
                            None => "no floor",
                        })
                    })
                    .collect();
                t += &format!(
                    "{}\n    [{}, {}, {}, {n}, [{}]]",
                    if k == 0 { "" } else { "," },
                    q(place),
                    q(thing),
                    q(kind),
                    c.join(", ")
                );
            }
            t += "\n  ]";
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

/// A kind's standing slots, by number (its entry's order, from 1): name and most.
fn standing(entry: &Json) -> BTreeMap<u64, (String, u32)> {
    let slots = entry.get("slots").and_then(Json::obj).unwrap_or(&[]);
    (1u64..)
        .zip(slots)
        .filter(|(_, (_, s))| {
            s.get("admits").and_then(Json::str) == Some("body")
                && matches!(s.get("posture").and_then(Json::str), None | Some("stand"))
        })
        .map(|(n, (name, s))| {
            let most = match s.get("most") {
                Some(Json::Int(m)) => u32::try_from(*m).unwrap_or(1).max(1),
                _ => 1,
            };
            (n, (name.clone(), most))
        })
        .collect()
}

/// The facts `text` with each thing a plan placed (`plans.mjs` marks it `plan`) given the boxes and slot points a live
/// world gives a thing placed new, unless the facts hold its own: `worldd::buildsafe::stand_as_kinds`, the creator's
/// place's own step, on a place of the thing's entry. So a placed stand blocks the walkers and rises around it as it
/// does in the world the plan was applied to.
pub fn stand_placed(text: &str, kinds: &[(String, Json)]) -> Result<String, String> {
    use replica::edit::{Edit, Op, Ref, Spot};
    use replica::encode::{Name, Value};
    use replica::pose::{Quat, Support, Vec3};
    use replica::world_model::Audience;
    if !text.contains("\"plan\"") {
        return Ok(text.to_owned());
    }
    let mut facts = json::parse(text)?;
    let entries = Json::Obj(kinds.to_vec());
    let structure = sim::structure::Structure::from_entries(&entries);
    let id = Id::new(Scope([0x8b; 16]), 2).ok_or("an id")?;
    let ints = |v: &Value| -> Option<Json> {
        match v {
            Value::Uint(u) => Some(Json::Int(i128::from(*u))),
            Value::Nint(n) => Some(Json::Int(-1 - i128::from(*n))),
            Value::Array(a) => a
                .iter()
                .map(|x| match x {
                    Value::Uint(u) => Some(Json::Int(i128::from(*u))),
                    Value::Nint(n) => Some(Json::Int(-1 - i128::from(*n))),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .map(Json::Arr),
            _ => None,
        }
    };
    let Json::Obj(top) = &mut facts else {
        return Err("facts: not an object".into());
    };
    let Some((_, Json::Arr(things))) = top.iter_mut().find(|(k, _)| k == "things") else {
        return Err("facts: no things".into());
    };
    for t in things.iter_mut() {
        let Json::Obj(t) = t else { continue };
        let get = |k: &str| t.iter().find(|(n, _)| n == k).map(|(_, v)| v);
        if get("plan").is_none() || get("solids").is_some() {
            continue;
        }
        let Some(kind) = get("entry")
            .or(get("def"))
            .and_then(Json::str)
            .and_then(Name::new)
        else {
            continue;
        };
        let mut edit = Edit {
            intent: id,
            actor: replica::effects::Actor::Creator(id),
            planned: 0,
            ops: vec![Op::Place {
                name: 1,
                kind,
                parent: Ref::Node(id),
                at: Spot {
                    slot: None,
                    position: Vec3::new(0, 0, 0),
                    orientation: Quat::IDENTITY,
                    support: Support::None,
                },
                audience: Audience::Everyone,
                fields: std::collections::BTreeMap::new(),
            }],
            claim: None,
        };
        worldd::buildsafe::stand_as_kinds(
            &mut edit,
            &entries,
            &structure,
            &std::collections::BTreeSet::new(),
        )
        .map_err(|r| format!("{}: {}", r.name, r.detail))?;
        let has_slots = get("slots").is_some();
        let Some(Op::Place { fields, .. }) = edit.ops.pop() else {
            continue;
        };
        if let Some(Value::Array(rows)) = fields.get(&sim::ground::scene::F_SOLIDS) {
            let rows: Vec<Json> = rows.iter().filter_map(ints).collect();
            t.push(("solids".into(), Json::Arr(rows)));
        }
        if !has_slots && let Some(Value::Array(rows)) = fields.get(&sim::ground::scene::F_SLOTS) {
            // Field 13's `[n, x, y, z, yaw, capacity]` as the facts' slot rows the import reads back.
            let rows: Vec<Json> = rows
                .iter()
                .filter_map(|r| match ints(r)? {
                    Json::Arr(r) if r.len() >= 6 => Some(Json::object([
                        ("n", r[0].clone()),
                        ("at", Json::Arr(r[1..4].to_vec())),
                        ("yaw", r[4].clone()),
                        ("capacity", r[5].clone()),
                    ])),
                    _ => None,
                })
                .collect();
            t.push(("slots".into(), Json::Arr(rows)));
        }
    }
    Ok(facts.to_json())
}

/// Sweeps the world the facts `text` start (`name` in the report), with the entries `kinds` (`content/kinds`).
pub fn sweep(name: &str, text: &str, kinds: Vec<(String, Json)>) -> Result<Report, String> {
    sweep_with(name, text, kinds, &[])
}

/// [`sweep`], with the seats and beds of the roots named `seats_in` (each one's rise per class, [`Report::seats`]).
pub fn sweep_with(
    name: &str,
    text: &str,
    mut kinds: Vec<(String, Json)>,
    seats_in: &[String],
) -> Result<Report, String> {
    let err = |e: &dyn std::fmt::Debug| format!("{name}: {e:?}");
    let placed = stand_placed(text, &kinds).map_err(|e| err(&e))?;
    let text = placed.as_str();
    // As `worldd seed` imports the entries: each stand point clear of its own kind's solids; then as serve loads them.
    let _ =
        import_eden::clear_stand_points(&import_eden::load(text).map_err(|e| err(&e))?, &mut kinds);
    let texts: Vec<(String, String)> = kinds
        .iter()
        .map(|(k, e)| (k.clone(), e.to_json()))
        .collect();
    let im = import_eden::load_with(text, &texts).map_err(|e| err(&e))?;
    let facts = json::parse(text).map_err(|e| err(&e))?;
    let mut label: BTreeMap<String, (String, Option<String>)> = BTreeMap::new();
    for t in facts.get("things").and_then(Json::arr).unwrap_or(&[]) {
        let Some(id) = t.get("id").and_then(Json::str) else {
            continue;
        };
        let n = t
            .get("name")
            .and_then(Json::str)
            .filter(|s| !s.is_empty())
            .unwrap_or(id);
        label.insert(
            id.to_owned(),
            (
                n.to_owned(),
                t.get("parent").and_then(Json::str).map(str::to_owned),
            ),
        );
    }
    let root_of = |id: &str| {
        let mut id = id.to_owned();
        for _ in 0..64 {
            match label.get(&id).and_then(|t| t.1.clone()) {
                Some(p) if label.contains_key(&p) => id = p,
                _ => break,
            }
        }
        label.get(&id).map_or(id, |t| t.0.clone())
    };
    // Each node's facts thing: its name and id, and its root's name.
    let named: BTreeMap<Id, (String, String)> = im
        .nodes
        .iter()
        .filter_map(|(key, node)| {
            let (n, _) = label.get(key)?;
            Some((*node, (format!("{n} {key}"), root_of(key))))
        })
        .collect();
    let (world, ground) = (im.nodes["world"], im.nodes["ground"]);
    let header = import_eden::header(world, &im.rules).map_err(|e| err(&e))?;
    let next = im.tree.to_state().next;
    let mut town = sim::walk::town::Town::new(
        im.tree,
        ground,
        sim::links::Doors::new(header, im.rules, next),
    )?;
    town.prepare_classes(CLASSES)?;
    let by_kind: BTreeMap<&str, &Json> = kinds.iter().map(|(k, e)| (k.as_str(), e)).collect();
    let (places, ..) = worldd::places::register(&mut town, &kinds);

    // Every standing slot the entries declare on the world's things: (thing, slot) -> (entry, slot name, most).
    let mut declared: BTreeMap<(Id, u64), (String, String, u32)> = BTreeMap::new();
    let mut stack = vec![town.tree.root()];
    while let Some(h) = stack.pop() {
        stack.extend(town.tree.children(h).unwrap_or(&[]).iter().copied());
        let Some(node) = town.tree.node(h) else {
            continue;
        };
        let entry = import_eden::entry_name(node.kind().as_str(), node.fields());
        let Some(e) = by_kind.get(entry) else {
            continue;
        };
        for (n, (slot, most)) in standing(e) {
            declared.insert((node.id(), n), (entry.to_owned(), slot, most));
        }
    }

    // The places as serve holds them: each with its thing's footprint on its floor and its line of holds.
    let mut slots = sim::slots::Slots::new();
    let owns: std::collections::BTreeSet<(Id, Id)> =
        places.iter().map(|p| (p.thing, p.floor)).collect();
    for p in &places {
        slots.add(p.clone()).map_err(|e| err(&e))?;
    }
    for (thing, floor) in owns {
        slots.footprint(thing, worldd::places::footprint(&town.tree, thing, floor));
    }
    for (thing, slot, line, grips) in worldd::places::holds(&town, &kinds) {
        slots.set_holds(thing, slot, line);
        slots.set_grips(thing, slot, grips);
    }

    // What the world publishes of each place for each class (the walk to it and the rise out), and whether each place's
    // standing walk end is ground on each class's walk map.
    let place_classes = worldd::place_classes::PlaceClasses::of(&mut town, &kinds, &places);
    let mut end_on_map: BTreeMap<(Id, u64), Vec<bool>> = BTreeMap::new();
    for size in CLASSES {
        let view = town.view_for_size(size).map_err(|e| err(&e))?;
        for p in &places {
            let on = (0..p.most()).any(|k| {
                p.walk_end_of(k, Stance::Stand)
                    .is_ok_and(|end| view.on_map(p.floor, end))
            });
            end_on_map
                .entry((p.thing, p.place.slot))
                .or_default()
                .push(on);
        }
    }

    // PROBE (#8644, temporary): every judged fact of the places whose thing's name holds SWEEP_PROBE.
    if let Ok(probe) = std::env::var("SWEEP_PROBE") {
        for size in CLASSES {
            let build = Build { size, ..Build::STANDARD };
            let floor_of = |p: &PlaceAt| town.surfaces_for(size).is_some_and(|f| f.contains_key(&p.floor));
            let floors: Vec<bool> = places.iter().map(floor_of).collect();
            let view = town.view_for_size(size).map_err(|e| err(&e))?;
            for (p, has_floor) in places.iter().zip(floors) {
                let Some((thing, place)) = named.get(&p.thing) else { continue };
                let Some((kind, ..)) = declared.get(&(p.thing, p.place.slot)) else { continue };
                if !probe.split(',').any(|q| thing.contains(q) || kind.contains(q)) {
                    continue;
                }
                let mm = |v: Vec3| [v.x / 1000, v.y / 1000, v.z / 1000];
                let stand = p.stand().ok();
                let end = p.walk_end_of(0, Stance::Stand).ok();
                let more = size.reach_more_mm() * 1000;
                let tries: Vec<String> = [("sit", 300_000 + more), ("any", replica::moves::REACH_MOST + 600_000 + more)]
                    .iter()
                    .map(|(n, reach)| {
                        let r = end.map(|e| view.walk_end(p.floor, e, *reach, None, None, None, None));
                        match r {
                            Some(Ok((f, to))) => format!("{n}:{}mm->{:?} on {f:?} onMap={}", reach / 1000, mm(to), view.on_map(f, to)),
                            Some(Err(e)) => format!("{n}:{}mm->ERR {e}", reach / 1000),
                            None => format!("{n}: no end"),
                        }
                    })
                    .collect();
                eprintln!(
                    "PROBE {} | {} | {kind} | {} slot {} | {} | floor {:?} hasFloor={} | point {:?} stand {:?} end {:?} endOnMap={} standOnMap={} cannot={} sealed={} | {}",
                    place, thing, p.place.slot, p.most(), size.name(), p.floor, has_floor,
                    mm(p.point), stand.map(mm), end.map(mm),
                    end.is_some_and(|e| view.on_map(p.floor, e)),
                    stand.is_some_and(|e| view.on_map(p.floor, e)),
                    place_classes.cannot(p.thing, p.place.slot, size),
                    end.is_some_and(|e| view.sealed(p.floor, e)),
                    tries.join(" ; ")
                );
                let _ = build;
            }
        }
    }

    let body = Id::new(Scope([0x8b; 16]), 1).ok_or_else(|| format!("{name}: a body id"))?;
    let mut r = Report {
        name: name.to_owned(),
        declared: declared.len(),
        ..Report::default()
    };
    let mut seen = std::collections::BTreeSet::new();
    for p in &places {
        let Some((kind, slot, _)) = declared.get(&(p.thing, p.place.slot)) else {
            continue;
        };
        seen.insert((p.thing, p.place.slot));
        let (thing, place) = named
            .get(&p.thing)
            .cloned()
            .unwrap_or_else(|| (format!("{:?}", p.thing), String::new()));
        let mut classes = Vec::new();
        for size in CLASSES {
            let build = Build {
                size,
                ..Build::STANDARD
            };
            let mut out = 0;
            let mut floor = true;
            for spot in 0..p.most() {
                match slots
                    .lets_out(&town, p, spot, Stance::Stand, body, build)
                    .map_err(|e| err(&e))?
                {
                    None => floor = false,
                    Some(true) => out += 1,
                    Some(false) => {}
                }
            }
            let walks = !place_classes.cannot(p.thing, p.place.slot, size);
            if std::env::var("SWEEP_PROBE").is_ok_and(|q| q.split(',').any(|q| thing.contains(q) || kind.contains(q))) {
                eprintln!("PROBE-RISE {place} | {thing} | {kind} | {} | floor={floor} out={out}/{} walks={walks}", size.name(), p.most());
            }
            classes.push(Verdict::of(floor, out, p.most(), walks));
        }
        r.rows.push(Row {
            thing,
            place,
            kind: kind.clone(),
            slot: slot.clone(),
            n: p.place.slot,
            most: p.most(),
            classes,
            end_on_map: end_on_map
                .remove(&(p.thing, p.place.slot))
                .unwrap_or_default(),
            at: [p.point.x / 1000, p.point.y / 1000, p.point.z / 1000],
        });
    }
    for p in &places {
        let Some((thing, place)) = named.get(&p.thing) else {
            continue;
        };
        if declared.contains_key(&(p.thing, p.place.slot)) || !seats_in.contains(place) {
            continue;
        }
        let kind = town
            .tree
            .handle(p.thing)
            .and_then(|h| town.tree.node(h))
            .map_or(String::new(), |n| {
                import_eden::entry_name(n.kind().as_str(), n.fields()).to_owned()
            });
        // A bed's place is lain in, any other seat's sat in: the stance the hand-in judges it in.
        let lies = by_kind
            .get(kind.as_str())
            .and_then(|e| e.get("slots").and_then(Json::obj))
            .and_then(|s| s.get(usize::try_from(p.place.slot).ok()?.checked_sub(1)?))
            .is_some_and(|(_, s)| s.get("posture").and_then(Json::str) == Some("lie"));
        let stance = if lies { Stance::Lie } else { Stance::Sit };
        let mut by = Vec::new();
        for size in CLASSES {
            let build = Build {
                size,
                ..Build::STANDARD
            };
            by.push(
                slots
                    .lets_out(&town, p, 0, stance, body, build)
                    .map_err(|e| err(&e))?,
            );
        }
        r.seats
            .push((place.clone(), thing.clone(), kind, p.place.slot, by));
    }
    for ((thing, n), (kind, slot, _)) in &declared {
        if !seen.contains(&(*thing, *n)) {
            let (t, place) = named
                .get(thing)
                .cloned()
                .unwrap_or_else(|| (format!("{thing:?}"), String::new()));
            r.unplaced.push([place, t, kind.clone(), slot.clone()]);
        }
    }
    r.rows
        .sort_by(|a, b| (&a.place, &a.thing, a.n).cmp(&(&b.place, &b.thing, b.n)));
    Ok(r)
}
