//! #5547 diagnostic sweep: a crew's put of a frame from stands around upright_a.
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

fn sweep(tag: &str, dx: i64, dz: i64) {
    let mut c = stand_crew_in(tag, 2, Some((60, -24)));
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let ua = slot_at(&c, "upright_a");
    let x = ua.x + FRAME_FROM + dx;
    for to in [
        v3(f0.x, 0, f0.z - FRAME_OUT),
        v3(x, 0, ua.z - FRAME_OUT),
        v3(x, 0, ua.z + dz),
    ] {
        let (end, _) = c.led(to, span);
        println!("SWEEP {dx} {dz}: walk to {to:?}: {} {}", end.kind, end.reason);
    }
    still(&c.w, c.w.souls[1]);
    let (f, b) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let p = BTreeMap::from([
        (1, c.bay.unwrap().to_value()),
        (2, Value::Uint(c.slots["upright_a"])),
    ]);
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, p);
    println!(
        "SWEEP {dx} {dz}: slot ({}, {}) front ({}, {}) back ({}, {}): put {} {} {}",
        ua.x, ua.z, f.x, f.z, b.x, b.z, got.kind, got.reason, got.detail
    );
}

#[test]
fn sweep_put_m400() {
    sweep("s5547a", -400_000, 0);
}
#[test]
fn sweep_put_m250() {
    sweep("s5547b", -250_000, 0);
}
#[test]
fn sweep_put_m100() {
    sweep("s5547c", -100_000, 0);
}
#[test]
fn sweep_put_p250() {
    sweep("s5547d", 250_000, 0);
}
#[test]
fn sweep_put_p400() {
    sweep("s5547e", 400_000, 0);
}
#[test]
fn sweep_put_z_m300() {
    sweep("s5547f", 0, -300_000);
}
#[test]
fn sweep_put_z_p300() {
    sweep("s5547g", 0, 300_000);
}
#[test]
fn sweep_put_z_p600() {
    sweep("s5547h", 0, 600_000);
}
