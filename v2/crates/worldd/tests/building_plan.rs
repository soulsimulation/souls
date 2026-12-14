//! #8150 A1: a building placed on Eden plans in at most 500 ms at p95, judged as the whole-world guard judges it. A
//! cottage is placed on Eden's open ground at 20 spots, as the world's checker plans it: its parts added by
//! `buildsafe::with_buildings`, checked, then `sim::edit::plan_classes` on the checker's town (timed). Each is planned
//! again with the whole-world guard (`sim::edit::plan`, the whole ground built on both sides), and both plans are
//! committed with the same bodies standing about the spot, some where the cottage stands: the verdicts and the parts
//! committed are the same.
//!
//! `cargo test -p worldd --release --test building_plan -- --ignored --nocapture`, with Eden's facts exported with its
//! map (`v2/tools/import-eden/README.md`; `EDEN_FACTS` to name another file).

// Times its own runs: the wall-clock rule (K7) binds the engine, not this test.
#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::time::Instant;

use replica::apply::Replica;
use replica::edit::{Edit, Op, Ref, Spot, World, check};
use replica::effects::Actor;
use replica::encode::Name;
use replica::ids::{Id, Minter, Scope};
use replica::pose::{Frame, Quat, Support, Vec3};
use replica::rules::json::{self, Value as Json};
use replica::world_model::Audience;
use sim::edit::safety::{Known, Who};
use sim::links::Doors;
use sim::routes::ALL;
use sim::walk::town::Town;

fn root() -> String {
    format!("{}/../../..", env!("CARGO_MANIFEST_DIR"))
}

/// Every `souls-entry/1` under `content/kinds`, by kind: as text, and as the one object the checker reads.
fn entries() -> (Vec<(String, String)>, Json) {
    fn walk(dir: &std::path::Path, out: &mut Vec<(String, String)>) {
        let mut paths: Vec<_> = std::fs::read_dir(dir)
            .unwrap()
            .filter_map(|e| Some(e.ok()?.path()))
            .collect();
        paths.sort();
        for p in paths {
            if p.is_dir() {
                walk(&p, out);
            } else if p.extension().is_some_and(|x| x == "json") {
                let text = std::fs::read_to_string(&p).unwrap();
                let Ok(v) = json::parse(&text) else { continue };
                if v.get("format").and_then(Json::str) != Some("souls-entry/1") {
                    continue;
                }
                if let Some(kind) = v.get("kind").and_then(Json::str) {
                    out.push((kind.to_owned(), v.to_json()));
                }
            }
        }
    }
    let mut texts = Vec::new();
    walk(
        &std::path::Path::new(&root()).join("content/kinds"),
        &mut texts,
    );
    let body: Vec<String> = texts
        .iter()
        .map(|(k, t)| format!("{}:{t}", Json::Str(k.clone()).to_json()))
        .collect();
    let all = json::parse(&format!("{{{}}}", body.join(","))).expect("the entries");
    (texts, all)
}

struct Eden {
    live: Replica,
    town: Town,
    ground: Id,
    world: World,
    entries: Json,
    cottage: String,
}

fn eden() -> Eden {
    let path = std::env::var("EDEN_FACTS")
        .unwrap_or_else(|_| format!("{}/.local/import-eden/eden-2026.facts.json", root()));
    let text = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    let (texts, entries) = entries();
    let im = import_eden::load_with(&text, &texts).expect("Eden loads");
    let (world_node, ground) = (im.nodes["world"], im.nodes["ground"]);
    let h = import_eden::header(world_node, &im.rules).expect("a header");
    let next = im.tree.to_state().next;
    let cottage = im
        .rules
        .kinds
        .keys()
        .find(|k| k.starts_with("eden:cottage@"))
        .expect("Eden's cottage kind")
        .clone();
    let doors = Doors::new(h.clone(), im.rules.clone(), next);
    let town = Town::new(im.tree.frozen(), ground, doors).expect("Eden's town");
    Eden {
        live: Replica::restored(h, im.tree, next),
        town,
        ground,
        world: World {
            creator: Id::new(Scope([0xc0; 16]), 1).expect("an id"),
            kinds: im.rules.kinds.clone(),
        },
        entries,
        cottage,
    }
}

impl Eden {
    /// A cottage placed at (`x`, `z`) m on the open ground, as the checker takes it: its parts added, then checked.
    /// The same spot gives the same edit, by the same intent.
    fn checked(&self, x: i64, z: i64) -> Result<replica::edit::Checked, replica::edit::Refused> {
        let mut e = Edit {
            claim: None,
            intent: Id::new(Scope([0x11; 16]), ((x + 1_000) * 10_000 + z + 1_000) as u64)
                .expect("an id"),
            actor: Actor::Creator(self.world.creator),
            planned: self.live.version(),
            ops: vec![Op::Place {
                name: 1,
                kind: Name::new(&self.cottage).expect("a name"),
                parent: Ref::Node(self.ground),
                at: Spot {
                    slot: None,
                    position: Vec3::new(x * 1_000_000, 0, z * 1_000_000),
                    orientation: Quat::IDENTITY,
                    support: Support::None,
                },
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            }],
        };
        worldd::buildsafe::with_buildings(
            &mut e,
            &self.entries,
            &self.world.kinds,
            self.live.tree(),
        )?;
        check(e, &self.live.frozen(), &self.world)
    }
}

/// Bodies on the open ground about (`x`, `z`) m: where the cottage stands and around it, each that stands on the
/// ground, with a different set of abilities.
fn bodies(w: &Eden, x: i64, z: i64) -> Vec<Who> {
    let surface = &w.town.surfaces[&w.ground];
    let frame = Frame {
        node: w.ground,
        slot: None,
    };
    let offsets = [
        (0, 0),
        (2, 1),
        (-2, -1),
        (9, 0),
        (-9, 0),
        (0, 9),
        (0, -9),
        (7, 7),
        (-7, -7),
        (12, -5),
    ];
    let mut out = Vec::new();
    for (k, (dx, dz)) in offsets.into_iter().enumerate() {
        let id = |n: u64| Id::new(Scope([0xb0; 16]), n).expect("an id");
        let at = Vec3::new((x + dx) * 1_000_000, 0, (z + dz) * 1_000_000);
        let Ok(b) = surface.place(id(1 + k as u64), frame, at, Quat::IDENTITY) else {
            continue;
        };
        out.push(Who {
            soul: id(100 + k as u64),
            body: b.id,
            pose: b.pose,
            has: (k as u8) & ALL,
            crossing: None,
            rise: None,
        });
    }
    out
}

/// The verdict of committing `planned` on a copy of the world with `bodies` standing: the refusal's name and detail,
/// or the bytes of the part committed.
fn verdict(w: &Eden, planned: &sim::edit::Planned, bodies: &[Who]) -> Result<Vec<u8>, String> {
    let mut live = w.live.frozen();
    let mut minter = Minter::new(Scope([0x77; 16]));
    sim::edit::commit(&mut live, &mut minter, planned, bodies, 1_000)
        .map(|done| replica::encode::encode(&done.part.to_value()).expect("the part's bytes"))
        .map_err(|r| format!("{}: {}", r.name, r.detail))
}

#[test]
#[ignore = "a measure: needs Eden's facts exported with its map; release build"]
fn eden_a_cottage_plans_within_500_ms_and_judges_as_the_whole_world_guard() {
    let w = eden();
    let copy = w.live.frozen();
    let spots: Vec<(i64, i64)> = (0..5)
        .flat_map(|i| (0..4).map(move |j| (-200 + i * 100, -150 + j * 100)))
        .collect();
    let (mut ms, mut refused) = (Vec::new(), 0);
    for (x, z) in spots {
        let checked = w.checked(x, z).expect("the cottage is checked");
        let known = Known::of(&w.town);
        let t = Instant::now();
        let on = sim::edit::plan_classes(
            checked,
            &copy,
            Some(w.ground),
            Some(&known),
            [],
            Minter::new(Scope([0x77; 16])),
        );
        ms.push(t.elapsed().as_secs_f64() * 1e3);
        drop(known);
        let checked = w.checked(x, z).expect("the cottage is checked");
        let whole = sim::edit::plan(checked, &copy, Some(w.ground));
        let (on, whole) = match (on, whole) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                let name = |r: &Result<sim::edit::Planned, replica::edit::Refused>| {
                    r.as_ref().err().map(|e| (e.name, e.detail.clone()))
                };
                assert_eq!(name(&a), name(&b), "({x}, {z}) m: both plans refused alike");
                println!("({x}, {z}) m: both refused at the plan: {:?}", name(&a));
                continue;
            }
        };
        let around = bodies(&w, x, z);
        let outside: Vec<Who> = around[around.len().min(3)..].to_vec();
        for (what, b) in [
            ("bodies about it", &around),
            ("bodies outside it", &outside),
        ] {
            let (a, b) = (verdict(&w, &on, b), verdict(&w, &whole, b));
            assert_eq!(
                a, b,
                "({x}, {z}) m, {what}: the town's verdict is the whole-world guard's"
            );
            refused += usize::from(a.is_err());
            println!(
                "({x}, {z}) m, {what}: {}",
                a.err().unwrap_or_else(|| "committed".into())
            );
        }
        println!(
            "({x}, {z}) m: planned on the town in {:.1} ms",
            ms.last().unwrap()
        );
    }
    ms.sort_by(f64::total_cmp);
    let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
    println!(
        "{} cottages planned on the town: p50 {:.1} ms, p95 {p95:.1} ms, most {:.1} ms; {refused} verdicts refused",
        ms.len(),
        ms[ms.len() / 2],
        ms[ms.len() - 1]
    );
    assert_eq!(ms.len(), 20, "20 placements");
    assert!(
        refused > 0,
        "some bodies stand where the cottage would bury them"
    );
    assert!(
        p95 <= 500.0,
        "A1: a cottage plans in at most 500 ms at p95 ({p95:.1} ms)"
    );
}

impl Eden {
    /// The buildings on Eden's open ground (children of it with a floor that holds a room), in the tree's order: not
    /// a footpath, a court or a river, which are walked as the open ground (their removal builds it whole).
    fn buildings(&self) -> Vec<Id> {
        let tree = self.live.tree();
        let gh = tree.handle(self.ground).expect("the ground");
        let is = |c: &replica::tree::Handle, kind: &str| {
            tree.node(*c)
                .is_some_and(|n| replica::world_model::plain(n.kind().as_str()) == kind)
        };
        let roomed = |f: &replica::tree::Handle| {
            is(f, import_eden::FLOOR)
                && tree
                    .children(*f)
                    .is_some_and(|k| k.iter().any(|r| is(r, import_eden::ROOM)))
        };
        tree.children(gh)
            .unwrap_or(&[])
            .iter()
            .filter(|&&c| tree.children(c).is_some_and(|k| k.iter().any(roomed)))
            .filter_map(|&c| tree.node(c).map(|n| n.id()))
            .collect()
    }

    /// Building `b` removed, as the checker takes it.
    fn removal(&self, b: Id) -> Result<replica::edit::Checked, replica::edit::Refused> {
        let e = Edit {
            claim: None,
            intent: Id::new(Scope([0x12; 16]), b.counter()).expect("an id"),
            actor: Actor::Creator(self.world.creator),
            planned: self.live.version(),
            ops: vec![Op::Remove { node: Ref::Node(b) }],
        };
        check(e, &self.live.frozen(), &self.world)
    }
}

/// #8213: a building removed from Eden plans within #8150's bar, judged as the whole-world guard judges it. The shop
/// `cd:3610` (whose removal opens a step off its neighbour's floor) and 19 more of Eden's buildings, each removed alone
/// from Eden as it is, as the world's checker plans it; each planned again with the whole-world guard, and both
/// committed with the same bodies about it: the verdicts and the parts committed are the same.
#[test]
#[ignore = "a measure: needs Eden's facts exported with its map; release build"]
fn eden_a_building_removed_plans_within_500_ms_and_judges_as_the_whole_world_guard() {
    let w = eden();
    let copy = w.live.frozen();
    let all = w.buildings();
    println!("{} buildings with rooms on Eden's open ground", all.len());
    let shop = *all
        .iter()
        .find(|&&b| replica::world_model::show(b) == "cd:3610")
        .expect("Eden's shop cd:3610");
    let removed: Vec<Id> = std::iter::once(shop)
        .chain(
            all.iter()
                .copied()
                .filter(|&b| b != shop)
                .step_by(all.len() / 19)
                .take(19),
        )
        .collect();
    let mut ms = Vec::new();
    for b in removed {
        let name = replica::world_model::show(b);
        let known = Known::of(&w.town);
        let checked = w.removal(b).expect("the removal is checked");
        let t = Instant::now();
        let on = sim::edit::plan_classes(
            checked,
            &copy,
            Some(w.ground),
            Some(&known),
            [],
            Minter::new(Scope([0x77; 16])),
        );
        ms.push(t.elapsed().as_secs_f64() * 1e3);
        drop(known);
        let whole = sim::edit::plan(
            w.removal(b).expect("the removal is checked"),
            &copy,
            Some(w.ground),
        );
        let (on, whole) = match (on, whole) {
            (Ok(a), Ok(b)) => (a, b),
            (a, b) => {
                let why = |r: &Result<sim::edit::Planned, replica::edit::Refused>| {
                    r.as_ref().err().map(|e| (e.name, e.detail.clone()))
                };
                assert_eq!(why(&a), why(&b), "{name}: both plans refused alike");
                println!("{name}: both refused at the plan: {:?}", why(&a));
                continue;
            }
        };
        let at = copy
            .tree()
            .node(copy.tree().handle(b).expect("the building"))
            .and_then(|n| n.place())
            .expect("its place")
            .position;
        let around = bodies(&w, at.x / 1_000_000, at.z / 1_000_000);
        let (a, c) = (verdict(&w, &on, &around), verdict(&w, &whole, &around));
        assert_eq!(
            a, c,
            "{name}: the town's verdict is the whole-world guard's"
        );
        println!(
            "{name}: planned on the town in {:.1} ms, {}",
            ms.last().unwrap(),
            a.err().unwrap_or_else(|| "committed".into())
        );
    }
    ms.sort_by(f64::total_cmp);
    let p95 = ms[(ms.len() * 95).div_ceil(100) - 1];
    println!(
        "{} buildings removed on the town: p50 {:.1} ms, p95 {p95:.1} ms, most {:.1} ms",
        ms.len(),
        ms[ms.len() / 2],
        ms[ms.len() - 1]
    );
    assert_eq!(ms.len(), 20, "20 removals");
    assert!(
        p95 <= 500.0,
        "a building removed plans in at most 500 ms at p95 ({p95:.1} ms)"
    );
}
