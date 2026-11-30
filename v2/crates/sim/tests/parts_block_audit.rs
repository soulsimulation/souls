//! #5583's audit, before any change: what giving every placed thing of bounds lower than a step its box would change.
//! It changes no engine code. Each template's facts are loaded with the library's entries, and the ground is cut twice:
//! as it is, and with the box of its kind's bounds on each low thing that has none (as if it were placed again).
//!
//! From `v2/`, with the facts exported (`AUDIT_FACTS` names them, separated by `:`):
//! `cargo test --release -p sim --test parts_block_audit -- --ignored --nocapture`.

mod common;

use import_eden::{F_SOLIDS, entry_name, entry_ways};
use replica::effects::{
    Actor, Body, Cause, Change, ChangeRec, Effect, Envelope, Part, Rest,
};
use replica::encode::{Value, encode};
use replica::rules::json::{Value as Json, parse};
use replica::tree::{Handle, Tree};
use replica::world_model::{Audience, plain};
use sim::ground::scene::{FLOOR, GROUND, Terrain, carried, xform_to};
use sim::ground::{BODY_HIGH, BODY_LOW, HUMAN_RADIUS, OpenGround, Scene, Turn, cut_floor};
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
    for path in std::env::var("AUDIT_FACTS").expect("AUDIT_FACTS").split(':') {
        let name = path.rsplit('/').next().unwrap_or(path);
        let text = std::fs::read_to_string(path).expect("the facts");
        let im = import_eden::load_with(&text, &texts).expect("the facts load");
        let (t, nodes) = common::town_of(im, b"5583-audit");
        let ground = nodes["ground"];
        let before = &t.tree;
        let gh = before.handle(ground).unwrap();
        let terrain = Terrain::of(before, ground).unwrap();
        let (mut things, mut boxed) = (0, 0);
        // By kind: how many would gain a box, how many sit in a slot, and how many boxes would then meet a body that
        // stands on the open ground.
        let mut by_kind: BTreeMap<String, [u32; 3]> = BTreeMap::new();
        let mut effects = Vec::new();
        for h in all(before) {
            let n = before.node(h).unwrap();
            things += 1;
            if n.fields().contains_key(&F_SOLIDS) {
                boxed += 1;
                continue;
            }
            let e = entry_name(n.kind().as_str(), n.fields()).to_owned();
            let Some([w, hi, d]) = lib.get(&e).and_then(|(v, _)| low(v)) else {
                continue;
            };
            let count = by_kind.entry(e).or_default();
            count[0] += 1;
            count[1] += u32::from(n.slot().is_some());
            if !carried(before, h)
                && let Ok(x) = xform_to(before, h, gh)
            {
                let g = Terrain::ground(terrain.as_ref(), x.pos.x, x.pos.z, x.pos.y);
                let y0 = x.pos.y - g;
                count[2] += u32::from(
                    y0 + hi as i64 * 1000 > BODY_LOW * 1000 && y0 < BODY_HIGH * 1000,
                );
            }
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
            "\n{name}: {things} nodes, {boxed} with boxes. Low things with none: {} ({} in slots)",
            effects.len(),
            by_kind.values().map(|c| c[1]).sum::<u32>()
        );
        for (k, [n, slot, meets]) in &by_kind {
            println!("  {k}: {n}, {slot} in slots, {meets} would meet a standing body's height");
        }
        if effects.is_empty() {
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
        let mut after = before.frozen();
        after
            .apply(&t.doors.header, &Part::read(&bytes).unwrap())
            .expect("the boxes set");
        let open = |tree: &Tree| -> BTreeMap<(i32, i32), String> {
            OpenGround::of(tree, ground, HUMAN_RADIUS)
                .unwrap()
                .cut_all(6)
                .into_iter()
                .map(|(sq, p)| (sq, format!("{:?}", p.pieces)))
                .collect()
        };
        let (a, b) = (open(before), open(&after));
        let differ = a.iter().filter(|(k, v)| b.get(k) != Some(v)).count();
        println!(
            "  open ground: {} squares now, {} with the boxes, {differ} cut differently",
            a.len(),
            b.len()
        );
        let (mut floors, mut changed) = (0, 0);
        for h in all(before) {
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
            let was = cut(before);
            floors += u32::from(was.is_some());
            changed += u32::from(was != cut(&after));
        }
        println!("  floors with ground of their own: {floors}, {changed} cut differently");
        assert_eq!(plain(before.node(gh).unwrap().kind().as_str()), GROUND);
    }
}
