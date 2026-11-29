//! #5547 diagnostic: walks whose goal is off the walkable surface (inside the frame stand's box).
use super::*;

#[test]
fn probe_walks_into_the_stand() {
    let mut c = stand_crew_in("p5547w", 3, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let g = c.g;
    // Soul 3, alone, to the stand's middle.
    c.hands[2].walk_to(g, v3(48 * M, 0, -24 * M));
    let got = socket_end(&mut c.hands[2].s);
    println!("PROBE lone walk into the stand: {} {} [{}]", got.kind, got.reason, got.detail);
    // The crew walk to a point inside the stand, the load's heading east.
    let (end, _) = c.led(v3(48 * M + 300_000, 0, -24 * M), span);
    println!("PROBE crew walk into the stand: {} {} [{}]", end.kind, end.reason, end.detail);
    // The crew walk with a way point inside the stand (`--via`).
    let to = v3(f0.x + 2 * M, 0, f0.z - M);
    let mut p = heading_walk(to, v3(to.x - span, 0, to.z));
    p.insert(
        replica::walk::P_VIA,
        Value::Array(vec![Value::Map(BTreeMap::from([
            (1, int(48 * M)),
            (2, int(-24 * M)),
        ]))]),
    );
    c.hands[0].send("eden:walk", g, p);
    let end = socket_end(&mut c.hands[0].s);
    println!("PROBE crew walk via the stand: {} {} [{}]", end.kind, end.reason, end.detail);
}
