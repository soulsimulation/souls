//! souls#7956: a world started from a checkpoint that holds timers on nodes gone (written while a restart left the
//! timers' index empty) clears them once, says which, and then holds none: what the audit reads is clean.

use super::Tree;
use crate::effects::{Refusal, TimerState};
use crate::encode::Name;
use crate::ids::{Id, Scope};
use std::collections::BTreeMap;

fn id(n: u64) -> Id {
    Id::new(Scope([0xee; 16]), n).unwrap()
}

#[test]
fn a_checkpoint_with_orphan_timers_is_cleared_once_then_audits_clean() {
    let root = id(1);
    let mut t = Tree::start(root, Name::new("souls:place").unwrap());
    let ring = |node| TimerState {
        node,
        due: 5,
        name: Name::new("souls:loose-ends").unwrap(),
    };
    // One timer on the root, one on a node this zone does not hold: what Eden's checkpoints carried.
    t.timer_put(id(50), ring(root));
    t.timer_put(id(51), ring(id(99)));
    let whole = t.seal_whole().unwrap();
    let mut all = BTreeMap::new();
    for (h, b) in &whole.nodes {
        all.insert(h.to_bytes(), b.clone());
    }
    for (_, h, b) in &whole.audiences {
        all.insert(h.to_bytes(), b.clone());
    }
    let audiences: Vec<_> = whole
        .audiences
        .iter()
        .map(|(a, h, _)| (*a, h.to_bytes()))
        .collect();
    let mut back = Tree::unseal(&audiences, &mut |h| {
        all.get(h).cloned().ok_or(Refusal {
            name: "checkpoint-missing",
            detail: String::new(),
        })
    })
    .unwrap();
    let orphans = |t: &Tree| {
        t.timers()
            .values()
            .filter(|s| t.handle(s.node).is_none())
            .count()
    };
    assert_eq!(orphans(&back), 1, "the checkpoint brings the orphan back");
    assert_eq!(
        back.clear_orphan_timers(),
        vec![(id(51), id(99))],
        "cleared, and said"
    );
    assert_eq!(back.clear_orphan_timers(), Vec::new(), "once");
    assert_eq!(orphans(&back), 0, "the audit finds none");
    assert_eq!(
        back.timers().keys().copied().collect::<Vec<_>>(),
        [id(50)],
        "the root's stays"
    );
    // The state hash follows the clear: sealed again, the tree holds one timer.
    let again = back.seal_whole().unwrap();
    assert_ne!(
        again
            .audiences
            .iter()
            .map(|(_, h, _)| h.to_bytes())
            .collect::<Vec<_>>(),
        whole
            .audiences
            .iter()
            .map(|(_, h, _)| h.to_bytes())
            .collect::<Vec<_>>(),
        "the cleared tree seals to new hashes"
    );
}
