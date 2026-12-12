//! souls#7956: a world started from a checkpoint that holds a timer on a node gone (written while a restart left the
//! timers' index empty) clears it as it starts, and its auditor's passes then find no fault. Its own process, so the
//! auditor's gauge (`health.json`'s `audit`) is this world's alone.

#![allow(clippy::disallowed_methods)]

use std::collections::BTreeMap;
use std::time::Duration;

use replica::effects::Refusal;
use replica::encode::{Value, decode, encode};
use replica::ids::{Hash, Id, Purpose, Scope, Version};
use replica::tree::Tree;
use replica::world_model::Audience;
use sim::checkpoint::{Blobs, Restored, Root};
use sim::log::Mem;
use worldd::answers::{self, Config};
use worldd::checkers::toggles;

const LINEAGE: Scope = Scope([0x56; 16]);

/// `tree`'s checkpoint, its public record carrying one more timer, on `node`, which the zone does not hold: the tree
/// read back, and each audience's state hash.
fn with_orphan(tree: &Tree, timer: Id, node: Id) -> (Tree, Vec<(Audience, Vec<u8>)>) {
    let whole = tree.seal_whole().unwrap();
    let mut all = BTreeMap::new();
    for (h, b) in &whole.nodes {
        all.insert(h.to_bytes(), b.clone());
    }
    let mut audiences = Vec::new();
    for (a, h, b) in &whole.audiences {
        let (h, b) = if *a == Audience::Everyone {
            let Value::Map(mut m) = decode(b).unwrap().value else {
                panic!("the public record")
            };
            let Some(Value::Array(timers)) = m.get_mut(&4) else {
                panic!("its timers")
            };
            timers.push(Value::Array(vec![
                timer.to_value(),
                Value::Map(BTreeMap::from([
                    (1, node.to_value()),
                    (2, Value::Uint(5)),
                    (
                        3,
                        Value::Text(replica::encode::Name::new("souls:loose-ends").unwrap()),
                    ),
                ])),
            ]));
            let b = encode(&Value::Map(m)).unwrap();
            (Hash::of(Purpose::StatePublic, &b), b)
        } else {
            (*h, b.clone())
        };
        all.insert(h.to_bytes(), b);
        audiences.push((*a, h.to_bytes()));
    }
    let back = Tree::unseal(&audiences, &mut |h| {
        all.get(h).cloned().ok_or(Refusal {
            name: "checkpoint-missing",
            detail: String::new(),
        })
    })
    .unwrap();
    (back, audiences)
}

/// A number in the auditor's gauge.
fn gauge(health: &str, key: &str) -> u64 {
    let (_, g) = health.split_once("\"audit\":{").expect("the audit gauge");
    let (_, n) = g
        .split_once(&format!("\"{key}\":"))
        .unwrap_or_else(|| panic!("{key} in {g}"));
    n.split(|c: char| !c.is_ascii_digit())
        .next()
        .and_then(|d| d.parse().ok())
        .unwrap_or_else(|| panic!("{key} is a number: {g}"))
}

#[test]
fn a_world_started_from_a_checkpoint_with_an_orphan_timer_clears_it_and_audits_clean() {
    let w = toggles::World::build(1, 2, 0);
    let gone = Id::new(Scope([0x57; 16]), 9).unwrap();
    let timer = Id::new(Scope([0x57; 16]), 10).unwrap();
    let (tree, audiences) = with_orphan(w.replica.tree(), timer, gone);
    let orphans = |t: &Tree| {
        t.timers()
            .values()
            .filter(|s| t.handle(s.node).is_none())
            .count()
    };
    assert_eq!(orphans(&tree), 1, "the checkpoint brings the orphan back");
    let header = w.replica.header().clone();
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.audit = 256;
    // A world restores only where it keeps checkpoints: an empty folder of its own, none taken in this run.
    let dir = std::env::temp_dir().join(format!("souls-orphan-timers-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    cfg.checkpoints = Some((dir.clone(), u64::MAX));
    cfg.restoring = Some(Some(Restored {
        tree,
        root: Root {
            version: Version {
                lineage: header.lineage,
                zone: header.zone,
                epoch: 1,
                sequence: w.replica.version(),
            },
            record: 0,
            seed: Vec::new(),
            audiences,
            log: None,
            minter: None,
        },
        rejected: Vec::new(),
        blobs: Blobs::default(),
    }));
    let world = answers::start(w.replica, toggles::rules(), Mem::with(Vec::new()), cfg)
        .expect("the world starts");
    let m = world.measures.clone().expect("measures are on");
    // Two whole passes after the start: every timer the tree holds was read at least once.
    let mut waits = 0;
    while gauge(&m.health(0), "passes") < 2 {
        waits += 1;
        assert!(waits < 2_000, "the auditor passes twice within 10 s");
        std::thread::sleep(Duration::from_millis(5));
    }
    let health = m.health(0);
    world.stop();
    let _ = std::fs::remove_dir_all(&dir);
    println!("audit after the start: {health}");
    for key in ["queued", "printed", "dropped"] {
        assert_eq!(gauge(&health, key), 0, "no fault line: {key}");
    }
}
