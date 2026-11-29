//! #5547 diagnostic: a Soul not in the crew walks into where the frame's west column goes while the frame is set in.
use super::*;

fn slot_at(c: &StandCrew, name: &str) -> Vec3 {
    let (copy, _) = served_copy(&c.w);
    let t = copy.tree();
    let bay = t.handle(c.bay.unwrap()).unwrap();
    sim::ground::scene::slot_points(t, bay, t.handle(c.g).unwrap())
        .unwrap()
        .into_iter()
        .find(|(n, _)| *n == c.slots[name])
        .unwrap()
        .1
}

fn race(tag: &str, from: i64, short: i64) {
    let mut c = stand_crew_in(tag, 3, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let ua = slot_at(&c, "upright_a");
    let g = c.g;
    for to in [
        v3(f0.x, 0, f0.z - FRAME_OUT),
        v3(ua.x + FRAME_FROM, 0, ua.z - FRAME_OUT),
        v3(ua.x + FRAME_FROM, 0, ua.z - short),
    ] {
        let (end, _) = c.led(to, span);
        println!("RACE {from} {short}: walk to {to:?}: {} {}", end.kind, end.reason);
    }
    still(&c.w, c.w.souls[1]);
    c.hands[2].walk_to(g, v3(ua.x - 450_000, 0, ua.z + from));
    let got = socket_end(&mut c.hands[2].s);
    println!("RACE {from} {short}: Soul 3 in the bay: {} {}", got.kind, got.reason);
    let p = BTreeMap::from([
        (1, c.bay.unwrap().to_value()),
        (2, Value::Uint(c.slots["upright_a"])),
    ]);
    let crew = c.crew;
    c.hands[0].send("part:put", crew, p);
    c.hands[2].walk_to(g, v3(ua.x - 450_000, 0, ua.z));
    let put = socket_end(&mut c.hands[0].s);
    let walk = socket_end(&mut c.hands[2].s);
    let third = body_at(&c.w, body_of(&c.w, c.w.souls[2]));
    println!(
        "RACE {from} {short}: put {} {} [{}]; walk {} {} [{}]; Soul 3 at {third:?}; frame in {:?}",
        put.kind,
        put.reason,
        put.detail,
        walk.kind,
        walk.reason,
        walk.detail,
        where_is(&c.w, c.fa)
    );
}

#[test]
fn race_put_a() {
    race("r5547a", 1_200_000, 500_000);
}
#[test]
fn race_put_b() {
    race("r5547b", 2_000_000, 500_000);
}
#[test]
fn race_put_c() {
    race("r5547c", 3_000_000, 500_000);
}
#[test]
fn race_put_d() {
    race("r5547d", 2_000_000, 0);
}
