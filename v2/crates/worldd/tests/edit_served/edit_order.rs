//! #5602, box 2 served: a world that kept running after a creator's edits, against the same world restarted from its
//! log or from a checkpoint. Its walks: the same Souls walk the same ways before and after the restart.
//!
//! The ground is the sim test's (`sim/tests/edit_order.rs`): a wading pond (x 4 to 8 m) beside a swimming pond (x 8
//! to 12 m), both z 4 to 9 m, and a box across the line between the open ground's squares (0, 0) and (1, 0) at
//! (16, 12) m. The creator places three walls, each cutting its square again in the running world: one in (0, 0), one
//! in (1, 0), and one on the wading pond's north shore at (6, 9) m. Before #5602's fix the sim test showed the running
//! ground then differed from the ground built whole at the shore (wading or dry), under the shore wall (wading ground
//! left there) and on the square line (which square's piece a near spot is on); since the fix it shows none. Souls
//! walk, not wade, in a served world (nothing calls `Town::allow`), so this measures a walker's served walks.
//!
//! Five Souls each walk, one at a time, to a point and back to where they started: west of the ponds, east of them,
//! beside the square line's box, just north of the shore wall, and into the shore wall (never stood inside, running or
//! restarted). The world is killed and served again (from its
//! log alone, or from a checkpoint), and the same walks are walked again. Each walk's answer and where its Soul comes
//! to rest ([`rest`]) are printed, and compared with the same walk before the restart.
//!
//! Ignored by default (minutes on a real clock): `cargo test -p worldd --release --test edit_served edit_order --
//! --ignored --nocapture`.
use super::restart_overlap::{Restart, gap, rest, serve_args, walk_all};
use super::*;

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

/// The sim test's ground: the two ponds, flat ground round them, and the box across the square line.
fn ponds() -> String {
    let ponds: [([i32; 4], i32); 2] = [([4, 4, 8, 9], -600), ([8, 4, 12, 9], -12_000)];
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
    format!(
        r#"{{"format": "souls/import-eden/1", "kinds": [{{"ref": "t@1", "hash": "aa", "name": "core:t", "form": "point"}}],
      "things": [{{"id": "e_line", "def": "t@1", "ref": "t@1", "parent": null, "pose": [16000, 0, 12000, 0], "world": [16000, 0, 12000, 0], "scale_ppm": 1000000, "solids": [[0, 0, 500, 500, 0, 0, 2000]]}}],
      "doors": [], "places": [{}], "bake": {{}}, "byRef": {{"t@1": 1}},
      "ground": {{"tileM": 16, "tiles": [{}]}}}}"#,
        places.join(", "),
        tiles.join(", ")
    )
}

/// The walks: each Soul's point, mm. The last is inside the wall placed on the shore after the world was built.
const TO: [[i64; 2]; 5] = [
    [3_000, 6_500],
    [14_500, 6_500],
    [16_000, 11_100],
    [6_000, 10_200],
    INTO_SHORE_WALL,
];
/// A point inside the shore wall, on the wading pond's north shore line: no ground to stand on, running or restarted.
const INTO_SHORE_WALL: [i64; 2] = [6_000, 9_000];

/// One Soul's walk out and back: the out answer and where it rested, then the back answer and where it rested.
type Round = ((u64, String), Vec3, (u64, String), Vec3);

/// Each Soul walks to its point and back, one at a time: each walk's answer and where it came to rest.
fn walks(
    w: &Seeded,
    socket: &Path,
    hands: &mut [Hand],
    bodies: &[Id],
    from: &[Vec3],
) -> Vec<Round> {
    let v = |p: [i64; 2]| v3(p[0] * 1000, 0, p[1] * 1000);
    (0..TO.len())
        .map(|k| {
            let there = walk_all(hands, w.ground, &[(k, v(TO[k]))]).remove(0);
            let at = rest(w, socket, &[bodies[k]])[0];
            let back = walk_all(hands, w.ground, &[(k, from[k])]).remove(0);
            let home = rest(w, socket, &[bodies[k]])[0];
            (there, at, back, home)
        })
        .collect()
}

fn run(kind: Restart) {
    let d = scratch(match kind {
        Restart::Log => "r5602l",
        Restart::Checkpoint => "r5602c",
    });
    let (x, z) = (-12, 20);
    let w = seed(&d, &ponds(), TO.len() as u64, (x, z));
    let (maker, actor) = creator(0x57);
    static_creator(&w, maker);
    let socket = d.join("s");
    let args: &[&str] = match kind {
        Restart::Log => &[],
        Restart::Checkpoint => &["--checkpoint-every", "2048"],
    };
    let (served, _) = serve_args(&w, &socket, args);
    // The creator's three walls, each in its own edit.
    let mut made = connect_socket(&socket);
    made.set_read_timeout(Some(Duration::from_secs(90)))
        .unwrap();
    let mut planned = 0;
    for (k, (wx, wz)) in [(14_000, 14_000), (26_000, 4_000), (6_000, 9_000)]
        .into_iter()
        .enumerate()
    {
        let bytes = edit_intent(
            &w,
            actor,
            k as u64 + 1,
            planned,
            wall(&w, wx * 1000, wz * 1000),
        );
        made.write_all(&u32::try_from(bytes.len()).unwrap().to_be_bytes())
            .unwrap();
        made.write_all(&bytes).unwrap();
        let got = socket_answer(&mut made);
        assert_eq!(got.kind, 1, "wall {k} commits: {got:?}");
        planned = got.version;
    }
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    // Each Soul's start: its row, 2 m apart along x. A Soul's body is born when it first acts (C3): it walks there.
    let from: Vec<Vec3> = (0..TO.len())
        .map(|k| v3((x + 2 * k as i64) * M, 0, z * M))
        .collect();
    let born: Vec<(usize, Vec3)> = from.iter().copied().enumerate().collect();
    let r = walk_all(&mut hands, w.ground, &born);
    assert!(
        r.iter().all(|r| r.0 == 1),
        "every Soul stands at its start: {r:?}"
    );
    let bodies: Vec<Id> = w.souls.iter().map(|s| body_of(&w, *s)).collect();
    let before = walks(&w, &socket, &mut hands, &bodies, &from);
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop(hands);
    drop(made);
    drop(served);
    let (served, said) = serve_args(&w, &socket, args);
    let restored = said
        .iter()
        .find_map(|l| {
            l.split("checkpoint Some(")
                .nth(1)?
                .split(')')
                .next()?
                .parse::<u64>()
                .ok()
        })
        .unwrap_or(0);
    match kind {
        Restart::Log => assert!(restored <= 1, "a restart from the log alone: {said:?}"),
        Restart::Checkpoint => assert!(restored > 1, "a restart from a checkpoint: {said:?}"),
    }
    let mut hands: Vec<Hand> = w
        .souls
        .iter()
        .zip(&sequences)
        .map(|(soul, seq)| {
            let mut h = Hand::new(&socket, &w, *soul);
            h.sequence = *seq;
            h
        })
        .collect();
    let after = walks(&w, &socket, &mut hands, &bodies, &from);
    drop(served);
    let mut differ = Vec::new();
    for (k, (b, a)) in before.iter().zip(&after).enumerate() {
        println!(
            "[{kind:?}] Soul {k} to {:?}: running {:?}, rests {:?}, back {:?}; restarted {:?}, rests {:?}, back {:?}; \
             {} mm apart at the point, {} mm at home",
            TO[k],
            b.0,
            b.1,
            b.2,
            a.0,
            a.1,
            a.2,
            gap(a.1, b.1) / 1000,
            gap(a.3, b.3) / 1000
        );
        if a.0 != b.0 || a.2 != b.2 || gap(a.1, b.1) > 50_000 || gap(a.3, b.3) > 50_000 {
            differ.push(k);
        }
    }
    // #5602: a walker's served walks are the same before and after the restart, within 50 mm.
    assert!(
        differ.is_empty(),
        "[{kind:?}] walks that differ after the restart: {differ:?}"
    );
    // The walk into the wall placed on the shore after the world was built: the running world gives it no ground
    // there, as the restarted world, built whole, gives none (before #5602's fix, the running world kept the pond's
    // wading ground under it).
    let k = TO.len() - 1;
    let goal = v3(INTO_SHORE_WALL[0] * 1000, 0, INTO_SHORE_WALL[1] * 1000);
    for (when, r) in [("running", &before[k]), ("restarted", &after[k])] {
        assert!(
            gap(r.1, goal) > 300_000,
            "[{kind:?}] {when}: a walker never stands inside the shore wall: {r:?}"
        );
    }
}

#[test]
#[ignore = "#5602: a served measure on a real clock, minutes; run with --ignored"]
fn a_walkers_walks_after_edits_are_the_same_after_a_log_restart_5602() {
    run(Restart::Log);
}

#[test]
#[ignore = "#5602: a served measure on a real clock, minutes; run with --ignored"]
fn a_walkers_walks_after_edits_are_the_same_after_a_checkpoint_restart_5602() {
    run(Restart::Checkpoint);
}
