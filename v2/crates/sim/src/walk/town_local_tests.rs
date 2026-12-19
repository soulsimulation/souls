//! S13 (0.133): a creator's building edit, which touches the open ground and a new floor, cuts again only the open
//! ground's squares it touches and reads only its own building, and the town it leaves equals a town built whole from
//! the same tree: every square's pieces, every floor's surface, every building, `link_at`, the basis's `known`,
//! `reach` and `joined`, and routes between standing spots. With the medium, large and giant classes prepared, each class is
//! cut again on its own basis and equals its own whole build the same way (S13b).
//!
//! `cargo test -p sim --release --lib walk::town::local_tests -- --ignored --nocapture` times the rebuild of a building
//! edit, a small path edit, a single wall, and the building moved and removed, on Eden (the exported facts file, as
//! `tests/g3b.rs` reads it).

// Times its own runs: the wall-clock rule (K7) binds the engine, not this test.
#![allow(clippy::disallowed_methods)]

use super::*;
use crate::routes::{HANDS, Hop, Route};
use import_eden::{
    F_HEIGHT, F_LEVEL, F_LINE_WIDTH, F_OUTLINE, F_SOLIDS, F_STAIRS, F_SURFACES, FLOOR, ROOM,
};
use replica::effects::{Actor, Body as Changes, Cause, Change, ChangeRec, Effect, Envelope, Rest};
use replica::encode::{Name, Value, encode};
use replica::ids::Scope;
use replica::pose::{Frame, Pose, Quat, Support, Vec3};
use replica::world_model::{Audience, plain};
use std::time::Instant;

const M: i64 = 1_000_000;

fn int(v: i64) -> Value {
    if v >= 0 {
        Value::Uint(v as u64)
    } else {
        Value::Nint((-1 - v) as u64)
    }
}

fn row(values: &[i64]) -> Value {
    Value::Array(values.iter().copied().map(int).collect())
}

fn polygon(x0: i64, x1: i64, z0: i64, z1: i64) -> Value {
    Value::Array(vec![
        row(&[x0, z0]),
        row(&[x1, z0]),
        row(&[x1, z1]),
        row(&[x0, z1]),
    ])
}

fn town_of(text: &str) -> Town {
    let im = import_eden::load(text).expect("the world loads");
    let root = im.nodes["world"];
    let ground = im.nodes["ground"];
    let header = import_eden::header(root, &im.rules).unwrap();
    let next = im.tree.to_state().next;
    Town::new(im.tree, ground, Doors::new(header, im.rules, next)).expect("the town")
}

/// The town built whole from `t`'s tree as it stands, each of `t`'s prepared classes built whole with it.
fn whole_of(t: &Town) -> Town {
    let d = &t.doors;
    let mut w = Town::new(
        t.tree.frozen(),
        t.ground,
        Doors::new(d.header.clone(), d.rules.clone(), d.next),
    )
    .expect("the whole town");
    w.prepare_classes(t.classes.keys().copied())
        .expect("the whole classes");
    w
}

/// The body classes the released catalogue prepares besides the standard one (as `worldd serve` prepares them).
const CLASSES: [Size; 3] = [Size::Medium, Size::Large, Size::Giant];

/// `changes` as one effect on the open ground by a creator, numbered from the zone's next sequence.
fn part(t: &Town, changes: Vec<Change>) -> Part {
    part_on(t, t.ground, changes)
}

/// [`part`], the effect on `node`.
fn part_on(t: &Town, node: Id, changes: Vec<Change>) -> Part {
    part_at(t, t.doors.next, node, changes)
}

/// [`part_on`], numbered `sequence`.
fn part_at(t: &Town, sequence: u64, node: Id, changes: Vec<Change>) -> Part {
    let e = Effect {
        envelope: Envelope {
            sequence,
            at: 0,
            cause: Cause::Intent(Id::new(Scope([7; 16]), 9_000).unwrap()),
            actor: Actor::Creator(Id::new(Scope([7; 16]), 9_001).unwrap()),
            audience: Audience::Everyone,
            node,
        },
        body: Changes::Changes(
            changes
                .into_iter()
                .map(|change| ChangeRec {
                    change,
                    rest: Rest::new(),
                })
                .collect(),
        ),
        events: None,
        rest: Rest::new(),
    };
    let bytes = encode(&Value::Map(BTreeMap::from([
        (1, Value::Bytes(t.doors.header.hash().to_bytes())),
        (2, Value::Array(vec![e.to_value()])),
    ])))
    .unwrap();
    Part::read(&bytes).unwrap()
}

/// A new node's id in the world's scope.
fn new_id(t: &Town, n: u64) -> Id {
    Id::new(t.ground.scope(), 0x7000_0000 + n).unwrap()
}

fn on_ground(t: &Town, at: Vec3) -> Pose {
    Pose {
        frame: Frame {
            node: t.ground,
            slot: None,
        },
        position: at,
        orientation: Quat::IDENTITY,
        support: Support::Surface {
            surface: t.ground,
            height: 0,
        },
    }
}

fn under(parent: Id) -> Pose {
    Pose {
        frame: Frame {
            node: parent,
            slot: None,
        },
        position: Vec3::ZERO,
        orientation: Quat::IDENTITY,
        support: Support::None,
    }
}

/// The kinds of a building with rooms: a child of the open ground with boxes, its floor and a room on it.
fn building_kinds(t: &Town) -> (Name, Name, Name) {
    let tree = &t.tree;
    let gh = tree.handle(t.ground).unwrap();
    let kids = |h| {
        tree.children(h)
            .unwrap_or(&[])
            .iter()
            .filter_map(|&c| tree.node(c))
    };
    for b in kids(gh) {
        if !b.fields().contains_key(&F_SOLIDS) {
            continue;
        }
        for f in kids(tree.handle(b.id()).unwrap()) {
            if plain(f.kind().as_str()) != FLOOR {
                continue;
            }
            if let Some(r) =
                kids(tree.handle(f.id()).unwrap()).find(|r| plain(r.kind().as_str()) == ROOM)
            {
                return (b.kind().clone(), f.kind().clone(), r.kind().clone());
            }
        }
    }
    panic!("no building with rooms on the open ground")
}

/// Where a 26 m by 9 m row of the open ground is clear (as the K18d test finds one): its least x and z, m.
fn clear_row(t: &Town) -> (i64, i64) {
    let surface = &t.surfaces[&t.ground];
    let frame = Frame {
        node: t.ground,
        slot: None,
    };
    let who = Id::new(Scope([0x77; 16]), 1).unwrap();
    let ok = |x: i64, z: i64| {
        surface
            .place(who, frame, Vec3::new(x * M, 0, z * M), Quat::IDENTITY)
            .is_ok()
    };
    for r in 0..40 {
        for (dx, dz) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ] {
            let (x0, z0) = (dx * r * 10, dz * r * 10);
            if (0..=25).all(|k| (0..=8).all(|j| ok(x0 + 2 * k, z0 + j))) {
                return (x0, z0);
            }
        }
    }
    panic!("no clear row on the open ground");
}

/// The creator's building batch of K18d (`worldd/tests/edit_served/k18d.rs`): a building with three walls and a
/// partition, its floor and two rooms, at (x + 8, z + 4) m.
fn building(t: &Town, (x, z): (i64, i64)) -> Part {
    building_turned(t, Vec3::new((x + 8) * M, 0, (z + 4) * M), 0)
}

/// [`building`]'s building at `at` on the open ground (µm), turned `yaw` millidegrees about it.
fn building_turned(t: &Town, at: Vec3, yaw: i64) -> Part {
    let (bk, fk, rk) = building_kinds(t);
    let (b, f, r1, r2) = (new_id(t, 1), new_id(t, 2), new_id(t, 3), new_id(t, 4));
    let solids = vec![
        row(&[0, 0, 100, 2000, 0, 0, 2500, 1, 0]),
        row(&[4000, 0, 100, 2000, 0, 0, 2500, 1, 0]),
        row(&[2000, -2000, 2000, 100, 0, 0, 2500, 1, 0]),
        row(&[2000, 2000, 2000, 100, 0, 0, 2500, 1, 0]),
    ];
    let room = |node, kind: &Name, dx| Change::Create {
        node,
        kind: kind.clone(),
        pose: Pose {
            position: Vec3::new(dx * M, 0, 0),
            ..under(f)
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([
            (F_LEVEL, int(0)),
            (F_HEIGHT, int(2500)),
            (F_OUTLINE, polygon(-1900, 1900, -1900, 1900)),
        ]),
    };
    part(
        t,
        vec![
            Change::Create {
                node: b,
                kind: bk,
                pose: Pose {
                    orientation: Quat::from_yaw_mdeg(yaw).unwrap(),
                    ..on_ground(t, at)
                },
                audience: Audience::Everyone,
                fields: BTreeMap::from([(F_SOLIDS, Value::Array(solids))]),
            },
            Change::Create {
                node: f,
                kind: fk,
                pose: under(b),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (F_LEVEL, int(0)),
                    (
                        F_SURFACES,
                        Value::Array(vec![Value::Array(vec![
                            int(0),
                            polygon(-4000, 4000, -2000, 2000),
                        ])]),
                    ),
                ]),
            },
            room(r1, &rk, -2),
            room(r2, &rk, 2),
        ],
    )
}

/// A single wall, 3 m by 0.2 m and 2.5 m tall, on the open ground at (x + 2, z + 4) m, half a metre before the open
/// side of [`building`]'s building: a new box of the kind of the first thing standing there with a box of its own.
fn wall(t: &Town, (x, z): (i64, i64)) -> Part {
    wall_at(t, Vec3::new((x + 2) * M, 0, (z + 4) * M))
}

/// The kind of the first thing standing on the open ground with a box of its own and nothing in it.
fn box_kind(t: &Town) -> Name {
    let tree = &t.tree;
    let gh = tree.handle(t.ground).unwrap();
    tree.children(gh)
        .unwrap()
        .iter()
        .filter_map(|&c| tree.node(c))
        .find(|n| {
            n.fields().contains_key(&F_SOLIDS)
                && tree
                    .children(tree.handle(n.id()).unwrap())
                    .is_some_and(|k| k.is_empty())
        })
        .expect("a thing with a box on the open ground")
        .kind()
        .clone()
}

/// [`wall`]'s wall, its middle at `at` on the open ground (µm).
fn wall_at(t: &Town, at: Vec3) -> Part {
    let kind = box_kind(t);
    part(
        t,
        vec![Change::Create {
            node: new_id(t, 10),
            kind,
            pose: on_ground(t, at),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(
                F_SOLIDS,
                Value::Array(vec![row(&[0, 0, 1500, 100, 0, 0, 2500, 1, 0])]),
            )]),
        }],
    )
}

/// [`building`]'s building moved 2 m along the row.
fn moved(t: &Town, (x, z): (i64, i64)) -> Part {
    let b = new_id(t, 1);
    part_on(
        t,
        b,
        vec![Change::Reparent {
            node: b,
            from: Frame {
                node: t.ground,
                slot: None,
            },
            pose: on_ground(t, Vec3::new((x + 10) * M, 0, (z + 4) * M)),
        }],
    )
}

/// [`building`]'s building removed.
fn removed(t: &Town) -> Part {
    let b = new_id(t, 1);
    part_on(t, b, vec![Change::Remove { node: b }])
}

/// A small path edit: the narrowest path on the open ground made 0.2 m wider, if the world has one.
fn path(t: &Town) -> Option<Part> {
    let tree = &t.tree;
    let gh = tree.handle(t.ground).unwrap();
    let (node, width) = tree
        .children(gh)
        .unwrap()
        .iter()
        .filter_map(|&c| tree.node(c))
        .filter_map(|n| match n.fields().get(&F_LINE_WIDTH) {
            Some(Value::Uint(w)) => Some((n.id(), *w as i64)),
            _ => None,
        })
        .min_by_key(|(_, w)| *w)?;
    Some(part_on(
        t,
        node,
        vec![Change::Set {
            node,
            field: F_LINE_WIDTH,
            to: int(width + 200),
            by: None,
        }],
    ))
}

/// An edit of the Eden timing test, made on the town as it stands, at the clear row.
type Edit = fn(&Town, (i64, i64)) -> Option<Part>;

/// The buildings on the open ground with a doorway onto it (a front door: the ground's own doorway, placed by the
/// building), with that many doorways, in id order.
fn with_front_doors(t: &Town) -> Vec<(Id, usize)> {
    let tree = &t.tree;
    let gh = tree.handle(t.ground).unwrap();
    let mut out = Vec::new();
    for &c in tree.children(gh).unwrap() {
        let thing = tree.node(c).unwrap().id();
        let mut doors = 0;
        let mut stack = vec![c];
        while let Some(h) = stack.pop() {
            stack.extend(tree.children(h).unwrap_or(&[]).iter().copied());
            doors += tree
                .links_of(h)
                .unwrap_or(&[])
                .iter()
                .filter(|e| tree.ty(e).as_str() == crate::ground::scene::DOORWAY)
                .filter(|e| e.other == t.ground)
                .count();
        }
        if doors > 0 {
            out.push((thing, doors));
        }
    }
    out
}

/// Building `b` moved `dx` m along x from where it stands.
fn nudged(t: &Town, b: Id, dx: i64) -> Part {
    let n = t.tree.node(t.tree.handle(b).unwrap()).unwrap();
    let place = n.place().unwrap();
    let mut at = place.position;
    at.x += dx * M / 2;
    part_on(
        t,
        b,
        vec![Change::Reparent {
            node: b,
            from: Frame {
                node: t.ground,
                slot: n.slot(),
            },
            pose: Pose {
                frame: Frame {
                    node: t.ground,
                    slot: n.slot(),
                },
                position: at,
                orientation: place.orientation,
                support: place.support,
            },
        }],
    )
}

/// Building `b` placed again as it stands now, after it is removed: every node of it created (parents first) and
/// every link with an end in it made again, in one effect on the open ground.
fn placed_again(t: &Town, b: Id) -> Vec<Change> {
    let tree = &t.tree;
    let mut changes = Vec::new();
    let mut links = BTreeSet::new();
    let mut stack = vec![tree.handle(b).unwrap()];
    while let Some(h) = stack.pop() {
        let n = tree.node(h).unwrap();
        let place = n.place().unwrap();
        changes.push(Change::Create {
            node: n.id(),
            kind: n.kind().clone(),
            pose: Pose {
                frame: Frame {
                    node: n.parent().unwrap(),
                    slot: n.slot(),
                },
                position: place.position,
                orientation: place.orientation,
                support: place.support,
            },
            audience: n.audience(),
            fields: n.fields().clone(),
        });
        links.extend(tree.links_of(h).unwrap_or(&[]).iter().map(|e| e.link));
        let mut kids = tree.children(h).unwrap_or(&[]).to_vec();
        kids.reverse();
        stack.extend(kids);
    }
    for link in links {
        let (ty, ends, owner, audience) = tree.link(link).unwrap();
        changes.push(Change::Link {
            link,
            ty: ty.clone(),
            ends,
            owner,
            audience,
        });
    }
    changes
}

/// `p` rebuilt on `t`'s ground off the clock, timed (the tree copy is the caller's, as K8's spares are).
fn rebuilt(t: &Town, p: &Part) -> (Rebuilt, f64) {
    let (mut base, header, versions, basis) = (
        t.tree.frozen(),
        t.doors.header.clone(),
        t.versions.clone(),
        t.basis(),
    );
    let t0 = Instant::now();
    let r =
        Town::rebuild_on(&mut base, &header, t.ground, &versions, &basis, p).expect("the rebuild");
    let ms = t0.elapsed().as_secs_f64() * 1000.0;
    drop(base);
    (r, ms)
}

/// Piece `p` of a map by its node, its square and its outline, never by its number.
fn piece_key(m: &Map, p: u32) -> String {
    let at = m.patch_of(p);
    format!("{:?} {:?} {:?}", at.node, at.square, m.piece(p).outline)
}

fn route_key(m: &Map, r: &Route) -> String {
    let hops: Vec<String> = r
        .hops
        .iter()
        .map(|h| match h {
            // A patch by its node and square: a town built whole numbers no versions (the local one bumps them).
            Hop::Patch { piece, .. } => piece_key(m, *piece),
            Hop::Link { id, kind } => format!("{id:?} {kind:?}"),
        })
        .collect();
    format!("{hops:?} {:?} {:?} {}", r.first_line, r.waypoints, r.length)
}

fn building_key(b: &Building) -> String {
    let floors: Vec<String> = b
        .floors
        .iter()
        .map(|(f, (level, patch))| format!("{f:?} {level} {:?}", patch.pieces))
        .collect();
    format!(
        "{:?} {:?} {floors:?} {:?} {:?}",
        b.thing, b.links, b.place, b.loose
    )
}

/// One class's geometry in a town, as [`differences`] compares it.
struct Class<'a> {
    tree: &'a Tree,
    ground: Id,
    basis: &'a Basis,
    map: &'a mut Map,
    surfaces: &'a BTreeMap<Id, Surface>,
    buildings: &'a [Building],
    link_at: &'a BTreeMap<Id, (usize, usize)>,
}

/// Class `size` of town `x`: the standard class's is the town's own.
fn class_of(x: &mut Town, size: Size) -> Class<'_> {
    if size == Size::Standard {
        return Class {
            tree: &x.tree,
            ground: x.ground,
            basis: &x.basis,
            map: &mut x.map,
            surfaces: &x.surfaces,
            buildings: &x.buildings,
            link_at: &x.link_at,
        };
    }
    let g = x.classes.get_mut(&size).expect("the class is prepared");
    Class {
        tree: &x.tree,
        ground: x.ground,
        basis: &g.basis,
        map: &mut g.map,
        surfaces: &g.surfaces,
        buildings: &g.buildings,
        link_at: &g.link_at,
    }
}

/// Each difference between the town `t` as installed and `w`, built whole from the same tree, in the standard class
/// and in each class `t` prepares (S13b); `routes` routes between standing spots of each whole map are compared too.
fn differences(t: &mut Town, w: &mut Town, routes: usize) -> Vec<String> {
    let mut out = Vec::new();
    let sizes: Vec<Size> = std::iter::once(Size::Standard)
        .chain(t.classes.keys().copied())
        .collect();
    assert!(
        t.classes.keys().eq(w.classes.keys()),
        "the same classes prepared"
    );
    for size in sizes {
        let d = class_differences(class_of(t, size), class_of(w, size), routes);
        out.extend(d.into_iter().map(|d| format!("{size:?}: {d}")));
    }
    out
}

/// Each difference between class geometry `t` as installed and `w`, built whole from the same tree.
fn class_differences(t: Class<'_>, w: Class<'_>, routes: usize) -> Vec<String> {
    let mut out = Vec::new();
    let (a, b) = (t.basis, w.basis);
    let sq: BTreeSet<_> = a.open.squares.keys().chain(b.open.squares.keys()).collect();
    for s in sq {
        if format!("{:?}", a.square(*s)) != format!("{:?}", b.square(*s)) {
            out.push(format!("square {s:?}"));
        }
    }
    if format!("{:?}", a.open.meets) != format!("{:?}", b.open.meets) {
        out.push("the open ground's meets".into());
    }
    // #8713: the limits a higher head is checked against on each square, which the squares' cut reads too.
    if format!("{:?}", a.open.headroom) != format!("{:?}", b.open.headroom) {
        out.push("the open ground's headroom".into());
    }
    if a.known != b.known {
        out.push("known".into());
    }
    if a.reach != b.reach {
        out.push("reach".into());
    }
    if a.joined != b.joined {
        out.push("joined".into());
    }
    // #8213: what the next edit reads besides, so a stale one shows at this edit, not the next.
    if a.ends != b.ends {
        out.push("ends".into());
    }
    if a.open.doors != b.open.doors {
        out.push("the open ground's doors".into());
    }
    if a.index.gates() != b.index.gates() {
        out.push("the index's gates".into());
    }
    if a.index.parts() != b.index.parts() {
        out.push("the index's parts".into());
    }
    if a.flags != b.flags {
        out.push("flags".into());
    }
    let floors = |x: &Class<'_>| -> BTreeMap<Id, String> {
        x.surfaces
            .iter()
            .filter(|(n, _)| **n != x.ground)
            .map(|(n, s)| (*n, format!("{:?}", s.pieces())))
            .collect()
    };
    if floors(&t) != floors(&w) {
        out.push("a floor's surface".into());
    }
    let buildings = |x: &Class<'_>| -> BTreeMap<Id, String> {
        x.buildings
            .iter()
            .map(|b| (b.thing, building_key(b)))
            .collect()
    };
    let (bt, bw) = (buildings(&t), buildings(&w));
    for thing in bt.keys().chain(bw.keys()).collect::<BTreeSet<_>>() {
        if bt.get(thing) != bw.get(thing) {
            out.push(format!("building {thing:?}"));
        }
    }
    let links: BTreeSet<Id> = t.link_at.keys().chain(w.link_at.keys()).copied().collect();
    for l in links {
        let of = |x: &Class<'_>| find_link(x.link_at, x.buildings, l).map(|k| format!("{k:?}"));
        if of(&t) != of(&w) {
            out.push(format!("link_at {l:?}"));
        }
    }
    // The links on the map itself, each with the pieces its ends lie on: what a route and the safety judge read.
    let on_map = |m: &Map| -> BTreeSet<String> {
        let rows = m.links().into_iter().zip(m.link_pieces());
        rows.map(|(l, pieces)| {
            let mut on: Vec<String> = pieces.iter().map(|&p| piece_key(m, p)).collect();
            on.sort();
            let (id, kind, door, blocked, ends) = (l.id, l.kind, l.door, l.blocked, l.ends);
            format!("{id:?} {kind:?} {door} {blocked:?} {ends:?} {on:?}")
        })
        .collect()
    };
    let (mt, mw) = (on_map(t.map), on_map(w.map));
    if let Some(l) = mt.symmetric_difference(&mw).next() {
        out.push(format!("the map's links; the first, {l}"));
    }
    let mut spots = Vec::new();
    for q in 0..w.map.counts().0 as u32 {
        let node = w.map.patch_of(q).node;
        for s in w.map.standing(q) {
            spots.push((node, Vec3::new(s[0] * 1000, s[1] * 1000, s[2] * 1000)));
        }
    }
    let go = |m: &mut Map, tree: &Tree, a: (Id, Vec3), b: (Id, Vec3)| {
        let (Some(from), Some(to)) = (m.spot(a.0, a.1), m.spot(b.0, b.1)) else {
            return "no spot".to_owned();
        };
        match m.route(tree, from, to, HANDS) {
            Ok(r) => route_key(m, &r),
            Err(e) => format!("{}: {}", e.name, e.detail),
        }
    };
    let mut seed = 0x5_13u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    let (mut differ, mut first) = (0, None);
    for _ in 0..routes {
        let (a, b) = (spots[next() % spots.len()], spots[next() % spots.len()]);
        let (here, whole) = (go(&mut *t.map, t.tree, a, b), go(&mut *w.map, w.tree, a, b));
        if here != whole {
            differ += 1;
            first.get_or_insert(format!("{a:?} to {b:?}: {here} / whole {whole}"));
        }
    }
    if let Some(first) = first {
        out.push(format!("{differ} of {routes} routes; the first, {first}"));
    }
    out
}

/// Rebuilds and installs `p` on `t`; whether it was built whole in the standard class or any prepared one, why, and how
/// long the rebuild took.
fn apply(t: &mut Town, p: &Part) -> (bool, Option<&'static str>, f64) {
    let (r, ms) = rebuilt(t, p);
    let classes = r.whole_classes();
    let whole = r.whole() || !classes.is_empty();
    let why = r.why.or_else(|| classes.iter().find_map(|(_, w)| *w));
    t.install(r, p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    (whole, why, ms)
}

#[test]
fn a_building_edit_rebuilds_only_its_squares_and_building_and_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    // Each prepared class is cut again as the standard one is, and equals its whole build too (S13b).
    t.prepare_classes(CLASSES).unwrap();
    let at = clear_row(&t);
    let p = building(&t, at);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(
        !whole,
        "the building edit is rebuilt locally, not whole ({why:?})"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
    // The new building is known to the next edit: a wall beside it is cut alone and still equals the whole.
    let p = wall(&t, at);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the wall is rebuilt locally ({why:?})");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after a wall beside it, the town equals the whole: {d:?}"
    );
    // A small path edit: the narrowest path made wider, cut alone.
    let p = path(&t).expect("the test world has a path");
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the path edit is rebuilt locally ({why:?})");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after a path edit, the town equals the whole: {d:?}"
    );
    // The building moved 2 m along the row: its old squares and its new are cut again, and it is read again there.
    // Two walks planned beforehand: one across the square the building stands on, one on a square far from it, and
    // one on the building's floor. The ground changed under the first and the third: they are planned again
    // (`Town::stale`, which the ladder plans again); the second is left as it is.
    let b = new_id(&t, 1);
    let sq = |m: i64| (m * M).div_euclid(crate::ground::SQUARE * 1000) as i32;
    let under_it = (sq(at.0 + 8), sq(at.1 + 4));
    let gv = t.versions.of(t.ground);
    let fv = t.versions.of(new_id(&t, 2));
    let walker = |n| Id::new(Scope([0x55; 16]), n).unwrap();
    t.planned.insert(walker(1), vec![(t.ground, gv)]);
    t.planned_squares
        .insert(walker(1), vec![(under_it.0 - 3, under_it.1), under_it]);
    t.planned.insert(walker(2), vec![(t.ground, gv)]);
    t.planned_squares
        .insert(walker(2), vec![(under_it.0 + 40, under_it.1 + 40)]);
    t.planned.insert(walker(3), vec![(new_id(&t, 2), fv)]);
    let p = moved(&t, at);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the moved building is rebuilt locally ({why:?})");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after the building moved, the town equals the whole: {d:?}"
    );
    assert_eq!(
        t.stale.get(&walker(1)),
        Some(&1),
        "the walk across its square is planned again"
    );
    assert_eq!(
        t.stale.get(&walker(2)),
        None,
        "the walk far from it is left"
    );
    assert_eq!(
        t.stale.get(&walker(3)),
        Some(&0),
        "the walk on its floor is planned again"
    );
    // The building removed: its squares are cut again, and it leaves the map, the basis and the list.
    let p = removed(&t);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the removed building is rebuilt locally ({why:?})");
    assert!(
        t.buildings.iter().all(|x| x.thing != b),
        "the removed building is not listed"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after the building was removed, the town equals the whole: {d:?}"
    );
    // K18d's edit: each floor's stairs taken away in turn (those on the ground floor met the open ground), and after
    // each the town still equals the whole.
    let stairs: Vec<Id> = t
        .buildings
        .iter()
        .flat_map(|b| b.floors.keys().copied())
        .filter(|&f| {
            let n = t.tree.node(t.tree.handle(f).unwrap()).unwrap();
            matches!(n.fields().get(&F_STAIRS), Some(Value::Array(a)) if !a.is_empty())
        })
        .collect();
    assert!(!stairs.is_empty(), "the test world has stairs");
    let mut local = 0;
    for f in stairs {
        let change = Change::Set {
            node: f,
            field: F_STAIRS,
            to: Value::Array(Vec::new()),
            by: None,
        };
        let p = part_on(&t, f, vec![change]);
        let (whole, _, _) = apply(&mut t, &p);
        local += usize::from(!whole);
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 100);
        assert!(
            d.is_empty(),
            "after {f:?}'s stairs were taken away, the town equals the whole: {d:?}"
        );
    }
    println!("stairs taken away: {local} rebuilt locally");
}

/// A creator's building 2 m square inside its four walls, with its floor and one room, at (x + 8, z + 4) m: a giant
/// body (1.3 m) fits nowhere on its floor, a standard one does.
fn narrow_building(t: &Town, (x, z): (i64, i64)) -> Part {
    let (bk, fk, rk) = building_kinds(t);
    let (b, f, r) = (new_id(t, 1), new_id(t, 2), new_id(t, 3));
    let solids = vec![
        row(&[-1000, 0, 100, 1000, 0, 0, 2500, 1, 0]),
        row(&[1000, 0, 100, 1000, 0, 0, 2500, 1, 0]),
        row(&[0, -1000, 1000, 100, 0, 0, 2500, 1, 0]),
        row(&[0, 1000, 1000, 100, 0, 0, 2500, 1, 0]),
    ];
    part(
        t,
        vec![
            Change::Create {
                node: b,
                kind: bk,
                pose: on_ground(t, Vec3::new((x + 8) * M, 0, (z + 4) * M)),
                audience: Audience::Everyone,
                fields: BTreeMap::from([(F_SOLIDS, Value::Array(solids))]),
            },
            Change::Create {
                node: f,
                kind: fk,
                pose: under(b),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (F_LEVEL, int(0)),
                    (
                        F_SURFACES,
                        Value::Array(vec![Value::Array(vec![
                            int(0),
                            polygon(-1000, 1000, -1000, 1000),
                        ])]),
                    ),
                ]),
            },
            Change::Create {
                node: r,
                kind: rk,
                pose: under(f),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (F_LEVEL, int(0)),
                    (F_HEIGHT, int(2500)),
                    (F_OUTLINE, polygon(-900, 900, -900, 900)),
                ]),
            },
        ],
    )
}

/// #7076: a building a class has nothing to stand on in (`bare`) is read again alone, never a reason to build that
/// class's whole ground, and the town equals the whole after it is placed (its squares cut again) and after a change
/// under its floor alone (the building read again, no square cut).
#[test]
fn a_building_too_narrow_for_a_class_is_read_alone_and_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let at = clear_row(&t);
    let (b, room) = (new_id(&t, 1), new_id(&t, 3));
    let p = narrow_building(&t, at);
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "placed, it is cut again in every class, none built whole ({:?}, {:?})",
        r.why,
        r.whole_classes()
    );
    assert!(r.squares() > 0, "its squares are cut again");
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    let of = |bs: &[Building]| bs.iter().find(|x| x.thing == b).cloned();
    let giant = of(&t.classes[&Size::Giant].buildings).expect("the giant class lists it");
    assert!(bare(&giant), "a giant body has nothing of it to stand on");
    assert!(reach(&giant).is_none(), "so it has no reach");
    let standard = of(&t.buildings).expect("the standard class lists it");
    assert!(!bare(&standard), "a standard body stands on its floor");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "placed, the town equals the whole: {d:?}");
    // Its room made narrower: a change under its floor alone, so no square is cut and the building is read again.
    let change = Change::Set {
        node: room,
        field: F_OUTLINE,
        to: polygon(-800, 800, -800, 800),
        by: None,
    };
    let p = part_on(&t, room, vec![change]);
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "its floor changed, it is read again in every class, none built whole ({:?}, {:?})",
        r.why,
        r.whole_classes()
    );
    assert_eq!(
        (r.squares(), r.buildings()),
        (0, 1),
        "no square cut, the one building read again"
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    let giant = of(&t.classes[&Size::Giant].buildings).expect("the giant class lists it");
    assert!(bare(&giant), "still nothing for a giant body to stand on");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "its floor changed, the town equals the whole: {d:?}"
    );
}

#[test]
fn a_building_with_front_doors_moved_removed_and_placed_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let doors = with_front_doors(&t);
    assert!(
        !doors.is_empty(),
        "the test world has buildings with front doors"
    );
    // Each moved half a metre: its doorways onto the ground move with it.
    let mut local = 0;
    for &(b, _) in &doors {
        let p = nudged(&t, b, 1);
        let (whole, _, _) = apply(&mut t, &p);
        local += usize::from(!whole);
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 300);
        assert!(
            d.is_empty(),
            "after {b:?} moved, the town equals the whole: {d:?}"
        );
    }
    println!(
        "{} buildings with front doors moved: {local} rebuilt locally",
        doors.len()
    );
    assert!(
        local > 0,
        "a building with front doors moved is rebuilt locally"
    );
    // The one with the most removed, then placed again as it was.
    let (b, _) = *doors.iter().max_by_key(|(_, n)| *n).unwrap();
    let again = placed_again(&t, b);
    let p = part_on(&t, b, vec![Change::Remove { node: b }]);
    let (whole, why, _) = apply(&mut t, &p);
    println!("removed: whole {whole}, why {why:?}");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after {b:?} was removed, the town equals the whole: {d:?}"
    );
    let p = part(&t, again);
    let (whole, why, _) = apply(&mut t, &p);
    println!("placed with its front doors: whole {whole}, why {why:?}");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after {b:?} was placed again, the town equals the whole: {d:?}"
    );
}

/// #8150: a new building whose front doors open onto the open ground (a creator's cottage) names the ground as an end of
/// each doorway link. That changes the ground's doorways, not the ground itself: its squares are cut again alone, it is
/// read on them with the gates, and the town equals a town built whole, in every prepared class.
#[test]
fn a_new_building_with_front_doors_cuts_only_its_squares_and_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let (b, _) = *with_front_doors(&t)
        .iter()
        .max_by_key(|(_, n)| *n)
        .expect("the test world has a building with front doors");
    // Taken away from the open ground's edge, then placed new in its middle, its doorways with it.
    let mut again = placed_again(&t, b);
    let p = part_on(&t, b, vec![Change::Remove { node: b }]);
    apply(&mut t, &p);
    let Change::Create { pose, .. } = &mut again[0] else {
        panic!("the building's own create first")
    };
    pose.position = Vec3::new(8 * M, pose.position.y, 20 * M);
    assert!(
        again
            .iter()
            .any(|c| matches!(c, Change::Link { ends, .. } if ends.contains(&t.ground))),
        "a doorway link ends on the open ground"
    );
    let p = part(&t, again);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(
        !whole,
        "the new building is cut locally, not whole ({why:?})"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
}

/// The steps of `thing` onto the open ground, as `t` holds it.
fn steps_onto_ground(t: &Town, thing: Id) -> BTreeSet<Id> {
    let b = t
        .buildings
        .iter()
        .find(|b| b.thing == thing)
        .expect("the building");
    b.links
        .iter()
        .filter(|l| l.kind == Kind::Step && l.ends.iter().flatten().any(|e| e.floor == t.ground))
        .map(|l| l.id)
        .collect()
}

/// Boxes on the open ground, one thing each, numbered from `n`: each its middle (µm) and its half sizes along x and z
/// (mm), 2.5 m tall, of [`box_kind`].
fn boxes_at(t: &Town, n: u64, boxes: &[(Vec3, i64, i64)]) -> Part {
    let kind = box_kind(t);
    let changes = boxes
        .iter()
        .enumerate()
        .map(|(k, &(at, hx, hz))| Change::Create {
            node: new_id(t, n + k as u64),
            kind: kind.clone(),
            pose: on_ground(t, at),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(
                F_SOLIDS,
                Value::Array(vec![row(&[0, 0, hx, hz, 0, 0, 2500, 1, 0])]),
            )]),
        })
        .collect();
    part(t, changes)
}

/// #8213: a floor's outline step whose far side meets no open ground (a box stands there) is no link its building is
/// known with. A deck walled in on its four sides holds no step onto the open ground at all (no link's end there).
/// When one wall is removed, the steps on that side meet the open ground again: the deck is read again on the new
/// meets, found by each step's own id, and the town equals a town built whole, in every prepared class. Eden's
/// `cd:3610` is this shape: a shop whose removal opens a step off its neighbour's floor.
#[test]
fn a_step_a_box_closed_opens_when_the_box_is_removed_and_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let (x, z) = clear_row(&town_of(&w.text));
    let text = with_deck(&w.text, (x + 4, z + 3));
    let deck = import_eden::load(&text).expect("the world loads").nodes["fixture-deck"];
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    let open = steps_onto_ground(&t, deck);
    assert!(!open.is_empty(), "the deck steps down onto the open ground");
    // Four walls 0.1 m out from the deck's edges (it spans 3 m by 2 m from the clear row's corner, 4 m and 3 m in).
    let at = |dx: i64, dz: i64| Vec3::new(x * M + dx * 1000, 0, z * M + dz * 1000);
    let walls = [
        (at(5_500, 5_100), 1_700, 100),
        (at(5_500, 2_900), 1_700, 100),
        (at(3_900, 4_000), 100, 1_200),
        (at(7_100, 4_000), 100, 1_200),
    ];
    let p = boxes_at(&t, 30, &walls);
    apply(&mut t, &p);
    // The removal alone is judged: it starts from the town built whole with the walls.
    let mut t = whole_of(&t);
    assert!(
        steps_onto_ground(&t, deck).is_empty(),
        "the walls close every step of the deck"
    );
    let wall = new_id(&t, 30);
    let p = part_on(&t, wall, vec![Change::Remove { node: wall }]);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the wall's removal is cut locally ({why:?})");
    let opened = steps_onto_ground(&t, deck);
    assert!(
        !opened.is_empty() && opened.is_subset(&open),
        "the deck's steps on that side open again"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after the wall was removed, the town equals the whole: {d:?}"
    );
}

/// The test world with a floor in its clear row that steps straight down onto the open ground: 3 m by 2 m, 200 mm up,
/// its middle 5.5 m and 4 m in from the row's corner, with a sheet 600 mm up west of it (all within a [`STEP`] of the
/// ground would be ground cover, and higher alone would get treads). Its thing, the row's corner, and the town.
fn with_low_floor() -> (Town, Id, (i64, i64)) {
    with_low_floor_at(200)
}

fn with_low_floor_at(height: i64) -> (Town, Id, (i64, i64)) {
    let w = testworld::generate(1, 0).expect("the test world");
    let (x, z) = clear_row(&town_of(&w.text));
    let text = with_deck(&w.text, (x - 4, z + 3));
    let deck = import_eden::load(&text).expect("the world loads").nodes["fixture-deck"];
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    let kind = t
        .tree
        .node(t.tree.handle(deck).unwrap())
        .unwrap()
        .kind()
        .clone();
    let at = Vec3::new(x * M + 5_500_000, 0, z * M + 4 * M);
    let mut p = platform(&t, &kind, at, (1500, 1000), height, 20);
    let sheet = |y: i64, x0: i64, x1: i64| Value::Array(vec![int(y), polygon(x0, x1, -1000, 1000)]);
    for e in &mut p.effects {
        let replica::effects::Body::Changes(cs) = &mut e.body else {
            continue;
        };
        for c in cs {
            if let Change::Create { fields, .. } = &mut c.change
                && fields.contains_key(&F_SURFACES)
            {
                let both = vec![sheet(height, -1500, 1500), sheet(600, -4500, -2000)];
                fields.insert(F_SURFACES, Value::Array(both));
            }
        }
    }
    apply(&mut t, &p);
    let floor = new_id(&t, 20);
    (t, floor, (x, z))
}

/// #8213: whether a step meets the open ground depends on the pieces under its meet, not on the meet alone. A floor's
/// one open side is a gap at the end of a wall; a cart outside stands before the gap. The ground beside the cart is
/// reached only past the gap, so the step's meet is the whole gap's width, as it is with the cart gone: its middle lies
/// on no ground with the cart there, and on the ground without it. With the cart removed the meets are the same and the
/// pieces are not: the floor is read again, and the town equals a town built whole, in every prepared class.
#[test]
fn a_step_whose_meets_stay_equal_opens_when_a_cart_is_removed_and_equals_the_whole() {
    let (mut t, thing, (x, z)) = with_low_floor();
    assert!(!steps_onto_ground(&t, thing).is_empty(), "it steps down");
    // Three sides are walled 0.1 m out; the fourth's wall stands on the edge and stops 1.6 m short of its end, and the
    // cart stands 0.5 m out from the gap.
    let at = |dx: i64, dz: i64| Vec3::new(x * M + dx * 1000, 0, z * M + dz * 1000);
    let boxes = [
        (at(6_600, 5_800), 600, 300),
        (at(5_500, 2_900), 1_700, 100),
        (at(3_900, 4_000), 100, 1_200),
        (at(7_100, 4_000), 100, 1_200),
        (at(4_500, 5_000), 900, 100),
    ];
    let p = boxes_at(&t, 30, &boxes);
    apply(&mut t, &p);
    // The removal alone is judged: it starts from the town built whole with the boxes.
    let mut t = whole_of(&t);
    assert!(
        steps_onto_ground(&t, thing).is_empty(),
        "the walls and the cart close every step of the floor"
    );
    let meets = t.basis.open.meets.clone();
    let cart = new_id(&t, 30);
    let p = part_on(&t, cart, vec![Change::Remove { node: cart }]);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the cart's removal is cut locally ({why:?})");
    assert_eq!(
        meets, t.basis.open.meets,
        "no meet of the open ground changed"
    );
    let mut w = whole_of(&t);
    assert!(
        !steps_onto_ground(&w, thing).is_empty(),
        "a town built whole has the step through the gap"
    );
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after the cart was removed, the town equals the whole: {d:?}"
    );
}

/// #8213: a floor's treads keep clear of what stands about it, so a crate taken from before a deck gives the deck a
/// tread back, whether or not the tread leads anywhere. A deck is fenced 1.1 m out on its four sides, past a tread's
/// depth, so no step of it ever meets the open ground, and a crate stands inside the fence. With the crate removed the
/// deck has the tread a whole build gives it, and the town equals a town built whole, in every prepared class.
#[test]
fn a_decks_tread_grown_back_inside_a_fence_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let (x, z) = clear_row(&town_of(&w.text));
    let text = with_deck(&w.text, (x + 4, z + 3));
    let deck = import_eden::load(&text).expect("the world loads").nodes["fixture-deck"];
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    let at = |dx: i64, dz: i64| Vec3::new(x * M + dx * 1000, 0, z * M + dz * 1000);
    let boxes = [
        (at(5_500, 5_500), 300, 300),
        (at(5_500, 6_200), 2_800, 100),
        (at(5_500, 1_800), 2_800, 100),
        (at(2_800, 4_000), 100, 2_300),
        (at(8_200, 4_000), 100, 2_300),
    ];
    let p = boxes_at(&t, 30, &boxes);
    apply(&mut t, &p);
    let mut t = whole_of(&t);
    let floor = |t: &Town| {
        let b = t.buildings.iter().find(|b| b.thing == deck);
        let (_, patch) = b.unwrap().floors.values().next().unwrap();
        patch.pieces.clone()
    };
    let before = floor(&t);
    let crate_ = new_id(&t, 30);
    let p = part_on(&t, crate_, vec![Change::Remove { node: crate_ }]);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the crate's removal is cut locally ({why:?})");
    let mut w = whole_of(&t);
    assert!(floor(&w) != before, "a town built whole has the tread back");
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after the crate was removed, the town equals the whole: {d:?}"
    );
}

/// The effects of `parts` as one part, numbered in turn from the zone's next sequence.
fn together<const N: usize>(t: &Town, parts: [Part; N]) -> Part {
    let mut parts = parts.into_iter();
    let mut all = parts.next().expect("a part");
    all.effects.extend(parts.flat_map(|p| p.effects));
    for (k, e) in all.effects.iter_mut().enumerate() {
        e.envelope.sequence = t.doors.next + k as u64;
    }
    all
}

/// #8213: several things changed in one edit. A walled deck with a platform beyond one wall: two of its walls and the
/// platform are removed together, then one wall is removed while the platform is placed again before the side that
/// opened. Each edit is cut locally and the town equals a town built whole, in every prepared class.
#[test]
fn several_removed_in_one_edit_and_one_removed_as_another_is_placed_equal_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let (x, z) = clear_row(&town_of(&w.text));
    let text = with_deck(&w.text, (x + 4, z + 3));
    let deck = import_eden::load(&text).expect("the world loads").nodes["fixture-deck"];
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    let at = |dx: i64, dz: i64| Vec3::new(x * M + dx * 1000, 0, z * M + dz * 1000);
    let walls = [
        (at(5_500, 5_100), 1_700, 100),
        (at(5_500, 2_900), 1_700, 100),
        (at(3_900, 4_000), 100, 1_200),
        (at(7_100, 4_000), 100, 1_200),
    ];
    let p = boxes_at(&t, 30, &walls);
    apply(&mut t, &p);
    let kind = t.tree.node(t.tree.handle(deck).unwrap()).unwrap();
    let kind = kind.kind().clone();
    let p = platform(&t, &kind, at(5_500, 6_900), (1000, 600), 400, 20);
    apply(&mut t, &p);
    let mut t = whole_of(&t);
    assert!(steps_onto_ground(&t, deck).is_empty(), "the walls close it");
    let gone = |t: &Town, n: u64| {
        let node = new_id(t, n);
        part_on(t, node, vec![Change::Remove { node }])
    };
    let judge = |t: &mut Town, what: &str, p: &Part| {
        let before = steps_onto_ground(t, deck);
        let (whole, why, _) = apply(t, p);
        assert!(!whole, "{what}: cut locally ({why:?})");
        assert_ne!(
            before,
            steps_onto_ground(t, deck),
            "{what}: its steps change"
        );
        let d = differences(t, &mut whole_of(t), 300);
        assert!(d.is_empty(), "{what}: the town equals the whole: {d:?}");
    };
    let p = together(&t, [gone(&t, 30), gone(&t, 32), gone(&t, 20)]);
    judge(&mut t, "two walls and the platform removed", &p);
    // The platform placed again (numbered anew), in front of the side that opened, as the wall across from it goes.
    let again = platform(&t, &kind, at(5_500, 6_900), (1000, 600), 400, 40);
    let p = together(&t, [gone(&t, 31), again]);
    judge(&mut t, "a wall removed as the platform is placed", &p);
}

/// #8213: an undo or a redo of a front door is an Unlink or a Link alone. The test world's front doors onto the open
/// ground are tried in turn until one's Unlink is cut locally; it is unlinked, then linked again as it was: each is
/// rebuilt on its own and the town equals a town built whole, in every prepared class.
#[test]
fn a_front_door_unlinked_and_linked_again_alone_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let doors: Vec<Id> = with_front_doors(&t)
        .iter()
        .filter_map(|(b, _)| t.buildings.iter().find(|x| x.thing == *b))
        .flat_map(|x| &x.links)
        .filter(|l| l.kind == Kind::Doorway && l.ends.iter().flatten().any(|e| e.floor == t.ground))
        .map(|l| l.id)
        .collect();
    let unlink = |t: &Town, link: Id| {
        let (_, ends, ..) = t.tree.link(link).expect("a link of the tree");
        part_on(t, ends[0], vec![Change::Unlink { link }])
    };
    let link = *doors
        .iter()
        .find(|&&l| !rebuilt(&t, &unlink(&t, l)).0.whole())
        .expect("a front door whose Unlink alone is cut locally");
    let (ty, ends, owner, audience) = t.tree.link(link).expect("a link of the tree");
    let again = Change::Link {
        link,
        ty: ty.clone(),
        ends,
        owner,
        audience,
    };
    for (what, change) in [
        ("unlinked", Change::Unlink { link }),
        ("linked again", again),
    ] {
        let p = part_on(&t, ends[0], vec![change]);
        let (whole, why, _) = apply(&mut t, &p);
        assert!(!whole, "the front door {what} is cut locally ({why:?})");
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 300);
        assert!(
            d.is_empty(),
            "the front door {what}: the town equals the whole: {d:?}"
        );
    }
}

/// #8213: a door standing on the open ground (a thing of its own in a building's front doorway) is what the building's
/// link holds as its door. Placed alone, then removed alone, it is cut locally each time and the building's link holds
/// the door, then none, as a town built whole reads it, in every prepared class.
#[test]
fn a_door_on_the_open_ground_placed_and_removed_alone_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    // A front doorway onto the open ground, where its end on the ground stands, and the building's own door in it, which
    // is taken out first.
    let ground = t.ground;
    let (link, at, own) = t
        .buildings
        .iter()
        .filter(|b| b.thing != ground)
        .flat_map(|b| &b.links)
        .filter(|l| l.kind == Kind::Doorway)
        .find_map(|l| {
            let e = l.ends.iter().flatten().find(|e| e.floor == ground)?;
            Some((l.id, e.middle(), l.door?))
        })
        .expect("a front doorway with a door");
    let p = part_on(&t, own, vec![Change::Remove { node: own }]);
    apply(&mut t, &p);
    let mut t = whole_of(&t);
    let door = new_id(&t, 30);
    let place = Change::Create {
        node: door,
        kind: box_kind(&t),
        pose: on_ground(&t, at),
        audience: Audience::Everyone,
        fields: BTreeMap::from([(crate::ground::scene::F_OPEN_DOOR_LINK, link.to_value())]),
    };
    let placed = part(&t, vec![place]);
    for (what, p, stands) in [("placed", Some(placed), true), ("removed", None, false)] {
        let p = p.unwrap_or_else(|| part_on(&t, door, vec![Change::Remove { node: door }]));
        let (whole, why, _) = apply(&mut t, &p);
        assert!(!whole, "the door {what} is cut locally ({why:?})");
        let mut w = whole_of(&t);
        let held = w.buildings.iter().flat_map(|b| &b.links);
        let held = held.filter(|l| l.id == link).all(|l| l.door.is_some());
        assert_eq!(held, stands, "the door {what}, as a whole build reads it");
        let d = differences(&mut t, &mut w, 300);
        assert!(
            d.is_empty(),
            "the door {what}: the town equals the whole: {d:?}"
        );
    }
}

/// #8213 on Eden: two removals a local cut once left differing from a town built whole. The shop
/// `old-town-south-arcade-1`, whose removal opens a step off its neighbour's floor onto the open ground; and the cabin
/// `lake-cabin-5`, whose removal reshapes the open ground's pieces where its neighbour's step lands, moving that step's
/// end by millimetres though its meets stay. Each is removed from Eden as it is, cut locally, and the town equals a
/// town built whole, in every prepared class. Each is found by its entity in Eden's template, not by a node id: node
/// ids follow the order the facts load in, and the ids first written here named each building's floor on the export.
#[test]
#[ignore = "needs the exported Eden facts file"]
fn eden_buildings_removed_beside_others_equal_the_whole() {
    let path_of = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(std::env::var("EDEN_FACTS").unwrap_or(path_of.into()))
        .expect("run v2/tools/import-eden/export/export.ts first");
    let nodes = import_eden::load(&text).expect("the world loads").nodes;
    let mut eden = town_of(&text);
    eden.prepare_classes(CLASSES).unwrap();
    let gh = eden.tree.handle(eden.ground).unwrap();
    let kids: Vec<Id> = eden
        .tree
        .children(gh)
        .unwrap()
        .iter()
        .map(|&c| eden.tree.node(c).unwrap().id())
        .collect();
    for (name, entity) in [
        ("old-town-south-arcade-1", "e_47f02c93"),
        ("lake-cabin-5", "e_05e1c5f6"),
    ] {
        let b = *nodes
            .get(entity)
            .unwrap_or_else(|| panic!("Eden's {name} ({entity}) is in the facts"));
        assert!(kids.contains(&b), "Eden's {name} stands on the open ground");
        let mut t = eden.copy().unwrap();
        let p = part_on(&t, b, vec![Change::Remove { node: b }]);
        let (whole, why, ms) = apply(&mut t, &p);
        println!("{name} removed: whole {whole} ({why:?}), rebuilt in {ms:.1} ms");
        assert!(!whole, "{name}'s removal is cut locally ({why:?})");
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 300);
        assert!(
            d.is_empty(),
            "{name} removed: the town equals the whole: {d:?}"
        );
    }
}

/// S13b review: a wall whose far edge stops short of a square's edge by less than a larger body's clearance changes the
/// next square for that body: each class cuts it again with its own reach and equals its own whole build. The wall
/// stops 1.2 m short (inside a giant's clearance, past a standard body's), and exactly each class's clearance short.
#[test]
fn a_wall_near_a_square_edge_equals_the_whole_in_each_class() {
    let w = testworld::generate(1, 0).expect("the test world");
    let edge = crate::ground::SQUARE * 1000;
    let clearance = |s: Size| (s.radius_mm() + crate::ground::MARGIN + 1) * 1000;
    let gaps = std::iter::once(1_200_000).chain(
        [Size::Standard, Size::Large, Size::Giant]
            .into_iter()
            .map(clearance),
    );
    for gap in gaps {
        let mut t = town_of(&w.text);
        t.prepare_classes(CLASSES).unwrap();
        // The wall is 3 m along x: its far edge `gap` short of x = 16 m, in the middle of the square in z.
        let p = wall_at(&t, Vec3::new(edge - gap - 1_500_000, 0, edge / 2));
        let (whole, why, _) = apply(&mut t, &p);
        assert!(
            !whole,
            "the wall {gap} µm short of the edge is rebuilt locally ({why:?})"
        );
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 300);
        assert!(
            d.is_empty(),
            "a wall {gap} µm short of a square's edge: the town equals the whole: {d:?}"
        );
    }
}

/// The facts `text` with a deck as Eden's commons deck is exported (#5216): a thing of one floor with no room, 3 m by
/// 2 m from (x, z) m, 0.24 m up (above a step, so a floor of its own and no ground cover).
fn with_deck(text: &str, (x, z): (i64, i64)) -> String {
    with_deck_at(text, (x, z), 240)
}

/// [`with_deck`]'s deck, `y` mm up.
fn with_deck_at(text: &str, (x, z): (i64, i64), y: i64) -> String {
    use replica::rules::json::{Value as Json, parse};
    let (x0, z0, x1, z1) = (x * 1000, z * 1000, x * 1000 + 3000, z * 1000 + 2000);
    let area = format!("[[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]]");
    let mut facts = parse(text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", Json::Arr(a)) => a.push(
                parse(&format!(
                    r#"{{"ref": "core-deck@1", "hash": "{}", "name": "core:deck", "form": "area", "layer": "surface",
                        "door": false, "mesh": false, "slots": 0}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(b"souls/testworld/core-deck@1"))
                ))
                .unwrap(),
            ),
            ("things", Json::Arr(a)) => a.push(
                parse(&format!(
                    r#"{{"id": "fixture-deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null,
                        "pose": [0, 0, 0, 0], "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "a deck",
                        "worldShape": true, "shape": {{"area": {area}}},
                        "floors": [{{"level": 0, "y": {y}, "polygon": {area}, "tag": "deck", "abs": true}}]}}"#
                ))
                .unwrap(),
            ),
            _ => {}
        }
    }
    facts.to_json()
}

/// #5963: a route search breaks ties between ways of one cost by where its portals are, never by their numbers. Each
/// square of the open ground is put back on its route map with the same pieces, as a local rebuild puts back the
/// squares it cuts again, which numbers those pieces and their portals anew. Every route sampled between standing
/// spots, and from each square's middle to each diagonal neighbour's (two ways of one cost, through either square
/// beside them, round the box on their corner), is the same as on the map as built: in a yard of 4 by 4 squares with
/// a box on each inner corner, and in two test worlds, in each class.
#[test]
fn a_map_whose_portals_are_numbered_again_chooses_the_same_routes() {
    // A box 4 m square and 2 m high on each inner corner of the yard's squares: a walk from a square's middle to its
    // diagonal neighbour's goes round it, either way at one cost.
    let boxes: Vec<String> = (-1..=1)
        .flat_map(|i| (-1..=1).map(move |j| (i * 16_000, j * 16_000)))
        .enumerate()
        .map(|(k, (x, z))| {
            format!(
                r#"{{"id": "box_{k}", "def": "core-thing@1", "ref": "core-thing@1", "parent": null,
                    "pose": [{x}, 0, {z}, 0], "world": [{x}, 0, {z}, 0], "scale_ppm": 1000000, "name": "box {k}",
                    "solids": [[0, 0, 2000, 2000, 0, 0, 2000]]}}"#
            )
        })
        .collect();
    let yard = format!(
        r#"{{"format": "souls/import-eden/1",
  "kinds": [{{"ref": "core-thing@1", "hash": "cc", "name": "core:thing", "form": "point"}}],
  "things": [{}], "doors": [],
  "places": [{{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-32000, -32000], [32000, -32000], [32000, 32000], [-32000, 32000]]}}],
  "bake": {{"things": 9, "doors": 0, "rooms": 0, "floors": 0, "floor surfaces": 0, "solids": 9, "slots": 0,
           "windows": 0, "doorways": 0}},
  "byRef": {{"core-thing@1": 9}}
}}"#,
        boxes.join(", ")
    );
    let w = testworld::generate(1, 0).expect("the test world");
    // The same answers' world (`tests/same_answers.rs`), whose routes include ways of one cost.
    let w3 = testworld::generate(1, 3).expect("the test world, seed 3");
    for (what, text) in [
        ("the yard of boxes", yard),
        ("the test world", w.text),
        ("the test world, seed 3", w3.text),
    ] {
        let mut t = town_of(&text);
        t.prepare_classes(CLASSES).unwrap();
        let sizes: Vec<Size> = std::iter::once(Size::Standard)
            .chain(t.classes.keys().copied())
            .collect();
        for size in sizes {
            let c = class_of(&mut t, size);
            let (n, differ) = numbered_again(&c);
            assert!(
                differ.is_empty(),
                "{what}, {size:?}: {} of {n} routes differ; the first: {}",
                differ.len(),
                differ[0]
            );
        }
    }
}

/// Routes on class `c`'s map as built and on the same map with every square put back in turn: how many were compared,
/// and where they differ.
fn numbered_again(c: &Class<'_>) -> (usize, Vec<String>) {
    let mut built = c.map.clone();
    let mut again = c.map.clone();
    let link_of = |id: Id| find_link(c.link_at, c.buildings, id).cloned();
    // Column by column from the last: a square put back numbers its portals after those of the squares put back
    // before it, so the portals of two ways round a corner, through the square beside it on x and the one beside it
    // on z, swap their order. Row by row from the last keeps their order as built.
    let mut order: Vec<_> = c.basis.open.squares.iter().collect();
    order.sort_by_key(|((i, j), _)| std::cmp::Reverse((*j, *i)));
    for (sq, pieces) in order {
        // Its wet pieces too, as the map holds them (#5602).
        let wet = (0..built.counts().0 as u32)
            .filter(|&q| built.patch_of(q).square == Some(*sq))
            .filter_map(|q| Some((built.water_of(q)?, built.piece(q).clone())))
            .collect();
        again
            .replace_squares(c.ground, 1, vec![(*sq, (**pieces).clone(), wet)], &link_of)
            .expect("the same pieces put back");
    }
    let mut spots = Vec::new();
    for q in 0..built.counts().0 as u32 {
        let node = built.patch_of(q).node;
        for s in built.standing(q) {
            spots.push((node, Vec3::new(s[0] * 1000, s[1] * 1000, s[2] * 1000)));
        }
    }
    let go = |m: &mut Map, a: (Id, Vec3), b: (Id, Vec3)| {
        let (Some(from), Some(to)) = (m.spot(a.0, a.1), m.spot(b.0, b.1)) else {
            return "no spot".to_owned();
        };
        match m.route(c.tree, from, to, HANDS) {
            Ok(r) => route_key(m, &r),
            Err(e) => format!("{}: {}", e.name, e.detail),
        }
    };
    let mut seed = 0x5_963u64;
    let mut next = || {
        seed = seed
            .wrapping_mul(6_364_136_223_846_793_005)
            .wrapping_add(1_442_695_040_888_963_407);
        (seed >> 33) as usize
    };
    let mut pairs: Vec<((Id, Vec3), (Id, Vec3))> = (0..1_000)
        .map(|_| (spots[next() % spots.len()], spots[next() % spots.len()]))
        .collect();
    let squares = &c.basis.open.squares;
    let middle = |(i, j): (i32, i32)| {
        let sq = crate::ground::SQUARE;
        let at = |k: i32| (i64::from(k) * sq + sq / 2) * 1000;
        (c.ground, Vec3::new(at(i), 0, at(j)))
    };
    for &(i, j) in squares.keys() {
        for d in [(1, 1), (1, -1)] {
            if squares.contains_key(&(i + d.0, j + d.1)) {
                pairs.push((middle((i, j)), middle((i + d.0, j + d.1))));
            }
        }
    }
    let mut differ = Vec::new();
    for &(a, b) in &pairs {
        let (one, two) = (go(&mut built, a, b), go(&mut again, a, b));
        if one != two {
            differ.push(format!("{a:?} to {b:?}: {one} / numbered again {two}"));
        }
    }
    (pairs.len(), differ)
}

/// #5216: a deck's one floor removed (Eden's commons deck, 27 Nov) left a thing with no floor, which no rebuild read
/// alone, so the whole ground was built for it. A whole build lists such a thing as no building: it leaves the town
/// as a removed building does, its squares cut again alone, and the town equals the whole in each class.
#[test]
fn a_deck_whose_one_floor_is_removed_is_cut_alone_and_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let (x, z) = clear_row(&town_of(&w.text));
    let text = with_deck(&w.text, (x + 4, z + 3));
    let im = import_eden::load(&text).expect("the world loads");
    let (deck, floor) = (im.nodes["fixture-deck"], im.nodes["fixture-deck/floor-0"]);
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    assert!(
        t.surfaces.contains_key(&floor) && t.buildings.iter().any(|b| b.thing == deck),
        "the deck's floor is walked as a floor of its own"
    );
    let squares = t.basis().open.squares.len();
    let p = part_on(&t, floor, vec![Change::Remove { node: floor }]);
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "the floor's removal is rebuilt locally, not whole ({:?})",
        r.why
    );
    // The work is the deck's own squares (it lies within one or two, with its clearance), not the world's: the deck
    // read alone, and the gates, as the steps up onto it (#5906) were links the open ground held.
    assert!(
        (1..=4).contains(&r.squares()) && r.squares() < squares && r.buildings() == 2,
        "{} of {squares} squares cut again, {} buildings read",
        r.squares(),
        r.buildings()
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    assert!(
        !t.surfaces.contains_key(&floor) && !t.buildings.iter().any(|b| b.thing == deck),
        "the deck left the town's buildings with its floor"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
    // The next edit beside it is cut alone too, on what the town now holds.
    let p = wall_at(&t, Vec3::new((x + 9) * M, 0, (z + 4) * M));
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "a wall beside it is rebuilt locally ({why:?})");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "after the wall, the town equals the whole: {d:?}"
    );
}

/// A plaza deck 200 mm up on flat terrain (ground cover) with a stage 400 mm up standing on it: over the terrain, the
/// stage is more than a step up, a floor of its own with its treads, though only 200 mm over the deck's top.
const PLAZA: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"},
            {"ref": "core-stage@1", "hash": "bb", "name": "core:stage", "form": "point"}],
  "things": [
    {"id": "e_plaza", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-plaza",
     "floors": [{"level": 1, "y": 200, "polygon": [[-6000, -5000], [6000, -5000], [6000, 5000], [-6000, 5000]]}]},
    {"id": "e_stage", "def": "core-stage@1", "ref": "core-stage@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-stage",
     "floors": [{"level": 1, "y": 400, "polygon": [[-4000, -3000], [4000, -3000], [4000, 3000], [-4000, 3000]]}]}
  ],
  "doors": [],
  "places": [{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-18000, -18000], [18000, -18000], [18000, 18000], [-18000, 18000]]}],
  "ground": {"tileM": 20, "tiles": [
    {"tx":-1,"tz":-1,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="},
    {"tx":-1,"tz":0,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="},
    {"tx":0,"tz":-1,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="},
    {"tx":0,"tz":0,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="}]},
  "bake": {"things": 2, "doors": 0, "rooms": 0, "floors": 2, "floor surfaces": 2, "solids": 0, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 0},
  "byRef": {"core-deck@1": 1, "core-stage@1": 1}
}"#;

/// #5906: the index of the open ground's children reads the terrain alone, as the whole build does, so a stage on a
/// plaza deck (ground cover) removed and placed again by a creator is still judged against the terrain: a floor of its
/// own 400 mm up, not cover 200 mm over the deck's top. The town equals the whole in each class.
#[test]
fn a_stage_on_a_plaza_deck_placed_again_is_judged_on_the_terrain_and_equals_the_whole() {
    let stage = import_eden::load(PLAZA).unwrap().nodes["e_stage"];
    let mut t = town_of(PLAZA);
    t.prepare_classes(CLASSES).unwrap();
    let raised = |t: &Town| t.buildings.iter().any(|b| b.thing == stage);
    assert!(raised(&t), "the stage is a floor of its own");
    let again = placed_again(&t, stage);
    let p = part_on(&t, stage, vec![Change::Remove { node: stage }]);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the removal is rebuilt locally ({why:?})");
    let p = part(&t, again);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(
        !whole,
        "the stage placed again is rebuilt locally ({why:?})"
    );
    assert!(raised(&t), "the stage placed again is a floor of its own");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
}

/// A creator's new platform: a thing of `kind` with one floor of no room, `half` (x, z) mm each side of `at` (µm, on
/// the open ground), its top `y` mm up; its nodes numbered from `n`.
fn platform(t: &Town, kind: &Name, at: Vec3, half: (i64, i64), y: i64, n: u64) -> Part {
    let (_, fk, _) = building_kinds(t);
    let (b, f) = (new_id(t, n), new_id(t, n + 1));
    part(
        t,
        vec![
            Change::Create {
                node: b,
                kind: kind.clone(),
                pose: on_ground(t, at),
                audience: Audience::Everyone,
                fields: BTreeMap::new(),
            },
            Change::Create {
                node: f,
                kind: fk,
                pose: under(b),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (F_LEVEL, int(0)),
                    (
                        F_SURFACES,
                        Value::Array(vec![Value::Array(vec![
                            int(y),
                            polygon(-half.0, half.0, -half.1, half.1),
                        ])]),
                    ),
                ]),
            },
        ],
    )
}

/// The treads of floor `floor` (its surfaces below its top `y`, µm), in its thing's frame.
fn treads(t: &Town, floor: Id, y: i64) -> Vec<Vec<[i64; 2]>> {
    crate::ground::scene::Scene::of(&t.tree, floor)
        .expect("the floor's scene")
        .surfaces
        .into_iter()
        .filter(|s| s.y < y)
        .map(|s| s.ring)
        .collect()
}

/// #5906 review: a platform's treads keep clear of the things about it. A second platform set half a metre from a
/// 400 mm one takes away the tread along the edge they face (it would lie under its deck); the edit is cut alone,
/// the first platform read again with it, and the town equals the whole.
#[test]
fn a_platform_set_half_a_metre_from_another_cuts_its_treads_back_and_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let (x, z) = clear_row(&town_of(&w.text));
    let (x0, z0) = ((x + 4) * 1000, (z + 3) * 1000);
    let text = with_deck_at(&w.text, (x + 4, z + 3), 400);
    let im = import_eden::load(&text).expect("the world loads");
    let (deck, floor) = (im.nodes["fixture-deck"], im.nodes["fixture-deck/floor-0"]);
    // The standard class alone: a giant does not fit on a 3 m by 2 m deck, and a floor with no room for the body is
    // read whole.
    let mut t = town_of(&text);
    let east = |t: &Town| {
        treads(t, floor, 400_000)
            .iter()
            .flatten()
            .map(|p| p[0])
            .max()
            .unwrap()
    };
    assert_eq!(
        east(&t),
        (x0 + 3000 + 1020) * 1000,
        "a tread along its east edge"
    );
    let kind = t
        .tree
        .node(t.tree.handle(deck).unwrap())
        .unwrap()
        .kind()
        .clone();
    // 0.5 m east of it, the same size and height.
    let at = Vec3::new((x0 + 3000 + 500 + 1500) * 1000, 0, (z0 + 1000) * 1000);
    let p = platform(&t, &kind, at, (1500, 1000), 400, 20);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the platform is rebuilt locally ({why:?})");
    assert_eq!(
        east(&t),
        (x0 + 3000) * 1000,
        "no tread along its east edge, which would lie under the other's deck"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
}

/// `text` with one more open place, an area like the test world's square over `[x0, z0, x1, z1]`, mm: open ground
/// cut with the rest.
fn with_yard(text: &str, [x0, z0, x1, z1]: [i64; 4]) -> String {
    use replica::rules::json::{Value as Json, parse};
    let area = format!("[[{x0}, {z0}], [{x1}, {z0}], [{x1}, {z1}], [{x0}, {z1}]]");
    let mut facts = parse(text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    for (k, v) in top.iter_mut() {
        if let ("places", Json::Arr(a)) = (k.as_str(), v) {
            a.push(
                parse(&format!(
                    r#"{{"id": "fixture.yard", "of": "area", "kind": "square", "name": "a yard",
                        "polygon": {area}}}"#
                ))
                .unwrap(),
            );
        }
    }
    facts.to_json()
}

/// The test world with a deck in its clear row (for its kind, a thing that holds a floor), open ground between the
/// square and the hall ([`with_yard`]: the hall's doors lie past the square's edge, where nothing was cut), a front
/// door, and a creator's 2 m square platform 400 mm up beside it (square to the world's axes, the door perhaps not):
/// its middle 1.5 m out from the wall and 1.5 m past the doorway's side, on clear ground that was cut, so it is cut
/// alone. `None` when the world has no such door.
fn beside_a_door() -> Option<(Town, crate::ground::scene::Doorway, [i64; 2], Part)> {
    use crate::ground::scene::Scene;
    let w = testworld::generate(1, 0).ok()?;
    let (x, z) = clear_row(&town_of(&w.text));
    let text = with_yard(&w.text, [-32_000, 24_000, 32_000, 96_000]);
    let text = with_deck_at(&text, (x + 4, z + 3), 400);
    let deck = import_eden::load(&text).ok()?.nodes["fixture-deck"];
    let t = town_of(&text);
    let gh = t.tree.handle(t.ground)?;
    let surface = &t.surfaces[&t.ground];
    let frame = Frame {
        node: t.ground,
        slot: None,
    };
    let who = Id::new(Scope([0x77; 16]), 1).unwrap();
    let clear = |p: [i64; 2]| {
        surface
            .place(who, frame, Vec3::new(p[0], 0, p[1]), Quat::IDENTITY)
            .is_ok()
    };
    let kind = t.tree.node(t.tree.handle(deck)?)?.kind().clone();
    let doors = Scene::ground_doorways(&t.tree, gh).ok()?;
    for d in doors {
        for (out, side) in [(1, 1), (1, -1), (-1, 1), (-1, -1)] {
            let ac = [d.across[0] * out, d.across[1] * out];
            let u = side * (d.width / 2 + 1_500_000);
            let v = 1_500_000;
            let mid = [
                d.at[0] + (d.along[0] * u + ac[0] * v) / 1_000_000,
                d.at[1] + (d.along[1] * u + ac[1] * v) / 1_000_000,
            ];
            let h = 1_000_000;
            let corners = [
                [mid[0] - h, mid[1] - h],
                [mid[0] + h, mid[1] - h],
                [mid[0] - h, mid[1] + h],
                [mid[0] + h, mid[1] + h],
                mid,
            ];
            if !corners.iter().all(|&c| clear(c)) {
                continue;
            }
            let p = platform(
                &t,
                &kind,
                Vec3::new(mid[0], 0, mid[1]),
                (1000, 1000),
                400,
                20,
            );
            if !rebuilt(&t, &p).0.whole() {
                return Some((t, d, mid, p));
            }
        }
    }
    None
}

/// #5906 review: no tread lies on the landing before a building's door (its width, a tread's depth each side). A
/// 400 mm platform set beside a front door ([`beside_a_door`]) has its tread there cut back; it is cut alone, and the
/// town equals the whole.
#[test]
fn a_platform_beside_a_door_keeps_its_treads_off_the_landing_and_equals_the_whole() {
    const D: i64 = 1_020_000;
    let (mut t, door, at, p) =
        beside_a_door().expect("a front door with clear ground beside it, cut alone");
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the platform is rebuilt locally ({why:?})");
    let floor = new_id(&t, 21);
    let rings = treads(&t, floor, 400_000);
    assert!(!rings.is_empty(), "the platform has treads");
    // Each tread, in the doorway's terms: along its wall from its middle, and out through it.
    let w2 = door.width / 2;
    for r in &rings {
        let (u, v): (Vec<i64>, Vec<i64>) = r
            .iter()
            .map(|p| {
                let (dx, dz) = (
                    i128::from(p[0] + at[0] - door.at[0]),
                    i128::from(p[1] + at[1] - door.at[1]),
                );
                let f = |a: [i64; 2]| {
                    ((i128::from(a[0]) * dx + i128::from(a[1]) * dz) / 1_000_000) as i64
                };
                (f(door.along), f(door.across))
            })
            .unzip();
        let (u0, u1) = (*u.iter().min().unwrap(), *u.iter().max().unwrap());
        let (v0, v1) = (*v.iter().min().unwrap(), *v.iter().max().unwrap());
        // To the millimetre a tread's corners are rounded to.
        let mm = 1000;
        assert!(
            u0 >= w2 - mm || u1 <= -w2 + mm || v0 >= D - mm || v1 <= -D + mm,
            "a tread on the door's landing: along {u0}..{u1}, out {v0}..{v1} µm (the landing {w2} and {D})"
        );
    }
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
}

/// #5216: two changes far apart in one part (a creator's batch) are each cut about themselves, and the squares
/// between them are left as they are: the work is the changes', not the box that holds them both. The town equals
/// the whole in each class.
#[test]
fn two_walls_far_apart_in_one_part_cut_only_their_own_squares_and_equal_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let (x, z) = clear_row(&t);
    // The clear row is 50 m long: one wall near each end, 44 m apart (more than two squares of 16 m).
    let (a, b) = (
        Vec3::new((x + 3) * M, 0, (z + 4) * M),
        Vec3::new((x + 47) * M, 0, (z + 4) * M),
    );
    let both = |t: &Town| {
        let (Changes::Changes(one), Changes::Changes(two)) = (
            wall_at(t, a).effects[0].body.clone(),
            wall_at(t, b).effects[0].body.clone(),
        ) else {
            panic!("a wall is one effect of changes")
        };
        let mut changes: Vec<Change> = one.into_iter().map(|c| c.change).collect();
        for c in two {
            let Change::Create {
                kind,
                pose,
                audience,
                fields,
                ..
            } = c.change
            else {
                panic!("a wall is created")
            };
            changes.push(Change::Create {
                node: new_id(t, 11),
                kind,
                pose,
                audience,
                fields,
            });
        }
        part(t, changes)
    };
    // What each wall cuts again alone, on the same town.
    let alone: BTreeSet<(i32, i32)> = [a, b]
        .into_iter()
        .flat_map(|at| rebuilt(&t, &wall_at(&t, at)).0.cut_squares())
        .collect();
    let p = both(&t);
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "two walls are rebuilt locally ({:?})",
        r.why
    );
    let cut: BTreeSet<(i32, i32)> = r.cut_squares().into_iter().collect();
    assert_eq!(
        cut, alone,
        "the two walls together cut again what each cuts alone, and nothing between them"
    );
    let span = |f: fn(&(i32, i32)) -> i32| {
        let v: Vec<i32> = cut.iter().map(f).collect();
        (v.iter().max().unwrap() - v.iter().min().unwrap() + 1) as usize
    };
    assert!(
        cut.len() < span(|s| s.0) * span(|s| s.1),
        "fewer squares than the box that holds both walls: {cut:?}"
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
}

/// #8150 on Eden: eight of Eden's buildings with front doors, each taken away and placed again as new with its
/// doorways onto the open ground (a creator's cottage is placed so). Each placing is cut locally, and the town it
/// leaves equals a town built whole.
#[test]
#[ignore = "needs the exported Eden facts file"]
fn eden_buildings_with_front_doors_placed_new_equal_the_whole() {
    let path_of = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(std::env::var("EDEN_FACTS").unwrap_or(path_of.into()))
        .expect("run v2/tools/import-eden/export/export.ts first");
    let mut t = town_of(&text);
    let doors = with_front_doors(&t);
    let mut placed = 0;
    for &(b, _) in doors.iter().step_by((doors.len() / 8).max(1)).take(8) {
        let again = placed_again(&t, b);
        let p = part_on(&t, b, vec![Change::Remove { node: b }]);
        apply(&mut t, &p);
        // The placing alone is judged: it starts from the town built whole without the building.
        t = whole_of(&t);
        let p = part(&t, again);
        let (whole, why, ms) = apply(&mut t, &p);
        let b = replica::world_model::show(b);
        println!("{b} placed new: whole {whole} ({why:?}), rebuilt in {ms:.1} ms");
        assert!(!whole, "{b} placed new is cut locally ({why:?})");
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 300);
        assert!(
            d.is_empty(),
            "{b} placed new: the town equals the whole: {d:?}"
        );
        placed += 1;
    }
    assert_eq!(placed, 8, "eight buildings with front doors placed new");
}

#[test]
#[ignore = "needs the exported Eden facts file"]
fn eden_building_path_and_wall_rebuild_times() {
    let path_of = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(std::env::var("EDEN_FACTS").unwrap_or(path_of.into()))
        .expect("run v2/tools/import-eden/export/export.ts first");
    // The standard class alone, then with the released catalogue's large and giant classes prepared (as `worldd
    // serve` prepares them for Eden): each prepared class is cut again as the standard one is (S13b).
    for classes in [vec![], CLASSES.to_vec()] {
        let t0 = Instant::now();
        let mut t = town_of(&text);
        t.prepare_classes(classes.iter().copied()).unwrap();
        println!(
            "Eden, classes {classes:?}: built whole in {:.0} ms",
            t0.elapsed().as_secs_f64() * 1000.0
        );
        // The tops of the ground cover, made again from the whole index as each local edit makes them (#5906).
        if let Some(raw) = &t.basis.open.terrain {
            let mut times = Vec::new();
            let mut n = 0;
            for _ in 0..5 {
                let t1 = Instant::now();
                let covers = t.basis.index.tops();
                n = covers.len();
                std::hint::black_box(raw.with_tops(&covers));
                times.push(t1.elapsed().as_secs_f64() * 1000.0);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "  the tops of {n} covers made again: {:.2} ms (median of 5)",
                times[2]
            );
        }
        let at = clear_row(&t);
        let edits: [(&str, Edit); 5] = [
            ("a building edit", |t, at| Some(building(t, at))),
            ("a small path edit", |t, _| path(t)),
            ("a single wall", |t, at| Some(wall(t, at))),
            ("the building moved", |t, at| Some(moved(t, at))),
            ("the building removed", |t, _| Some(removed(t))),
        ];
        for (what, make) in edits {
            let Some(p) = make(&t, at) else {
                println!("  {what}: none in this world");
                continue;
            };
            let mut times = Vec::new();
            let mut kind = (false, None, Vec::new());
            for _ in 0..3 {
                let (r, ms) = rebuilt(&t, &p);
                kind = (r.whole(), r.why, r.whole_classes());
                times.push(ms);
            }
            times.sort_by(f64::total_cmp);
            println!(
                "  {what}: rebuild {:.1} ms (median of 3; all {times:.1?}), whole {}, why {:?}, classes whole {:?}",
                times[1], kind.0, kind.1, kind.2
            );
            apply(&mut t, &p);
        }
        let mut w = whole_of(&t);
        let d = differences(&mut t, &mut w, 500);
        assert!(d.is_empty(), "the local rebuilds equal the whole: {d:?}");
        println!("  the town after the five equals Eden built whole, each class (500 routes each)");
    }
}

/// A deck 530 mm up reached by an outside stair whose foot stands 4 m out, 100 mm up, past the deck's reach; and a
/// low box 120 mm tall (its top one a body stands on) far off (#6815 review).
const STAIR_FOOT: &str = r#"{
  "format": "souls/import-eden/1",
  "kinds": [{"ref": "core-deck@1", "hash": "aa", "name": "core:deck", "form": "point"},
            {"ref": "core-path@1", "hash": "bb", "name": "core:path", "form": "point"}],
  "things": [
    {"id": "e_deck", "def": "core-deck@1", "ref": "core-deck@1", "parent": null, "pose": [0, 0, 0, 0],
     "world": [0, 0, 0, 0], "scale_ppm": 1000000, "name": "test-deck",
     "floors": [{"level": 1, "y": 530, "polygon": [[-2000, -2000], [2000, -2000], [2000, 2000], [-2000, 2000]]}],
     "stairs": [{"id": "steps", "kind": "stairs", "from": 0, "to": 1, "path": [[4000, 0], [2000, 0]], "width": 1200, "y0": 100, "y1": 530}]},
    {"id": "e_path", "def": "core-path@1", "ref": "core-path@1", "parent": null, "pose": [12000, 0, 10000, 0],
     "world": [12000, 0, 10000, 0], "scale_ppm": 1000000, "name": "test-path",
     "solids": [[0, 0, 500, 800, 0, 0, 120, 0, 0]]}
  ],
  "doors": [],
  "places": [{"id": "p_yard", "name": "yard", "kind": "zone", "of": "area",
              "polygon": [[-18000, -18000], [18000, -18000], [18000, 18000], [-18000, 18000]]}],
  "ground": {"tileM": 20, "tiles": [
    {"tx":-1,"tz":-1,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="},
    {"tx":-1,"tz":0,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="},
    {"tx":0,"tz":-1,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="},
    {"tx":0,"tz":0,"heights":"AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA","classes":"AAAAAA=="}]},
  "bake": {"things": 2, "doors": 0, "rooms": 0, "floors": 1, "floor surfaces": 1, "solids": 1, "slots": 0, "windows": 0, "doorways": 0, "stairs:stairs": 1},
  "byRef": {"core-deck@1": 1, "core-path@1": 1}
}"#;

/// #6815: a local edit that changes the tops reads again each building with a link's end on the open ground where the
/// tops changed, though the end lies past the building's reach: the low box moved under the stair's foot, 4.4 m from
/// the deck's middle, lifts the foot onto its top as a whole build does, in each class.
#[test]
fn a_cover_moved_under_a_stair_foot_past_the_decks_reach_equals_the_whole() {
    let path = import_eden::load(STAIR_FOOT).unwrap().nodes["e_path"];
    let mut t = town_of(STAIR_FOOT);
    t.prepare_classes(CLASSES).unwrap();
    let n = t.tree.node(t.tree.handle(path).unwrap()).unwrap();
    let place = n.place().unwrap();
    let frame = Frame {
        node: t.ground,
        slot: n.slot(),
    };
    let p = part_on(
        &t,
        path,
        vec![Change::Reparent {
            node: path,
            from: frame,
            pose: Pose {
                frame,
                position: Vec3::new(4_400_000, 0, 0),
                orientation: place.orientation,
                support: place.support,
            },
        }],
    );
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the box's move is rebuilt locally ({why:?})");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 100);
    assert!(d.is_empty(), "the local rebuild equals the whole: {d:?}");
}

/// [`building`]'s building, its middle at (x, z) m on the open ground, its nodes numbered from `n` (the building, its
/// floor, its two rooms).
fn building_at(t: &Town, (x, z): (i64, i64), n: u64) -> Part {
    let p = building(t, (x - 8, z - 4));
    let renumber = |id: Id| {
        let k = (0..4).find(|k| new_id(t, 1 + k) == id);
        k.map_or(id, |k| new_id(t, n + k))
    };
    let mut changes = Vec::new();
    for e in &p.effects {
        let Changes::Changes(cs) = &e.body else {
            unreachable!()
        };
        for c in cs {
            let Change::Create {
                node,
                kind,
                pose,
                audience,
                fields,
            } = &c.change
            else {
                unreachable!()
            };
            let mut pose = *pose;
            pose.frame.node = renumber(pose.frame.node);
            changes.push(Change::Create {
                node: renumber(*node),
                kind: kind.clone(),
                pose,
                audience: *audience,
                fields: fields.clone(),
            });
        }
    }
    part(t, changes)
}

/// #7076: two buildings whose floors meet edge to edge share a step (#3227: each one's open edge steps onto the
/// other's floor). An edit of one reads the other again with it, never the whole ground, in each class: placing the
/// second beside the first (the squares cut again), a change under one's floor alone (its room's outline: no square
/// cut), and one moved along their shared edge. After each the town equals the whole.
#[test]
fn buildings_that_share_a_step_are_read_again_together_and_equal_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let (x, z) = clear_row(&t);
    let (a, b) = (new_id(&t, 1), new_id(&t, 11));
    let p = building_at(&t, (x + 8, z + 2), 1);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the first building is rebuilt locally ({why:?})");
    // The second's south edge on the first's north edge: 4 m on, the floors 4 m deep.
    let p = building_at(&t, (x + 8, z + 6), 11);
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "the second, beside the first, is rebuilt locally in every class ({:?}, {:?})",
        r.why,
        r.whole_classes()
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    let shared: Vec<Size> = std::iter::once(Size::Standard)
        .chain(CLASSES)
        .filter(|s| {
            let j = if *s == Size::Standard {
                &t.basis.joined
            } else {
                &t.classes[s].basis.joined
            };
            j.contains(&a) && j.contains(&b)
        })
        .collect();
    println!("classes in which the two share a step: {shared:?}");
    assert!(
        shared.contains(&Size::Standard),
        "the two share a step in the standard class"
    );
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "placed beside it, the town equals the whole: {d:?}"
    );
    // The first's west room made narrower: a change under its floor alone.
    let room = new_id(&t, 3);
    let change = Change::Set {
        node: room,
        field: F_OUTLINE,
        to: polygon(-1800, 1800, -1800, 1800),
        by: None,
    };
    let p = part_on(&t, room, vec![change]);
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "its floor changed, it is read again with the other, none built whole ({:?}, {:?})",
        r.why,
        r.whole_classes()
    );
    assert_eq!(
        (r.squares(), r.buildings()),
        (0, 2),
        "no square cut, the two buildings read again"
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(
        d.is_empty(),
        "its floor changed, the town equals the whole: {d:?}"
    );
    // The second moved half a metre along their shared edge.
    let p = nudged(&t, b, 1);
    let (whole, why, _) = apply(&mut t, &p);
    assert!(!whole, "the second moved is rebuilt locally ({why:?})");
    let mut w = whole_of(&t);
    let d = differences(&mut t, &mut w, 300);
    assert!(d.is_empty(), "moved, the town equals the whole: {d:?}");
}

/// #7076: a box set on a floor before its front door, its near face 0.8 m in: a larger body may no longer reach the
/// doorway from the floor, and the doorway is then the open ground's own (a gate), or the other way about. The edit is
/// under the floor alone: its building is read again, and the open ground's gates with it when a link joins or leaves
/// it, never the whole ground, in each class; the town equals the whole after each. The test world's front doors are
/// tried in turn, each from both sides, until one moves a link.
#[test]
fn a_box_set_before_a_front_door_reads_its_building_and_the_gates_again_and_equals_the_whole() {
    use crate::ground::scene::Scene;
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    t.prepare_classes(CLASSES).unwrap();
    let gh = t.tree.handle(t.ground).unwrap();
    let kind = {
        let tree = &t.tree;
        tree.children(gh)
            .unwrap()
            .iter()
            .filter_map(|&c| tree.node(c))
            .find(|n| {
                n.fields().contains_key(&F_SOLIDS)
                    && tree
                        .children(tree.handle(n.id()).unwrap())
                        .is_some_and(|k| k.is_empty())
            })
            .expect("a thing with a box on the open ground")
            .kind()
            .clone()
    };
    let doors = Scene::ground_doorways(&t.tree, gh).expect("the ground's doorways");
    let (mut tried, mut gates, mut n) = (0, 0, 40);
    for d in doors {
        let Some(floor) = find_link(&t.link_at, &t.buildings, d.link).and_then(|l| {
            l.ends
                .iter()
                .flatten()
                .map(|e| e.floor)
                .find(|f| *f != t.ground)
        }) else {
            continue;
        };
        for side in [1, -1] {
            let fh = t.tree.handle(floor).unwrap();
            let xf = xform_to(&t.tree, fh, gh).unwrap();
            let h = d.width / 2 + 400_000;
            let depth = 800_000 + h;
            let at = Vec3::new(
                d.at[0] + d.across[0] * side * depth / 1_000_000,
                d.y,
                d.at[1] + d.across[1] * side * depth / 1_000_000,
            );
            let mut local = back(&xf, at).unwrap();
            local.y = 0;
            let hm = h / 1000;
            let p = part_on(
                &t,
                floor,
                vec![Change::Create {
                    node: new_id(&t, n),
                    kind: kind.clone(),
                    pose: Pose {
                        position: local,
                        ..under(floor)
                    },
                    audience: Audience::Everyone,
                    fields: BTreeMap::from([(
                        F_SOLIDS,
                        Value::Array(vec![row(&[0, 0, hm, hm, 0, 0, 2000, 1, 0])]),
                    )]),
                }],
            );
            n += 1;
            let (r, _) = rebuilt(&t, &p);
            let read_gates = |f: &Fresh| match f {
                Fresh::Buildings(bs) | Fresh::Squares(_, _, bs) => {
                    bs.iter().any(|(b, _)| b.thing == t.ground)
                }
                Fresh::Whole(_) => false,
            };
            let moved = std::iter::once(&r.fresh)
                .chain(CLASSES.iter().filter_map(|&s| r.class(s)))
                .any(read_gates);
            tried += 1;
            assert!(
                !r.whole() && r.whole_classes().is_empty(),
                "a box before a front door is rebuilt locally in every class ({:?}, {:?})",
                r.why,
                r.whole_classes()
            );
            t.install(r, &p)
                .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
            let mut w = whole_of(&t);
            let d = differences(&mut t, &mut w, 300);
            assert!(
                d.is_empty(),
                "after a box before a front door, the town equals the whole: {d:?}"
            );
            gates += usize::from(moved);
            if moved {
                break;
            }
        }
        if gates > 0 {
            break;
        }
    }
    println!("{tried} boxes set before front doors; the gates read again after {gates}");
    assert!(
        gates > 0,
        "a box before a front door moves a link between its building and the gates in some class"
    );
}

/// #7581: a creator's word set on a node the town does not hold (as a thing a Soul came to hold after the town was
/// built sits in a body the town never had) commits without the node being projected into the town: a thing's words
/// move, support and seat nothing, so their set never judges where the node sits by the parent-admits-child rule.
/// Here the node is a room straight on the open ground, which the world's rules do not admit there.
#[test]
fn i7581_a_word_set_on_a_node_the_town_lacks_is_not_projected() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    let (_, _, room) = building_kinds(&t);
    let node = new_id(&t, 1);
    let mut base = t.tree.frozen();
    let header = t.doors.header.clone();
    let made = part(
        &t,
        vec![Change::Create {
            node,
            kind: room,
            pose: on_ground(&t, Vec3::ZERO),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
    );
    base.apply(&header, &made)
        .expect("the canonical tree holds it");
    assert!(t.tree.handle(node).is_none(), "the town does not hold it");
    let named = |field| Change::Set {
        node,
        field,
        to: Value::Map(BTreeMap::from([(21, node.to_value())])),
        by: None,
    };
    let words = part_at(
        &t,
        t.doors.next + 1,
        node,
        replica::fields::WORDS.iter().map(|&f| named(f)).collect(),
    );
    let r = Town::rebuild_on(
        &mut base,
        &header,
        t.ground,
        &t.versions,
        &t.basis(),
        &words,
    )
    .expect("the rebuild");
    t.install(r, &words)
        .unwrap_or_else(|e| panic!("the word set is refused: {}: {}", e.name, e.detail));
    assert!(
        t.tree.handle(node).is_none(),
        "nothing was projected for words"
    );
}

/// #7607: any other set on a node the town does not hold copies the node in, with its ancestors, as the world holds and
/// admitted them: they are not judged again. Here the node is a room straight on the open ground, which the world's
/// rules do not admit there; a tint on it commits, and the town then holds it where the world has it.
#[test]
fn i7607_a_set_on_a_node_the_town_lacks_copies_it_as_the_world_has_it() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    let (_, _, room) = building_kinds(&t);
    let node = new_id(&t, 1);
    let mut base = t.tree.frozen();
    let header = t.doors.header.clone();
    let made = part(
        &t,
        vec![Change::Create {
            node,
            kind: room,
            pose: on_ground(&t, Vec3::ZERO),
            audience: Audience::Everyone,
            fields: BTreeMap::new(),
        }],
    );
    base.apply(&header, &made)
        .expect("the canonical tree holds it");
    assert!(t.tree.handle(node).is_none(), "the town does not hold it");
    let red = Value::Array(vec![Value::Array(vec![
        Value::Text(Name::new(replica::tint::WHOLE).unwrap()),
        Value::Uint(0xff0000),
    ])]);
    let tint = part_at(
        &t,
        t.doors.next + 1,
        node,
        vec![Change::Set {
            node,
            field: replica::tint::F_TINT,
            to: red.clone(),
            by: None,
        }],
    );
    let r = Town::rebuild_on(&mut base, &header, t.ground, &t.versions, &t.basis(), &tint)
        .expect("the rebuild");
    t.install(r, &tint)
        .unwrap_or_else(|e| panic!("the tint is refused: {}: {}", e.name, e.detail));
    let n = t
        .tree
        .handle(node)
        .and_then(|h| t.tree.node(h))
        .expect("the town holds the node the world has");
    assert_eq!(n.parent(), Some(t.ground), "where the world has it");
    assert_eq!(n.fields().get(&replica::tint::F_TINT), Some(&red), "tinted");
}

/// #7650: a start finds the steps from one thing's floor onto another's ([`crate::links::floor_joins_on`]) on its
/// threads, each thread a share of the buildings; the same joins, in the same order, as on one. Two buildings whose
/// floors meet edge to edge, as above, share a step.
#[test]
fn floor_joins_on_threads_are_the_joins_on_one() {
    let w = testworld::generate(1, 0).expect("the test world");
    let mut t = town_of(&w.text);
    let (x, z) = clear_row(&t);
    for (at, n) in [((x + 8, z + 2), 1), ((x + 8, z + 6), 11)] {
        let p = building_at(&t, at, n);
        let (r, _) = rebuilt(&t, &p);
        t.install(r, &p)
            .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    }
    let bs: Vec<&Building> = t.buildings.iter().collect();
    let one = crate::links::floor_joins_on(&bs, 1);
    assert!(!one.is_empty(), "the two share a step");
    for threads in [2, 3, 8] {
        assert_eq!(
            format!("{one:?}"),
            format!("{:?}", crate::links::floor_joins_on(&bs, threads)),
            "on {threads} threads"
        );
    }
}

// ------------------------------------------------------------------------------------------------ #8366: land edits

/// The open ground's tiles in `t`: its tile side (mm) and each row [tx, tz, heights, classes] as the tree holds it.
fn tile_rows(t: &Town) -> (i64, Vec<Value>) {
    use crate::ground::scene::{F_TILE_SIZE, F_TILES};
    let g = t.tree.node(t.tree.handle(t.ground).unwrap()).unwrap();
    let side = match g.fields().get(&F_TILE_SIZE) {
        Some(Value::Uint(u)) => *u as i64,
        _ => panic!("the open ground has terrain"),
    };
    let Some(Value::Array(rows)) = g.fields().get(&F_TILES) else {
        panic!("the open ground has tiles")
    };
    (side, rows.clone())
}

/// The tiles `rows` with `dh(x, z)` (mm, at a sample's x and z, mm) added to each sample, and the rows it changed.
fn bumped(side: i64, rows: &[Value], dh: &dyn Fn(i64, i64) -> i64) -> (Value, usize) {
    let mut changed = 0;
    let out = rows
        .iter()
        .map(|r| {
            let Value::Array(r) = r else {
                panic!("a tile row")
            };
            let [
                Value::Uint(_) | Value::Nint(_),
                Value::Uint(_) | Value::Nint(_),
                Value::Bytes(h),
                Value::Bytes(c),
            ] = &r[..]
            else {
                panic!("a tile is [tx, tz, heights, classes]")
            };
            let at = |v: &Value| match v {
                Value::Uint(u) => *u as i64,
                Value::Nint(n) => -1 - *n as i64,
                _ => unreachable!(),
            };
            let (tx, tz) = (at(&r[0]), at(&r[1]));
            let n = c.len().isqrt();
            let mut heights = h.clone();
            for j in 0..=n {
                for i in 0..=n {
                    let k = (j * (n + 1) + i) * 4;
                    let x = tx * side + i as i64 * side / n as i64;
                    let z = tz * side + j as i64 * side / n as i64;
                    let d = dh(x, z) as i32;
                    if d != 0 {
                        let old = i32::from_le_bytes(heights[k..k + 4].try_into().unwrap());
                        heights[k..k + 4].copy_from_slice(&(old + d).to_le_bytes());
                    }
                }
            }
            if heights != *h {
                changed += 1;
            }
            Value::Array(vec![
                r[0].clone(),
                r[1].clone(),
                Value::Bytes(heights),
                r[3].clone(),
            ])
        })
        .collect();
    (Value::Array(out), changed)
}

/// A round bump of `h` mm and radius `r` m at (`cx`, `cz`) m: smooth to its rim, 0 past it.
fn bump(cx: i64, cz: i64, r: i64, h: i64) -> impl Fn(i64, i64) -> i64 {
    move |x, z| {
        let (dx, dz) = ((x - cx * 1000) as f64, (z - cz * 1000) as f64);
        let q = (dx * dx + dz * dz) / ((r * 1000) as f64).powi(2);
        if q >= 1.0 {
            0
        } else {
            (h as f64 * (1.0 - q) * (1.0 - q)).round() as i64
        }
    }
}

/// The world's place kind (`eden:place`), as a landform's node is placed with it.
fn place_kind(t: &Town) -> Name {
    let gh = t.tree.handle(t.ground).unwrap();
    t.tree
        .children(gh)
        .unwrap()
        .iter()
        .filter_map(|&c| t.tree.node(c))
        .find(|n| plain(n.kind().as_str()) == crate::ground::scene::PLACE)
        .map(|n| n.kind().clone())
        .expect("the world's place kind")
}

/// The creator's `land hill` (`water`: none) or `land pond` (`water`: its level, mm) batch at (`cx`, `cz`) m, radius
/// `r` m, as the client expands it (soul's `src/creator/terrain`): the landform's place with its outline, and the open
/// ground's tiles with the changed ones patched. → the part, and how many tiles it changes.
fn landform(
    t: &Town,
    n: u64,
    (cx, cz): (i64, i64),
    r: i64,
    h: i64,
    water: Option<i64>,
) -> (Part, usize) {
    use crate::ground::scene::{F_PLACE_OF, F_TILES, F_WATER_LEVEL};
    let (side, rows) = tile_rows(t);
    let (tiles, changed) = bumped(side, &rows, &bump(cx, cz, r, h));
    let mut fields = BTreeMap::from([
        (
            F_OUTLINE,
            polygon(
                (cx - r) * 1000,
                (cx + r) * 1000,
                (cz - r) * 1000,
                (cz + r) * 1000,
            ),
        ),
        (
            28,
            Value::Bytes(
                format!(
                    r#"{{"kind":"bump","c":[{cx},{cz}],"r":{r},"h":{}}}"#,
                    h / 1000
                )
                .into_bytes(),
            ),
        ),
    ]);
    match water {
        Some(level) => {
            fields.insert(F_PLACE_OF, Value::Text(Name::new("eden:water").unwrap()));
            fields.insert(F_WATER_LEVEL, int(level));
        }
        None => {
            fields.insert(F_PLACE_OF, Value::Text(Name::new("eden:landform").unwrap()));
        }
    }
    let node = new_id(t, n);
    let changes = vec![
        Change::Create {
            node,
            kind: place_kind(t),
            pose: under(t.ground),
            audience: Audience::Everyone,
            fields,
        },
        Change::Set {
            node: t.ground,
            field: F_TILES,
            to: tiles,
            by: None,
        },
    ];
    (part(t, changes), changed)
}

/// The undo of a landform batch: its place taken away, the tiles as they were.
fn unlandform(t: &Town, node: Id, rows: Vec<Value>) -> Part {
    use crate::ground::scene::F_TILES;
    together(
        t,
        [
            part_on(t, node, vec![Change::Remove { node }]),
            part(
                t,
                vec![Change::Set {
                    node: t.ground,
                    field: F_TILES,
                    to: Value::Array(rows),
                    by: None,
                }],
            ),
        ],
    )
}

/// Spots on Eden's open ground where a 20 m hill stands clear of buildings: a regular sample, in metres.
fn land_spots() -> Vec<(i64, i64)> {
    vec![(300, 60), (-150, 180), (120, -300), (-300, -60), (200, 200)]
}

/// Spots on Eden's open ground with buildings near, where #8366 measured its slowest land edits, in metres.
fn land_spots_by_buildings() -> Vec<(i64, i64)> {
    vec![(322, 38), (198, 202), (-283, -47), (-243, -67), (100, -280)]
}

#[test]
#[ignore = "a measure: needs the exported Eden facts file; release build"]
fn eden_land_hill_and_pond_rebuild_times() {
    let path_of = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(std::env::var("EDEN_FACTS").unwrap_or(path_of.into()))
        .expect("run v2/tools/import-eden/export/export.ts first");
    let mut eden = town_of(&text);
    eden.prepare_classes(CLASSES).unwrap();
    let (mut hill, mut pond, mut undo) = (Vec::new(), Vec::new(), Vec::new());
    // #8713: the town equals a whole build at every spot, the ones with buildings near too, after the edit and
    // after its undo. Every spot is tried before any is judged, so one run names each that differs.
    let mut wrong = Vec::new();
    let clear = land_spots().len();
    let spots = land_spots().into_iter().chain(land_spots_by_buildings());
    for (k, at) in spots.enumerate() {
        for (what, water, out) in [("hill", None, &mut hill), ("pond", Some(-200), &mut pond)] {
            let mut t = eden.copy().unwrap();
            let (_, rows) = tile_rows(&t);
            let h = if water.is_some() { -1_200 } else { 12_000 };
            let (p, tiles) = landform(
                &t,
                10 + k as u64,
                at,
                if water.is_some() { 6 } else { 14 },
                h,
                water,
            );
            let (r, ms) = rebuilt(&t, &p);
            let whole = r.whole() || !r.whole_classes().is_empty();
            let why = r
                .why
                .or_else(|| r.whole_classes().iter().find_map(|(_, w)| *w));
            println!(
                "{what} at {at:?}: {tiles} tiles, whole {whole} ({why:?}), rebuilt in {ms:.1} ms"
            );
            if let Err(e) = t.install(r, &p) {
                println!("  not installed: {}: {}", e.name, e.detail);
                continue;
            }
            if k < clear {
                out.push(ms);
            }
            let mut wt = whole_of(&t);
            let d = differences(&mut t, &mut wt, 300);
            if !d.is_empty() {
                println!("  differs from the whole: {d:?}");
                wrong.push(format!("{what} at {at:?}: {d:?}"));
            }
            let u = unlandform(&t, new_id(&t, 10 + k as u64), rows);
            let (whole, why, ms) = apply(&mut t, &u);
            println!("  undone: whole {whole} ({why:?}), rebuilt in {ms:.1} ms");
            if k < clear {
                undo.push(ms);
            }
            let mut wt = whole_of(&t);
            let d = differences(&mut t, &mut wt, 300);
            if !d.is_empty() {
                println!("  undone, differs from the whole: {d:?}");
                wrong.push(format!("{what} at {at:?} undone: {d:?}"));
            }
        }
    }
    for (what, ms) in [
        ("hill", &mut hill),
        ("pond", &mut pond),
        ("undo", &mut undo),
    ] {
        ms.sort_by(f64::total_cmp);
        println!(
            "{what}: p50 {:.1} ms, most {:.1} ms",
            ms[ms.len() / 2],
            ms[ms.len() - 1]
        );
    }
    assert!(
        wrong.is_empty(),
        "the town equals the whole after every land edit and undo: {wrong:#?}"
    );
}

/// `text` (a facts file) with a terrain under its open ground (#8366): tiles of 16 m, 1 m samples, over x and z from
/// -128 m to 128 m, at `h(x, z)` mm (x and z in m).
fn with_terrain(text: &str, h: &dyn Fn(i64, i64) -> i64) -> String {
    use replica::rules::json::{Value as Json, parse};
    fn b64(bytes: &[u8]) -> String {
        const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
        let mut s = String::new();
        for c in bytes.chunks(3) {
            let n = (u32::from(c[0]) << 16)
                | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
                | u32::from(*c.get(2).unwrap_or(&0));
            for k in 0..4 {
                s.push(if k <= c.len() {
                    A[(n >> (18 - 6 * k) & 63) as usize] as char
                } else {
                    '='
                });
            }
        }
        s
    }
    const N: i64 = 16;
    let mut tiles = Vec::new();
    for tz in -8..8 {
        for tx in -8..8 {
            let mut heights = Vec::new();
            for j in 0..=N {
                for i in 0..=N {
                    heights.extend_from_slice(&(h(tx * N + i, tz * N + j) as i32).to_le_bytes());
                }
            }
            tiles.push(format!(
                r#"{{"tx": {tx}, "tz": {tz}, "heights": "{}", "classes": "{}"}}"#,
                b64(&heights),
                b64(&vec![0; (N * N) as usize])
            ));
        }
    }
    let ground = parse(&format!(
        r#"{{"tileM": {N}, "tiles": [{}]}}"#,
        tiles.join(", ")
    ))
    .unwrap();
    let mut facts = parse(text).unwrap();
    let Json::Obj(top) = &mut facts else {
        panic!("facts")
    };
    top.retain(|(k, _)| k != "ground");
    top.push(("ground".into(), ground));
    facts.to_json()
}

/// #8366: a land edit (a hill, a pond) and its undo, which set the open ground's tiles and place or take away the
/// landform's place, cut again only the squares where the tiles differ, and the town each leaves equals a town built
/// whole from the same tree: every square's pieces, every floor, every building, the links and 300 routes, in every
/// prepared class.
#[test]
fn a_land_edit_and_its_undo_cut_only_the_tiles_they_change_and_equal_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let text = with_terrain(&w.text, &|x, z| 40 * ((x + 2 * z).rem_euclid(9) - 4));
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    let (x, z) = clear_row(&t);
    for (k, (what, at, r, h, water)) in [
        ("a hill", (x + 6, z + 4), 6, 2_500, None),
        ("a pond", (x + 20, z + 4), 3, -900, Some(-200)),
    ]
    .into_iter()
    .enumerate()
    {
        let (_, rows) = tile_rows(&t);
        let (p, tiles) = landform(&t, 50 + k as u64, at, r, h, water);
        assert!(tiles > 0, "{what} changes the tiles");
        let before: BTreeMap<_, _> = t.basis.open.squares.clone();
        let (whole, why, ms) = apply(&mut t, &p);
        println!("{what}: {tiles} tiles, whole {whole} ({why:?}), {ms:.1} ms");
        assert!(
            !whole,
            "{what} is cut where the tiles differ, not whole ({why:?})"
        );
        // Not a change the cut cannot see: squares under it read otherwise, and the open ground stands at its height.
        let reshaped = before
            .iter()
            .filter(|(sq, p)| t.basis.open.squares.get(sq) != Some(p))
            .count();
        assert!(reshaped > 0, "{what} reshapes the squares under it");
        if water.is_none() {
            let top = |t: &Town| {
                let s = &t.surfaces[&t.ground];
                let frame = Frame {
                    node: t.ground,
                    slot: None,
                };
                let who = Id::new(Scope([0x77; 16]), 2).unwrap();
                s.place(who, frame, Vec3::new(at.0 * M, 0, at.1 * M), Quat::IDENTITY)
                    .map(|b| b.pose.position.y)
                    .ok()
            };
            let (here, whole) = (top(&t), top(&whole_of(&t)));
            assert_eq!(
                here, whole,
                "{what}: a body at its middle stands where a whole build stands it"
            );
            assert!(
                here.is_some_and(|y| y > 2 * M),
                "{what}: a body at its middle stands on it ({here:?})"
            );
        }
        let mut wt = whole_of(&t);
        let d = differences(&mut t, &mut wt, 300);
        assert!(d.is_empty(), "{what}: the town equals the whole: {d:?}");
        let u = unlandform(&t, new_id(&t, 50 + k as u64), rows);
        let (whole, why, _) = apply(&mut t, &u);
        assert!(
            !whole,
            "{what} undone is cut where the tiles differ, not whole ({why:?})"
        );
        let mut wt = whole_of(&t);
        let d = differences(&mut t, &mut wt, 300);
        assert!(
            d.is_empty(),
            "{what} undone: the town equals the whole: {d:?}"
        );
    }
}

/// #8713: a pond dug in a terrain tile a building stands in, squares away from the building, leaves the town a whole
/// build leaves, and so does its undo. The cut about the pond never cuts the building's other squares again, so a
/// whole build may cut them only from the ground under them. It did not: whether a wall was cut against the terrain
/// was read from the lowest sample of the tiles it stands in (#8397), which the pond lowers.
#[test]
fn a_pond_dug_in_a_tile_a_building_stands_in_squares_away_equals_the_whole() {
    let w = testworld::generate(1, 0).expect("the test world");
    let text = with_terrain(&w.text, &|x, z| 40 * ((x + 2 * z).rem_euclid(9) - 4));
    let mut t = town_of(&text);
    t.prepare_classes(CLASSES).unwrap();
    let (x, z) = clear_row(&t);
    // A seam between two tiles (16 m a side, as the squares are) in the clear row, which the building's side walls
    // cross: turned 20° so that no wall lies along the grid.
    let seam = (x + 8).div_euclid(16) * 16 + 16;
    let west = (seam / 16 - 1) as i32;
    let before = t.basis.open.squares.clone();
    let b = building_turned(&t, Vec3::new((seam - 2) * M, 0, (z + 4) * M), 20_000);
    apply(&mut t, &b);
    assert!(
        before
            .iter()
            .any(|(sq, p)| sq.0 == west && t.basis.open.squares.get(sq) != Some(p)),
        "the building's walls stand on a square west of the seam"
    );
    // The pond is judged against a town built whole with the building in it.
    let mut t = whole_of(&t);
    let (_, rows) = tile_rows(&t);
    // 2.5 m deep at its middle, 12 m east of the seam: more than a body's height below the walls' feet.
    let (p, tiles) = landform(&t, 60, (seam + 12, z + 4), 3, -2_500, Some(-200));
    assert!(tiles > 0, "the pond changes the tiles");
    let (r, _) = rebuilt(&t, &p);
    assert!(
        !r.whole() && r.whole_classes().is_empty(),
        "the pond is cut where the tiles differ, not whole"
    );
    let cut = r.cut_squares();
    assert!(
        !cut.is_empty() && cut.iter().all(|sq| sq.0 > west),
        "the pond cuts its own squares, none west of the seam: {cut:?}"
    );
    t.install(r, &p)
        .unwrap_or_else(|e| panic!("install refused: {}: {}", e.name, e.detail));
    let mut wt = whole_of(&t);
    let d = differences(&mut t, &mut wt, 300);
    assert!(d.is_empty(), "the pond: the town equals the whole: {d:?}");
    let u = unlandform(&t, new_id(&t, 60), rows);
    let (whole, why, _) = apply(&mut t, &u);
    assert!(
        !whole,
        "the pond undone is cut where the tiles differ, not whole ({why:?})"
    );
    let mut wt = whole_of(&t);
    let d = differences(&mut t, &mut wt, 300);
    assert!(
        d.is_empty(),
        "the pond undone: the town equals the whole: {d:?}"
    );
}

#[test]
fn headroom_recut_across_a_roof_keeps_the_distant_square_clear() {
    let w = testworld::generate(1, 0).unwrap();
    let mut t = town_of(&with_terrain(&w.text, &|_, _| 0));
    let z = -88i64;
    // The solid runs from 7 to 19 m across x=16. Raise the sample at
    // its centre, away from its anchor. The child itself stays unchanged.
    let p = part(
        &t,
        vec![Change::Create {
            node: new_id(&t, 712),
            kind: box_kind(&t),
            pose: on_ground(&t, Vec3::new(7 * M, 0, z * M)),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(
                F_SOLIDS,
                Value::Array(vec![row(&[6000, 0, 6000, 1200, 0, 1900, 2000, 1, 0])]),
            )]),
        }],
    );
    apply(&mut t, &p);
    let (side, rows) = tile_rows(&t);
    let (raised, count) = bumped(side, &rows, &|x, zm| {
        if (x, zm) == (13_000, z * 1000) {
            200
        } else {
            0
        }
    });
    assert_eq!(count, 1);
    assert!(t.surfaces[&t.ground].holds([13 * M, z * M]));
    for (to, clear) in [(raised, false), (Value::Array(rows), true)] {
        let p = part(
            &t,
            vec![Change::Set {
                node: t.ground,
                field: crate::ground::scene::F_TILES,
                to,
                by: None,
            }],
        );
        let (r, _) = rebuilt(&t, &p);
        assert_eq!(r.cut_squares(), vec![(0, z.div_euclid(16) as i32)]);
        t.install(r, &p).unwrap();
        let cold = whole_of(&t);
        for town in [&t, &cold] {
            let on = &town.surfaces[&town.ground];
            assert_eq!(on.holds([13 * M, z * M]), clear);
            for x in [12, 14, 17] {
                assert!(on.holds([x * M, z * M]), "x={x}");
            }
        }
        assert!(t.basis.open.squares == cold.basis.open.squares);
    }
}

#[test]
fn headroom_refuses_a_step_down_before_registering_the_crossing() {
    use replica::kinds::sizes::Build;
    let (mut t, deck, (x, z)) = with_low_floor_at(50);
    // A 1900 mm overhang just outside the edge of the 50 mm floor.
    // The open-ground end under it lies 341 mm out from the edge.
    let p = part(
        &t,
        vec![Change::Create {
            node: new_id(&t, 713),
            kind: box_kind(&t),
            pose: on_ground(&t, Vec3::new(x * M + 8_480_000, 0, z * M + 4 * M)),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(
                F_SOLIDS,
                Value::Array(vec![row(&[0, 0, 1000, 1500, 0, 1900, 2000, 1, 0])]),
            )]),
        }],
    );
    apply(&mut t, &p);
    let (link, near) = steps_onto_ground(&t, deck)
        .into_iter()
        .find_map(|id| {
            let l = find_link(&t.link_at, &t.buildings, id)?;
            let near = l.ends.iter().flatten().find(|e| e.floor != t.ground)?;
            let far = l.ends.iter().flatten().find(|e| e.floor == t.ground)?;
            (far.middle().x >= (x + 7) * M).then_some((id, *near))
        })
        .expect("an outward step");
    let who = new_id(&t, 714);
    let frame = Frame {
        node: near.floor,
        slot: None,
    };
    for (build, fits) in [
        (
            Build {
                height_mm: 1950,
                ..Build::STANDARD
            },
            false,
        ),
        (Build::STANDARD, true),
    ] {
        let body = t.surfaces[&near.floor]
            .place_built(who, frame, near.middle(), Quat::IDENTITY, build)
            .unwrap();
        let crossing = t.track(&body, link, M, 0);
        if fits {
            let track = crossing.unwrap().unwrap();
            assert_eq!(track.to, t.ground);
            assert!(track.arrive.unwrap().x >= (x + 7) * M);
        } else {
            assert_eq!(crossing.unwrap_err().name, "link-end-off-ground");
            assert!(!t.crossings.contains_key(&who));
        }
    }
}

#[test]
fn headroom_rejects_a_persistent_roof_over_a_runners_live_landing() {
    use crate::host::Runner;
    use replica::bodies::{Class, Family, Resource};
    use replica::kinds::sizes::Build;
    let (mut t, deck, (x, z)) = with_low_floor_at(50);
    let roof = |t: &Town, height: i64, whole: bool, z_mm: i64| {
        let mut changes = vec![Change::Create {
            node: new_id(t, 715),
            kind: box_kind(t),
            pose: on_ground(t, Vec3::new(x * M + 8_480_000, 0, z * M + z_mm * 1000)),
            audience: Audience::Everyone,
            fields: BTreeMap::from([(
                F_SOLIDS,
                Value::Array(vec![row(&[
                    0,
                    0,
                    1000,
                    1500,
                    0,
                    height,
                    height + 100,
                    1,
                    0,
                ])]),
            )]),
        }];
        if whole {
            changes.push(Change::Set {
                node: t.ground,
                field: F_SOLIDS,
                to: Value::Array(vec![]),
                by: None,
            });
        }
        part(t, changes)
    };
    let (link, near) = steps_onto_ground(&t, deck)
        .into_iter()
        .find_map(|id| {
            let l = find_link(&t.link_at, &t.buildings, id)?;
            let near = l.ends.iter().flatten().find(|e| e.floor != t.ground)?;
            let far = l.ends.iter().flatten().find(|e| e.floor == t.ground)?;
            (far.middle().x >= (x + 7) * M).then_some((id, *near))
        })
        .unwrap();
    let body_id = new_id(&t, 716);
    let build = Build {
        height_mm: 1950,
        ..Build::STANDARD
    };
    let body = t.surfaces[&near.floor]
        .place_built(
            body_id,
            Frame {
                node: near.floor,
                slot: None,
            },
            near.middle(),
            Quat::IDENTITY,
            build,
        )
        .unwrap();
    let family = || Family {
        name: Name::new("souls:humanoid").unwrap(),
        resources: ["souls:leg-left", "souls:leg-right"]
            .map(|n| Resource {
                name: Name::new(n).unwrap(),
                class: Class::Locomotion,
                slot: None,
            })
            .to_vec(),
    };
    let mut run = Runner::new(50_000);
    run.controller.add_built(family(), body, build).unwrap();
    let goal = Vec3::new((x + 10) * M, 0, (z + 4) * M);
    let legs = t.plan(&body, t.ground, goal).unwrap();
    assert!(legs.iter().any(|l| l.link == Some(link)));
    let route = skills::route::Route::new(
        legs.iter()
            .map(|l| skills::route::Leg {
                link: l.link,
                to: l.to,
            })
            .collect(),
        M,
        run.tick,
    );
    run.start(body_id, Box::new(route)).unwrap();
    let prepare = |height, whole, z_mm| {
        let p = roof(&t, height, whole, z_mm);
        let (r, _) = rebuilt(&t, &p);
        assert_eq!(r.whole(), whole);
        r
    };
    let blocked = [
        prepare(1900, false, 4000),
        prepare(1900, true, 4000),
        prepare(1600, false, 4000),
    ];
    let clear = [prepare(2100, false, 4000), prepare(1900, true, 24000)];
    // Each candidate predates the actual departure.
    for r in &blocked {
        t.check_landings(r, &run.controller).unwrap();
    }
    let mut moving = 0;
    for _ in 0..120 {
        run.tick(&mut t).unwrap();
        assert!(run.refused.is_empty(), "{:?}", run.refused);
        if run.controller.carried(body_id) {
            moving += 1;
            let before = *run.controller.body(body_id).unwrap();
            for r in &blocked {
                assert_eq!(
                    t.check_landings(r, &run.controller).unwrap_err().name,
                    "edit.body-support-changed"
                );
            }
            for r in &clear {
                t.check_landings(r, &run.controller).unwrap();
            }
            assert_eq!(run.controller.body(body_id), Some(&before));
        } else if moving > 0 {
            break;
        }
    }
    assert!(moving > 1);
    assert!(!run.controller.carried(body_id));
    assert_eq!(run.controller.crossers().count(), 0);
    assert_eq!(
        run.controller.body(body_id).unwrap().pose.frame.node,
        t.ground
    );
    // A changed endpoint between ticks is current immediately, including
    // a glide taking the same body off the former landing.
    let end = Vec3::new(x * M + 7_341_000, 0, z * M + 4 * M);
    let glide = |to| crate::controller::Glide {
        to,
        from_at: run.now,
        by: run.now + M,
        land: Some(t.ground),
    };
    run.controller.glide(body_id, glide(goal)).unwrap();
    t.check_landings(&blocked[0], &run.controller).unwrap();
    run.controller.glide(body_id, glide(end)).unwrap();
    assert!(t.check_landings(&blocked[0], &run.controller).is_err());
    run.controller.glide(body_id, glide(goal)).unwrap();
    t.check_landings(&blocked[0], &run.controller).unwrap();
}

/// #8752: a roof whose middle stands over low ground and whose low end stands over a pond on higher ground in the
/// next square: the dry ground under that end is cut round the whole roof, the wading ground is left.
fn roof_over_a_pond(y0: i64) -> Town {
    use crate::ground::scene::{F_PLACE_OF, F_WATER_LEVEL};
    let w = testworld::generate(1, 0).unwrap();
    let z = -88i64;
    let mut t = town_of(&with_terrain(&w.text, &|x, zm| {
        if !(0..48).contains(&x) || !(-110..-66).contains(&zm) {
            0
        } else if (18..=26).contains(&x) && (z - 3..=z + 3).contains(&zm) {
            450
        } else {
            (200 * (x - 13)).clamp(0, 600)
        }
    }));
    let p = part(
        &t,
        vec![
            Change::Create {
                node: new_id(&t, 752),
                kind: box_kind(&t),
                pose: on_ground(&t, Vec3::new(7 * M, 0, z * M)),
                audience: Audience::Everyone,
                fields: BTreeMap::from([(
                    F_SOLIDS,
                    Value::Array(vec![row(&[6000, 0, 6000, 1200, 0, y0, y0 + 100, 1, 0])]),
                )]),
            },
            Change::Create {
                node: new_id(&t, 753),
                kind: place_kind(&t),
                pose: under(t.ground),
                audience: Audience::Everyone,
                fields: BTreeMap::from([
                    (
                        F_OUTLINE,
                        polygon(17_000, 27_000, (z - 4) * 1000, (z + 4) * 1000),
                    ),
                    (F_PLACE_OF, Value::Text(Name::new("eden:water").unwrap())),
                    (F_WATER_LEVEL, int(600)),
                ]),
            },
        ],
    );
    apply(&mut t, &p);
    t
}

#[test]
fn o31_probe_wading_under_a_low_roof() {
    use crate::gaits::Ground;
    use crate::host::Runner;
    use crate::routes::{CLIMB, WADE};
    use replica::bodies::{Class, Family, Resource};
    use replica::kinds::sizes::Build;
    for y0 in [2_200, 2_500] {
        for height_mm in [1_750, 2_300] {
            for (what, from, to) in [
                ("to a spot under it", [18_500, -94_000], [18_500, -88_000]),
                ("past it", [18_500, -94_000], [18_500, -82_000]),
                ("round a corner", [24_000, -94_000], [17_500, -83_000]),
            ] {
                let mut t = roof_over_a_pond(y0);
                let at = |p: [i64; 2]| Vec3::new(p[0] * 1000, 0, p[1] * 1000);
                let who = new_id(&t, 754);
                t.allow(who, HANDS | CLIMB | WADE);
                let frame = Frame {
                    node: t.ground,
                    slot: None,
                };
                let build = Build {
                    height_mm,
                    ..Build::STANDARD
                };
                let tag = format!("roof {y0} body {height_mm} {what}");
                let dry = &t.surfaces[&t.ground];
                let under = [18_500_000, -88_000_000];
                let wade = &t.water.surfaces(Ground::Wading).unwrap()[&t.ground];
                println!(
                    "{tag}: dry holds it {}, wading holds it {}, the dry limits permit the point {}",
                    dry.holds(under),
                    wade.holds(under),
                    t.basis.open.headroom.permits(
                        t.basis.open.tops.as_deref(),
                        height_mm * 1000,
                        under,
                        under
                    )
                );
                let body = dry
                    .place_built(who, frame, at(from), Quat::IDENTITY, build)
                    .unwrap();
                let legs = match t.plan(&body, t.ground, at(to)) {
                    Ok(l) => l,
                    Err(e) => {
                        println!("{tag}: plan refused {} {}", e.name, e.detail);
                        continue;
                    }
                };
                let family = Family {
                    name: Name::new("souls:humanoid").unwrap(),
                    resources: ["souls:leg-left", "souls:leg-right"]
                        .map(|n| Resource {
                            name: Name::new(n).unwrap(),
                            class: Class::Locomotion,
                            slot: None,
                        })
                        .to_vec(),
                };
                let mut run = Runner::new(50_000);
                run.controller.add_built(family, body, build).unwrap();
                let route = skills::route::Route::new(
                    legs.iter()
                        .map(|l| skills::route::Leg {
                            link: l.link,
                            to: l.to,
                        })
                        .collect(),
                    M,
                    run.tick,
                );
                run.start(who, Box::new(route)).unwrap();
                let (mut under_it, mut least) = (0, i64::MAX);
                for _ in 0..2_000 {
                    run.tick(&mut t).unwrap();
                    let p = run.controller.body(who).unwrap().pose.position;
                    if (7 * M..=19 * M).contains(&p.x)
                        && (-89_200_000..=-86_800_000).contains(&p.z)
                    {
                        under_it += 1;
                        assert_eq!(run.controller.ground(who), Ground::Wading);
                        let bed = t.basis.open.terrain.as_ref().unwrap();
                        assert_eq!(bed.height_at(p.x, p.z), Some(p.y), "stands on the bed");
                        least = least.min(y0 * 1000 - p.y);
                    }
                    if run.ended.contains_key(&who) {
                        break;
                    }
                }
                println!(
                    "{tag}: legs {}, ended {:?} at {:?}, {under_it} ticks under the roof, least room {least} µm, refused {:?}",
                    legs.len(),
                    run.ended.get(&who),
                    run.controller.body(who).unwrap().pose.position,
                    run.refused
                );
            }
        }
    }
}

#[test]
fn o31_probe_the_mover_steps_under_a_low_roof() {
    use crate::gaits::{Ground, WADE as GAIT};
    use crate::routes::{CLIMB, WADE};
    use replica::kinds::sizes::{Build, Size};
    use replica::pose::{ControllerInput, Mode};
    for y0 in [2_200, 2_500] {
        for height_mm in [1_750, 2_300] {
            let mut t = roof_over_a_pond(y0);
            let who = new_id(&t, 755);
            t.allow(who, HANDS | CLIMB | WADE);
            let held = t.surfaces_on(Size::Standard, Ground::Wading).unwrap()[&t.ground].clone();
            let mut given = held.clone();
            given.set_headroom(&t.basis.open.headroom);
            for (what, on) in [("as the town holds it", held), ("given the limits", given)] {
                let build = Build {
                    height_mm,
                    ..Build::STANDARD
                };
                let frame = Frame {
                    node: t.ground,
                    slot: None,
                };
                // In the pond, 1.3 m outside the roof's edge, wading toward its middle line.
                let start = Vec3::new(18_500_000, 0, -90_500_000);
                let mut b = on
                    .place_built(who, frame, start, Quat::IDENTITY, build)
                    .unwrap();
                let input = ControllerInput {
                    velocity: Vec3::new(0, 0, GAIT.speed),
                    mode: Mode::Surface,
                };
                let mut refused = None;
                for k in 0..56 {
                    if let Err(e) = on.step(&mut b, input, 50_000, (k + 1) * 50_000) {
                        refused = Some((k, e.name, e.detail));
                        break;
                    }
                }
                println!(
                    "mover, roof {y0} body {height_mm}, {what}: at {:?}, room {} µm, refused {refused:?}",
                    b.pose.position,
                    y0 * 1000 - b.pose.position.y
                );
            }
        }
    }
}
