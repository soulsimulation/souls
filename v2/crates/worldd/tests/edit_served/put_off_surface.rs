//! #5547 diagnostic: a crew that took its frame at a shorter span puts it in upright_a.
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

fn short(tag: &str, from: i64) {
    let mut c = stand_crew_from(tag, 2, Some((60, -24)), from);
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let ua = slot_at(&c, "upright_a");
    for to in [
        v3(f0.x, 0, f0.z - FRAME_OUT),
        v3(ua.x + from, 0, ua.z - FRAME_OUT),
        v3(ua.x + from, 0, ua.z - 300_000),
    ] {
        let (end, _) = c.led(to, span);
        println!("SHORT {from}: walk to {to:?}: {} {}", end.kind, end.reason);
    }
    still(&c.w, c.w.souls[1]);
    let (f, b) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let p = BTreeMap::from([
        (1, c.bay.unwrap().to_value()),
        (2, Value::Uint(c.slots["upright_a"])),
    ]);
    let crew = c.crew;
    let got = c.hands[0].act("part:put", crew, p);
    still(&c.w, c.w.souls[1]);
    let (f2, b2) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    println!(
        "SHORT {from}: span {span}; slot ({}, {}) front ({}, {}) back ({}, {}): put {} {} [{}]; then front ({}, {}) back ({}, {}); frame in {:?}",
        ua.x, ua.z, f.x, f.z, b.x, b.z, got.kind, got.reason, got.detail, f2.x, f2.z, b2.x, b2.z,
        where_is(&c.w, c.fa).0 == c.bay
    );
}

#[test]
fn short_put_800() {
    short("q5547a", 800_000);
}
#[test]
fn short_put_700() {
    short("q5547b", 700_000);
}
#[test]
fn short_put_620() {
    short("q5547c", 620_000);
}
