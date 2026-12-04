//! #5602: no ground answer depends on how the ground got there.
//!
//! A small world: a wading pond (x 4 to 8 m) beside a swimming pond (x 8 to 12 m), both z 4 to 9 m, a small wading
//! pond across the square line (x 14 to 18 m, z 1 to 3 m), flat dry ground round them, and four boxes. Three edits move a box each: A in square (0, 0) (the ponds' square), B in square (1, 0),
//! C onto the wading pond's north shore. One box (`e_line`) stands across the line between squares (0, 0) and (1, 0)
//! and is never moved. Each order of edits runs in a town that cuts only the squares an edit touches (`rebuild_on`,
//! `install`, as the running world does), and is compared with the same tree built whole (as a restart builds it):
//!
//! - **Box 1:** `spot_for` (four bodies), `spot_near`, routes from each map's own spots, routes from the same spots on
//!   both maps (the piece of the same ground holding the same point), standing places (`spots::within`) and the town's
//!   own walk plans.
//! - **Box 2:** the running town, a town restarted from its tree (a checkpoint), and one whose tree is rebuilt by
//!   committing the same parts to the starting tree (the log): their saved state, their ground answers, and walkers'
//!   own walks there, positions and the body rows they log.
//!
//! Each answer that differs is counted by what differs. Before #5602's fix 6 to 9 kinds differed in each order (wading
//! ground left under a box moved onto a shore, and ties broken by piece numbers); the fix (a square's water cut again
//! with it, and every tie broken by facts) leaves none, and the tests assert none. Run with `--nocapture` to see the
//! counts and the first few differences of each kind.
//!
//! `cargo test -p sim --release --test edit_order -- --nocapture`

mod common;

use common::{humanoid, id, route, stand, town_of};
use replica::effects::{
    Actor, Body as EffectBody, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::ids::Id;
use replica::pose::{Frame, Pose, Quat, Vec3};
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::gaits::Ground;
use sim::host::Runner;
use sim::links::Doors;
use sim::mover::Floors;
use sim::routes::{ALL, HANDS, Hop, Map, Mask, Route, SWIM, Spot, WADE};
use sim::spots::{Target, within};
use sim::unstick::Ladder;
use sim::walk::World;
use sim::walk::town::Town;
use std::collections::BTreeMap;

const SPEED: i64 = 1_400_000;
const TICK: i64 = 50_000;

fn b64(bytes: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::new();
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for k in 0..4 {
            if k <= c.len() {
                s.push(A[(n >> (18 - 6 * k) & 63) as usize] as char);
            } else {
                s.push('=');
            }
        }
    }
    s
}

/// The boxes: id, where (mm), half size (mm).
const BOXES: [(&str, [i64; 2], i64); 4] = [
    ("e_a", [14_000, 14_000], 300),
    ("e_b", [26_000, 4_000], 300),
    ("e_c", [6_000, 11_000], 300),
    ("e_line", [16_000, 12_000], 500),
];

/// The world: two ponds that touch (wading, swimming), flat ground round them, and [`BOXES`].
fn world() -> import_eden::Import {
    // The third, a wading pond across the line between squares (0, 0) and (1, 0): its pieces lie in both, so the
    // order a wet surface lists them in shows which square was cut last.
    let ponds: [([i32; 4], i32); 3] = [
        ([4, 4, 8, 9], -600),
        ([8, 4, 12, 9], -12_000),
        ([14, 1, 18, 3], -600),
    ];
    let height = |x: i32, z: i32| -> i32 {
        ponds
            .iter()
            .find(|([a, b, c, d], _)| x > *a && x < *c && z > *b && z < *d)
            .map_or(0, |v| v.1)
    };
    let mut tiles = Vec::new();
    for tz in -2..2 {
        for tx in -2..2 {
            let mut h = Vec::new();
            for j in 0..=16 {
                for i in 0..=16 {
                    h.extend_from_slice(&height(tx * 16 + i, tz * 16 + j).to_le_bytes());
                }
            }
            tiles.push(format!(
                r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "{}"}}"#,
                b64(&h),
                b64(&[0u8; 256])
            ));
        }
    }
    let mut places = vec![r#"{"id": "park", "of": "area", "kind": "park", "name": "park", "polygon": [[-32000, -32000], [31999, -32000], [31999, 31999], [-32000, 31999]]}"#.to_owned()];
    for (k, ([x0, z0, x1, z1], _)) in ponds.iter().enumerate() {
        let [a, b, c, d] = [x0, z0, x1, z1].map(|v| v * 1000);
        places.push(format!(
            r#"{{"id": "pond{k}.water", "of": "water", "kind": "pond", "name": "pond", "level": -200, "polygon": [[{a}, {b}], [{c}, {b}], [{c}, {d}], [{a}, {d}]]}}"#
        ));
    }
    let things: Vec<String> = BOXES
        .iter()
        .map(|(name, [x, z], h)| {
            format!(
                r#"{{"id": "{name}", "def": "t@1", "ref": "t@1", "parent": null, "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "solids": [[0, 0, {h}, {h}, 0, 0, 2000]]}}"#
            )
        })
        .collect();
    let text = format!(
        r#"{{"format": "souls/import-eden/1", "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}],
      "things": [{}], "doors": [], "places": [{}], "bake": {{}}, "byRef": {{"t@1": 1}},
      "ground": {{"tileM": 16, "tiles": [{}]}}}}"#,
        things.join(", "),
        places.join(", "),
        tiles.join(", ")
    );
    import_eden::load(&text).expect("the world loads")
}

/// An edit: which box moves, and by how much (mm, x and z).
#[derive(Clone, Copy, Debug)]
struct Edit(&'static str, [i64; 2]);
const A: Edit = Edit("e_a", [-1_000, 0]);
const B: Edit = Edit("e_b", [0, 1_000]);
const C: Edit = Edit("e_c", [0, -2_000]);

/// The part a creator's move of `e` commits, numbered from the town's next sequence.
fn part(t: &Town, nodes: &BTreeMap<String, Id>, e: Edit) -> Part {
    let thing = nodes[e.0];
    let n = t.tree.node(t.tree.handle(thing).unwrap()).unwrap();
    let place = n.place().unwrap();
    let from = Frame {
        node: n.parent().unwrap(),
        slot: n.slot(),
    };
    let pose = Pose {
        frame: from,
        position: Vec3::new(
            place.position.x + e.1[0] * 1000,
            place.position.y,
            place.position.z + e.1[1] * 1000,
        ),
        orientation: place.orientation,
        support: place.support,
    };
    let effect = Effect {
        envelope: Envelope {
            sequence: t.doors.next,
            at: 0,
            cause: Cause::Intent(id(9_000)),
            actor: Actor::Creator(id(9_001)),
            audience: Audience::Everyone,
            node: thing,
        },
        body: EffectBody::Changes(vec![ChangeRec {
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
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![effect.to_value()])),
    ])))
    .unwrap();
    Part::read(&bytes).unwrap()
}

/// A run: the starting town, the running town after `edits` (each cut where it touched), and the parts committed.
struct Run {
    ran: Town,
    nodes: BTreeMap<String, Id>,
    parts: Vec<Part>,
    /// The squares each edit cut again.
    cut: Vec<Vec<(i32, i32)>>,
}

fn run(edits: &[Edit]) -> Run {
    let (mut ran, nodes) = town_of(world(), b"souls/edit-order-test/1");
    let g = ran.ground;
    let (mut parts, mut cut) = (Vec::new(), Vec::new());
    for &e in edits {
        let p = part(&ran, &nodes, e);
        let mut base = ran.tree.frozen();
        let (header, versions, basis) =
            (ran.doors.header.clone(), ran.versions.clone(), ran.basis());
        let r = Town::rebuild_on(&mut base, &header, g, &versions, &basis, &p).expect("rebuilt");
        assert!(!r.whole(), "{e:?} is cut where it touched, not built whole");
        cut.push(r.cut_squares());
        ran.install(r, &p)
            .unwrap_or_else(|e| panic!("{}: {}", e.name, e.detail));
        parts.push(p);
    }
    Run {
        ran,
        nodes,
        parts,
        cut,
    }
}

/// A town built whole from `tree`, as a restart builds its ground.
fn whole(r: &Run, tree: Tree) -> Town {
    let d = &r.ran.doors;
    Town::new(
        tree,
        r.ran.ground,
        Doors::new(d.header.clone(), d.rules.clone(), d.next),
    )
    .expect("the town built whole")
}

/// The tree rebuilt from the log: the starting tree with each committed part committed again, in order.
fn replayed(r: &Run) -> Tree {
    let (start, _) = town_of(world(), b"souls/edit-order-test/1");
    let mut tree = start.tree;
    for p in &r.parts {
        tree.commit(&r.ran.doors.header, p, &r.ran.doors.rules)
            .unwrap_or_else(|e| panic!("the log's part commits again: {e:?}"));
    }
    tree
}

/// What differs, by kind of answer and what differs; with the first few examples of each.
#[derive(Default)]
struct Diff {
    asked: BTreeMap<&'static str, usize>,
    by: BTreeMap<String, (usize, Vec<String>)>,
}

impl Diff {
    fn ask(&mut self, what: &'static str) {
        *self.asked.entry(what).or_default() += 1;
    }
    fn add(&mut self, key: String, example: String) {
        let e = self.by.entry(key).or_default();
        e.0 += 1;
        if e.1.len() < 4 {
            e.1.push(example);
        }
    }
    fn counts(&self) -> BTreeMap<String, usize> {
        self.by.iter().map(|(k, (n, _))| (k.clone(), *n)).collect()
    }
    fn print(&self, name: &str) {
        println!("== {name}: asked {:?}", self.asked);
        for (k, (n, ex)) in &self.by {
            println!("   {n:>5}  {k}");
            for e in ex {
                println!("            {e}");
            }
        }
    }
}

const MASKS: [(&str, Mask); 4] = [
    ("walks", HANDS),
    ("wades", HANDS | WADE),
    ("swims", HANDS | SWIM),
    ("all", ALL),
];

fn kind(m: &Map, s: Option<Spot>) -> String {
    s.map_or("none".into(), |s| format!("{:?}", m.piece(s.piece).ground))
}

fn said(m: &Map, s: Option<Spot>) -> String {
    s.map_or("none".into(), |s| {
        format!(
            "{:?} {:?} at {:?}",
            m.piece(s.piece).ground,
            m.patch_of(s.piece).square,
            s.at
        )
    })
}

/// A route as a body walks it, without the map's piece numbers: its length, the line on its first piece, the portals
/// it crosses, and each hop by its ground and square, or its link.
fn plain_route(m: &Map, r: &Result<Route, replica::effects::Refusal>) -> String {
    match r {
        Ok(r) => {
            let hops: Vec<String> = r
                .hops
                .iter()
                .map(|h| match h {
                    Hop::Patch { at, piece } => {
                        format!("{:?}{:?}", m.piece(*piece).ground, at.square)
                    }
                    Hop::Link { id, kind } => format!("{kind:?} {id:?}"),
                })
                .collect();
            format!(
                "{} mm, line {:?}, by {:?}, hops {hops:?}",
                r.length, r.first_line, r.waypoints
            )
        }
        Err(e) => format!("{}: {}", e.name, e.detail),
    }
}

/// The spot of ground kind `k` holding `p` (mm) on the open ground's square of `p`: the same spot on any map of this
/// ground, whatever its piece numbers.
fn spot_of(m: &Map, g: Id, p: [i64; 2], k: Ground) -> Option<Spot> {
    let sq = (
        p[0].div_euclid(16_000) as i32,
        p[1].div_euclid(16_000) as i32,
    );
    let (n, ..) = m.counts();
    (0..n as u32)
        .filter(|&q| {
            let at = m.patch_of(q);
            at.node == g && at.square == Some(sq) && m.piece(q).ground == k
        })
        .find(|&q| m.off_piece(q, p) == 0)
        .map(|q| Spot {
            piece: q,
            at: [p[0], i64::from(m.piece(q).vertices[0][1]), p[1]],
        })
}

/// The grid of points the spot questions ask at, mm: every 250 mm over the ponds, the boxes and the square's line.
fn grid() -> Vec<[i64; 2]> {
    let mut out = Vec::new();
    for z in (2_000..=15_000).step_by(250) {
        for x in (2_000..=28_000).step_by(250) {
            out.push([x, z]);
        }
    }
    out
}

/// Points routes start and end at, mm, each with the grounds a spot there may be on.
const ENDS: [[i64; 2]; 10] = [
    [3_000, 6_500],
    [4_000, 6_500],
    [6_000, 4_000],
    [6_000, 6_500],
    [8_000, 6_500],
    [8_000, 4_000],
    [10_000, 6_500],
    [14_500, 6_500],
    [16_000, 12_000],
    [24_000, 6_500],
];

/// Box 1: the ground answers of `a` (the running town) and `b`, compared.
fn compare(a: &mut Town, b: &mut Town) -> Diff {
    let g = a.ground;
    let mut d = Diff::default();
    // The wet surfaces a wading or swimming body steps on, cut once a body may wade (`Town::allow`).
    for t in [&mut *a, &mut *b] {
        t.allow(id(900), ALL);
    }
    for k in [Ground::Wading, Ground::Water] {
        let order = |t: &Town| -> Vec<String> {
            t.water.surfaces(k).map_or(Vec::new(), |s| {
                s.values()
                    .flat_map(|s| {
                        s.pieces()
                            .into_iter()
                            .map(|pc| format!("{:?}", pc.vertices.first()))
                    })
                    .collect()
            })
        };
        let (x, y) = (order(a), order(b));
        d.ask("wet surface order");
        if x != y {
            d.add(
                format!("wet surface order: {k:?}"),
                format!("running {x:?}; whole {y:?}"),
            );
        }
    }
    // Spots: each body's spot at each point, and the near spot (dry ground) within 600 mm.
    for p in grid() {
        let at = Vec3::new(p[0] * 1000, 0, p[1] * 1000);
        for (what, has) in MASKS {
            d.ask("spot_for");
            let (x, y) = (a.map.spot_for(g, at, has), b.map.spot_for(g, at, has));
            let (sx, sy) = (said(&a.map, x), said(&b.map, y));
            if sx != sy {
                d.add(
                    format!("spot_for {what}: {} / {}", kind(&a.map, x), kind(&b.map, y)),
                    format!("{p:?}: running {sx}; whole {sy}"),
                );
            }
        }
        // Whether the point is wet, as the slots read it (`Floors::wet`: a spot on wading ground or water).
        d.ask("wet");
        let (x, y) = (a.wet(g, at), b.wet(g, at));
        if x != y {
            d.add(format!("wet: {x} / {y}"), format!("{p:?}"));
        }
        // Where a wading or swimming body's goal is on its wet surface (`Water::near`).
        for k in [Ground::Wading, Ground::Water] {
            d.ask("water near");
            let (x, y) = (a.water.near(&a.map, k, at), b.water.near(&b.map, k, at));
            let (sx, sy) = (said(&a.map, x), said(&b.map, y));
            if sx != sy {
                d.add(
                    format!("water near {k:?}"),
                    format!("{p:?}: running {sx}; whole {sy}"),
                );
            }
        }
        d.ask("spot_near");
        let (x, y) = (a.map.spot_near(g, at, 600), b.map.spot_near(g, at, 600));
        let (sx, sy) = (said(&a.map, x), said(&b.map, y));
        if sx != sy {
            d.add(
                format!("spot_near: {} / {}", kind(&a.map, x), kind(&b.map, y)),
                format!("{p:?}: running {sx}; whole {sy}"),
            );
        }
    }
    // Routes from each map's own spots (as a body's plan picks them), then from the same spots on both maps.
    let (ta, tb) = (a.tree.frozen(), b.tree.frozen());
    for s in ENDS {
        for t in ENDS {
            if s == t {
                continue;
            }
            let v = |p: [i64; 2]| Vec3::new(p[0] * 1000, 0, p[1] * 1000);
            for (what, has) in MASKS {
                d.ask("route, own spots");
                let own = |m: &mut Map, tree: &Tree| -> String {
                    let (Some(x), Some(y)) = (m.spot_for(g, v(s), has), m.spot_for(g, v(t), has))
                    else {
                        return "no spot".into();
                    };
                    let r = m.route(tree, x, y, has);
                    plain_route(m, &r)
                };
                let (x, y) = (own(&mut a.map, &ta), own(&mut b.map, &tb));
                if x != y {
                    d.add(
                        format!("route from own spots, {what}"),
                        format!("{s:?} to {t:?}: running {x}; whole {y}"),
                    );
                }
                for ks in [Ground::Dry, Ground::Wading, Ground::Water] {
                    for kt in [Ground::Dry, Ground::Wading, Ground::Water] {
                        let (Some(xs), Some(xt), Some(ys), Some(yt)) = (
                            spot_of(&a.map, g, s, ks),
                            spot_of(&a.map, g, t, kt),
                            spot_of(&b.map, g, s, ks),
                            spot_of(&b.map, g, t, kt),
                        ) else {
                            continue;
                        };
                        d.ask("route, same spots");
                        let x = a.map.route(&ta, xs, xt, has);
                        let y = b.map.route(&tb, ys, yt, has);
                        let (x, y) = (plain_route(&a.map, &x), plain_route(&b.map, &y));
                        if x != y {
                            d.add(
                                format!("route from the same spots, {what}"),
                                format!("{s:?} {ks:?} to {t:?} {kt:?}: running {x}; whole {y}"),
                            );
                        }
                    }
                }
            }
        }
    }
    // Standing places (the spot tables' grant, `within`), 1.5 m round each point of a coarser grid.
    let pts: Vec<[i64; 2]> = grid()
        .into_iter()
        .filter(|p| p[0] % 1_000 == 0 && p[1] % 1_000 == 0)
        .collect();
    let ask = |t: &mut Town| -> Vec<String> {
        t.with_ground(|_, gr| {
            pts.iter()
                .map(|p| {
                    let at = Vec3::new(p[0] * 1000, 0, p[1] * 1000);
                    format!("{:?}", within(gr, Target::new(g, at), 1_500_000, None))
                })
                .collect()
        })
    };
    let (x, y) = (ask(a), ask(b));
    for (k, p) in pts.iter().enumerate() {
        d.ask("within");
        if x[k] != y[k] {
            d.add(
                "within (standing place)".into(),
                format!("{p:?}: running {}; whole {}", x[k], y[k]),
            );
        }
    }
    // The town's own walk plans for a body that walks (no wading or swimming), from one start to each point.
    for s in ENDS {
        for t in ENDS {
            if s == t {
                continue;
            }
            let v = |p: [i64; 2]| Vec3::new(p[0] * 1000, 0, p[1] * 1000);
            d.ask("plan");
            let plan = |town: &mut Town| -> String {
                let Ok(body) = town.surfaces[&g].place(
                    id(77),
                    Frame {
                        node: g,
                        slot: None,
                    },
                    v(s),
                    Quat::IDENTITY,
                ) else {
                    return "no place to stand".into();
                };
                format!("{:?}", town.plan(&body, g, v(t)).map_err(|e| e.name))
            };
            let (x, y) = (plan(a), plan(b));
            if x != y {
                d.add(
                    "plan (walk legs)".into(),
                    format!("{s:?} to {t:?}: running {x}; whole {y}"),
                );
            }
        }
    }
    d
}

/// The orders compared in box 1. Each pair (A, B) and (B, A) commutes: the trees are the same.
const ORDERS: [(&str, &[Edit]); 6] = [
    ("A", &[A]),
    ("A B", &[A, B]),
    ("B A", &[B, A]),
    ("C", &[C]),
    ("A B C", &[A, B, C]),
    ("C B A", &[C, B, A]),
];

/// Box 1: for each order of edits, which answers of the running town differ from the same tree built whole; and
/// which answers of two orders that end at the same tree differ from each other.
#[test]
fn no_answer_depends_on_edit_history_5602() {
    let mut found = BTreeMap::new();
    let mut runs = BTreeMap::new();
    for (name, edits) in ORDERS {
        let mut r = run(edits);
        println!("== order {name}: squares cut again {:?}", r.cut);
        let mut w = whole(&r, r.ran.tree.frozen());
        let d = compare(&mut r.ran, &mut w);
        d.print(&format!("order {name}, running against built whole"));
        found.insert(name, d.counts());
        runs.insert(name, r);
    }
    // Two orders that end at the same tree, running against running.
    for (x, y) in [("A B", "B A"), ("A B C", "C B A")] {
        let mut ra = runs.remove(x).unwrap();
        let mut rb = runs.remove(y).unwrap();
        let (ha, hb) = (state(&ra.ran.tree), state(&rb.ran.tree));
        assert_eq!(ha, hb, "orders {x} and {y} end at the same tree");
        let d = compare(&mut ra.ran, &mut rb.ran);
        d.print(&format!("order {x} against order {y}, both running"));
        found.insert(
            if x == "A B" {
                "A B / B A"
            } else {
                "A B C / C B A"
            },
            d.counts(),
        );
    }
    // None (#5602): the same tree answers the same however it got there. Before the fix, every order differed from
    // the tree built whole (A, A B, B A: 5 or 6 kinds, wading ground on a shore line and the square line's spot_near;
    // C, A B C, C B A: 9 kinds, with wading ground left under the box moved onto the shore), and A B from B A.
    let expected: BTreeMap<&str, BTreeMap<String, usize>> =
        found.keys().map(|&k| (k, BTreeMap::new())).collect();
    assert_eq!(found.len(), 8, "six orders and two pairs of orders");
    assert_eq!(found, expected, "an answer depends on edit history");
}

/// The tree's saved state: its state hash for each audience, built whole.
fn state(t: &Tree) -> String {
    format!("{:?}", t.state_hashes_whole().expect("the state hashes"))
}

/// Box 2: the running town after edits, a town restarted from its tree (a checkpoint), and one whose tree is rebuilt
/// from the committed parts (the log): saved state, ground answers, then walkers' walks.
#[test]
fn a_restart_from_a_checkpoint_or_the_log_against_the_running_town_5602() {
    let mut r = run(&[A, B, C]);
    let ck = r.ran.tree.frozen();
    let log = replayed(&r);
    println!("== saved state: running {}", state(&r.ran.tree));
    println!("== saved state: log      {}", state(&log));
    assert_eq!(
        state(&r.ran.tree),
        state(&ck),
        "a checkpoint is the running tree"
    );
    assert_eq!(
        state(&r.ran.tree),
        state(&log),
        "the log rebuilds the running tree"
    );
    let mut ck = whole(&r, ck);
    let mut log = whole(&r, log);
    let d = compare(&mut ck, &mut log);
    d.print("checkpoint against log");
    assert!(
        d.by.is_empty(),
        "a checkpoint restart and a log restart answer the same"
    );
    let d = compare(&mut r.ran, &mut ck);
    d.print("running against checkpoint");
    // None (#5602): before the fix, nine kinds differed, among them 15 points of wading ground left under the moved
    // box.
    assert!(
        d.by.is_empty(),
        "the running town answers as its restart: {:?}",
        d.counts()
    );
    // Walks: the same walkers, from the same places, in each town, stepped for 30 s.
    let g = r.ran.ground;
    let walkers: [([i64; 2], [i64; 2]); 6] = [
        ([3_000, 4_000], [10_000, 12_000]),
        ([14_500, 6_500], [3_000, 6_500]),
        ([16_000, 10_000], [16_000, 14_500]),
        ([2_500, 10_000], [24_000, 6_500]),
        ([24_000, 6_500], [4_000, 4_000]),
        ([6_000, 10_500], [6_000, 13_000]),
    ];
    let walk = |t: &mut Town| -> (Vec<String>, Vec<String>) {
        let v = |p: [i64; 2]| Vec3::new(p[0] * 1000, 0, p[1] * 1000);
        let mut runner = Runner::new(TICK);
        let mut ladder = Ladder::new();
        for (k, (s, e)) in walkers.iter().enumerate() {
            let who = id(500 + k as u64);
            let body = stand(t, who, g, v(*s));
            let legs = t.plan(&body, g, v(*e)).expect("a plan");
            runner
                .add(humanoid(), body, route(&legs, SPEED, TICK))
                .expect("a walker");
            ladder.add(who, id(600 + k as u64), SPEED, g, v(*e), legs);
        }
        for _ in 0..600 {
            let _ = ladder.step(&mut runner, t);
        }
        let at = runner
            .controller
            .bodies()
            .map(|b| format!("{:?} {:?}", b.id, b.pose.position))
            .collect();
        let rows = runner
            .controller
            .log()
            .iter()
            .map(|l| format!("{} {:?} {:?}", l.at, l.body, l.bytes))
            .collect();
        (at, rows)
    };
    let (pa, la) = walk(&mut r.ran);
    let (pc, lc) = walk(&mut ck);
    let (pl, ll) = walk(&mut log);
    let moved = |x: &[String], y: &[String]| x.iter().zip(y).filter(|(a, b)| a != b).count();
    println!(
        "== walks: positions differ running/checkpoint {}, running/log {}, checkpoint/log {}",
        moved(&pa, &pc),
        moved(&pa, &pl),
        moved(&pc, &pl)
    );
    println!(
        "== walks: body rows {} / {} / {}; differ running/checkpoint {}, checkpoint/log {}",
        la.len(),
        lc.len(),
        ll.len(),
        moved(&la, &lc),
        moved(&lc, &ll)
    );
    assert_eq!(pc, pl, "checkpoint and log walk the same");
    assert_eq!(lc, ll, "checkpoint and log log the same rows");
    assert_eq!(pa, pc, "the running town and its restart walk the same");
    assert_eq!(la, lc, "the running town and its restart log the same rows");
    let _ = &r.nodes;
}
