//! #7557: a walk held short by a crowd never rests inside another body's room. Three walkers sent to one point at
//! once with the walk alone (N7, no standing spots), on N2's test world's open ground: the first reaches the point,
//! the others are held near it as near as the crowd allows. When every walk has ended, no two stand nearer than the
//! distance two bodies keep apart at rest (`Size::apart_mm`, both radii): the walk's guard keeps that distance from a
//! body at rest near its goal, not two personal rooms (`skills::route::ROOM`).
//!
//! `cargo test -p sim --release --test rest_room -- --nocapture` prints where each stands.

mod common;

use common::{id, stand, walk};
use replica::kinds::sizes::Size;
use replica::pose::Vec3;
use sim::host::Runner;

const SPEED: i64 = 1_400_000;
const TICK: i64 = 50_000;

fn flat(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

#[test]
fn three_walkers_sent_to_one_point_at_once_rest_outside_each_others_room() {
    let apart = Size::Standard.apart_mm(Size::Standard) * 1000;
    let cases: [(&str, [[i64; 2]; 3]); 3] = [
        ("in a line", [[-3_000, 0], [-3_600, 0], [-4_200, 0]]),
        ("abreast", [[-3_000, -600], [-3_000, 0], [-3_000, 600]]),
        ("from three sides", [[-3_000, 0], [2_000, 2_000], [2_000, -2_000]]),
    ];
    for (name, starts) in cases {
        let (mut t, _) = common::town(b"souls/7557-rest-room/1");
        let ground = t.ground;
        let target = Vec3::new(0, 0, 0);
        let mut c = Runner::new(TICK);
        for (k, s) in starts.iter().enumerate() {
            let b = stand(
                &t,
                id(k as u64 + 1),
                ground,
                Vec3::new(s[0] * 1000, 0, s[1] * 1000),
            );
            walk(&mut c, &mut t, b, SPEED, ground, target)
                .unwrap_or_else(|e| panic!("no plan: {}: {}", e.name, e.detail));
        }
        for _ in 0..600 {
            if c.runs.is_empty() {
                break;
            }
            c.tick(&mut t).unwrap();
        }
        assert!(c.runs.is_empty(), "{name}: every walk ends");
        let at: Vec<Vec3> = c.controller.bodies().map(|b| b.pose.position).collect();
        let mut least = i64::MAX;
        for a in 0..at.len() {
            for b in a + 1..at.len() {
                least = least.min(flat(at[a], at[b]));
            }
        }
        println!(
            "#7557 {name}: at {:?} mm, nearest pair {} mm",
            at.iter()
                .map(|p| (p.x / 1000, p.z / 1000))
                .collect::<Vec<_>>(),
            least / 1000
        );
        assert!(
            least >= apart - 10_000,
            "{name}: two bodies rest {} mm apart, within both radii ({} mm)",
            least / 1000,
            apart / 1000
        );
    }
}
