//! E4's checks (#2772) in Eden 2026, from N1's exported facts: the seven set-downs of the 240 requests (a flower pot on
//! a windowsill, a pie on a doorstep, crates stacked, two armchairs swapped, a flag planted on the beach, a tent
//! pitched, a hopscotch chalked), one refusal by G2's rule, the one-place check over the log, and the ground's rebuild
//! times. Run `node v2/tools/import-eden/export/export.ts` from the repository root, then
//! `cargo test -p sim --release setdown -- --ignored --nocapture` from `v2/`.
//!
//! The bodies are stand-ins (a thing with two hand slots, a Soul's each) placed where the case needs them; walking to
//! the spot and taking the thing up are N9's and B4's, so the things are put in the hands by B4's transfer.

use std::collections::BTreeMap;
use std::time::Instant;

use import_eden::Import;
use replica::effects::{
    Body, Cause, Change, ChangeRec, Header, Part, Refusal, Rest, TransferRec, schema_hash,
};
use replica::encode::{Name, Value, encode};
use replica::ids::{Hash, Id, Minter, Purpose, Scope};
use replica::kinds::Kinds;
use replica::kinds::place::{Facing, Outlines, Word};
use replica::kinds::sizes::{Build, Size};
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::rules::json::parse;
use replica::time::Micros;
use replica::tree::Tree;
use replica::world_model::{Audience, parse_kinds, plain, show};

use super::{
    Ask, Chosen, Reach, SetDown, What, World, judge, judge_on, part, plan, rest_on, root_of,
};
use crate::edit::safety::{Known, Who};
use crate::ground::scene::Scene;
use crate::ground::{HUMAN_RADIUS, OpenGround};
use crate::ground::{Turn, cut_floor};
use crate::links::Doors;
use crate::routes::HANDS;
use crate::slots::hands::{Entry, transfer};
use crate::spots::flat;
use crate::walk::town::Town;
use replica::select::Spot;

const FACTS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../.local/import-eden/eden-2026.facts.json"
);
const HOLDER: &str = "{1: \"test:holder\", 2: \"thing\", 6: {1: [\"thing\"], 2: [\"thing\"]}}";
/// A hopscotch court chalked on the ground: 1 m by 3 m, flat.
const HOPSCOTCH: &str = "{1: \"test:hopscotch\", 2: \"thing\", 7: {1: [1000, 0, 3000]}}";
/// A carry weight, its geometry as the catalog's (`content/kinds/exercise/carry_weight.json`, #6320).
const WEIGHT: &str = "{1: \"test:weight\", 2: \"thing\", 7: {1: [380, 280, 240]}}";

fn content(path: &str) -> String {
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../../../content/kinds/");
    std::fs::read_to_string(format!("{p}{path}")).expect("a content kind")
}

/// A content entry's `geometry.bounds_mm`, as diagnostic notation.
fn bounds(path: &str) -> [i64; 3] {
    let j = parse(&content(path)).expect("json");
    let b = j
        .get("geometry")
        .and_then(|g| g.get("bounds_mm"))
        .expect("bounds");
    let v: Vec<i64> = b
        .arr()
        .expect("a list")
        .iter()
        .map(|n| match n {
            replica::rules::json::Value::Int(i) => *i as i64,
            _ => panic!("a whole number"),
        })
        .collect();
    [v[0], v[1], v[2]]
}

struct Eden {
    town: Town,
    kinds: Kinds,
    /// Outlines of imported kinds that give none of their own and have no boxes, from Soul Actions' entries.
    by_plain: BTreeMap<String, Outlines>,
    nodes: BTreeMap<String, Id>,
    ground: Id,
    holder: Name,
    /// The test kinds' full names: the holder, the hopscotch, the tent, the weight.
    names: Vec<Name>,
    /// Today's def ref to its kind's full name.
    kinds_by_ref: BTreeMap<String, String>,
    mint: Minter,
    /// Each stand-in body's Soul, and the Souls not yet given a body.
    souls: BTreeMap<Id, Id>,
    /// The stand-in bodies not of the standard class (#6320), as the clock's snapshot gives them.
    sizes: BTreeMap<Id, Size>,
    /// The planner as it was before #6320: every body kept clear by the standard class's radius.
    cleared_as_standard: bool,
    /// Whether a set-down is judged by its body's reach (#8798); the checks of where a thing fits are not.
    reach: bool,
    spare: Vec<Id>,
    /// The tree as imported, and every part committed since.
    start: Tree,
    log: Vec<Part>,
    at: Micros,
}

fn header(root: Id, kinds: &[Name]) -> Header {
    let v = Value::Map(BTreeMap::from([
        (
            1,
            Value::Bytes(Hash::of(Purpose::Fixture, b"souls/e4-setdown/1").to_bytes()),
        ),
        (2, Value::Bytes(schema_hash().to_bytes())),
        (3, Value::Bytes(root.scope().0.to_vec())),
        (4, root.to_value()),
        (5, Value::Uint(0)),
        (
            6,
            Value::Array(kinds.iter().map(|k| Value::Text(k.clone())).collect()),
        ),
        (7, Value::Array(Vec::new())),
    ]));
    Header::read(&encode(&v).unwrap()).unwrap()
}

fn eden() -> Eden {
    let text =
        std::fs::read_to_string(FACTS).expect("run v2/tools/import-eden/export/export.ts first");
    eden_of(&text)
}

/// N2's small built test world (its open ground and buildings), for checks CI runs without the exported facts.
fn built() -> Eden {
    eden_of(&testworld::generate(1, 0).expect("the test world").text)
}

fn eden_of(text: &str) -> Eden {
    let Import {
        tree,
        mut rules,
        nodes,
        kinds: kinds_by_ref,
        ..
    } = import_eden::load(text).expect("Eden loads");
    let [w, h, d] = bounds("containers/tent.json");
    let tent = format!("{{1: \"test:tent\", 2: \"thing\", 7: {{1: [{w}, {h}, {d}]}}}}");
    let texts = [HOLDER, HOPSCOTCH, tent.as_str(), WEIGHT];
    let mut kinds = Kinds::default();
    let names = kinds.load(&[
        ("holder", HOLDER),
        ("hopscotch", HOPSCOTCH),
        ("tent", &tent),
        ("weight", WEIGHT),
    ]);
    assert_eq!(names.len(), 4, "{:?}", kinds.refused());
    rules
        .kinds
        .extend(parse_kinds(&texts.join("\n")).expect("the test kinds"));
    let mut spare = Vec::new();
    let mut mint = Minter::new(Scope([0xe4; 16]));
    for _ in 0..12 {
        let s = mint.mint().unwrap();
        rules.souls.insert(s);
        spare.push(s);
    }
    let root = nodes["world"];
    let ground = nodes["ground"];
    let hd = header(root, &names);
    let next = tree.to_state().next;
    let start = tree.frozen();
    let town = Town::new(tree, ground, Doors::new(hd, rules, next)).expect("the town");
    let o = |p: &str| {
        let [w, h, d] = bounds(p);
        replica::kinds::place::Geometry {
            bounds_mm: [w, h, d],
            front: true,
        }
        .outlines()
    };
    let by_plain = BTreeMap::from([
        ("core:flower_pot".to_owned(), o("garden/nursery_pot.json")),
        ("core:pie_pack".to_owned(), o("kitchen/pie.json")),
    ]);
    Eden {
        town,
        holder: names[0].clone(),
        names: names.clone(),
        kinds_by_ref,
        kinds,
        by_plain,
        nodes,
        ground,
        mint: Minter::new(Scope([0xe5; 16])),
        souls: BTreeMap::new(),
        sizes: BTreeMap::new(),
        cleared_as_standard: false,
        reach: false,
        spare,
        start,
        log: Vec::new(),
        at: 1_000_000,
    }
}

/// The things of an imported kind (plain name), in id order.
fn of_kind(tree: &Tree, kind: &str) -> Vec<Id> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(h) = stack.pop() {
        let Some(n) = tree.node(h) else { continue };
        if plain(n.kind().as_str()) == kind {
            out.push(n.id());
        }
        stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
    }
    out.sort();
    out
}

fn m(v: i64) -> String {
    format!("{:.2}", v as f64 / 1e6)
}

/// A kind's outlines: its section 7, else Soul Actions' entry for an imported kind with none.
fn outline(kinds: &Kinds, by_plain: &BTreeMap<String, Outlines>, k: &Name) -> Option<Outlines> {
    kinds
        .get(k.as_str())
        .and_then(|d| d.geometry)
        .map(|g| g.outlines())
        .or_else(|| by_plain.get(plain(k.as_str())).copied())
}

impl Eden {
    fn header(&self) -> Header {
        self.town.doors.header.clone()
    }

    /// Commits a part. A part that touches no node's ground is committed with no rebuild; one that does goes through
    /// G3's path (rebuilt off the clock thread, installed on the tick it commits), and the touched ground is also cut
    /// alone: N3's cut of each touched floor, or of each open-ground square under the thing.
    #[allow(clippy::disallowed_methods)] // times the rebuild: the wall-clock rule binds the engine, not this test
    fn commit(&mut self, p: Part) -> Rebuild {
        let hd = self.header();
        let before = self.town.tree.frozen();
        let mut after = before.frozen();
        after.apply(&hd, &p).expect("the part applies");
        let touched = crate::ground::touched(&before, &after, &p);
        let mut out = Rebuild::default();
        if touched.is_empty() {
            self.town
                .tree
                .commit(&hd, &p, &self.town.doors.rules)
                .expect("the part commits");
            self.town.doors.next += p.effects.len() as u64;
        } else {
            let (versions, basis) = (self.town.versions.clone(), self.town.basis());
            let t0 = Instant::now();
            let r = Town::rebuild(before, &hd, self.ground, &versions, &basis, &p)
                .expect("the rebuild");
            out.g3_ns = t0.elapsed().as_nanos();
            out.whole = r.whole();
            out.touched = touched.len();
            self.town.install(r, &p).expect("the part commits");
            for n in &touched {
                if *n == self.ground {
                    let og =
                        OpenGround::of(&after, self.ground, HUMAN_RADIUS).expect("open ground");
                    for (i, j) in squares(&after, &p) {
                        let t0 = Instant::now();
                        let patch = og.cut_square(i, j);
                        out.cut_ns.push(t0.elapsed().as_nanos());
                        assert!(!patch.pieces.is_empty());
                    }
                } else {
                    let t0 = Instant::now();
                    let s = Scene::of(&after, *n).expect("a floor");
                    cut_floor(&s, HUMAN_RADIUS, Turn::NONE).expect("its cut");
                    out.cut_ns.push(t0.elapsed().as_nanos());
                }
            }
        }
        self.log.push(p);
        self.at += 1_000_000;
        out
    }

    fn world_part(&self, entries: Vec<Entry>) -> Part {
        let mut p = part(
            &self.header(),
            self.town.doors.next,
            self.at,
            self.spare[0],
            Cause::World,
            entries,
        )
        .unwrap();
        for e in &mut p.effects {
            e.envelope.actor = replica::effects::Actor::World;
        }
        let bytes = encode(&p.to_value()).unwrap();
        Part::read(&bytes).unwrap()
    }

    /// A stand-in body for a new Soul, standing at `position` in `parent`'s frame on `surface`.
    fn body(&mut self, parent: Id, position: Vec3, surface: Id) -> Id {
        let soul = self.spare.remove(0);
        let body = self.create(self.holder.clone(), parent, position, surface);
        self.souls.insert(body, soul);
        body
    }

    /// A new thing of `kind` at `position` in `parent`'s frame on `surface`.
    fn create(&mut self, kind: Name, parent: Id, position: Vec3, surface: Id) -> Id {
        self.create_with(kind, parent, position, surface, BTreeMap::new())
    }

    /// A new thing as [`Eden::create`] makes it, with `fields` (its solid boxes, as a world gives a placed thing).
    fn create_with(
        &mut self,
        kind: Name,
        parent: Id,
        position: Vec3,
        surface: Id,
        fields: BTreeMap<u64, Value>,
    ) -> Id {
        let body = self.mint.mint().unwrap();
        let e = (
            parent,
            Audience::Everyone,
            replica::effects::Body::Changes(vec![replica::effects::ChangeRec {
                change: replica::effects::Change::Create {
                    node: body,
                    kind,
                    pose: Pose {
                        frame: Frame {
                            node: parent,
                            slot: None,
                        },
                        position,
                        orientation: Quat::IDENTITY,
                        support: Support::Surface { surface, height: 0 },
                    },
                    audience: Audience::Everyone,
                    fields,
                },
                rest: replica::effects::Rest::new(),
            }]),
        );
        let p = self.world_part(vec![e]);
        self.commit(p);
        body
    }

    /// B4's transfer of `thing` into `body`'s first free hand.
    fn take(&mut self, body: Id, thing: Id) {
        let t = &self.town.tree;
        let slot = if crate::slots::in_slot(t, body, 1).is_none() {
            1
        } else {
            2
        };
        let id = self.mint.mint().unwrap();
        let hd = self.header();
        let to = Frame {
            node: body,
            slot: Some(slot),
        };
        let e = transfer(&hd, thing, Audience::Everyone, to, id);
        let p = self.world_part(e.to_vec());
        self.commit(p);
    }

    /// Every stand-in body, as G2 judges it, and where each stands (root µm) with its size class, which a set-down
    /// avoids.
    fn bodies(&self) -> (Vec<Who>, Vec<(Vec3, Size)>) {
        let t = &self.town.tree;
        let mut whos = Vec::new();
        let mut at = Vec::new();
        for (&body, &soul) in &self.souls {
            let Some(n) = t.handle(body).and_then(|h| t.node(h)) else {
                continue;
            };
            let place = n.place().unwrap();
            whos.push(Who {
                soul,
                body,
                pose: Pose {
                    frame: Frame {
                        node: n.parent().unwrap(),
                        slot: None,
                    },
                    position: place.position,
                    orientation: place.orientation,
                    support: place.support,
                },
                has: HANDS,
                crossing: None,
                rise: None,
            });
            let size = match self.sizes.get(&body) {
                Some(&s) if !self.cleared_as_standard => s,
                _ => Size::Standard,
            };
            at.push((root_of(t, body).unwrap().pos, size));
        }
        (whos, at)
    }

    /// How far `body` reaches, when set-downs are judged by it (#8798): the world's 1.5 m and its class's more.
    fn reach_of(&self, body: Id) -> Option<Reach> {
        if !self.reach {
            return None;
        }
        let t = &self.town.tree;
        let n = t.node(t.handle(body)?)?;
        let frame = Frame {
            node: n.parent()?,
            slot: n.slot(),
        };
        let size = self.sizes.get(&body).copied().unwrap_or(Size::Standard);
        Some(Reach {
            from: super::body_in_root(t, frame, n.place()?.position, &|_, _| None, 0)
                .expect("where it is"),
            um: NEAR + size.reach_more_mm() * 1000,
            size,
        })
    }

    /// Plans a set-down by `body`'s Soul, as one part.
    fn plan(
        &mut self,
        body: Id,
        what: What,
        word: Word,
        anchor: Option<Id>,
        facing: Facing,
    ) -> Result<(SetDown, Part), Refusal> {
        let (_, at) = self.bodies();
        let soul = self.souls[&body];
        let hd = self.header();
        let ask = Ask {
            soul,
            body,
            what,
            word,
            anchor,
            facing,
            bodies: &at,
            reach: self.reach_of(body),
        };
        let (kinds, by_plain) = (&self.kinds, &self.by_plain);
        let outline = |k: &Name| outline(kinds, by_plain, k);
        let mint = &mut self.mint;
        let rules = self.town.doors.rules.clone();
        let at_now = self.at;
        let sd = self.town.with_ground(|tree, g| {
            let mut w = World {
                tree,
                rules: &rules,
                ground: g,
                outlines: &outline,
                header: &hd,
                mint,
            };
            plan(&mut w, &ask, at_now)
        })?;
        let p = part(
            &hd,
            self.town.doors.next,
            self.at,
            soul,
            Cause::World,
            sd.entries.clone(),
        )?;
        Ok((sd, p))
    }

    /// Plans a set-down, judges it by G2's rule for the bodies as they stand, and commits it.
    fn set_down(
        &mut self,
        body: Id,
        what: What,
        word: Word,
        anchor: Option<Id>,
        facing: Facing,
    ) -> Result<(Chosen, Rebuild), Refusal> {
        let (sd, p) = self.plan(body, what, word, anchor, facing)?;
        let (whos, _) = self.bodies();
        let whole = judge(
            &self.town.tree,
            &self.header(),
            Some(self.ground),
            &p,
            &whos,
        );
        // G2b (#3488): the guard on the town judges as the whole world's.
        let known = Known::of(&self.town);
        let on = judge_on(&self.town.tree, &self.header(), &p, &whos, &known);
        assert_eq!(format!("{on:?}"), format!("{whole:?}"), "G2b: same verdict");
        whole?;
        Ok((sd.chosen, self.commit(p)))
    }

    fn pos(&self, id: Id) -> Vec3 {
        root_of(&self.town.tree, id).unwrap().pos
    }

    /// A stand-in body beside `thing` (in its parent's frame, `dx` µm along x), on the ground it stands on.
    fn beside(&mut self, thing: Id, dx: i64) -> Id {
        let t = &self.town.tree;
        let n = t.node(t.handle(thing).unwrap()).unwrap();
        let (parent, place) = (n.parent().unwrap(), n.place().unwrap());
        let (surface, _) = replica::select::standing(t, thing).unwrap();
        let at = Vec3::new(place.position.x + dx, place.position.y, place.position.z);
        self.body(parent, at, surface)
    }

    /// A stand-in body on the open ground at root point `p`.
    fn on_ground(&mut self, p: Vec3) -> Id {
        let g = self.ground;
        self.body(g, Vec3::new(p.x, 0, p.z), g)
    }

    fn kind_of(&self, id: Id) -> String {
        let t = &self.town.tree;
        t.handle(id)
            .and_then(|h| t.node(h))
            .map_or(String::new(), |n| plain(n.kind().as_str()).to_owned())
    }

    fn row(&self, case: &str, c: &Chosen, r: &Rebuild) -> String {
        let p = self.pos(c.thing);
        format!(
            "| {case} | {} | {}, on {} | ({}, {}, {}) | {}.{} | {} |",
            self.kind_of(c.thing),
            self.kind_of(c.parent),
            self.kind_of(c.surface),
            m(p.x),
            m(p.y),
            m(p.z),
            c.ring,
            c.k,
            r.show()
        )
    }
}

/// What a commit's ground cost: G3's rebuild (ns), whether it built the whole ground, how many nodes it touched, and
/// N3's cut of each touched node's ground alone (ns).
#[derive(Debug, Default)]
struct Rebuild {
    g3_ns: u128,
    whole: bool,
    touched: usize,
    cut_ns: Vec<u128>,
}

impl Rebuild {
    fn show(&self) -> String {
        if self.touched == 0 {
            return "none".into();
        }
        let ms = |ns: u128| format!("{:.2}", ns as f64 / 1e6);
        format!(
            "N3 cut {} ms; G3 {} ms ({})",
            self.cut_ns
                .iter()
                .map(|n| ms(*n))
                .collect::<Vec<_>>()
                .join(", "),
            ms(self.g3_ns),
            if self.whole {
                "whole ground"
            } else {
                "the building"
            }
        )
    }
}

/// The open ground's squares (`crate::ground::SQUARE`) under what the part sets down or makes there.
fn squares(after: &Tree, p: &Part) -> Vec<(i32, i32)> {
    let mut out = Vec::new();
    for e in &p.effects {
        let node = match &e.body {
            Body::Transfer(TransferRec::Leave { node, .. }) => *node,
            Body::Changes(cs) => match cs.first().map(|c| &c.change) {
                Some(Change::Create { node, .. }) => *node,
                _ => continue,
            },
            _ => continue,
        };
        let Ok(x) = root_of(after, node) else {
            continue;
        };
        let sq = crate::ground::SQUARE;
        let (i, j) = (
            (x.pos.x / 1000).div_euclid(sq),
            (x.pos.z / 1000).div_euclid(sq),
        );
        out.push((i as i32, j as i32));
    }
    out
}

/// How many nodes hold `thing` as a child in `tree`.
fn parents(tree: &Tree, thing: Id) -> usize {
    let Some(h) = tree.handle(thing) else {
        return 0;
    };
    let mut n = 0;
    let mut stack = vec![tree.root()];
    while let Some(at) = stack.pop() {
        let cs = tree.children(at).unwrap_or(&[]);
        n += cs.iter().filter(|c| **c == h).count();
        stack.extend(cs.iter().copied());
    }
    n
}

#[test]
#[ignore = "needs the exported Eden facts"]
fn the_seven_set_downs_in_eden() {
    let mut e = eden();
    let t = e.town.tree.frozen();
    let by_ref = e.kinds_by_ref.clone();
    let kind = |r: &str| plain(&by_ref[r]).to_owned();
    let free = |id: &Id| {
        t.handle(*id)
            .and_then(|h| t.node(h))
            .is_some_and(|n| n.slot().is_none())
    };
    let mut rows: Vec<String> = Vec::new();
    let mut moved: Vec<Id> = Vec::new();

    // 1. A flower pot on a windowsill.
    let pot = of_kind(&t, &kind("core-flower-pot@1"))[0];
    let window = of_kind(&t, import_eden::WINDOW)[0];
    let p = e.pos(window);
    let pb = e.on_ground(Vec3::new(p.x, 0, p.z + 3_000_000));
    e.take(pb, pot);
    let (c, r) = e
        .set_down(pb, What::Held(pot), Word::On, Some(window), Facing::AsItWas)
        .expect("the pot on the sill");
    assert_eq!(c.surface, window);
    rows.push(e.row("a flower pot on the windowsill (on)", &c, &r));
    moved.push(pot);

    // 2. A pie on a doorstep: in front of the first door whose front is the open ground.
    let pie = of_kind(&t, &kind("core-pie-pack@1"))[0];
    let door = of_kind(&t, &kind("core-door@2"))
        .into_iter()
        .find(|d| {
            replica::select::resolve(&t, &Spot::Front(*d), None, &|_, _| false)
                .is_ok_and(|r| r.frame == e.ground)
        })
        .expect("a door that opens outside");
    let d = e.pos(door);
    let pb = e.on_ground(Vec3::new(d.x + 2_500_000, 0, d.z + 2_500_000));
    e.take(pb, pie);
    let (c, r) = e
        .set_down(
            pb,
            What::Held(pie),
            Word::InFrontOf,
            Some(door),
            Facing::Toward(door),
        )
        .expect("the pie on the doorstep");
    assert_eq!(c.parent, e.ground);
    let gap = flat(e.pos(pie), d);
    assert!(gap < 2_000_000, "the pie is {} m from the door", m(gap));
    rows.push(e.row("a pie on a doorstep (in_front_of the door)", &c, &r));
    moved.push(pie);

    // 3. Crates stacked: one crate on another.
    let crates: Vec<Id> = of_kind(&t, &kind("core-crate@1"))
        .into_iter()
        .filter(free)
        .collect();
    let (a, b) = (crates[0], crates[1]);
    let cb = e.beside(b, 900_000);
    e.take(cb, a);
    let (c, r) = e
        .set_down(cb, What::Held(a), Word::On, Some(b), Facing::AsItWas)
        .expect("the crates stacked");
    assert_eq!((c.parent, c.surface), (b, b));
    assert!(e.pos(a).y > e.pos(b).y + 400_000);
    rows.push(e.row("crates stacked (on the crate)", &c, &r));
    moved.push(a);

    // 4. Two armchairs swapped: each Soul stands where the other's chair was and sets its own down there.
    let chairs: Vec<Id> = of_kind(&t, &kind("core-armchair@1"))
        .into_iter()
        .filter(free)
        .collect();
    let parent = |id: Id| t.node(t.handle(id).unwrap()).unwrap().parent();
    let (ca, cb2) = chairs
        .iter()
        .find_map(|a| {
            chairs
                .iter()
                .find(|b| *b != a && parent(**b) == parent(*a))
                .map(|b| (*a, *b))
        })
        .expect("two armchairs in one room");
    let (was_a, was_b) = (e.pos(ca), e.pos(cb2));
    let x = e.beside(cb2, 0);
    let y = e.beside(ca, 0);
    e.take(x, ca);
    e.take(y, cb2);
    let (c, r) = e
        .set_down(x, What::Held(ca), Word::Here, None, Facing::AsItWas)
        .expect("the first armchair where the second was");
    rows.push(e.row("two armchairs swapped: the first (here)", &c, &r));
    let (c, r) = e
        .set_down(y, What::Held(cb2), Word::Here, None, Facing::AsItWas)
        .expect("the second armchair where the first was");
    rows.push(e.row("two armchairs swapped: the second (here)", &c, &r));
    assert!(flat(e.pos(ca), was_b) < flat(e.pos(ca), was_a));
    assert!(flat(e.pos(cb2), was_a) < flat(e.pos(cb2), was_b));
    moved.extend([ca, cb2]);

    // 5. A flag planted on the beach: a Soul on the sea's shore sets a golf flag down where it stands.
    let flag = of_kind(&t, &kind("eden-golf-flag@1"))[0];
    let shore = e.nodes["e_d6506d17.shore"];
    let beach = (1..40)
        .map(|k| Vec3::new(61_381_000, 0, 147_337_000 + k * 1_000_000))
        .find(|p| e.town.map.spot(e.ground, *p).is_some())
        .expect("walkable sand on the shore");
    let fb = e.on_ground(beach);
    e.take(fb, flag);
    let (c, r) = e
        .set_down(fb, What::Held(flag), Word::Here, None, Facing::AsItWas)
        .expect("the flag on the beach");
    assert_eq!(c.parent, e.ground);
    assert!(r.touched > 0, "a flag is walked round");
    rows.push(e.row(
        &format!("a flag planted on the beach (here, {})", e.kind_of(shore)),
        &c,
        &r,
    ));
    moved.push(flag);

    // 6. A tent pitched: made where the Soul stands, beside the campsite.
    let camp = e.pos(of_kind(&t, &kind("core-tent@1"))[0]);
    let tb = e.on_ground(Vec3::new(camp.x + 6_000_000, 0, camp.z));
    let tent = e.names[2].clone();
    let (c, r) = e
        .set_down(tb, What::Make(tent), Word::Here, None, Facing::AsItWas)
        .expect("the tent pitched");
    assert!(r.touched > 0, "a tent is walked round");
    rows.push(e.row("a tent pitched (made here)", &c, &r));
    moved.push(c.thing);

    // 7. A hopscotch chalked: made flat where its Soul stands, so no ground is cut.
    let hb = e.on_ground(Vec3::new(camp.x + 6_000_000, 0, camp.z + 8_000_000));
    let hop = e.names[1].clone();
    let (c, r) = e
        .set_down(hb, What::Make(hop), Word::Here, None, Facing::AsItWas)
        .expect("the hopscotch chalked");
    assert_eq!(r.touched, 0, "a flat mark rebuilds no ground");
    rows.push(e.row("a hopscotch chalked (made here, flat)", &c, &r));
    moved.push(c.thing);

    // The refusal (A2): a crate set down where a Soul walks in after the check is refused by G2's rule before it
    // commits, naming that Soul; nothing is written.
    let c3 = crates[2];
    let qb = e.on_ground(Vec3::new(camp.x - 8_000_000, 0, camp.z));
    e.take(qb, c3);
    let (sd, _) = e
        .plan(qb, What::Held(c3), Word::Here, None, Facing::AsItWas)
        .expect("the plan");
    let to = e
        .pos(sd.chosen.parent)
        .plus(sd.chosen.pose.position)
        .unwrap();
    let z = e.on_ground(to);
    let zsoul = e.souls[&z];
    // On the commit tick the part is numbered from the zone's next sequence, as it would be written.
    let p = part(
        &e.header(),
        e.town.doors.next,
        e.at,
        e.souls[&qb],
        Cause::World,
        sd.entries.clone(),
    )
    .unwrap();
    let (whos, _) = e.bodies();
    let refused = judge(&e.town.tree, &e.header(), Some(e.ground), &p, &whos)
        .expect_err("refused before it commits");
    assert_eq!(refused.name, "edit.would-bury", "{}", refused.detail);
    assert!(refused.detail.contains(&show(zsoul)), "{}", refused.detail);
    let held = e.town.tree.node(e.town.tree.handle(c3).unwrap()).unwrap();
    assert_eq!(held.parent(), Some(qb), "nothing was written");
    println!(
        "refused: {} ({}): a Soul walked onto the chosen spot, {} m from the setter",
        refused.name,
        refused.detail,
        m(flat(e.pos(qb), to))
    );

    // The one-place check (A4): the log replayed from the import, each thing in exactly one place at every position.
    let mut tree = e.start.frozen();
    let hd = e.header();
    let mut positions = 0;
    for p in &e.log {
        tree.apply(&hd, p).expect("the log replays");
        positions += 1;
        for thing in &moved {
            let n = parents(&tree, *thing);
            assert!(
                n == 1 || (n == 0 && tree.handle(*thing).is_none()),
                "{} has {n} parents at position {positions}",
                show(*thing)
            );
        }
    }
    assert!(moved.iter().all(|t| parents(&tree, *t) == 1));
    println!(
        "one place: {} things in exactly one place at each of the {positions} positions of the log",
        moved.len()
    );

    println!("| case | thing | rests in, on | at (m, root) | ring.place | ground rebuilt |");
    println!("|---|---|---|---|---|---|");
    for r in &rows {
        println!("{r}");
    }
}

/// A stand-in body's build in a size class, for the controller (#6320).
fn build_of(size: Size) -> Build {
    Build {
        size,
        height_mm: 1_750,
        hover_mm: 0,
        grip_mm: None,
    }
}

fn walker() -> replica::bodies::Family {
    use replica::bodies::{Class, Family, Resource};
    let r = |n: &str| Resource {
        name: Name::new(n).unwrap(),
        class: Class::Locomotion,
        slot: None,
    };
    Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: vec![r("souls:leg-left"), r("souls:leg-right")],
    }
}

impl Eden {
    /// A body of class `size` placed at root point `p` on the open ground (its class's ground), as `body`.
    fn stand_as(&self, body: Id, size: Size, p: Vec3) -> Result<crate::mover::Body, Refusal> {
        let g = self.ground;
        let s = &self.town.surfaces_for(size).expect("the class prepared")[&g];
        let frame = Frame {
            node: g,
            slot: None,
        };
        let at = Vec3::new(p.x, 0, p.z);
        s.place_built(body, frame, at, Quat::IDENTITY, build_of(size))
    }

    /// The live map step of a set-down's part as the world prepares it (worldd `PreparedMaps::prepare_part`): the
    /// part's ground rebuilt on the town's basis, and every body of a prepared class placed again on its class's
    /// ground after it (`Rebuilt::prepare_rebind_surfaces`). Refused as the world refuses the set-down.
    fn placed_again(&self, p: &Part) -> Result<(), Refusal> {
        let g = self.ground;
        let mut c = crate::controller::Controller::new();
        let mut movers = Vec::new();
        for (&body, &size) in &self.sizes {
            let moved = self
                .stand_as(body, size, self.pos(body))
                .expect("the body stands on its class's ground before the set-down");
            c.add_built(walker(), moved, build_of(size)).unwrap();
            movers.push(c.build_basis(body).unwrap());
        }
        let (versions, basis) = (self.town.versions.clone(), self.town.basis());
        let r = Town::rebuild(
            self.town.tree.frozen(),
            &self.header(),
            g,
            &versions,
            &basis,
            p,
        )
        .expect("the rebuild");
        r.prepare_rebind_surfaces(&movers, g).map(|_| ())
    }

    /// A carry weight ([`WEIGHT`]) in `body`'s hand, with its solid box as a world gives a placed weight (field 12:
    /// middle, half sizes, turn, foot and top, mm), so the ground is cut round it where it is set down.
    fn weight_for(&mut self, body: Id) -> Id {
        let kind = self.names[3].clone();
        let g = self.ground;
        let at = self.pos(body);
        let row = [0u64, 0, 190, 120, 0, 0, 280].map(Value::Uint).to_vec();
        let solids = BTreeMap::from([(
            crate::ground::scene::F_SOLIDS,
            Value::Array(vec![Value::Array(row)]),
        )]);
        let w = self.create_with(kind, g, Vec3::new(at.x, 0, at.z), g, solids);
        self.take(body, w);
        w
    }
}

/// #6320 (S14's stuck carry weight, #6314): a holder of the medium, large or giant class sets a carry weight down
/// `here` on Eden's commons lawn. Before #6320 the planner kept the thing clear of every body by the standard class's
/// radius (`cleared_as_standard`): the weight went down inside the holder's own class's clearance, where that class's
/// ground is cut round it, and on a served Eden the world's map step then refused the set-down `off-surface` at the
/// holder's own point, so the Soul held the weight for good. Now each body is kept clear by its own class's radius:
/// the weight is at least that class's clearance from the holder, the set-down commits, and every body is placed
/// again on its class's ground.
#[test]
#[ignore = "needs the exported Eden facts"]
fn a_wider_holder_sets_a_weight_down_clear_of_its_own_class() {
    // The commons lawn's open corner S14 left for group exercise (ground frame, m): x -2 to 5, z 16 to 21.
    let lawn = Vec3::new(1_500_000, 0, 18_500_000);
    let probe = Minter::new(Scope([0x63; 16])).mint().unwrap();
    // The weight's narrower half (mm): its footprint reaches at least this far from its middle on every side.
    let least_half = 120;
    for size in [Size::Medium, Size::Large, Size::Giant] {
        let clear = (size.radius_mm() + crate::ground::MARGIN + least_half) * 1000;
        for old in [true, false] {
            let mut e = eden();
            e.town.prepare_classes([size]).unwrap();
            e.cleared_as_standard = old;
            let when = if old { "before" } else { "after" };
            assert!(
                e.stand_as(probe, size, lawn).is_ok(),
                "{size:?} stands on the lawn"
            );
            let holder = e.on_ground(lawn);
            e.sizes.insert(holder, size);
            let w = e.weight_for(holder);
            let (sd, p) = e
                .plan(holder, What::Held(w), Word::Here, None, Facing::AsItWas)
                .unwrap_or_else(|r| panic!("{size:?} {when}: {}: {}", r.name, r.detail));
            let gap = flat(sd.chosen.pose.position, lawn);
            println!("{size:?} {when}: here, {} m from the holder", m(gap));
            if old {
                assert!(gap < clear, "{size:?} before: within its own clearance");
                continue;
            }
            assert!(gap >= clear, "{size:?}: {} m, inside its clearance", m(gap));
            assert!(
                sd.walk,
                "a weight is gone round: its set-down rebuilds the ground"
            );
            e.placed_again(&p)
                .unwrap_or_else(|r| panic!("{size:?} placed again: {}: {}", r.name, r.detail));
            let (whos, _) = e.bodies();
            let known = Known::of(&e.town);
            judge_on(&e.town.tree, &e.header(), &p, &whos, &known)
                .unwrap_or_else(|r| panic!("{size:?} judged: {}: {}", r.name, r.detail));
            drop(known);
            e.commit(p);
            assert_eq!(
                e.pos(w),
                sd.chosen.pose.position,
                "{size:?}: the weight is down"
            );
        }
    }
}

/// #6320 on N2's small built world, which CI runs: a medium, large or giant holder sets a carry weight down `here`
/// on the open ground. With every body kept clear by the standard class's clearance (`cleared_as_standard`, as the
/// planner was before #6320) the weight goes down inside the holder's own class's cut, and the live map step
/// ([`Eden::placed_again`]) refuses the set-down `off-surface` at the holder's own point: the Soul keeps the weight
/// for good. With each body kept clear by its own class the map step places every body again and the set-down commits.
#[test]
fn a_wider_holder_sets_a_weight_down_on_its_own_ground() {
    // Open ground west of the test world's square (ground frame, µm), by its entry.
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    for size in [Size::Medium, Size::Large, Size::Giant] {
        for old in [true, false] {
            let mut e = built();
            e.town.prepare_classes([size]).unwrap();
            e.cleared_as_standard = old;
            let when = if old {
                "standard clearance"
            } else {
                "its own clearance"
            };
            let holder = e.on_ground(spot);
            e.sizes.insert(holder, size);
            let w = e.weight_for(holder);
            let (sd, p) = e
                .plan(holder, What::Held(w), Word::Here, None, Facing::AsItWas)
                .unwrap_or_else(|r| panic!("{size:?}, {when}: {}: {}", r.name, r.detail));
            let gap = flat(sd.chosen.pose.position, spot);
            let placed = e.placed_again(&p);
            println!(
                "{size:?}, {when}: {} m from the holder; map step: {:?}",
                m(gap),
                placed.as_ref().map_err(|r| r.name)
            );
            if old {
                let r = placed.expect_err("the old place is inside the holder's own cut");
                assert_eq!(r.name, "off-surface", "{size:?}: {}", r.detail);
                continue;
            }
            placed.unwrap_or_else(|r| panic!("{size:?} placed again: {}: {}", r.name, r.detail));
            let (whos, _) = e.bodies();
            let known = Known::of(&e.town);
            judge_on(&e.town.tree, &e.header(), &p, &whos, &known)
                .unwrap_or_else(|r| panic!("{size:?} judged: {}: {}", r.name, r.detail));
            drop(known);
            e.commit(p);
            assert_eq!(
                e.pos(w),
                sd.chosen.pose.position,
                "{size:?}: the weight is down"
            );
        }
    }
}

/// #6320's 1 mm: the planner's clearance and the map step's cut agree. The map step cuts each class's ground round a
/// box by the class's radius, [`crate::ground::CUT_ROOM`] (61 mm) and the grid's rounding; a clearance of the radius
/// and [`crate::ground::MARGIN`] (60 mm), strictly compared, kept points between them that the cut leaves off the
/// ground. Swept in quarter millimetres off a carry weight's face and corner, every point [`super::keeps_clear`] keeps
/// is on the class's cut ground, and the old clearance kept some that are not.
#[test]
fn the_planner_keeps_clear_exactly_what_the_cut_leaves() {
    use crate::ground::MARGIN;
    use crate::ground::scene::{Solid, Surface as Floor};
    let (lo, hi) = ([-190_000, -120_000], [190_000, 120_000]);
    let ring = [
        [lo[0], lo[1]],
        [hi[0], lo[1]],
        [hi[0], hi[1]],
        [lo[0], hi[1]],
    ];
    let wide = 6_000_000;
    let s = Scene {
        surfaces: vec![Floor {
            y: 0,
            ring: vec![[-wide, -wide], [wide, -wide], [wide, wide], [-wide, wide]],
        }],
        solids: vec![Solid {
            ring,
            y0: 0,
            y1: 2_000_000,
            loose: false,
        }],
        ..Scene::default()
    };
    let node = Id::new(Scope([7; 16]), 1).unwrap();
    let frame = Frame { node, slot: None };
    for size in [Size::Medium, Size::Large, Size::Giant] {
        let r = size.radius_mm();
        let patch = cut_floor(&s, r, Turn::NONE).unwrap();
        let floor = crate::mover::Surface::new(node, patch.pieces);
        let old_clear = (r + MARGIN) * 1000;
        let (mut off, mut old_missed) = (0, 0);
        for (corner, (dx, dz)) in [(false, (1_000, 0)), (true, (707, 707))] {
            for k in (r - 20) * 4..=(r + 80) * 4 {
                let b = Vec3::new(
                    hi[0] + dx * k / 4,
                    0,
                    if corner { hi[1] } else { 0 } + dz * k / 4,
                );
                let cut = floor.place(node, frame, b, Quat::IDENTITY).is_err();
                off += usize::from(cut);
                assert!(
                    !(cut && super::keeps_clear(lo, hi, b, size)),
                    "{size:?}: kept {} µm off the box, off the cut ground",
                    dx * k / 4
                );
                let old_kept = !(b.x > lo[0] - old_clear
                    && b.x < hi[0] + old_clear
                    && b.z > lo[1] - old_clear
                    && b.z < hi[1] + old_clear);
                old_missed += usize::from(cut && old_kept);
            }
        }
        println!(
            "{size:?}: {off} points off the cut ground; the old clearance kept {old_missed} of them"
        );
        assert!(off > 0, "{size:?}: the sweep reaches the cut");
        assert!(
            old_missed > 0,
            "{size:?}: the old clearance kept points the cut leaves off"
        );
    }
}

/// #6575: two flat things made `here` by one Soul on N2's small built world, which CI runs, the second planned on the
/// tree that already holds the first. A flat thing has no boxes, so the first's footprint is met through its kind's
/// outline (`World::outlines`): the second is put beside it, never on it, and neither under the Soul.
#[test]
fn two_things_made_here_on_one_tree_take_two_places() {
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let mut e = built();
    let maker = e.on_ground(spot);
    let hop = e.names[1].clone();
    let mut feet = Vec::new();
    for n in 0..2 {
        let (sd, p) = e
            .plan(
                maker,
                What::Make(hop.clone()),
                Word::Here,
                None,
                Facing::AsItWas,
            )
            .unwrap_or_else(|r| panic!("make {n}: {}: {}", r.name, r.detail));
        assert!(!sd.walk, "a flat mark is walked over");
        let (whos, _) = e.bodies();
        judge_on(&e.town.tree, &e.header(), &p, &whos, &Known::of(&e.town))
            .unwrap_or_else(|r| panic!("make {n} judged: {}: {}", r.name, r.detail));
        e.commit(p);
        let at = e.pos(sd.chosen.thing);
        // The hopscotch is 1 m by 3 m, made square to the Soul (which faces +z): half 0.5 m in x, 1.5 m in z.
        feet.push((
            [at.x - 500_000, at.z - 1_500_000],
            [at.x + 500_000, at.z + 1_500_000],
        ));
        assert_eq!(sd.chosen.parent, e.ground);
    }
    let ((lo0, hi0), (lo1, hi1)) = (feet[0], feet[1]);
    let overlap = lo0[0] < hi1[0] && lo1[0] < hi0[0] && lo0[1] < hi1[1] && lo1[1] < hi0[1];
    assert!(!overlap, "two pieces on one spot: {feet:?}");
    for (lo, hi) in feet {
        assert!(
            super::keeps_clear(lo, hi, e.pos(maker), Size::Standard),
            "a piece under its maker"
        );
    }
}

/// #8827: a body in a slot its thing lists no point for is where the entry's point puts it; with none there either, its
/// place is not known and it is told to stand up first, never taken to be at the thing's origin.
#[test]
fn i8827_a_body_in_a_slot_with_no_point_is_placed_by_the_entry_or_refused_in_words() {
    let e = built();
    let frame = Frame {
        node: e.ground,
        slot: Some(3),
    };
    let t = &e.town.tree;
    let off = Vec3::new(10, 0, 20);
    let given = super::body_in_root(
        t,
        frame,
        off,
        &|_, n| {
            (n == 3).then_some(super::Given {
                at: Vec3::new(1_000, 500, 2_000),
                stand: Vec3::ZERO,
            })
        },
        0,
    );
    let free = Frame {
        slot: None,
        ..frame
    };
    let there = super::body_in_root(t, free, Vec3::new(1_010, 500, 2_020), &|_, _| None, 0);
    assert_eq!(given.expect("the entry's"), there.expect("on the ground"));
    let r = super::body_in_root(t, frame, off, &|_, _| None, 0).expect_err("no point anywhere");
    assert_eq!(r.name, "setdown.frame");
    assert!(
        r.detail.contains("stand up, then ask again"),
        "{}",
        r.detail
    );
}

/// #6493: one turned thing anywhere in the world whose boxes cannot be read (a field-12 row of three numbers) never
/// stops another Soul's set-down elsewhere. The reader leaves it out, as it leaves out a level box's unreadable row;
/// before, every set-down refused `setdown.frame` while it stood.
#[test]
fn one_unreadable_turned_thing_never_stops_a_set_down_elsewhere() {
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let mut e = built();
    let maker = e.on_ground(spot);
    let g = e.ground;
    let [w, _, y, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    let rolled = Quat::new(w, 0, 0, y).unwrap();
    let bad = Value::Array(vec![Value::Array([0u64, 0, 500].map(Value::Uint).to_vec())]);
    let node = e.mint.mint().unwrap();
    let entry = (
        g,
        Audience::Everyone,
        Body::Changes(vec![replica::effects::ChangeRec {
            change: Change::Create {
                node,
                kind: e.names[3].clone(),
                pose: Pose {
                    frame: Frame {
                        node: g,
                        slot: None,
                    },
                    position: Vec3::new(spot.x + 30_000_000, 0, spot.z),
                    orientation: rolled,
                    support: Support::Surface {
                        surface: g,
                        height: 0,
                    },
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(crate::ground::scene::F_SOLIDS, bad)]),
            },
            rest: replica::effects::Rest::new(),
        }]),
    );
    // Straight into the tree, with no rebuild of the ground: the walk cut reads boxes by its own rule.
    let p = e.world_part(vec![entry]);
    let hd = e.header();
    e.town
        .tree
        .commit(&hd, &p, &e.town.doors.rules)
        .expect("the part commits");
    e.town.doors.next += p.effects.len() as u64;
    let hop = e.names[1].clone();
    let (sd, _) = e
        .plan(maker, What::Make(hop), Word::Here, None, Facing::AsItWas)
        .unwrap_or_else(|r| panic!("make beside nothing: {}: {}", r.name, r.detail));
    assert_eq!(sd.chosen.parent, g);
}

/// #8001 on N2's small built world: a carry weight set down on a table's top touches the table and is allowed; the
/// same weight set down into the table (its middle 300 mm under the top) would rest inside the table's box and is
/// refused `edit.overlaps-thing`, naming both, by the set-down's judge, whole and on the town alike.
#[test]
fn a_set_down_onto_a_top_is_allowed_and_into_it_refused() {
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let mut e = built();
    let holder = e.on_ground(spot);
    let w = e.weight_for(holder);
    // A table 2 m east of the holder: one box 1 m by 1 m, 750 mm high (N1's row, mm).
    let g = e.ground;
    let row = [0u64, 0, 500, 500, 0, 0, 750].map(Value::Uint).to_vec();
    let solids = BTreeMap::from([(
        crate::ground::scene::F_SOLIDS,
        Value::Array(vec![Value::Array(row)]),
    )]);
    let table_at = Vec3::new(spot.x + 2_000_000, 0, spot.z);
    let kind = e.names[3].clone();
    let table = e.create_with(kind, g, table_at, g, solids);
    let (sd, p) = e
        .plan(
            holder,
            What::Held(w),
            Word::On,
            Some(table),
            Facing::AsItWas,
        )
        .unwrap_or_else(|r| panic!("planned on the table: {}: {}", r.name, r.detail));
    assert_eq!(
        e.pos(table).y + 750_000,
        root_y(&e, &sd),
        "on the table's top"
    );
    let (whos, _) = e.bodies();
    let known = Known::of(&e.town);
    judge(&e.town.tree, &e.header(), Some(g), &p, &whos)
        .unwrap_or_else(|r| panic!("on the top: {}: {}", r.name, r.detail));
    judge_on(&e.town.tree, &e.header(), &p, &whos, &known)
        .unwrap_or_else(|r| panic!("on the top, on the town: {}: {}", r.name, r.detail));
    drop(known);
    // Into it: the same weight put down where the table stands, its foot 450 mm up the table's box.
    let soul = e.souls[&holder];
    let into = Pose {
        frame: Frame {
            node: g,
            slot: None,
        },
        position: Vec3::new(table_at.x, 450_000, table_at.z),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: table,
            height: 0,
        },
    };
    let id = e.mint.mint().unwrap();
    let entries = crate::slots::hands::transfer_at(&e.header(), w, Audience::Everyone, into, id);
    let p = part(
        &e.header(),
        e.town.doors.next,
        e.at,
        soul,
        Cause::World,
        entries.to_vec(),
    )
    .unwrap();
    let known = Known::of(&e.town);
    for r in [
        judge(&e.town.tree, &e.header(), Some(g), &p, &whos),
        judge_on(&e.town.tree, &e.header(), &p, &whos, &known),
    ] {
        let r = r.expect_err("into the table is refused");
        assert_eq!(r.name, crate::edit::safety::OVERLAPS, "{}", r.detail);
        assert!(
            r.detail.contains(&show(w)) && r.detail.contains(&show(table)),
            "{}",
            r.detail
        );
    }
}

/// Where a planned set-down puts the thing, root height µm.
fn root_y(e: &Eden, sd: &SetDown) -> i64 {
    e.pos(sd.chosen.parent)
        .plus(sd.chosen.pose.position)
        .unwrap()
        .y
}

/// #8503: a made-up thing of several heights 3 m east of a new holder at `spot` on N2's small built world, its boxes
/// `rows` (N1's rows, mm) and its one slot at `slot` mm up, as a table's top slot is.
fn tiered(e: &mut Eden, spot: Vec3, rows: &[[u64; 7]], slot: u64) -> (Id, Id) {
    let holder = e.on_ground(spot);
    let g = e.ground;
    let solids = rows
        .iter()
        .map(|r| Value::Array(r.map(Value::Uint).to_vec()))
        .collect();
    let slots = vec![Value::Array(
        [1, 0, slot, 0, 0, 9].map(Value::Uint).to_vec(),
    )];
    let fields = BTreeMap::from([
        (crate::ground::scene::F_SOLIDS, Value::Array(solids)),
        (crate::ground::scene::F_SLOTS, Value::Array(slots)),
    ]);
    let kind = e.names[3].clone();
    let at = Vec3::new(spot.x + 3_000_000, 0, spot.z);
    (holder, e.create_with(kind, g, at, g, fields))
}

/// A wide low top 1.2 m by 1.8 m and 760 mm high, as [`tiered`]'s first row.
const LOW_TOP: [u64; 7] = [0, 0, 600, 900, 0, 0, 760];

/// A weight set on `table` by `holder`, judged and committed: where it rests from the table's origin, µm.
fn set_on(e: &mut Eden, holder: Id, table: Id) -> Result<[i64; 3], Refusal> {
    let w = e.weight_for(holder);
    e.set_down(
        holder,
        What::Held(w),
        Word::On,
        Some(table),
        Facing::AsItWas,
    )?;
    let (at, on) = (e.pos(w), e.pos(table));
    Ok([at.x - on.x, at.y - on.y, at.z - on.z])
}

/// #8503: a footprint over two levels. A wide top at 760 mm has a layer 16 mm thick and 200 mm square lying on its
/// middle, too small for a carry weight (380 by 240 mm) to lie wholly on. Set on the thing, the weight is not put
/// over the middle, where it would lie across the layer's edge: it rests on the wide top, at 760 mm, beside the layer
/// (its nearer edge no more than a touch over it), and the set-down's judge passes it. Before #8503 it was planned
/// over the middle at 760 mm, 16 mm inside the layer, and the judge refused it `edit.overlaps-thing`.
#[test]
fn a_thing_is_set_beside_a_higher_level_it_does_not_fit_on() {
    let mut e = built();
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let (holder, table) = tiered(&mut e, spot, &[LOW_TOP, [0, 0, 100, 100, 0, 760, 776]], 760);
    let [x, y, z] = set_on(&mut e, holder, table)
        .unwrap_or_else(|r| panic!("set on the thing: {}: {}", r.name, r.detail));
    assert_eq!(y, 760_000, "on the wide top");
    assert!(
        x.abs() >= 210_000 || z.abs() >= 210_000,
        "beside the layer: ({x}, {z})"
    );
}

/// #8503: a box too narrow to lie on bears nothing. A post 40 mm square stands 400 mm above the middle of the wide
/// top; a second thing has a wide basin 600 mm high, a column 440 mm square from 500 to 1500 mm over its middle
/// and a finial 160 mm square from 1650 to 2150 mm on the column. A weight set on the first rests on the wide top at
/// 760 mm, clear of the post, never on the post. One set on the second fits on the column's top only through the
/// finial, so it rests on the basin at 600 mm, clear of the column. Each passes the set-down's judge.
#[test]
fn a_thing_is_never_set_on_a_box_it_does_not_fit_on() {
    let mut e = built();
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let (holder, table) = tiered(&mut e, spot, &[LOW_TOP, [0, 0, 20, 20, 0, 760, 1160]], 760);
    let [x, y, z] = set_on(&mut e, holder, table)
        .unwrap_or_else(|r| panic!("set on the thing: {}: {}", r.name, r.detail));
    assert_eq!(y, 760_000, "on the wide top, not the post");
    assert!(
        x.abs() >= 130_000 || z.abs() >= 130_000,
        "clear of the post: ({x}, {z})"
    );
    let mut e = built();
    let rows = [
        [0, 0, 2050, 2050, 0, 0, 600],
        [0, 0, 220, 220, 0, 500, 1500],
        [0, 0, 80, 80, 0, 1650, 2150],
    ];
    let (holder, basin) = tiered(&mut e, spot, &rows, 0);
    let [x, y, z] = set_on(&mut e, holder, basin)
        .unwrap_or_else(|r| panic!("set on the basin: {}: {}", r.name, r.detail));
    assert_eq!(y, 600_000, "on the basin, not the column");
    assert!(
        x.abs() >= 330_000 || z.abs() >= 330_000,
        "clear of the column: ({x}, {z})"
    );
}

/// #8503: a thing of several heights fills with things set on it, none resting in one of its boxes. The wide top at
/// 760 mm carries a strip 16 mm thick and 400 mm wide across it (a second level a weight lies wholly on) and, by one
/// corner, a box 200 mm square standing 200 mm above the top, too narrow for a weight to lie wholly on. Weights are
/// set on it until one is refused. Each one committed passed the set-down's judge and rests at 776 mm on the strip
/// or at 760 mm on the wide top, the level a creator's place at its middle rests at ([`rest_on`]). Both levels are
/// used, and the refusal that ends it is `setdown.no-room`. Before #8503 a place whose footprint lay partly over the
/// strip or the standing box was planned inside that box, and the judge refused it `edit.overlaps-thing` though free
/// places remained.
#[test]
fn a_top_of_several_heights_fills_with_nothing_resting_in_its_boxes() {
    let mut e = built();
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let rows = [
        LOW_TOP,
        [0, 0, 600, 200, 0, 760, 776],
        [400, 650, 100, 100, 0, 760, 960],
    ];
    let (holder, table) = tiered(&mut e, spot, &rows, 760);
    let mut levels = BTreeMap::new();
    let ended = loop {
        let [x, y, z] = match set_on(&mut e, holder, table) {
            Ok(at) => at,
            Err(r) => break r,
        };
        let placed = rest_on(&e.town.tree, table, Vec3::new(x, 0, z));
        assert_eq!(
            placed,
            Some(y),
            "at ({x}, {z}): where a creator's place rests it"
        );
        *levels.entry(y).or_insert(0usize) += 1;
        assert!(levels.values().sum::<usize>() < 60, "it fills: {levels:?}");
    };
    assert_eq!(
        ended.name, "setdown.no-room",
        "{}: {levels:?}",
        ended.detail
    );
    assert!(
        levels.len() == 2
            && levels.get(&760_000).is_some_and(|n| *n >= 2)
            && levels.get(&776_000).is_some_and(|n| *n >= 2),
        "both levels hold weights, and no other: {levels:?}"
    );
}

/// #8503: an obstructed place is refused by the rule that was there (#8001). A weight put down on the wide top where
/// a box stands on it (its foot at the top's height, inside the standing box) is refused `edit.overlaps-thing`, naming
/// both, by the set-down's judge.
#[test]
fn a_place_inside_a_box_standing_on_a_top_is_refused_as_through_it() {
    let mut e = built();
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let rows = [LOW_TOP, [400, 650, 100, 100, 0, 760, 960]];
    let (holder, table) = tiered(&mut e, spot, &rows, 760);
    let w = e.weight_for(holder);
    let on = e.pos(table);
    let g = e.ground;
    let into = Pose {
        frame: Frame {
            node: g,
            slot: None,
        },
        position: Vec3::new(on.x + 300_000, on.y + 760_000, on.z + 600_000),
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: table,
            height: 0,
        },
    };
    let id = e.mint.mint().unwrap();
    let entries = crate::slots::hands::transfer_at(&e.header(), w, Audience::Everyone, into, id);
    let soul = e.souls[&holder];
    let p = part(
        &e.header(),
        e.town.doors.next,
        e.at,
        soul,
        Cause::World,
        entries.to_vec(),
    )
    .unwrap();
    let (whos, _) = e.bodies();
    let r = judge(&e.town.tree, &e.header(), Some(g), &p, &whos)
        .expect_err("a place inside the standing box is refused");
    assert_eq!(r.name, crate::edit::safety::OVERLAPS, "{}", r.detail);
    assert!(
        r.detail.contains(&show(w)) && r.detail.contains(&show(table)),
        "{}",
        r.detail
    );
}

/// #8503: a thing whose boxes say no more than one height is set on as before. One box 975 mm high with a slot at
/// 752 mm inside it (a model's whole bounds as its one box, its top slot below what stands on its top): a weight set
/// on it rests on the box's top, at 975 mm, over its middle. Nothing in one box says where its top is lower.
#[test]
fn a_thing_of_one_box_is_set_on_at_its_top_as_before() {
    let mut e = built();
    let spot = Vec3::new(-39_000_000, 0, 30_000_000);
    let (holder, table) = tiered(&mut e, spot, &[[0, 0, 382, 590, 0, 0, 975]], 752);
    let w = e.weight_for(holder);
    e.set_down(
        holder,
        What::Held(w),
        Word::On,
        Some(table),
        Facing::AsItWas,
    )
    .unwrap_or_else(|r| panic!("set on the thing: {}: {}", r.name, r.detail));
    let (at, on) = (e.pos(w), e.pos(table));
    assert_eq!([at.x - on.x, at.y - on.y, at.z - on.z], [0, 975_000, 0]);
}

/// #8503, the rule on boxes alone ([`super::rests_in`]). A top at 760 mm, 1.2 m square, carries a layer 16 mm thick
/// over its east half, a box standing 200 mm above it by its north edge and a post 40 mm square 400 mm above its
/// south-west part; a shelf board hangs over all of it 1.3 m up. A thing 280 mm tall and 380 by 240 mm, tried on the
/// top at 760 mm:
/// - clear of them all rests there, under the board that is wholly above it;
/// - with any part more than a touch over the layer, the standing box or the post would rest in that box, whether
///   its middle is over the box or beside it: the place is not taken, and it is never raised onto the box;
/// - with an edge a touch (10 mm) or less over the layer or the standing box, as the overlap rule lets a thing touch,
///   rests there; so it does over a layer no thicker than a touch;
/// - under a board lower than its own height it is not placed.
#[test]
fn a_place_is_not_taken_where_the_thing_would_rest_in_a_box_under_its_footprint() {
    use replica::kinds::solid::Solid;
    let mm = |v: i64| v * 1000;
    let b = |x0: i64, z0: i64, x1: i64, z1: i64, y0: i64, y1: i64| {
        let ring = [
            [mm(x0), mm(z0)],
            [mm(x1), mm(z0)],
            [mm(x1), mm(z1)],
            [mm(x0), mm(z1)],
        ];
        let s = Solid {
            ring,
            y0: mm(y0),
            y1: mm(y1),
        };
        (s, super::ring_bounds(&ring))
    };
    let top = b(-600, -600, 600, 600, 0, 760);
    let own = [
        top.clone(),
        b(0, -600, 600, 600, 760, 776),
        b(-600, 400, -400, 600, 760, 960),
        b(-420, -420, -380, -380, 760, 1160),
        b(-600, -600, 600, 600, 1300, 1330),
    ];
    let taken = |own: &[(Solid, [i64; 4])], x: i64, z: i64| {
        let foot = [
            [mm(x - 190), mm(z - 120)],
            [mm(x + 190), mm(z - 120)],
            [mm(x + 190), mm(z + 120)],
            [mm(x - 190), mm(z + 120)],
        ];
        !super::rests_in(own, &foot, mm(760), mm(280))
    };
    assert!(taken(&own, -300, 0), "on the top");
    assert!(!taken(&own, 300, 0), "over the layer");
    assert!(!taken(&own, 100, 0), "its middle on the layer");
    assert!(
        !taken(&own, -100, 0),
        "an edge on the layer, its middle off"
    );
    assert!(taken(&own, -180, 0), "an edge a touch over the layer");
    assert!(!taken(&own, -179, 0), "an edge 11 mm over the layer");
    assert!(!taken(&own, -300, 300), "an edge in the standing box");
    assert!(
        taken(&own, -300, 290),
        "an edge a touch into the standing box"
    );
    assert!(!taken(&own, -410, 480), "its middle on the standing box");
    assert!(!taken(&own, -400, -400), "its middle on the post");
    assert!(!taken(&own, -300, -300), "the post under one corner");
    assert!(taken(&own, -200, -300), "an edge a touch over the post");
    let thin = [top.clone(), b(0, -600, 600, 600, 760, 770)];
    assert!(
        taken(&thin, -100, 0) && taken(&thin, 100, 0),
        "a touch-thin layer"
    );
    let low = [top, b(-600, -600, 600, 600, 1000, 1030)];
    assert!(!taken(&low, 0, 0), "under a board lower than it is tall");
}

/// The world's reach of a standard body for a put, µm (`worldd`'s `acts::reach_um`).
const NEAR: i64 = 1_500_000;

/// Open ground west of the test world's square, by its entry.
fn lawn() -> Vec3 {
    Vec3::new(-39_000_000, 0, 30_000_000)
}

/// A free point of the open ground about 15 m from `p`.
fn far_from(e: &Eden, p: Vec3) -> Vec3 {
    [(0, 15), (15, 0), (0, -15), (-15, 0)]
        .into_iter()
        .map(|(x, z)| Vec3::new(p.x + x * 1_000_000, 0, p.z + z * 1_000_000))
        .find(|p| e.town.map.spot(e.ground, *p).is_some())
        .expect("open ground 15 m away")
}

/// The point a refusal names to stand at, µm on the plan.
fn named_point(r: &Refusal) -> [i64; 2] {
    let at = r
        .detail
        .split("stand at (")
        .nth(1)
        .and_then(|w| w.split(')').next());
    let at = at.unwrap_or_else(|| panic!("a point to walk to: {}", r.detail));
    let v: Vec<i64> = at
        .split(", ")
        .map(|n| n.parse::<i64>().expect("whole mm") * 1000)
        .collect();
    [v[0], v[1]]
}

/// #8798: every word that names a place, asked from 15 m away, is refused `out-of-reach`; from the point the refusal
/// names the same words choose the same place, within reach, and the thing is put down. For a carry weight by and on a
/// table, for one in the middle of a room asked from outside it, and for a hopscotch made beside the table.
#[test]
fn i8798_a_place_past_the_reach_is_refused_and_names_a_point_it_is_reached_from() {
    let room = {
        let e = built();
        let t = &e.town.tree;
        let mut found = None;
        let mut stack = vec![t.root()];
        while let Some(h) = stack.pop() {
            let n = t.node(h).unwrap();
            if n.fields().contains_key(&crate::ground::scene::F_OUTLINE)
                && super::admits_things(&e.town.doors.rules, t, h)
                && n.id() != e.ground
            {
                found.get_or_insert(n.id());
            }
            stack.extend(t.children(h).unwrap_or(&[]).iter().copied());
        }
        found.expect("a room")
    };
    let words = [
        (Word::NextTo, false, false),
        (Word::Against, false, false),
        (Word::InFrontOf, false, false),
        (Word::Behind, false, false),
        (Word::In, false, false),
        (Word::On, false, false),
        (Word::NextTo, false, true),
        (Word::In, true, false),
        (Word::Middle, true, false),
    ];
    for (word, in_room, made) in words {
        let mut e = built();
        let case = format!("{} (room {in_room}, made {made})", word.name());
        let (near, table) = tiered(&mut e, lawn(), &[LOW_TOP], 760);
        let anchor = if in_room { room } else { table };
        let start = if in_room {
            lawn()
        } else {
            far_from(&e, e.pos(table))
        };
        let far = if in_room { near } else { e.on_ground(start) };
        let hop = What::Make(e.names[1].clone());
        let w = e.weight_for(far);
        let what = if made { hop.clone() } else { What::Held(w) };
        let ask = |e: &mut Eden, b: Id, what: &What| {
            e.plan(b, what.clone(), word, Some(anchor), Facing::AsItWas)
        };
        // Where it goes when nothing asks how far the body is, as on main.
        let (as_before, _) = ask(&mut e, far, &what).expect("a place");
        let jump = {
            let p = e.pos(as_before.chosen.parent);
            let at = as_before.chosen.pose.position.plus(p).unwrap();
            flat(at, start)
        };
        assert!(jump > 3_000_000, "{case}: far from the body, {jump}");
        e.reach = true;
        let r = ask(&mut e, far, &what).expect_err("too far");
        println!("{case}: {}: {}", r.name, r.detail);
        assert_eq!(r.name, "out-of-reach", "{case}");
        let [x, z] = named_point(&r);
        // Another Soul at the point named, on the floor the thing goes to, asks the same.
        let c = as_before.chosen;
        let floor = match word {
            Word::On => e.ground,
            _ => c.parent,
        };
        let fx = root_of(&e.town.tree, floor).unwrap();
        let at = super::into(&fx, Vec3::new(x, fx.pos.y, z)).unwrap();
        let there = e.body(
            floor,
            Vec3::new(at.x, 0, at.z),
            if word == Word::On { floor } else { c.surface },
        );
        let what = if made {
            hop
        } else {
            What::Held(e.weight_for(there))
        };
        let (sd, _) = ask(&mut e, there, &what)
            .unwrap_or_else(|r| panic!("{case} from there: {}: {}", r.name, r.detail));
        assert_eq!(sd.chosen.parent, c.parent, "{case}: the same parent");
        assert!(
            flat(sd.chosen.pose.position, c.pose.position) < super::PITCH / 2,
            "{case}: the same place: {:?}, {:?}",
            sd.chosen.pose.position,
            c.pose.position
        );
        e.set_down(there, what, word, Some(anchor), Facing::AsItWas)
            .unwrap_or_else(|r| panic!("{case} put down: {}: {}", r.name, r.detail));
    }
}

/// #8798: each size class puts a weight on a post with room for one place just inside its own reach (the world's and
/// its class's more, from its middle to the weight's nearest edge), and is refused 10 mm past it. The post's height
/// changes nothing: its top is 2.1 m up.
#[test]
fn i8798_each_size_reaches_as_far_as_its_own_class() {
    for size in Size::ALL {
        let mut e = built();
        e.reach = true;
        let (_, post) = tiered(&mut e, lawn(), &[[0, 0, 200, 130, 0, 0, 2_100]], 2_100);
        let edge = NEAR + size.reach_more_mm() * 1000 + 190_000;
        let p = e.pos(post);
        for (off, done) in [(-10_000, true), (10_000, false)] {
            let body = e.on_ground(Vec3::new(p.x - edge - off, 0, p.z));
            e.sizes.insert(body, size);
            let w = e.weight_for(body);
            let r = e.plan(body, What::Held(w), Word::On, Some(post), Facing::AsItWas);
            assert_eq!(r.is_ok(), done, "{size:?}, {off} um past its reach");
            if let Err(r) = r {
                assert_eq!(r.name, "out-of-reach", "{size:?}: {}", r.detail);
            }
        }
    }
}

/// #8798: a point is named only to a body known to stand there. The way to a post runs 500 mm beside a wall: a standard
/// body is sent along it, and a giant, whose own ground ends further from the wall, is told to walk nearer.
#[test]
fn i8798_a_giant_is_not_sent_to_a_point_beside_a_wall() {
    for size in [Size::Standard, Size::Giant] {
        let mut e = built();
        e.reach = true;
        let (_, post) = tiered(&mut e, lawn(), &[[0, 0, 200, 130, 0, 0, 800]], 800);
        let p = e.pos(post);
        let (kind, g) = (e.names[3].clone(), e.ground);
        let wall = [0u64, 0, 4_000, 100, 0, 0, 2_500].map(Value::Uint).to_vec();
        let wall = BTreeMap::from([(
            crate::ground::scene::F_SOLIDS,
            Value::Array(vec![Value::Array(wall)]),
        )]);
        e.create_with(kind, g, Vec3::new(p.x, 0, p.z - 600_000), g, wall);
        let body = e.on_ground(Vec3::new(p.x - 9_000_000, 0, p.z));
        e.sizes.insert(body, size);
        let w = e.weight_for(body);
        let r = e
            .plan(body, What::Held(w), Word::On, Some(post), Facing::AsItWas)
            .expect_err("9 m off");
        println!("{size:?}: {}: {}", r.name, r.detail);
        assert_eq!(r.name, "out-of-reach");
        if size == Size::Standard {
            let [_, z] = named_point(&r);
            let gap = z - (p.z - 500_000);
            let giant = Size::Giant.radius_mm() * 1000;
            assert!(
                gap < giant,
                "a giant does not fit there: {gap} um of {giant}"
            );
        } else {
            assert!(!r.detail.contains("stand at"), "{}", r.detail);
            assert!(r.detail.contains("next: walk nearer"), "{}", r.detail);
        }
    }
}

/// #8798: the distance to a thing's outline: to its nearest edge, 0 in it, and to the point itself for a thing that
/// gives no outline (a lamp with neither boxes nor a kind's footprint), never 0 because a point has no inside.
#[test]
fn i8798_a_thing_with_no_outline_is_measured_as_a_point() {
    let point = [[0, 0]; 4];
    assert_eq!(super::to_outline([3_000, 4_000], &point), 5_000);
    assert_eq!(super::to_outline([0, 0], &point), 0);
    let line = [[-10, 0], [10, 0], [10, 0], [-10, 0]];
    assert_eq!(super::to_outline([25, 0], &line), 15, "past its end");
    assert_eq!(super::to_outline([5, 0], &line), 0, "on it");
    let square = [[-10, -10], [10, -10], [10, 10], [-10, 10]];
    assert_eq!(super::to_outline([0, 0], &square), 0);
    assert_eq!(super::to_outline([30, 0], &square), 20);
}

/// #8798: a body that sits or lies reaches from its place, not from the origin of what it sits in: its seat is 4 m from
/// that origin, with a table 1.2 m before it and another 5 m off.
#[test]
fn i8798_a_seated_body_reaches_from_its_seat() {
    let mut e = built();
    e.reach = true;
    let (_, near) = tiered(&mut e, lawn(), &[LOW_TOP], 760);
    let p = e.pos(near);
    let sitting_at = Vec3::new(p.x - 1_200_000, 0, p.z);
    let g = e.ground;
    let slots = Value::Array(vec![Value::Array(
        [1, 4_000, 450, 0, 0, 9].map(Value::Uint).to_vec(),
    )]);
    let bench = e.create_with(
        e.holder.clone(),
        g,
        Vec3::new(sitting_at.x - 4_000_000, 0, sitting_at.z),
        g,
        BTreeMap::from([(crate::ground::scene::F_SLOTS, slots)]),
    );
    let sitter = e.on_ground(Vec3::new(sitting_at.x, 0, sitting_at.z - 2_000_000));
    e.take(bench, sitter);
    let w = e.weight_for(sitter);
    e.plan(sitter, What::Held(w), Word::On, Some(near), Facing::AsItWas)
        .unwrap_or_else(|r| panic!("on the table in front: {}: {}", r.name, r.detail));
    let (_, across) = tiered(
        &mut e,
        Vec3::new(sitting_at.x - 3_000_000, 0, sitting_at.z + 5_000_000),
        &[LOW_TOP],
        760,
    );
    let r = e
        .plan(
            sitter,
            What::Held(w),
            Word::On,
            Some(across),
            Facing::AsItWas,
        )
        .expect_err("across the room");
    assert_eq!(r.name, "out-of-reach", "{}", r.detail);

    // The same lying there: on its back, 100 mm above the seat's point.
    let frame = Frame {
        node: bench,
        slot: Some(1),
    };
    let t = &e.town.tree;
    let place = t.node(t.handle(sitter).unwrap()).unwrap().place().unwrap();
    let support = place.support;
    let [c, _, s, _] = Quat::from_yaw_mdeg(90_000).unwrap().parts();
    let pose = Pose {
        frame,
        position: Vec3::new(0, 100_000, 0),
        orientation: Quat::new(c, s, 0, 0).unwrap(),
        support,
    };
    let part = e.world_part(vec![(
        sitter,
        Audience::Everyone,
        Body::Changes(vec![ChangeRec {
            change: Change::Reparent {
                node: sitter,
                from: frame,
                pose,
            },
            rest: Rest::new(),
        }]),
    )]);
    e.commit(part);
    e.plan(sitter, What::Held(w), Word::On, Some(near), Facing::AsItWas)
        .unwrap_or_else(|r| panic!("lying, on the table: {}: {}", r.name, r.detail));
    let r = e
        .plan(
            sitter,
            What::Held(w),
            Word::On,
            Some(across),
            Facing::AsItWas,
        )
        .expect_err("lying, across the room");
    assert_eq!(r.name, "out-of-reach", "{}", r.detail);
}

/// #8798: height is no part of the distance. A weight is put on the floor of an open box 600 mm deep by a body beside
/// it, over its side.
#[test]
fn i8798_a_thing_is_put_into_a_deep_box_within_reach() {
    let mut e = built();
    e.reach = true;
    let rows = [
        [500, 500, 500, 500, 0, 0, 50],
        [0, 500, 20, 500, 0, 50, 650],
        [1_000, 500, 20, 500, 0, 50, 650],
        [500, 0, 500, 20, 0, 50, 650],
        [500, 1_000, 500, 20, 0, 50, 650],
    ];
    let (_, deep) = tiered(&mut e, lawn(), &rows, 50);
    let p = e.pos(deep);
    let body = e.on_ground(Vec3::new(p.x + 500_000, 0, p.z - 600_000));
    let w = e.weight_for(body);
    let (sd, _) = e
        .plan(body, What::Held(w), Word::On, Some(deep), Facing::AsItWas)
        .unwrap_or_else(|r| panic!("into the box: {}: {}", r.name, r.detail));
    let at = e
        .pos(sd.chosen.parent)
        .plus(sd.chosen.pose.position)
        .unwrap();
    assert_eq!(at.y, p.y + 50_000, "on its floor");
    let inside = |v: i64| (20_000..980_000).contains(&v);
    assert!(inside(at.x - p.x) && inside(at.z - p.z), "{at:?}");
}

/// #8798: on a table longer than the reach, asked from its end, the place within reach nearest its middle is taken; one
/// whose middle is within reach takes the place it took before the reach was asked. `here` never goes past the reach: with the ground covered 2 m round the body there is no room, though
/// there is further off.
#[test]
fn i8798_on_and_here_take_only_places_within_reach() {
    let mut e = built();
    e.reach = true;
    let (_, long) = tiered(&mut e, lawn(), &[[0, 0, 600, 3_000, 0, 0, 760]], 760);
    let p = e.pos(long);
    let end = e.on_ground(Vec3::new(p.x, 0, p.z - 3_400_000));
    let w = e.weight_for(end);
    let (sd, _) = e
        .plan(end, What::Held(w), Word::On, Some(long), Facing::AsItWas)
        .unwrap_or_else(|r| panic!("from its end: {}: {}", r.name, r.detail));
    let at = e
        .pos(sd.chosen.parent)
        .plus(sd.chosen.pose.position)
        .unwrap();
    let d = flat(at, e.pos(end));
    // To the weight's middle, whose corner is at most 225 mm nearer.
    assert!(d <= NEAR + 225_000, "within reach of its end: {d}");
    assert!(
        d > NEAR,
        "the nearest to the middle of those within it: {d}"
    );

    // Within reach of the middle, from the far side of a wide table: the middle, as before.
    let mut e = built();
    let (_, wide) = tiered(&mut e, lawn(), &[LOW_TOP], 760);
    let p = e.pos(wide);
    let side = e.on_ground(Vec3::new(p.x, 0, p.z - 1_300_000));
    let w = e.weight_for(side);
    let on = |e: &mut Eden| {
        e.plan(side, What::Held(w), Word::On, Some(wide), Facing::AsItWas)
            .unwrap_or_else(|r| panic!("from its side: {}: {}", r.name, r.detail))
            .0
            .chosen
    };
    let before = on(&mut e);
    e.reach = true;
    assert_eq!(on(&mut e), before, "the place it took before");

    let mut e = built();
    let spot = far_from(&e, lawn());
    let body = e.on_ground(spot);
    let w = e.weight_for(body);
    let sheet = [0u64, 0, 2_000, 2_000, 0, 0, 10].map(Value::Uint).to_vec();
    let (kind, g) = (e.names[3].clone(), e.ground);
    let fields = BTreeMap::from([(
        crate::ground::scene::F_SOLIDS,
        Value::Array(vec![Value::Array(sheet)]),
    )]);
    e.create_with(kind, g, spot, g, fields);
    let here = |e: &mut Eden| e.plan(body, What::Held(w), Word::Here, None, Facing::AsItWas);
    here(&mut e).expect("further off there is room");
    e.reach = true;
    let r = here(&mut e).expect_err("none within reach");
    assert_eq!(r.name, "setdown.no-room", "{}", r.detail);
}
