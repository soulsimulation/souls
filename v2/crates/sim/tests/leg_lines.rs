//! #8275: a leg of a walk is walked on one node. A walk crosses a link (a doorway, a step, a shore) only at a leg's
//! end, but the line searched for inside a leg could lead through a building open on two sides, where that was a
//! little shorter than the ground round it that the walk was planned over. Its walker then pushed at the doorway's
//! edge until it was ended `walk.blocked`: on Eden, from the commons lawn, at the pavilion's south side, whatever seat
//! beyond it the walk was to.
//!
//! `cargo test -p sim --release --locked --test leg_lines -- --nocapture`; Eden's test needs N1's exported facts file
//! (`node v2/tools/import-eden/export/export.ts` from the repository root) and runs with `--ignored`.

mod common;

use common::{arrived, dist, id, stand, town_of, walk};
use replica::ids::Id;
use replica::pose::{Frame, Quat, Vec3};
use replica::rules::json::{Value as Json, parse};
use sim::host::Runner;
use sim::walk::node_of;
use sim::walk::town::Town;

const SPEED: i64 = 1_400_000; // µm a second: today's walking pace
const TICK: i64 = 50_000; // µs: 20 ticks a second
/// A walk that has stayed within 2 m of one place this many ticks is stuck: 15 s.
const STUCK: usize = 300;

/// A point of the open ground, mm.
fn v(x: i64, z: i64) -> Vec3 {
    Vec3::new(x * 1000, 0, z * 1000)
}

/// Walks `who` from `start` on the open ground to `goal` on node `on`, with no ladder, as a form's walk goes: how many
/// links its plan crosses, and where it stuck, if it did not arrive.
fn walked(t: &mut Town, start: Vec3, on: Id, goal: Vec3) -> Result<(usize, Option<Vec3>), String> {
    let me = id(1);
    let body = stand(t, me, t.ground, start);
    let mut r = Runner::new(TICK);
    let legs =
        walk(&mut r, t, body, SPEED, on, goal).map_err(|e| format!("{}: {}", e.name, e.detail))?;
    let (mut mark, mut since) = ((node_of(&body), start), 0);
    while !r.runs.is_empty() && since < STUCK {
        r.tick(t).map_err(|e| format!("{}: {}", e.name, e.detail))?;
        let b = r.controller.body(me).expect("the body");
        let (node, p) = (node_of(b), b.pose.position);
        if node != mark.0 || dist(p, mark.1) > 2_000_000 {
            (mark, since) = ((node, p), 0);
        } else {
            since += 1;
        }
    }
    let end = r.controller.body(me).expect("the body").pose.position;
    let links = legs.iter().filter(|l| l.link.is_some()).count();
    Ok((links, arrived(&r, me).is_none().then_some(end)))
}

/// Flat open ground from -32 m to 32 m both ways (squares of 16 m, so x = 0 and z = 0 are square edges), with Eden's
/// commons pavilion on it as Eden's facts have it (`leg_lines/commons.json`, the three things' rows as exported): open on all four sides, its floor 100 mm
/// up, the deck 200 mm high by its south side and the podium on the deck.
fn commons() -> Town {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/leg_lines/commons.json");
    let text = std::fs::read_to_string(path).expect("the commons");
    town_of(
        import_eden::load(&text).expect("the world loads"),
        b"souls/leg-lines-test/1",
    )
    .0
}

/// From the lawn west of the pavilion (Eden's commons lawn, where a local world's Soul is born at (1, 0) m) to places
/// east of it: each walk arrives, whether its plan leads round the pavilion or through it. Before #8275 the walks
/// planned round it from (1, 0) m were led into its south side and stuck there.
#[test]
fn walks_past_an_open_pavilion_arrive() {
    let t = &mut commons();
    let g = t.ground;
    let held = |t: &Town, at: Vec3| {
        let frame = Frame {
            node: g,
            slot: None,
        };
        t.surfaces[&g]
            .place(id(9), frame, at, Quat::IDENTITY)
            .is_ok()
    };
    let (mut round, mut through, mut stuck) = (0, 0, Vec::new());
    let goals = [
        v(21_140, -7_400),
        v(23_250, -4_640),
        v(21_000, -14_000),
        v(17_500, 3_000),
    ];
    for x in (-3..=6).map(|k| k * 1_000) {
        for z in (-8..=2).map(|k| k * 1_000) {
            let start = v(x, z);
            if !held(t, start) {
                continue;
            }
            for goal in goals {
                let (links, end) = walked(t, start, g, goal).expect("a plan");
                *(if links == 0 { &mut round } else { &mut through }) += 1;
                if let Some(end) = end {
                    stuck.push(format!(
                        "from {start:?} to {goal:?} ({links} links): at {end:?}"
                    ));
                }
            }
        }
    }
    println!("{round} walks planned round the pavilion, {through} through it");
    assert!(round > 0, "walks round the pavilion");
    assert!(
        stuck.is_empty(),
        "{} stuck:\n{}",
        stuck.len(),
        stuck.join("\n")
    );
}

/// Every seat on Eden's open ground, walked to from the commons lawn (where a local world's Soul is born), the campus
/// quad (where a new Soul arrives) and the lawn's south: each with a place to stand by it is arrived at. Before #8275
/// nine were not from the commons lawn, three of them at the fire circle, the rest up to 157 m off.
#[test]
#[ignore = "needs the exported Eden facts file: node v2/tools/import-eden/export/export.ts"]
fn every_outdoor_seat_on_eden_is_walked_to() {
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../../.local/import-eden/eden-2026.facts.json"
    );
    let text = std::fs::read_to_string(path).expect("the exported Eden facts");
    let im = import_eden::load(&text).expect("Eden loads");
    let nodes = im.nodes.clone();
    let t = &mut town_of(im, b"souls/leg-lines-test/1").0;
    let facts = parse(&text).expect("the facts");
    // Each thing on the open ground with a seat: its id, its name and its first seat, its own frame (µm).
    let seats: Vec<(&str, &str, Vec3)> = facts
        .get("things")
        .and_then(Json::arr)
        .expect("things")
        .iter()
        .filter(|th| th.get("parent").and_then(Json::str).is_none() && th.get("floors").is_none())
        .filter_map(|th| {
            let seat = th
                .get("slots")?
                .arr()?
                .iter()
                .find(|s| s.get("kind").and_then(Json::str) == Some("seat"))?;
            let at = |k: usize| match seat.get("at")?.arr()?.get(k)? {
                Json::Int(n) => Some(*n as i64 * 1000),
                _ => None,
            };
            let name = th.get("name").and_then(Json::str).unwrap_or("");
            Some((th.get("id")?.str()?, name, Vec3::new(at(0)?, 0, at(2)?)))
        })
        .collect();
    let mut failed = Vec::new();
    for start in [v(1_000, 0), v(-12_000, -92_000), v(0, 20_000)] {
        let (mut walks, mut no_place) = (0, 0);
        for (thing, name, at) in &seats {
            let body = stand(t, id(1), t.ground, start);
            let place = t
                .view()
                .on_floor(nodes[*thing], *at)
                .and_then(|(on, p, _)| {
                    Some((on, t.view().stand_near(on, p, 1_200_000, Some(&body))?))
                });
            let Some((on, goal)) = place else {
                no_place += 1;
                continue;
            };
            walks += 1;
            match walked(t, start, on, goal) {
                Ok((_, None)) => {}
                Ok((links, Some(end))) => failed.push(format!(
                    "{name} ({thing}) from {start:?}: {links} links, stuck at {end:?}"
                )),
                Err(e) => failed.push(format!("{name} ({thing}) from {start:?}: {e}")),
            }
        }
        println!(
            "from {start:?}: {walks} seats walked to, {no_place} with no place to stand within 1.2 m"
        );
        assert!(walks > 50, "Eden's seats");
    }
    assert!(
        failed.is_empty(),
        "{} failed:\n{}",
        failed.len(),
        failed.join("\n")
    );
}
