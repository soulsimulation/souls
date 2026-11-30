//! #5583's audit, before any change: what giving every placed thing of bounds lower than a step its box would change.
//! It changes no engine code. Each template's facts are loaded with the library's entries, and the world is built
//! twice: as it is, and with the box of its kind's bounds on each low thing that has none (as if it were placed again).
//! It compares squares, floors, spot tables and routes. It can't count what a creator placed or what a Soul took or put
//! (facts hold neither), any answer but these, or the braces (no entry states them yet).
//!
//! From `v2/`, with the facts exported (`AUDIT_FACTS` names them, separated by `:`):
//! `cargo test --release -p sim --test parts_block_audit -- --ignored --nocapture`.

mod common;

use import_eden::{F_SOLIDS, entry_name, entry_ways};
use replica::effects::{Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest};
use replica::encode::{Value, encode};
use replica::ids::{Id, sha256};
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{Value as Json, parse};
use replica::tree::{Handle, Tree};
use replica::world_model::{Audience, plain};
use sim::activity::carry::Load;
use sim::ground::scene::{FLOOR, GROUND, Terrain, carried, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS, OpenGround, Scene, Turn, cut_floor};
use sim::spots::{Table, Target};
use sim::walk::Leg;
use sim::walk::town::Town;
use std::collections::BTreeMap;
use std::path::Path;

/// Every `souls-entry/1` entry under `dir`, by kind, with its text.
fn entries(dir: &Path, out: &mut BTreeMap<String, (Json, String)>) {
    for e in std::fs::read_dir(dir).expect("content/kinds").flatten() {
        let p = e.path();
        if p.is_dir() {
            entries(&p, out);
        } else if p.extension().is_some_and(|x| x == "json") {
            let text = std::fs::read_to_string(&p).expect("an entry");
            let Ok(v) = parse(&text) else { continue };
            if v.get("format").and_then(Json::str) == Some("souls-entry/1")
                && let Some(k) = v.get("kind").and_then(Json::str)
            {
                out.insert(k.to_owned(), (v.clone(), text));
            }
        }
    }
}

/// The bounds of an entry the design would give a box and main gives none: lower than a step, no boxes of its own, and
/// no ways of its own (`buildsafe::stand_as_kinds` keeps that exception).
fn low(entry: &Json) -> Option<[u64; 3]> {
    let g = entry.get("geometry")?;
    if g.get("solids_mm").is_some() || entry_ways(entry).is_ok_and(|w| w.is_some()) {
        return None;
    }
    let b = g.get("bounds_mm")?.arr()?;
    let n = |k: usize| match b.get(k) {
        Some(Json::Int(n)) => u64::try_from(*n).ok(),
        _ => None,
    };
    let b = [n(0)?, n(1)?, n(2)?];
    (b[1] < BODY_LOW as u64).then_some(b)
}

fn all(tree: &Tree) -> Vec<Handle> {
    let mut out = vec![tree.root()];
    let mut k = 0;
    while k < out.len() {
        out.extend(tree.children(out[k]).unwrap_or(&[]).iter().copied());
        k += 1;
    }
    out
}

/// What is counted of one kind's low things with no box.
#[derive(Default)]
struct Count {
    things: u32,
    seated: u32,
    on_ground: u32,
    elsewhere: u32,
    carried: u32,
    tilted: u32,
    meets: u32,
    /// The lowest and highest underside above the open ground under it, mm.
    up: Option<[i64; 2]>,
}

/// The spot table round each target: whether it is clear, and its places.
fn tables(t: &mut Town, at: &[(Id, Vec3)]) -> Vec<String> {
    t.with_ground(|_, g| {
        at.iter()
            .map(|&(node, p)| {
                let table = Table::new(g, Target::new(node, p));
                let places: Vec<_> = table.places.iter().map(|p| (p.ring, p.k, p.at)).collect();
                format!("{} {places:?}", table.clear)
            })
            .collect()
    })
}

/// The legs of each walk, or why there is none. A start no body can stand on is its own answer.
fn routes(t: &mut Town, pairs: &[((Id, Vec3), (Id, Vec3))]) -> Vec<Result<Vec<Leg>, String>> {
    (pairs.iter())
        .map(|&((from, a), (to, b))| {
            let body = t
                .surfaces
                .get(&from)
                .ok_or("no surface")?
                .place(
                    common::id(77),
                    Frame {
                        node: from,
                        slot: None,
                    },
                    a,
                    Quat::IDENTITY,
                )
                .map_err(|e| format!("start: {}", e.name))?;
            t.view().plan(&body, to, b).map_err(|e| e.name.to_string())
        })
        .collect()
}

#[test]
#[ignore = "an audit of exported facts (AUDIT_FACTS), not a check"]
fn what_giving_low_things_their_boxes_would_change() {
    let root = format!("{}/../../..", env!("CARGO_MANIFEST_DIR"));
    let mut lib = BTreeMap::new();
    entries(Path::new(&format!("{root}/content/kinds")), &mut lib);
    let texts: Vec<(String, String)> = (lib.iter())
        .map(|(k, (_, t))| (k.clone(), t.clone()))
        .collect();
    println!(
        "library: {} entries, {} low with no boxes or ways of their own",
        lib.len(),
        lib.values().filter(|(v, _)| low(v).is_some()).count()
    );
    // What a crew can carry, and how the world itself would turn it (a creator's place may turn anything any way).
    let loads = (lib.iter())
        .filter(|(_, (v, _))| low(v).is_some())
        .filter_map(|(k, (v, _))| Some((k, Load::of(v).ok()?)));
    for (k, l) in loads {
        let turn = |q: Quat| {
            let [_, x, _, z] = q.parts();
            if (x, z) == (0, 0) {
                "upright"
            } else {
                "tilted"
            }
        };
        println!(
            "  a crew can carry {k}: held {}, at rest {}",
            l.held().map_or("unread", |(_, q)| turn(q)),
            l.resting(Vec3::ZERO, Quat::IDENTITY)
                .map_or("unread", |(_, q)| turn(q))
        );
    }
    for path in std::env::var("AUDIT_FACTS")
        .expect("AUDIT_FACTS")
        .split(':')
    {
        let name = path.rsplit('/').next().unwrap_or(path);
        let text = std::fs::read_to_string(path).expect("the facts");
        let hash: String = sha256(text.as_bytes())
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        let load = || import_eden::load_with(&text, &texts).expect("the facts load");
        let (mut t, nodes) = common::town_of(load(), b"5583-audit");
        let ground = nodes["ground"];
        let before = t.tree.frozen();
        let gh = before.handle(ground).unwrap();
        assert_eq!(plain(before.node(gh).unwrap().kind().as_str()), GROUND);
        let terrain = Terrain::of(&before, ground).unwrap();
        let (mut nodes_n, mut boxed) = (0, 0);
        let mut by_kind: BTreeMap<String, (u64, Count)> = BTreeMap::new();
        // The kinds whose entry lists its own boxes (a frame's posts), as the facts' things have them.
        let mut own: BTreeMap<String, BTreeMap<usize, u32>> = BTreeMap::new();
        let (mut effects, mut gain) = (Vec::new(), Vec::new());
        for h in all(&before) {
            let n = before.node(h).unwrap();
            nodes_n += 1;
            let e = entry_name(n.kind().as_str(), n.fields()).to_owned();
            let entry = lib.get(&e).map(|(v, _)| v);
            let listed = entry
                .and_then(|v| v.get("geometry"))
                .and_then(|g| g.get("solids_mm"))
                .is_some();
            let rows = match n.fields().get(&F_SOLIDS) {
                Some(Value::Array(r)) => r.len(),
                _ => 0,
            };
            if listed {
                *own.entry(e.clone()).or_default().entry(rows).or_default() += 1;
            }
            if n.fields().contains_key(&F_SOLIDS) {
                boxed += 1;
                continue;
            }
            let Some([w, hi, d]) = entry.and_then(low) else {
                continue;
            };
            let (_, c) = by_kind.entry(e).or_insert((hi, Count::default()));
            c.things += 1;
            if carried(&before, h) {
                c.carried += 1;
            } else if n.slot().is_some() {
                c.seated += 1;
            } else if n.parent() == Some(ground) {
                c.on_ground += 1;
            } else {
                c.elsewhere += 1;
            }
            if let Some(p) = n.place() {
                let [_, x, _, z] = p.orientation.parts();
                c.tilted += u32::from((x, z) != (0, 0));
            }
            if !carried(&before, h)
                && let Ok(x) = xform_to(&before, h, gh)
            {
                let y0 = x.pos.y - Terrain::ground(terrain.as_ref(), x.pos.x, x.pos.z, x.pos.y);
                c.meets +=
                    u32::from(y0 + hi as i64 * 1000 > BODY_LOW * 1000 && y0 < BODY_HIGH * 1000);
                let mm = y0 / 1000;
                c.up = Some(c.up.map_or([mm; 2], |[a, b]| [a.min(mm), b.max(mm)]));
            }
            gain.push(n.id());
            let row = [0, 0, w / 2, d / 2, 0, 0, hi].map(Value::Uint).to_vec();
            effects.push(Effect {
                envelope: Envelope {
                    sequence: t.doors.next + effects.len() as u64,
                    at: 0,
                    cause: Cause::Intent(common::id(9_000)),
                    actor: Actor::Creator(common::id(9_001)),
                    audience: Audience::Everyone,
                    node: n.id(),
                },
                body: Body::Changes(vec![ChangeRec {
                    change: Change::Set {
                        node: n.id(),
                        field: F_SOLIDS,
                        to: Value::Array(vec![Value::Array(row)]),
                        by: None,
                    },
                    rest: Rest::new(),
                }]),
                events: None,
                rest: Rest::new(),
            });
        }
        println!(
            "\n{name}: sha256 {hash}\n  {nodes_n} nodes, {boxed} with boxes, {} low things with none",
            effects.len()
        );
        for (k, (hi, c)) in &by_kind {
            println!(
                "  {k} ({hi} mm tall): {}; {} seated, {} on the open ground, {} elsewhere, {} carried, {} tilted; underside {:?} mm over the open ground; {} at a standing body's height",
                c.things, c.seated, c.on_ground, c.elsewhere, c.carried, c.tilted, c.up, c.meets
            );
        }
        for (k, rows) in &own {
            println!("  {k} lists its own boxes; things by rows of boxes: {rows:?}");
        }
        let open = |tree: &Tree| -> BTreeMap<(i32, i32), String> {
            OpenGround::of(tree, ground, HUMAN_RADIUS)
                .unwrap()
                .cut_all(6)
                .into_iter()
                .map(|(sq, p)| (sq, format!("{:?}", p.pieces)))
                .collect()
        };
        let a = open(&before);
        if effects.is_empty() {
            println!("  open ground: {} squares; nothing gains a box", a.len());
            continue;
        }
        let bytes = encode(&Value::Map(BTreeMap::from([
            (1, Value::Bytes(t.doors.header.hash().to_bytes())),
            (
                2,
                Value::Array(effects.iter().map(Effect::to_value).collect()),
            ),
        ])))
        .unwrap();
        // The same world read again, with the boxes set before its town is built.
        let mut im = load();
        im.tree
            .apply(&t.doors.header, &Part::read(&bytes).unwrap())
            .expect("the boxes set");
        let (mut u, _) = common::town_of(im, b"5583-audit");
        let b = open(&u.tree);
        let differ = (a
            .keys()
            .chain(b.keys())
            .collect::<std::collections::BTreeSet<_>>())
        .into_iter()
        .filter(|k| a.get(*k) != b.get(*k))
        .count();
        println!(
            "  open ground: {} squares now, {} with the boxes, {differ} cut differently",
            a.len(),
            b.len()
        );
        let (mut floors, mut changed) = (0, 0);
        for h in all(&before) {
            let n = before.node(h).unwrap();
            if plain(n.kind().as_str()) != FLOOR {
                continue;
            }
            let cut = |tree: &Tree| {
                Scene::of(tree, n.id())
                    .and_then(|s| cut_floor(&s, HUMAN_RADIUS, Turn::NONE))
                    .map(|p| format!("{:?}", p.pieces))
                    .ok()
            };
            let (was, now) = (cut(&before), cut(&u.tree));
            floors += u32::from(was.is_some() || now.is_some());
            changed += u32::from(was != now);
        }
        println!("  floors with ground of their own: {floors}, {changed} cut differently");

        // Spots: the table round each low thing's point on the floor a body stands on there. Routes: between places to
        // stand within 2 m of those points, as main has them, each to the next and to the seventh after it.
        let at: Vec<(Id, Vec3)> = (gain.iter())
            .filter_map(|&g| t.view().on_floor(g, Vec3::ZERO).map(|(f, p, _)| (f, p)))
            .collect();
        let stands: Vec<(Id, Vec3)> = (at.iter())
            .filter_map(|&(f, p)| Some((f, t.view().stand_near(f, p, 2_000_000, None)?)))
            .collect();
        let pairs: Vec<_> = (0..stands.len())
            .flat_map(|k| [1, 7].map(|d| (stands[k], stands[(k + d) % stands.len()])))
            .collect();
        let (sa, sb) = (tables(&mut t, &at), tables(&mut u, &at));
        println!(
            "  spot tables: {} targets ({} low things have no floor), {} differ",
            at.len(),
            gain.len() - at.len(),
            sa.iter().zip(&sb).filter(|(x, y)| x != y).count()
        );
        let (ra, rb) = (routes(&mut t, &pairs), routes(&mut u, &pairs));
        let pick = |f: fn(&Result<Vec<Leg>, String>, &Result<Vec<Leg>, String>) -> bool| {
            ra.iter().zip(&rb).filter(|(x, y)| f(x, y)).count()
        };
        println!(
            "  routes: {} pairs, {} differ: {} found on main only, {} with the boxes only, {} found on both by other legs, {} refused on both for another reason",
            pairs.len(),
            pick(|x, y| x != y),
            pick(|x, y| x.is_ok() && y.is_err()),
            pick(|x, y| x.is_err() && y.is_ok()),
            pick(|x, y| x.is_ok() && y.is_ok() && x != y),
            pick(|x, y| x.is_err() && y.is_err() && x != y)
        );
    }
}
