//! #8714: an undo of a land edit cuts the ground once (the guard's cut is the walkers' maps' and the checker's own
//! town's), and what it installs equals a town built whole, so the edit after it is cut once too; on another basis than
//! the guard's it is cut again, and equals the whole too. The same land edits show an edit's own cut is kept (#3743).

use super::*;
use crate::buildsafe::{Committed, MapBasis, Taken};
use replica::edit::{Edit, Op, Ref, Spot, World, check as check_edit};
use replica::encode::Name;
use replica::ids::{Minter, Scope};
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json::{Value as Json, parse};
use replica::world_model::Audience;
use sim::edit::undo::{Before, History};
use sim::ground::scene::{F_OUTLINE, F_PLACE_OF, F_TILES, F_WATER_LEVEL};
use sim::links::Doors;
use sim::walk::town::Town;

/// A tile's side, m, and its samples each way.
const N: i64 = 16;
const CLASSES: [Size; 2] = [Size::Medium, Size::Large];

fn int(v: i64) -> Value {
    if v >= 0 {
        Value::Uint(v as u64)
    } else {
        Value::Nint((-1 - v) as u64)
    }
}

/// N2's test world on flat terrain: tiles of 16 m, 1 m samples, from -128 m to 128 m.
fn facts() -> String {
    // 17 x 17 heights of 4 bytes and 16 x 16 classes, all zero, in base64.
    let (heights, classes) = ("A".repeat(1_540) + "AA==", "A".repeat(340) + "AA==");
    let tiles: Vec<String> = (-8..8)
        .flat_map(|tz| (-8..8).map(move |tx| (tx, tz)))
        .map(|(tx, tz)| {
            format!(r#"{{"tx": {tx}, "tz": {tz}, "heights": "{heights}", "classes": "{classes}"}}"#)
        })
        .collect();
    let ground = format!(r#"{{"tileM": {N}, "tiles": [{}]}}"#, tiles.join(", "));
    let mut facts = parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    top.retain(|(k, _)| k != "ground");
    top.push(("ground".into(), parse(&ground).unwrap()));
    facts.to_json()
}

/// A served world's share of an edit and its undo: the live replica, the walkers' town, the checker's and the history.
struct W {
    live: Replica,
    walkers: Town,
    checker: TownCopy,
    history: History,
    world: World,
    ground: Id,
    place: Name,
    ids: Minter,
    intents: Minter,
}

impl W {
    fn new() -> W {
        let im = import_eden::load(&facts()).expect("the world loads");
        let ground = im.nodes["ground"];
        let header = import_eden::header(im.nodes["world"], &im.rules).unwrap();
        let next = im.tree.to_state().next;
        let live = Replica::restored(header.clone(), im.tree.frozen(), next);
        let doors = Doors::new(header, im.rules.clone(), next);
        let mut walkers = Town::new(im.tree, ground, doors).expect("the town");
        walkers.prepare_classes(CLASSES).expect("the classes");
        let mut checker = TownCopy::new(im.rules.kinds.clone());
        checker.add(Taken {
            seed: Some((next, walkers.duplicate())),
            parts: Vec::new(),
        });
        let place = im.rules.kinds.keys().find(|k| k.starts_with("eden:place@"));
        W {
            live,
            walkers,
            checker,
            history: History::default(),
            place: Name::new(place.expect("the place kind")).unwrap(),
            world: World {
                creator: Id::new(Scope([0xc0; 16]), 1).unwrap(),
                kinds: im.rules.kinds,
            },
            ground,
            ids: Minter::new(Scope([0x95; 16])),
            intents: Minter::new(Scope([0x11; 16])),
        }
    }

    fn actor(&self) -> Actor {
        Actor::Creator(self.world.creator)
    }

    /// The walkers' basis, as the clock hands it to the checker.
    fn source(&self) -> MapBasis {
        MapBasis {
            version: self.live.version(),
            ground: self.ground,
            stamp: Arc::new(self.walkers.versions.clone()),
            basis: self.walkers.basis(),
        }
    }

    /// A land edit at (`cx`, `cz`) m as a creator's client sends it: the landform's place, and the rows of the tiles it
    /// raises by `h` mm (a pond with its water's `level`). Checked, planned, prepared and committed as the world does.
    /// → the cuts its check made, and the bytes of its part as planned and as committed.
    fn land(&mut self, (cx, cz): (i64, i64), h: i64, level: Option<i64>) -> (u64, [Vec<u8>; 2]) {
        const R: i64 = 4;
        let tree = self.live.tree();
        let g = tree.node(tree.handle(self.ground).unwrap()).unwrap();
        let Some(Value::Array(tiles)) = g.fields().get(&F_TILES) else {
            panic!("the open ground has tiles")
        };
        let rows: Vec<Value> = tiles
            .iter()
            .filter_map(|row| {
                let Value::Array(row) = row else {
                    panic!("a tile row")
                };
                let at = |v: &Value| match v {
                    Value::Uint(u) => *u as i64,
                    Value::Nint(n) => -1 - *n as i64,
                    _ => panic!("a tile's number"),
                };
                let (tx, tz) = (at(&row[0]), at(&row[1]));
                let Value::Bytes(old) = &row[2] else {
                    panic!("a tile's heights")
                };
                let mut heights = old.clone();
                for (k, s) in heights.chunks_exact_mut(4).enumerate() {
                    let (i, j) = (k as i64 % (N + 1), k as i64 / (N + 1));
                    let (dx, dz) = (tx * N + i - cx, tz * N + j - cz);
                    let d = h * (R * R - dx * dx - dz * dz).max(0) / (R * R);
                    let now = i32::from_le_bytes(s.try_into().unwrap()) + d as i32;
                    s.copy_from_slice(&now.to_le_bytes());
                }
                (heights != *old).then(|| {
                    Value::Array(vec![
                        row[0].clone(),
                        row[1].clone(),
                        Value::Bytes(heights),
                        row[3].clone(),
                    ])
                })
            })
            .collect();
        assert!(!rows.is_empty(), "the edit changes the tiles");
        let ring = [(-R, -R), (R, -R), (R, R), (-R, R)]
            .map(|(x, z)| Value::Array(vec![int((cx + x) * 1000), int((cz + z) * 1000)]));
        let of = level.map_or("eden:landform", |_| "eden:water");
        let mut fields = BTreeMap::from([
            (F_OUTLINE, Value::Array(ring.to_vec())),
            (F_PLACE_OF, Value::Text(Name::new(of).unwrap())),
        ]);
        fields.extend(level.map(|l| (F_WATER_LEVEL, int(l))));
        let edit = Edit {
            claim: None,
            intent: self.intents.mint().unwrap(),
            actor: self.actor(),
            planned: self.live.version(),
            ops: vec![
                Op::Place {
                    name: 1,
                    kind: self.place.clone(),
                    parent: Ref::Node(self.ground),
                    at: Spot {
                        slot: None,
                        position: Vec3::ZERO,
                        orientation: Quat::IDENTITY,
                        support: Support::None,
                    },
                    audience: Audience::Everyone,
                    fields,
                },
                Op::Rows {
                    node: Ref::Node(self.ground),
                    field: F_TILES,
                    rows,
                },
            ],
        };
        let before = safety::cuts();
        let copy = self.live.frozen();
        let checked = check_edit(edit, &copy, &self.world).expect("the edit is checked");
        let town = self.checker.on(&copy, Some(self.ground), false);
        let known = Known::of(town.expect("the checker's town"));
        let ids = self.ids.clone();
        let mut planned = sim::edit::plan_classes(
            checked,
            &copy,
            Some(self.ground),
            Some(&known),
            CLASSES,
            ids,
        )
        .expect("planned");
        let kept = planned.take_map().expect("the guard's ground");
        let as_planned = encode(&kept.part().to_value()).unwrap();
        let maps = PreparedMaps::prepare_classes(
            &copy,
            &planned,
            Some(kept),
            self.ids.clone(),
            &[],
            &self.source(),
            &BTreeMap::new(),
            &[],
        )
        .expect("the maps");
        let cuts = safety::cuts() - before;
        let as_prepared = encode(&maps.part.to_value()).unwrap();
        let reads = planned.checked.reads.iter().map(|(_, id)| *id);
        let was = Before::of(self.live.tree(), reads);
        let c = sim::edit::commit(&mut self.live, &mut self.ids, &planned, &[], 7).expect("done");
        self.history.record(&was, &self.live, &c.part, None);
        self.install(maps, c.part);
        (cuts, [as_planned, as_prepared])
    }

    /// The committed part on the walkers' town, and handed to the checker's with the ground kept for it, as `answers`
    /// hands an edit's and an undo's.
    fn install(&mut self, mut maps: PreparedMaps, part: Arc<Part>) {
        let map = maps.checker.take();
        self.walkers.install(maps.live, &part).expect("installed");
        self.checker.add(Taken {
            seed: None,
            parts: vec![Committed { part, map }],
        });
    }

    /// The newest edit's undo (or the newest undo's redo) checked on the checker's town against `source`, committed
    /// and installed as the world does. → the cuts its check made, and those the checker's town made to take it.
    fn undo(&mut self, redo: bool, source: &MapBasis) -> [u64; 2] {
        let copy = self.live.frozen();
        // The checker's town catches up with the edits committed since, before the undo is looked at.
        self.checker.on(&copy, Some(self.ground), false);
        let (actor, live) = (self.actor(), &mut self.live);
        let effects = self.history.preview(redo, live, &self.world, actor, 9);
        let sizes = CLASSES.into_iter().enumerate();
        let sizes = sizes.map(|(k, s)| (Id::new(Scope([0x77; 16]), k as u64 + 1).unwrap(), s));
        let before = safety::cuts();
        let checked = check(
            Ask {
                actor,
                creator: Some(self.world.creator),
                redo,
                effects: effects.expect("an undo"),
                copy: &copy,
                kinds: &self.world.kinds,
                moving: &[],
                sizes: &sizes.collect(),
                source: Some(source),
                movers: &[],
                stages: &measures::EditStages::start(),
            },
            &mut self.checker,
        )
        .unwrap_or_else(|r| panic!("the undo is checked: {} {}", r.name, r.detail));
        let cuts = safety::cuts() - before;
        let mut rule = |_: &Replica, _: &[Effect]| Ok(());
        let done = if redo {
            self.history.redo(live, &self.world, actor, 9, &mut rule)
        } else {
            self.history.undo(live, &self.world, actor, 9, &mut rule)
        };
        self.install(checked.maps.expect("maps"), done.expect("undone").part);
        let before = safety::cuts();
        self.checker
            .on(&self.live.frozen(), Some(self.ground), false);
        [cuts, safety::cuts() - before]
    }

    /// Whether the checker's town stands on the walkers' very basis, with every edit installed.
    fn shared(&mut self) -> bool {
        let town = self
            .checker
            .on(&self.live.frozen(), Some(self.ground), false);
        let basis = town.expect("the checker's town").basis();
        basis.same(&self.walkers.basis())
    }

    /// The walkers' town equals one built whole from the same tree: in every class each surface's pieces, and the
    /// standard class's links, with the pieces their ends lie on.
    fn equals_the_whole(&self, what: &str) {
        let d = &self.walkers.doors;
        let doors = Doors::new(d.header.clone(), d.rules.clone(), d.next);
        let mut whole = Town::new(self.walkers.tree.frozen(), self.ground, doors).unwrap();
        whole.prepare_classes(CLASSES).unwrap();
        let surfaces = |t: &Town, size: Size| -> BTreeMap<Id, Vec<String>> {
            let of = t.surfaces_for(size).expect("a prepared class");
            of.iter()
                .map(|(n, s)| {
                    // The pieces are numbered as they were cut, and one cut away is left empty (`Surface::replace`):
                    // compared by what they are, the empty ones aside.
                    let real = s.pieces().iter().filter(|p| !p.vertices.is_empty());
                    let mut p: Vec<String> = real.map(|p| format!("{p:?}")).collect();
                    assert!(!p.is_empty(), "{size:?}: {n:?} has ground");
                    p.sort();
                    (*n, p)
                })
                .collect()
        };
        for size in [Size::Standard, Size::Medium, Size::Large] {
            let (a, b) = (surfaces(&self.walkers, size), surfaces(&whole, size));
            assert!(a.keys().eq(b.keys()), "{what}: {size:?}: the same surfaces");
            let differ: Vec<&Id> = a.keys().filter(|n| a[n] != b[n]).collect();
            assert!(differ.is_empty(), "{what}: {size:?}: {differ:?} differ");
        }
        let links = |t: &Town| -> BTreeSet<String> {
            let rows = t.map.links().into_iter().zip(t.map.link_pieces());
            rows.map(|(l, on)| {
                let piece =
                    |p: &u32| format!("{:?} {:?}", t.map.patch_of(*p).square, t.map.piece(*p));
                let mut on: Vec<String> = on.iter().map(piece).collect();
                on.sort();
                format!(
                    "{:?} {:?} {} {:?} {:?} {on:?}",
                    l.id, l.kind, l.door, l.blocked, l.ends
                )
            })
            .collect()
        };
        assert_eq!(links(&self.walkers), links(&whole), "{what}: the links");
    }
}

/// Clear open ground in the test world, m.
const SPOT: (i64, i64) = (-60, 60);

#[test]
fn an_undo_of_a_land_edit_cuts_the_ground_once_and_equals_the_whole() {
    for (what, h, level) in [("a hill", 1_500, None), ("a pond", -900, Some(-200))] {
        let mut w = W::new();
        let flat = w.live.tree().frozen();
        // The edit, right after a ground the checker's town shares with the walkers': cut once, its part prepared as
        // it was planned, byte for byte.
        let (cuts, [planned, prepared]) = w.land(SPOT, h, level);
        let differ = planned.iter().zip(&prepared).filter(|(a, b)| a != b);
        let differ = differ.count() + planned.len().abs_diff(prepared.len());
        println!(
            "{what}: {cuts} cuts; {} bytes planned, {differ} differ prepared",
            planned.len()
        );
        assert_eq!((cuts, differ), (1, 0), "{what}: one cut, one part");
        w.equals_the_whole(what);
        // Its undo.
        let source = w.source();
        let cuts = w.undo(false, &source);
        println!("{what} undone: {cuts:?} cuts (its check, the checker's town)");
        let tiles = |t: &replica::tree::Tree| {
            t.node(t.handle(w.ground).unwrap()).unwrap().fields()[&F_TILES].clone()
        };
        assert!(
            tiles(w.live.tree()) == tiles(&flat),
            "{what} undone: flat again"
        );
        w.equals_the_whole(&format!("{what} undone"));
        assert_eq!(
            cuts,
            [1, 0],
            "{what} undone: the guard's cut is the maps' and the checker's town's"
        );
        assert!(w.shared(), "{what} undone: one basis for both towns");
        // So a pond right after the undo is cut once too, as after any edit.
        let (cuts, [planned, prepared]) = w.land(SPOT, -900, Some(-200));
        println!("a pond right after {what} undone: {cuts} cuts");
        assert!(planned == prepared, "the part prepared as it was planned");
        assert_eq!(cuts, 1, "a pond right after {what} undone");
        w.equals_the_whole(&format!("a pond after {what} undone"));
    }
}

/// The guard's ground is used only on the very basis it was cut on: on a basis that is merely equal (the checker's town
/// built whole again, as after a check that panicked) the maps' ground is cut again.
#[test]
fn an_undo_on_another_basis_than_its_guards_is_cut_again_and_equals_the_whole() {
    let mut w = W::new();
    w.land(SPOT, 1_500, None);
    assert!(w.shared(), "one basis after an edit");
    w.checker.reset();
    assert!(!w.shared(), "a town built whole has a basis of its own");
    let source = w.source();
    let [cuts, _] = w.undo(false, &source);
    assert_eq!(
        cuts, 2,
        "the undo's ground is cut on the walkers' own basis"
    );
    w.equals_the_whole("a hill undone");
}
