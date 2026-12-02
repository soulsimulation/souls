//! world-memory-growth: dropping the spot tables no one holds is invisible. A busy run on N2's test world (crowds
//! sent to one point, so overflow points are granted, and walkers spread over the ground, sent again to targets they
//! asked before) gives the same grants, releases and refusals, and leaves every body in the same place, whether the
//! tables are dropped after every tick or only as the world drops them.
//!
//! `cargo test -p sim --release --test spot_drops -- --nocapture`

mod common;

use common::{id, send, stand};
use replica::pose::Vec3;
use sim::host::Runner;
use sim::spots::{Entry, Target};

const SPEED: i64 = 1_400_000; // µm a second
const TICK: i64 = 50_000; // µs

/// One of twelve points over the ground, µm.
fn point(i: i64) -> Vec3 {
    Vec3::new(
        (i % 4 - 2) * 6_000_000 + 1_000_000,
        0,
        (i / 4 - 1) * 6_000_000 + 1_000_000,
    )
}

fn run(drop_every_tick: bool) -> (Vec<Entry>, Vec<(u64, Vec3)>, usize) {
    let (mut t, _) = common::town(b"souls/spots-test/1");
    let ground = t.ground;
    let mut c = Runner::new(TICK);
    let mut dropped = 0;
    for wave in 0..6i64 {
        for k in 0..24i64 {
            // Half the walkers crowd one point a wave (beyond its places: overflow); the rest spread over twelve
            // points, each wave's choice a shift of the last, so targets are asked again after their tables went.
            let target = if k < 12 {
                point(wave % 3)
            } else {
                point((k + wave * 5) % 12)
            };
            let from = Vec3::new(
                (k % 6 - 3) * 2_500_000,
                0,
                (k / 6 - 2) * 2_500_000 - 9_000_000,
            );
            let who = id(k as u64 + 1);
            let body = stand(&t, who, ground, from);
            let order = id(1_000 + (wave * 100 + k) as u64);
            send(&mut c, body, SPEED, Target::new(ground, target), order).unwrap();
        }
        for _ in 0..300 {
            c.tick(&mut t).unwrap();
            if drop_every_tick {
                let before = t.spots.tables();
                t.spots.sweep();
                dropped += before - t.spots.tables();
            }
        }
    }
    let mut at: Vec<(u64, Vec3)> = c
        .controller
        .bodies()
        .map(|w| (w.id.counter(), w.pose.position))
        .collect();
    at.sort_by_key(|(n, _)| *n);
    (t.spots.record.clone(), at, dropped)
}

#[test]
fn answers_are_the_same_when_every_unheld_table_is_dropped_at_every_tick() {
    let (kept, kept_at, _) = run(false);
    let (swept, swept_at, dropped) = run(true);
    let count = |f: fn(&Entry) -> bool| kept.iter().filter(|e| f(e)).count();
    let grants = count(|e| matches!(e, Entry::Grant { .. }));
    let refusals = count(|e| matches!(e, Entry::Refuse { .. }));
    let releases = count(|e| matches!(e, Entry::Release { .. }));
    println!(
        "{grants} grants, {releases} releases, {refusals} refusals; {dropped} tables dropped in the swept run"
    );
    assert!(dropped > 0, "the swept run dropped tables");
    assert!(grants > 50, "a busy run: {grants} grants");
    if let Some(i) = kept.iter().zip(&swept).position(|(a, b)| a != b) {
        panic!(
            "the first entry that differs, {i}: kept {:?}, swept {:?}",
            kept[i], swept[i]
        );
    }
    assert_eq!(kept.len(), swept.len(), "the same number of entries");
    assert_eq!(kept_at, swept_at, "every body in the same place");
}
