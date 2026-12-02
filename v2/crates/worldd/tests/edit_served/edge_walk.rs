//! #5650 on a served world, by a Soul's own intent: a Soul standing in a slanted passage across the edge of a ground
//! square walks to a point on the next square, behind the way the passage leads. Its line went straight on from the
//! edge into the passage's side; refused there and searched for again, it was given the same line, and its walk ended
//! `goal-unreachable` though a way led round the side. It now goes by the next square's own line.
//!
//! The world is the second passage of sim's `tests/edge_loop.rs`, turned a quarter turn to lie across x = 16 m and
//! moved so the Soul is born between its walls, 134 mm from the edge.
//! `cargo test -p worldd --locked --test edit_served edge_walk -- --nocapture`. The Soul's place is read at rest
//! ([`rest`]).
use super::step_out::rest;
use super::*;

/// Where the Soul is seeded, m. A birth takes a spot 1 m from there (`sim::life`'s ring; this Soul's is the one at
/// 30 degrees): [`BORN`].
const SEEDED: (i64, i64) = (15, 8);
/// Where the Soul is born, µm: between the walls, 134 mm from the edge x = 16 m.
const BORN: (i64, i64) = (15_866_000, 8_500_000);
/// Its goal on the x > 16 m square, µm.
const GOAL: (i64, i64) = (18_250_000, 4_816_000);

/// Flat open ground from -32 m to 32 m both ways (squares of 16 m: x = 16 m is a square's edge) with one thing on it:
/// two walls 3 m long and 40 mm thick, 940 mm apart, slanted 30 degrees off the edge, which the strip between them
/// crosses about z = 8.7 m. One wall ends just short of the edge; the other runs 1.4 m on into the next square.
fn passage_world() -> String {
    let tile = |tx: i64, tz: i64| {
        format!(
            r#"{{"tx": {tx}, "tz": {tz}, "heights": "AAAAAAAAAAAAAAAAAAAAAA==", "classes": "AA=="}}"#
        )
    };
    format!(
        r#"{{"format": "souls/import-eden/1",
          "kinds": [{{"ref": "core-block@1", "hash": "ab", "name": "core:block", "form": "point"}}],
          "things": [{{"id": "e_1", "def": "core-block@1", "ref": "core-block@1", "parent": null,
            "pose": [15550, 0, 7952, 300000], "world": [15550, 0, 7952, 300000], "scale_ppm": 1000000,
            "solids": [[0, -470, 1500, 20, 0, 0, 1980, 1, 0], [0, 470, 1500, 20, 0, 0, 1980, 1, 0]]}}],
          "doors": [], "places": [], "bake": {{}}, "byRef": {{}},
          "ground": {{"tileM": 32, "tiles": [{}]}}}}"#,
        [tile(-1, -1), tile(0, -1), tile(-1, 0), tile(0, 0)].join(", ")
    )
}

/// Every part the served world has logged, in order: every record, also one with no effects (a tick whose only news
/// is where a body is), which [`logged`] leaves out.
fn parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(r).unwrap())
        .collect()
}

/// Where `body` stood in each of its rows in the log, in order.
fn rows(w: &Seeded, body: Id) -> Vec<Vec3> {
    let mut at = Vec::new();
    for p in parts(w) {
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            at.extend(
                rows.iter()
                    .filter_map(worldd::bodies::read_row)
                    .filter(|(b, _, _)| *b == body)
                    .map(|(_, pose, _)| pose.position),
            );
        }
    }
    at
}

/// The events named `name` in the log.
fn events_named(w: &Seeded, name: &str) -> usize {
    parts(w)
        .iter()
        .flat_map(|p| p.effects.iter())
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == name)
        .count()
}

/// The Soul is born between the walls and asked to walk to its goal on the next square: the walk ends done, the Soul
/// at rest within 1 m of its goal (a walk is given a standing place by its point), and the world moved nobody.
#[test]
fn a_soul_in_a_slanted_passage_across_a_square_edge_walks_out_to_its_goal() {
    let d = scratch("edgewalk");
    let w = seed(&d, &passage_world(), 1, SEEDED);
    let socket = d.join("s");
    let s = serve_with(&w, &socket, None);
    s.line("listening ", 120);
    let mut hand = Hand::new(&socket, &w, w.souls[0]);
    let goal = v3(GOAL.0, 0, GOAL.1);
    // No Soul stands in a world until it acts (C3): this walk births the Soul at its birth spot, and is its walk out
    // of the passage.
    let t0 = Instant::now();
    hand.walk_to(w.ground, goal);
    let got = socket_end(&mut hand.s);
    let took = t0.elapsed();
    let body = body_of(&w, w.souls[0]);
    let at = rest(&w, &[body])[0];
    let way = rows(&w, body);
    let born = way[0];
    let off = apart_mm(at, goal);
    let made_way = events_named(&w, "souls:made-way");
    // Its turns back along x: a walk out goes one way across the edge.
    let steps: Vec<i64> = way
        .windows(2)
        .map(|p| (p[1].x - p[0].x).signum())
        .filter(|s| *s != 0)
        .collect();
    let turns = steps.windows(2).filter(|s| s[0] != s[1]).count();
    println!(
        "edge walk: born at {born:?}; answered {got:?} after {took:?}; at rest at {at:?}, {off} mm from its goal; \
         {} rows, {turns} turns along x; the world's end word {:?}; {made_way} made-way events",
        way.len(),
        walk_end(&w, body)
    );
    // The known case the readers are checked on: the Soul is born at its birth spot, between the walls.
    let spot = v3(BORN.0, 0, BORN.1);
    assert!(apart_mm(born, spot) <= 100, "born at {born:?}");
    assert_eq!(got.kind, 1, "the walk out of the passage ends: {got:?}");
    assert!(off <= 1_000, "at rest at {at:?}, {off} mm from its goal");
    assert_eq!(made_way, 0, "the world moved nobody");
}
