//! #5533, `souls:carry-blocked` with what blocks and a runnable next, on a served world by Souls' intents: the
//! strangers' case (#5377). A crew held up by the stand it took its frame from steps aside toward the stand's middle,
//! where the frame's way meets the other frame in the stand: the carry stops, the frame is set down, and the refusal
//! names the stand, where the frame was set down and the next step; that next step runs.
use super::*;
use replica::world_model::show;

/// The points a refusal's next names after `carry to <crew> `, on the ground's plan (µm).
fn points(detail: &str, crew: Id) -> Vec<Vec3> {
    let key = format!("carry to {} ", show(crew));
    let (_, rest) = detail
        .split_once(&key)
        .unwrap_or_else(|| panic!("a point to carry to: {detail}"));
    let rest = rest.split(", then on").next().unwrap();
    let m = |t: &str| (t.trim().parse::<f64>().unwrap() * 1e6).round() as i64;
    rest.split(" or ")
        .map(|p| {
            let (x, z) = p.split_once(',').unwrap();
            v3(m(x), 0, m(z))
        })
        .collect()
}

/// The front's crew walk east is held up by the stand (#5441); its next names no point toward the stand's middle, where
/// the frame's way meets frame B (before, it named a metre either side unchecked). The front walks the crew a metre that
/// way all the same (the strangers' client chose such a point): the walk is refused `souls:carry-blocked` naming the
/// stand, where the frame was set down and `next: part take <crew> <frame>, then carry to <crew> x,z, then on` (before,
/// the detail was empty), and the set-down names the stand (field 6). The take, asked at once while the frame is on its
/// way down, waits until it rests and takes it (before, it was answered done and the crew was left with nothing); the
/// carry to the first point named is done, the frame held.
#[test]
fn carry_blocked_names_what_blocks_and_its_next_runs() {
    // #7128: the walk east is held up by a post in the back's way ([`super::stand_crew_held`]), not by frame A's old
    // place in the stand, which a take now clears from the walkers' map. The way toward frame B is blocked as before.
    let (mut c, _) = stand_crew_held("c5533", 2, None);
    let (f0, b0) = (body_at(&c.w, c.fb), body_at(&c.w, c.bb));
    let span = apart_mm(f0, b0) * 1000;
    let (end, _) = c.led(v3(f0.x + 3 * M, 0, f0.z), span);
    println!("the front's crew walk east: {end:?}");
    assert_eq!(end.reason, "souls:crew-held-up", "{end:?}");
    let f1 = body_at(&c.w, c.fb);
    let offered = points(&end.detail, c.crew);
    assert!(
        offered.iter().all(|p| p.z < f1.z + M / 2),
        "no point toward frame B: {}",
        end.detail
    );

    // A metre toward the stand's middle (frame B, in the stand's other slot, is 0.3 m that way).
    let (end, _) = c.led(v3(f1.x, 0, f1.z + M), span);
    println!("a metre toward frame B: {end:?}");
    assert_eq!((end.kind, end.reason.as_str()), (2, "souls:carry-blocked"));
    let (crew, fa, stand) = (show(c.crew), show(c.fa), show(c.stand));
    assert!(
        end.detail.contains(&format!("the load met {stand}"))
            && end.detail.contains("set down at ")
            && end.detail.contains(&format!(
                "next: part take {crew} {fa}, then carry to {crew} "
            )),
        "names the stand, the set-down and the next step: {}",
        end.detail
    );
    let downs = c.set_downs();
    assert_eq!(downs.len(), 1, "set down once: {downs:?}");
    assert_eq!(
        (downs[0].get(&3), downs[0].get(&6)),
        (
            Some(&Value::Text(Name::new("souls:carry-blocked").unwrap())),
            Some(&c.stand.to_value())
        ),
        "{:?}",
        downs[0]
    );

    // The next step at once: take it again, then carry it to the first point named.
    let to = points(&end.detail, c.crew)[0];
    let crew_id = c.crew;
    let got = c.hands[0].act("part:take", crew_id, BTreeMap::from([(1, c.fa.to_value())]));
    println!("taken again: {got:?}");
    assert_eq!(got.kind, 1, "taken again: {got:?}");
    assert_eq!(
        where_is(&c.w, c.fa).0,
        Some(c.crew),
        "frame A rides its crew"
    );
    still(&c.w, c.w.souls[1]);
    let (end, _) = c.led(to, span);
    println!("carried to {to:?}: {end:?}");
    assert_eq!(end.kind, 1, "carried to the point named: {end:?}");
    // CI twice found frame A on the ground here after a carry answered done (not reproduced on a laptop): the crew's
    // set-downs and where frame A is say which way it got there.
    let at = where_is(&c.w, c.fa);
    assert_eq!(
        at.0,
        Some(c.crew),
        "the crew holds frame A; it is at {at:?}; the crew's set-downs: {:?}",
        c.set_downs()
    );
}
