//! #6859 (after #6468): a kind a creator defines whose record declares floors (a god's uploaded model defined with its
//! measured tops, `define --tops`) gets, when a thing of it is placed, the floor node a boot kind with declared floors
//! gets (`buildsafe::with_buildings`), and that floor is a place to stand at the record's height. A record without
//! floors gives its thing none. The world's edit checker reads the definition from the world or from the same batch.

use std::collections::BTreeMap;

use replica::apply::Replica;
use replica::edit::{Edit, Op, Ref, Spot, World, check};
use replica::effects::Actor;
use replica::encode::{Name, Value};
use replica::ids::{Id, Minter, Scope};
use replica::kinds::defined;
use replica::pose::{Quat, Support, Vec3};
use replica::rules::json;
use replica::world_model::Audience;
use sim::edit::{commit, plan};

/// A deck 3 m square and 0.3 m high, its walk box a block beside it; with `floors`, the deck's top as a floor row.
fn record(name: &str, floors: bool) -> Vec<u8> {
    let rows = if floors {
        r#","floors":[{"top_mm":300,"size_mm":[3000,3000],"at_mm":[-1500,0]}]"#
    } else {
        ""
    };
    let text = format!(
        r#"{{"format":"souls-entry/1","kind":"tops:{name}","owner":"thing","geometry":{{"bounds_mm":[6000,900,3000],"solids_mm":[[2250,0,750,750,0,0,900]]{rows}}}}}"#
    );
    defined::read(text.as_bytes(), &|_| false)
        .expect("a creator's record")
        .bytes
}

struct W {
    live: Replica,
    header: replica::effects::Header,
    rules: replica::tree::Rules,
    root: Id,
    ground: Id,
    world: World,
    minter: Minter,
    intents: Minter,
    at: i64,
}

impl W {
    fn new() -> W {
        let im = import_eden::load(&testworld::generate(1, 0).expect("the test world").text)
            .expect("the test world loads");
        let (root, ground) = (im.nodes["world"], im.nodes["ground"]);
        let h = import_eden::header(root, &im.rules).expect("a header");
        let next = im.tree.to_state().next;
        let kinds = im.rules.kinds.clone();
        W {
            live: Replica::restored(h.clone(), im.tree, next),
            header: h,
            rules: im.rules.clone(),
            root,
            ground,
            world: World {
                creator: Id::new(Scope([0xc0; 16]), 1).expect("an id"),
                kinds,
            },
            minter: Minter::new(Scope([0x77; 16])),
            intents: Minter::new(Scope([0x11; 16])),
            at: 0,
        }
    }

    /// A definition's place at the world's root, and the full name it defines.
    fn define(&self, name: u64, bytes: &[u8]) -> (Op, String) {
        let full = defined::read(bytes, &|_| false).expect("a record").full;
        let op = Op::Place {
            name,
            kind: Name::new(&defined::kind().0).expect("souls:kind"),
            parent: Ref::Node(self.root),
            at: Spot {
                slot: None,
                position: Vec3::new(0, 0, 0),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::from([
                (
                    defined::NAME,
                    Value::Text(Name::new(&full).expect("a name")),
                ),
                (defined::ENTRY, Value::Bytes(bytes.to_vec())),
            ]),
        };
        (op, full)
    }

    fn place(&self, name: u64, kind: &str, x: i64) -> Op {
        Op::Place {
            name,
            kind: Name::new(kind).expect("a name"),
            parent: Ref::Node(self.ground),
            at: Spot {
                slot: None,
                position: Vec3::new(x, 0, 6_000_000),
                orientation: Quat::IDENTITY,
                support: Support::None,
            },
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }
    }

    /// The creator's edit as the world's checker takes it: its buildings' parts added, then checked, planned and
    /// committed whole. → the ids its own names were given, and how many ids the intake reserved for its parts.
    fn edit(&mut self, ops: Vec<Op>) -> (BTreeMap<u64, Id>, u64) {
        let mut e = Edit {
            claim: None,
            intent: self.intents.mint().expect("an id"),
            actor: Actor::Creator(self.world.creator),
            planned: self.live.version(),
            ops,
        };
        let entries = json::parse("{}").expect("no boot entries");
        let reserved = worldd::buildsafe::parts_ids(&e, &BTreeMap::new(), self.live.tree());
        worldd::buildsafe::with_buildings(&mut e, &entries, &self.world.kinds, self.live.tree())
            .expect("expanded");
        let copy = self.live.frozen();
        let checked = check(e, &copy, &self.world).expect("checked");
        let planned = plan(checked, &copy, None).expect("planned");
        self.at += 1_000;
        let done =
            commit(&mut self.live, &mut self.minter, &planned, &[], self.at).expect("committed");
        (done.names, reserved)
    }

    /// A Soul's body set down at `at` (µm, the frame of `floor`) on the floor's walk surface, as the world places one:
    /// the surface the world's walking cuts from the floor, refused `off-surface` where it holds nobody.
    fn stand_on(&self, floor: Id, at: Vec3) -> Result<replica::pose::Pose, String> {
        let next = self.live.tree().to_state().next;
        let doors = sim::links::Doors::new(self.header.clone(), self.rules.clone(), next);
        let town = sim::walk::town::Town::new(self.live.tree().frozen(), self.ground, doors)
            .expect("the world's walking");
        let surface = town
            .surfaces
            .get(&floor)
            .ok_or("the floor is not walked on")?;
        let soul = Id::new(Scope([0x5e; 16]), 1).expect("an id");
        let frame = replica::pose::Frame {
            node: floor,
            slot: None,
        };
        surface
            .place(soul, frame, at, Quat::IDENTITY)
            .map(|b| b.pose)
            .map_err(|e| format!("{e:?}"))
    }

    /// The floor nodes a thing holds.
    fn floors(&self, thing: Id) -> Vec<Id> {
        let tree = self.live.tree();
        let h = tree.handle(thing).expect("the thing");
        tree.children(h)
            .unwrap_or_default()
            .iter()
            .filter_map(|c| tree.node(*c))
            .filter(|n| replica::world_model::plain(n.kind().as_str()) == sim::ground::scene::FLOOR)
            .map(|n| n.id())
            .collect()
    }
}

#[test]
fn a6859_a_creators_kind_with_floors_gets_its_floor_and_one_without_none() {
    let mut w = W::new();
    let (deck, deck_kind) = w.define(1, &record("deck", true));
    let (plain, plain_kind) = w.define(2, &record("plain", false));
    w.edit(vec![deck, plain]);
    // The definitions are in the world: a place of each, in its own edit, as `define` then `place` sends them.
    let (names, reserved) = w.edit(vec![w.place(1, &deck_kind, 12_000_000)]);
    assert_eq!(
        reserved, 1,
        "the intake reserves an id for the deck's floor"
    );
    let thing = names[&1];
    let floors = w.floors(thing);
    assert_eq!(
        floors.len(),
        1,
        "the deck holds the floor its kind declares"
    );
    let tree = w.live.tree();
    let floor = tree
        .node(tree.handle(floors[0]).expect("the floor"))
        .expect("the floor");
    // Its surface rows are `[y, ring]` in the thing's frame, millimetres: one at the record's top, 0.3 m.
    let surfaces = floor
        .fields()
        .get(&sim::ground::scene::F_SURFACES)
        .expect("the floor's surfaces");
    let replica::encode::Value::Array(rows) = surfaces else {
        panic!("surfaces are rows: {surfaces:?}")
    };
    assert!(
        matches!(rows.as_slice(), [replica::encode::Value::Array(r)] if matches!(r.first(), Some(replica::encode::Value::Uint(300)))),
        "one surface at the record's top, 300 mm: {rows:?}"
    );
    // A place to stand: the floor's scene reads it, as a boot kind's declared floor, and a Soul set down over the
    // deck's middle stands on it, 0.3 m up, held by the floor; past the deck's edge it does not.
    sim::ground::scene::Scene::of(tree, floors[0]).expect("the floor's scene");
    let stood = w
        .stand_on(floors[0], Vec3::new(-1_500_000, 0, 0))
        .expect("a Soul stands on the deck's top");
    assert_eq!(
        stood.support,
        Support::Surface {
            surface: floors[0],
            height: 0
        },
        "held by the deck's floor"
    );
    assert_eq!(stood.position.y, 300_000, "at the record's top: {stood:?}");
    assert!(
        w.stand_on(floors[0], Vec3::new(1_500_000, 0, 0)).is_err(),
        "the deck's floor holds nobody beside the deck"
    );
    let (names, reserved) = w.edit(vec![w.place(1, &plain_kind, -12_000_000)]);
    assert_eq!(reserved, 0);
    assert!(
        w.floors(names[&1]).is_empty(),
        "a record with no floors gives its thing none"
    );
}

#[test]
fn a6859_a_kind_defined_and_placed_in_one_batch_gets_its_floor() {
    let mut w = W::new();
    let (deck, deck_kind) = w.define(1, &record("deck", true));
    let place = w.place(2, &deck_kind, 12_000_000);
    let (names, reserved) = w.edit(vec![deck, place]);
    assert_eq!(reserved, 1);
    assert_eq!(w.floors(names[&2]).len(), 1, "the deck holds its floor");
}

/// A creator's record as sent: the deck's with `geometry` given whole, and `more` top-level text after it.
fn sent(geometry: &str, more: &str) -> String {
    format!(
        r#"{{"format":"souls-entry/1","kind":"tops:odd","owner":"thing","geometry":{geometry}{more}}}"#
    )
}

#[test]
fn a6859_a_floor_with_a_length_past_a_kilometre_is_refused_and_never_panics() {
    let text = sent(
        r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":300,"size_mm":[3000,3000],"at_mm":[9223372036854775807,0]}]}"#,
        "",
    );
    let (name, why) = defined::read(text.as_bytes(), &|_| false).expect_err("refused");
    assert_eq!(name, "kind.invalid", "{why}");
    assert!(why.contains("at_mm is over 1000000 mm"), "{why}");
    // The record read as it was sent, with no check: counting its ways' ids sums nothing and refuses.
    let entry = json::parse(&text).expect("JSON");
    assert_eq!(import_eden::placed::way_ids_most(&entry), None);
    // Sent in one batch with a place of its kind, the intake and the expansion take it without a panic: it defines
    // nothing, and the checker refuses the batch for it.
    let mut w = W::new();
    let full = defined::full_name("tops:odd", text.as_bytes());
    let mut define = w.define(1, &record("deck", true)).0;
    if let Op::Place { fields, .. } = &mut define {
        fields.insert(
            defined::NAME,
            Value::Text(Name::new(&full).expect("a name")),
        );
        fields.insert(defined::ENTRY, Value::Bytes(text.into_bytes()));
    }
    let mut e = Edit {
        claim: None,
        intent: w.intents.mint().expect("an id"),
        actor: Actor::Creator(w.world.creator),
        planned: w.live.version(),
        ops: vec![define, w.place(2, &full, 12_000_000)],
    };
    assert_eq!(
        worldd::buildsafe::parts_ids(&e, &BTreeMap::new(), w.live.tree()),
        0
    );
    let entries = json::parse("{}").expect("no boot entries");
    worldd::buildsafe::with_buildings(&mut e, &entries, &w.world.kinds, w.live.tree())
        .expect("expanded");
    assert_eq!(e.ops.len(), 2, "no parts for a kind that is not defined");
    assert!(
        check(e, &w.live.frozen(), &w.world).is_err(),
        "the batch is refused"
    );
}

#[test]
fn a6859_a_floor_outside_the_kinds_bounds_is_refused_by_name() {
    for (geometry, why) in [
        (
            r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":300,"size_mm":[3000,3000],"at_mm":[2000,0]}]}"#,
            "past the bounds' x",
        ),
        (
            r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":300,"size_mm":[3000,4000]}]}"#,
            "past the bounds' z",
        ),
        (
            r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":1200,"size_mm":[3000,3000]}]}"#,
            "above the bounds' top",
        ),
        (
            r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":-10,"size_mm":[3000,3000]}]}"#,
            "below the thing's foot",
        ),
        (
            r#"{"floors":[{"top_mm":300,"size_mm":[3000,3000]}]}"#,
            "with no bounds",
        ),
    ] {
        let (name, detail) =
            defined::read(sent(geometry, "").as_bytes(), &|_| false).expect_err(why);
        assert_eq!(name, "kind.floor-outside", "{why}: {detail}");
    }
    // At the edge, the floor fills the bounds: taken.
    defined::read(
        sent(
            r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":900,"size_mm":[3000,3000],"at_mm":[-1500,0]}]}"#,
            "",
        )
        .as_bytes(),
        &|_| false,
    )
    .expect("a floor at the bounds' edge");
}

#[test]
fn a6859_a_creators_record_with_a_building_is_refused() {
    let (name, why) = defined::read(
        sent(
            r#"{"bounds_mm":[6000,900,3000],"floors":[{"top_mm":300,"size_mm":[3000,3000]}]}"#,
            r#","building":{"floors":[{"level":1,"y":300}]}"#,
        )
        .as_bytes(),
        &|_| false,
    )
    .expect_err("refused");
    assert_eq!(name, "kind.invalid");
    assert!(why.contains("no building section"), "{why}");
}
