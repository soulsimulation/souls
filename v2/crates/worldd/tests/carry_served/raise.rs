//! #5067, raise and lower on a served world, by Souls' own intents through a real gateway: two Souls carry the loose
//! rack upright lying, set it down, stand at its raise stations and raise it about its foot until it stands, held;
//! then lower it again. The foot never moves on the plan, the part turns on a sampled track (a motion sample a tick,
//! none a jump), too few carriers and a carrier out of reach are refused by name, and the words come in order.

use super::*;
use sim::activity::carry::grips::{self, Holds};
use sim::activity::carry::raise::{SIDE, Spec};

/// The `souls:carry-track` phases said of `carry`, in order.
fn phases(dir: &Path, carry: Id) -> Vec<String> {
    effects(dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| {
            ev.name.as_str() == "souls:carry-track" && ev.fields.get(&1) == Some(&carry.to_value())
        })
        .filter_map(|ev| match ev.fields.get(&3) {
            Some(Value::Text(t)) => Some(t.as_str().to_owned()),
            _ => None,
        })
        .collect()
}

/// Waits until `phase` has been said of `carry` `times` times, at most `secs` seconds; else fails, with what the
/// served world said on its own lines of a raise.
async fn said(dir: &Path, served: &Served, carry: Id, phase: &str, times: usize, secs: u64) {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        let all = phases(dir, carry);
        if all.iter().filter(|p| *p == phase).count() >= times {
            return;
        }
        if Instant::now() > end {
            while let Ok(l) = served.lines.try_recv() {
                if l.contains("worldd:") || l.contains("panick") || l.contains("rais") {
                    println!("served: {l}");
                }
            }
            panic!("no {phase} within {secs} s: {all:?}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// The phases of the `souls:carry-grips` words said of `carry`, in order, each with how many it names holding.
fn grips_said(dir: &Path, carry: Id) -> Vec<(String, usize)> {
    effects(dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == grips::GRIPS)
        .filter(|ev| ev.fields.get(&1) == Some(&carry.to_value()))
        .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
        .map(|h| (h.phase, h.holds.len()))
        .collect()
}

/// Every motion sample of `node` in the log: its position and its turn.
fn samples(dir: &Path, node: Id) -> Vec<(Vec3, replica::pose::Quat)> {
    effects(dir)
        .into_iter()
        .filter_map(|e| match e.body {
            Body::Changes(cs) => cs.into_iter().find_map(|c| match c.change {
                Change::Motion(h) if h.node == node => Some((h.pose.position, h.pose.orientation)),
                _ => None,
            }),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn raise_two_souls_carry_a_lying_upright_raise_it_hold_it_and_lower_it() {
    raise_and_lower("craise", false).await;
}

/// A world stopped while the upright is part way up and started again never leaves it leaning: it finds the raise in
/// its log and lowers the part from where it is, on the same track (the foot where it was, no sample a jump), until
/// it lies; then it is put down and let go.
#[tokio::test(flavor = "multi_thread")]
async fn raise_a_restart_part_way_lays_the_upright_down_again_never_leaning() {
    raise_and_lower("crestart", true).await;
}

async fn raise_and_lower(tag: &str, restart: bool) {
    let d = scratch(tag);
    let facts = world(&d);
    let socket = d.join("s");
    // Two carry and raise it; a third walks near by all through the raise and its end (the camp's walkers: #5067,
    // its standing commit was refused `edit.body-stale` while bodies moved).
    let (dir, ids, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 3);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, frame) = (im.nodes["ground"], im.nodes["loose-upright"]);
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((40 + 2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let entry = construction("rack_upright.json");
    let (l, spec) = (
        Load::of(&entry).unwrap(),
        Spec::of(&entry).expect("a raise"),
    );
    let at = upright_at();
    // Carried lying: lifted from beside its edges (laid along the line its carriers stand on, Soul 1 east), walked
    // 6 m north and set down.
    let [back, front] = l.places();
    let places = [spot(at, front, false), spot(at, back, false)];
    for (k, p) in places.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls[..2].iter_mut() {
        s.answer().await.expect("walks to its end");
    }
    together(&dir, &bodies[..2], &places, 60).await;
    let offered = souls[0]
        .act(
            "activity:offer",
            ground,
            BTreeMap::from([
                (1, carry_kind(&dir)),
                (2, Value::Text(Name::new(FRONT).unwrap())),
                (3, Value::Array(vec![bodies[1].to_value()])),
            ]),
        )
        .await
        .expect("the carry offered");
    let carry = carry_made(&dir, &offered);
    // Too few: a crew of one is refused by name.
    let alone = souls[0]
        .act("part:raise", carry, BTreeMap::from([(1, frame.to_value())]))
        .await;
    println!("raised by one: {alone:?}");
    assert_eq!(alone.map(|_| ()), Err("raise.crew-too-small".to_owned()));
    souls[1]
        .act("activity:accept", carry, BTreeMap::new())
        .await
        .expect("accepts");
    // Standing, it is not raised.
    let stood_up = souls[0]
        .act("part:raise", carry, BTreeMap::from([(1, frame.to_value())]))
        .await;
    assert_eq!(stood_up.map(|_| ()), Err("raise.not-lying".to_owned()));
    souls[0]
        .act("carry:lift", carry, BTreeMap::from([(1, frame.to_value())]))
        .await
        .expect("lifted, laid flat between them");
    let north: Vec<Vec3> = places
        .iter()
        .map(|p| Vec3::new(p.x, 0, p.z + 6 * M))
        .collect();
    for (k, p) in north.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls[..2].iter_mut() {
        s.answer().await.expect("carries it north");
    }
    souls[1]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down");
    tokio::time::sleep(Duration::from_millis(500)).await;
    let lying = moves_of(&dir, frame).last().cloned().expect("set down");
    assert_eq!(lying.frame.node, ground);
    let (foot, lie) = (lying.position, lying.orientation);
    let dir_of = |q: replica::pose::Quat, v: Vec3| q.rotate(v).unwrap();
    let (along, across) = (
        dir_of(lie, Vec3::new(0, M, 0)),
        dir_of(lie, Vec3::new(M, 0, 0)),
    );
    assert!(along.y.abs() <= 20_000, "it lies: {along:?}");
    let on = |a: i64, b: i64| {
        let v = |x: i64, y: i64| {
            (i128::from(x) * i128::from(a) + i128::from(y) * i128::from(b)) / i128::from(M)
        };
        Vec3::new(
            foot.x + v(across.x, along.x) as i64,
            0,
            foot.z + v(across.z, along.z) as i64,
        )
    };
    let beside = spec.half_width + SIDE;
    // The lifter (Soul 1) beside its top end, the footer beside its base on the other side.
    let stations = [on(beside, spec.height), on(-beside, 0)];
    println!(
        "lying with its foot at ({}, {}) mm, its top toward ({}, {}); the lifter to ({}, {}), the footer to ({}, {})",
        foot.x / 1000,
        foot.z / 1000,
        along.x / 1000,
        along.z / 1000,
        stations[0].x / 1000,
        stations[0].z / 1000,
        stations[1].x / 1000,
        stations[1].z / 1000
    );
    for (k, p) in stations.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls[..2].iter_mut() {
        s.answer().await.expect("walks to its raise station");
    }
    for (b, p) in bodies.iter().zip(&stations) {
        let off = close_to(&dir, *b, *p, 100_000, 30).await;
        assert!(off <= 250_000, "at its station: {off} µm off");
    }
    // A carrier out of reach of its hold is refused by name: the footer, at the base, asks to lift the top.
    let far = souls[1]
        .act("part:raise", carry, BTreeMap::from([(1, frame.to_value())]))
        .await;
    println!("raised by the footer, 2.4 m from the top: {far:?}");
    assert_eq!(far.map(|_| ()), Err("part.grip-out-of-reach".to_owned()));
    assert!(phases(&dir, carry).iter().all(|p| p != "souls:raise"));
    let before = samples(&dir, carry).len();
    souls[0]
        .act("part:raise", carry, BTreeMap::from([(1, frame.to_value())]))
        .await
        .expect("the raise begins");
    // The third Soul walks to and fro 3 m off the frame's other side while it is raised and stood, until it is held.
    if !restart {
        let (a, b) = (on(-3 * M, 0), on(-3 * M, 2 * M));
        let end = Instant::now() + Duration::from_secs(30);
        for k in 0.. {
            let to = if k % 2 == 0 { b } else { a };
            souls[2]
                .act("eden:walk", ground, point(to))
                .await
                .expect("the third walks near by");
            let held = grips_said(&dir, carry).iter().any(|g| g.0 == "souls:held");
            let turned = phases(&dir, carry).iter().any(|p| p == "souls:lowered");
            if held || turned || Instant::now() > end {
                println!("the third walked {} legs near by", k + 1);
                break;
            }
        }
    }
    // The track: a sample a tick, the foot where it was on the plan, the top never more than 60 mm from the last.
    let top = |q: replica::pose::Quat| dir_of(q, Vec3::new(0, spec.height, 0));
    let checked = |track: &[(Vec3, replica::pose::Quat)], what: &str| {
        assert!(
            track.len() >= 60,
            "{what}: a track, {} samples",
            track.len()
        );
        for (p, _) in track {
            assert!(
                (p.x - foot.x).abs() <= 1 && (p.z - foot.z).abs() <= 1,
                "{what}: the foot stays put: {p:?}"
            );
        }
        let step = track
            .windows(2)
            .map(|w| {
                let (a, b) = (top(w[0].1), top(w[1].1));
                (i128::from(a.x - b.x).pow(2)
                    + i128::from(a.y - b.y).pow(2)
                    + i128::from(a.z - b.z).pow(2))
                .isqrt()
            })
            .max()
            .unwrap_or(0);
        println!(
            "{what}: {} samples, its top at most {} mm a tick",
            track.len(),
            step / 1000
        );
        assert!(step <= 60_000, "{what}: no jump: {step} µm in a tick");
    };
    if restart {
        // Part way up (40 samples, some two seconds): the world stops, and starts again.
        let end = Instant::now() + Duration::from_secs(20);
        while samples(&dir, carry).len() < before + 40 {
            assert!(Instant::now() < end, "the raise never got part way");
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        drop(served);
        let part_way = samples(&dir, carry);
        let lean = top(part_way.last().unwrap().1);
        println!(
            "stopped part way: {} samples, its top {} mm up of {}",
            part_way.len() - before,
            lean.y / 1000,
            spec.height / 1000
        );
        assert!(
            lean.y > 100_000 && lean.y < spec.height - 100_000,
            "leaning: {lean:?}"
        );
        let served = super::grips::serve_again(&dir, &socket);
        served.line("listening ", 180);
        said(&dir, &served, carry, "souls:lowered", 1, 40).await;
        tokio::time::sleep(Duration::from_millis(300)).await;
        let all = samples(&dir, carry);
        checked(
            &all[before..],
            "raised part way, then lowered by the world started again",
        );
        let laid = moves_of(&dir, frame).last().cloned().expect("laid down");
        let y = dir_of(laid.orientation, Vec3::new(0, M, 0));
        println!(
            "after the restart: lying at ({}, {}, {}) mm, its length {y:?}; phases {:?}; grips {:?}",
            laid.position.x / 1000,
            laid.position.y / 1000,
            laid.position.z / 1000,
            phases(&dir, carry),
            grips_said(&dir, carry)
        );
        assert_eq!(laid.frame.node, ground);
        assert!(y.y.abs() <= 20_000, "it lies, never left leaning: {y:?}");
        assert!(
            (laid.position.x - foot.x).abs() <= 1_000 && (laid.position.z - foot.z).abs() <= 1_000,
            "its foot where it was: {:?}",
            laid.position
        );
        assert_eq!(
            grips_said(&dir, carry).last().map(|g| g.0.clone()),
            Some("souls:released".to_owned())
        );
        drop(served);
        return;
    }
    said(&dir, &served, carry, "souls:raised", 1, 30).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let all = samples(&dir, carry);
    let up = &all[before..];
    checked(up, "raised");
    let stands = moves_of(&dir, frame).last().cloned().expect("stood up");
    let y = dir_of(stands.orientation, Vec3::new(0, M, 0));
    println!(
        "raised: standing at ({}, {}, {}) mm, its length {y:?}; phases {:?}; grips {:?}",
        stands.position.x / 1000,
        stands.position.y / 1000,
        stands.position.z / 1000,
        phases(&dir, carry),
        grips_said(&dir, carry)
    );
    assert_eq!(stands.frame.node, ground);
    assert!(y.y >= M - 200, "it stands: {y:?}");
    assert!(
        (stands.position.x - foot.x).abs() <= 1_000
            && (stands.position.z - foot.z).abs() <= 1_000
            && stands.position.y.abs() <= 2_000,
        "on its foot, where its foot lay: {:?}",
        stands.position
    );
    // Held, never free: its crew's holds are said held, both of them.
    let g = grips_said(&dir, carry);
    assert!(g.contains(&("souls:raise".to_owned(), 2)), "{g:?}");
    assert_eq!(g.last(), Some(&("souls:held".to_owned(), 2)), "{g:?}");
    // #5067 item 2, E209: each holder's two hands on its own end of the frame, in its plane, 1.05 m and 1.35 m above
    // the frame's foot (on the ground): where a standing body holds it upright, not at the foot or overhead.
    let held = effects(&dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == grips::GRIPS)
        .filter(|ev| ev.fields.get(&1) == Some(&carry.to_value()))
        .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
        .next_back()
        .expect("the held word");
    let posts: Vec<i64> = held.holds.iter().map(|h| h.hands[0].x).collect();
    println!("held: {:?}", held.holds);
    // E209: each at its end, in the frame's own plane.
    assert!(
        posts[0] == -posts[1] && posts[0].abs() == spec.half_width,
        "one on each end: {posts:?}"
    );
    for h in &held.holds {
        assert_eq!([h.hands[0].y, h.hands[1].y], grips::HOLD_HANDS, "{h:?}");
        assert_eq!(
            (h.hands[0].x, h.hands[0].z),
            (h.hands[1].x, 0),
            "in its plane: {h:?}"
        );
    }
    // Each holder walks round to beside its end, 0.35 m beyond it (`grips::stance`). The lowering waits for
    // the world to have each one at its stance (within 30 mm, where the world counts it arrived): while the world
    // still carries the lifter there the lowering is refused `raise.way-blocked`, a load race on a busy runner.
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        let feet = stood(&dir);
        let offs: Vec<i128> = held
            .holds
            .iter()
            .map(|h| {
                let st = dir_of(stands.orientation, grips::stance(h).0);
                let p = Vec3::new(stands.position.x + st.x, 0, stands.position.z + st.z);
                let f = feet[&h.body];
                (i128::from(f.x - p.x).pow(2) + i128::from(f.z - p.z).pow(2)).isqrt()
            })
            .collect();
        if offs.iter().all(|o| *o <= 30_000) {
            println!("the holders stand beside its ends, {offs:?} µm off");
            break;
        }
        assert!(Instant::now() < end, "beside its ends: {offs:?} µm off");
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    // And their walks there are over (a holder still walking to its stance has no way to walk the lowering yet, and a
    // lowering asked then is refused `raise.way-blocked`): the holders stand where they stood half a second ago.
    let mut last = stood(&dir);
    loop {
        tokio::time::sleep(Duration::from_millis(500)).await;
        let now = stood(&dir);
        if held
            .holds
            .iter()
            .all(|h| now.get(&h.body) == last.get(&h.body))
        {
            break;
        }
        assert!(Instant::now() < end, "the holders still walking");
        last = now;
    }
    // Lowered again by the same crew: laid down about the same foot, and let go.
    let before = samples(&dir, carry).len();
    // At its last tick there the world may still carry it: refused `raise.way-blocked`, the lowering is asked once more
    // when the lifter's body has moved no more (its stance reached), as an agent would on that refusal.
    let lowered = souls[0].act("part:lower", carry, BTreeMap::new()).await;
    if lowered.as_ref().err().map(String::as_str) == Some("raise.way-blocked") {
        println!(
            "the lowering refused raise.way-blocked while the lifter reached its stance: asked again"
        );
        let lifter = bodies[0];
        let end = Instant::now() + Duration::from_secs(10);
        let mut last = stood(&dir)[&lifter];
        loop {
            tokio::time::sleep(Duration::from_millis(200)).await;
            let now = stood(&dir)[&lifter];
            if now == last {
                break;
            }
            assert!(Instant::now() < end, "the lifter still moving: {now:?}");
            last = now;
        }
        souls[0]
            .act("part:lower", carry, BTreeMap::new())
            .await
            .expect("the lowering begins");
    } else {
        lowered.expect("the lowering begins");
    }
    said(&dir, &served, carry, "souls:lowered", 1, 30).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let all = samples(&dir, carry);
    checked(&all[before..], "lowered");
    let laid = moves_of(&dir, frame).last().cloned().expect("laid down");
    let y = dir_of(laid.orientation, Vec3::new(0, M, 0));
    println!(
        "lowered: lying at ({}, {}, {}) mm, its length {y:?}; phases {:?}; grips {:?}",
        laid.position.x / 1000,
        laid.position.y / 1000,
        laid.position.z / 1000,
        phases(&dir, carry),
        grips_said(&dir, carry)
    );
    assert_eq!(laid.frame.node, ground);
    assert!(y.y.abs() <= 20_000, "it lies: {y:?}");
    assert!(
        (laid.position.x - foot.x).abs() <= 1_000 && (laid.position.z - foot.z).abs() <= 1_000,
        "its foot where it stood: {:?}",
        laid.position
    );
    assert!(
        (laid.position.y - spec.half_thick).abs() <= 2_000,
        "on its face"
    );
    let p = phases(&dir, carry);
    let of = |w: &str| p.iter().position(|x| x == w).unwrap_or(usize::MAX);
    assert!(
        of("souls:raise") < of("souls:raised")
            && of("souls:raised") < of("souls:lower")
            && of("souls:lower") < of("souls:lowered"),
        "the words in order: {p:?}"
    );
    assert_eq!(
        grips_said(&dir, carry).last().map(|g| g.0.clone()),
        Some("souls:released".to_owned())
    );
    // Its crew may leave now.
    for s in souls[..2].iter_mut() {
        s.act("activity:leave", carry, BTreeMap::new())
            .await
            .expect("a leave is accepted once it lies");
    }
    drop(served);
}

/// #5067 (orienting): two Souls carry the loose rack upright lying, then turn it a quarter turn about its middle
/// (`carry:turn`): the world walks both round with it, the load turns a motion sample a tick at most 1.6 degrees a
/// tick, its middle stays put, the world says `souls:carry-track` `souls:turn`, and the carry goes on at its new
/// heading: set down, it lies turned a quarter. A heading of zero is refused by name.
#[tokio::test(flavor = "multi_thread")]
async fn turn_two_souls_turn_a_lying_frame_a_quarter_turn_about_its_middle() {
    let d = scratch("cturn");
    let facts = world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, frame) = (im.nodes["ground"], im.nodes["loose-upright"]);
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((40 + 2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let l = Load::of(&construction("rack_upright.json")).unwrap();
    let at = upright_at();
    let [back, front] = l.places();
    let places = [spot(at, front, false), spot(at, back, false)];
    for (k, p) in places.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls.iter_mut() {
        s.answer().await.expect("walks to its end");
    }
    together(&dir, &bodies, &places, 60).await;
    let offered = souls[0]
        .act(
            "activity:offer",
            ground,
            BTreeMap::from([
                (1, carry_kind(&dir)),
                (2, Value::Text(Name::new(FRONT).unwrap())),
                (3, Value::Array(vec![bodies[1].to_value()])),
            ]),
        )
        .await
        .expect("the carry offered");
    let carry = carry_made(&dir, &offered);
    souls[1]
        .act("activity:accept", carry, BTreeMap::new())
        .await
        .expect("accepts");
    souls[0]
        .act("carry:lift", carry, BTreeMap::from([(1, frame.to_value())]))
        .await
        .expect("lifted, laid flat between them");
    said(&dir, &served, carry, "souls:lifted", 1, 20).await;
    let before = samples(&dir, carry);
    let (p0, q0) = *before.last().unwrap();
    let dir_of = |q: replica::pose::Quat| q.rotate(Vec3::new(M, 0, 0)).unwrap();
    let h0 = dir_of(q0);
    // A heading of nothing is no turn.
    let none = souls[1]
        .act(
            "carry:turn",
            carry,
            BTreeMap::from([(3, point(Vec3::ZERO).remove(&1).unwrap())]),
        )
        .await;
    assert_eq!(none.map(|_| ()), Err("carry-turn-heading".to_owned()));
    // A quarter turn, from east toward north: its heading now turned about +y.
    let want = Vec3::new(h0.z, 0, -h0.x);
    souls[1]
        .act(
            "carry:turn",
            carry,
            BTreeMap::from([(3, point(want).remove(&1).unwrap())]),
        )
        .await
        .expect("the turn begins");
    said(&dir, &served, carry, "souls:turn", 1, 10).await;
    tokio::time::sleep(Duration::from_secs(5)).await;
    let all = samples(&dir, carry);
    let turn = &all[before.len() - 1..];
    let (p1, q1) = *turn.last().unwrap();
    let h1 = dir_of(q1);
    let cos = (i128::from(h1.x) * i128::from(want.x) + i128::from(h1.z) * i128::from(want.z))
        * 1000
        / (i128::from(M)
            * (i128::from(want.x).pow(2) + i128::from(want.z).pow(2))
                .isqrt()
                .max(1));
    let step = turn
        .windows(2)
        .map(|w| {
            let (a, b) = (dir_of(w[0].1), dir_of(w[1].1));
            (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt()
        })
        .max()
        .unwrap_or(0);
    let moved = (i128::from(p1.x - p0.x).pow(2) + i128::from(p1.z - p0.z).pow(2)).isqrt();
    println!(
        "turned: {} samples, heading {h0:?} to {h1:?} ({cos} thousandths of the one asked), at most {step} µm of its \
         direction a tick, its middle {moved} µm off",
        turn.len()
    );
    assert!(cos >= 990, "a quarter turn: {cos}");
    assert!(turn.len() >= 50, "a track, not a step: {}", turn.len());
    assert!(step <= 30_000, "at most about 1.6 degrees a tick: {step}");
    assert!(moved <= 150_000, "about its middle: {moved} µm");
    // The carry goes on at its new heading: set down, it lies turned.
    souls[0]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down");
    tokio::time::sleep(Duration::from_millis(2000)).await;
    let laid = moves_of(&dir, frame).last().cloned().expect("laid");
    assert_eq!(laid.frame.node, ground);
    drop(served);
}

/// #6502 (A1): a turn into a stranger is refused before anything moves, and goes ahead once the stranger has walked
/// away. Two Souls carry the loose rack upright lying; a third, outside the crew, stands on the front carrier's way
/// round the load, half way through a quarter turn. The turn is refused `carry-turn-way-occupied`, naming the
/// stranger, and nothing moves. The stranger walks 5 m off; the same turn, asked again, begins.
#[tokio::test(flavor = "multi_thread")]
async fn turn_a_turn_into_a_stranger_is_refused_then_goes_ahead_once_it_has_left() {
    let d = scratch("cturn-stranger");
    let facts = world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 3);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, frame) = (im.nodes["ground"], im.nodes["loose-upright"]);
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((40 + 2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let l = Load::of(&construction("rack_upright.json")).unwrap();
    let at = upright_at();
    let [back, front] = l.places();
    let places = [spot(at, front, false), spot(at, back, false)];
    for (k, p) in places.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls[..2].iter_mut() {
        s.answer().await.expect("walks to its end");
    }
    together(&dir, &bodies[..2], &places, 60).await;
    let offered = souls[0]
        .act(
            "activity:offer",
            ground,
            BTreeMap::from([
                (1, carry_kind(&dir)),
                (2, Value::Text(Name::new(FRONT).unwrap())),
                (3, Value::Array(vec![bodies[1].to_value()])),
            ]),
        )
        .await
        .expect("the carry offered");
    let carry = carry_made(&dir, &offered);
    souls[1]
        .act("activity:accept", carry, BTreeMap::new())
        .await
        .expect("accepts");
    souls[0]
        .act("carry:lift", carry, BTreeMap::from([(1, frame.to_value())]))
        .await
        .expect("lifted, laid flat between them");
    said(&dir, &served, carry, "souls:lifted", 1, 20).await;
    let (_, q0) = *samples(&dir, carry).last().unwrap();
    let h0 = q0.rotate(Vec3::new(M, 0, 0)).unwrap();
    let want = Vec3::new(h0.z, 0, -h0.x);
    // Half way round the front carrier's arc: from the middle, between where it stands and where the turn takes it.
    let feet = stood(&dir);
    let (f, b) = (feet[&bodies[0]], feet[&bodies[1]]);
    let mid = Vec3::new((f.x + b.x) / 2, 0, (f.z + b.z) / 2);
    let r = (i128::from(f.x - mid.x).pow(2) + i128::from(f.z - mid.z).pow(2)).isqrt();
    let unit = |x: i128, z: i128| {
        let n = (x * x + z * z).isqrt().max(1);
        (x * i128::from(M) / n, z * i128::from(M) / n)
    };
    let u0 = unit(i128::from(f.x - mid.x), i128::from(f.z - mid.z));
    let u1 = unit(i128::from(want.x), i128::from(want.z));
    let half = unit(u0.0 + u1.0, u0.1 + u1.1);
    let on_arc = Vec3::new(
        mid.x + (half.0 * r / i128::from(M)) as i64,
        0,
        mid.z + (half.1 * r / i128::from(M)) as i64,
    );
    souls[2]
        .act("eden:walk", ground, point(on_arc))
        .await
        .expect("the stranger walks onto the arc");
    let off = close_to(&dir, bodies[2], on_arc, 250_000, 30).await;
    assert!(
        off <= 250_000,
        "the stranger stands on the arc: {off} µm off"
    );
    let turn = BTreeMap::from([(3, point(want).remove(&1).unwrap())]);
    still(&dir, &bodies).await;
    let feet_before = stood(&dir);
    let before = samples(&dir, carry);
    let held = *before.last().expect("the load's pose as held");
    let refused = souls[1].act("carry:turn", carry, turn.clone()).await;
    println!("the stranger {off} µm off the arc's middle; the turn: {refused:?}");
    assert_eq!(
        refused.map(|_| ()),
        Err("carry-turn-way-occupied".to_owned()),
        "a turn into a stranger waits for the way to clear"
    );
    tokio::time::sleep(Duration::from_millis(1000)).await;
    // Nothing moved for the refused turn: the load stays where it was held (the carry may say it again, unchanged), and
    // its carriers stand where they stood.
    let after = samples(&dir, carry);
    assert!(
        after[before.len()..].iter().all(|s| *s == held),
        "the load did not move for the refused turn"
    );
    let feet_after = stood(&dir);
    for b in &bodies[..2] {
        assert_eq!(
            feet_after.get(b),
            feet_before.get(b),
            "a carrier did not move for the refused turn"
        );
    }
    // The stranger walks 5 m on, out of the way; the same turn, asked again, begins.
    let away = Vec3::new(
        mid.x + (half.0 * (r + 5 * i128::from(M)) / i128::from(M)) as i64,
        0,
        mid.z + (half.1 * (r + 5 * i128::from(M)) / i128::from(M)) as i64,
    );
    souls[2]
        .act("eden:walk", ground, point(away))
        .await
        .expect("the stranger walks away");
    let gone = close_to(&dir, bodies[2], away, 300_000, 30).await;
    assert!(
        gone <= 300_000,
        "the stranger has walked away: {gone} µm off"
    );
    souls[1]
        .act("carry:turn", carry, turn)
        .await
        .expect("the turn begins once the way is clear");
    said(&dir, &served, carry, "souls:turn", 1, 10).await;
    drop(served);
}

/// #5254: a walk never answers as an arrival short of its goal. A Soul sent to beside the loose frame's edge arrives
/// within 0.4 m. Then two crews of two walk past each other on crossing lanes: each walk that answers done stands within
/// 0.4 m of its goal; any other answers `walk.stopped-short`.
#[tokio::test(flavor = "multi_thread")]
async fn walk_a_walk_short_of_its_goal_says_so_and_two_crews_walk_past_each_other() {
    let d = scratch("cwalk");
    let facts = world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 4);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let ground = im.nodes["ground"];
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((40 + 2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let l = Load::of(&construction("rack_upright.json")).unwrap();
    let at = upright_at();
    let off = |b: Id, p: Vec3| {
        let f = stood(&dir)[&b];
        (i128::from(f.x - p.x).pow(2) + i128::from(f.z - p.z).pow(2)).isqrt() as i64
    };
    // Beside its edge: arrives.
    let edge = spot(at, l.half_width + 350_000, false);
    souls[0]
        .act("eden:walk", ground, point(edge))
        .await
        .expect("arrives beside its edge");
    assert!(
        off(bodies[0], edge) <= 400_000,
        "within 0.4 m: {}",
        off(bodies[0], edge)
    );
    // Two pairs on crossing lanes, 8 m each, meeting halfway.
    let c = Vec3::new(44 * M, 0, -24 * M);
    let goals = [
        Vec3::new(c.x - 4 * M, 0, c.z - 300_000),
        Vec3::new(c.x - 4 * M, 0, c.z + 300_000),
        Vec3::new(c.x + 4 * M, 0, c.z - 300_000),
        Vec3::new(c.x + 4 * M, 0, c.z + 300_000),
    ];
    let starts = [goals[2], goals[3], goals[0], goals[1]];
    for (k, p) in starts.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls.iter_mut() {
        let _ = s.answer().await;
    }
    for (k, p) in goals.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for (k, s) in souls.iter_mut().enumerate() {
        let got = s.answer().await;
        let gap = off(bodies[k], goals[k]);
        println!(
            "crossing walker {k}: {got:?}, {} mm off its goal",
            gap / 1000
        );
        // #5254: each arrives within 0.4 m, the others' bodies having moved off (its walk sent again meanwhile).
        assert!(got.is_ok(), "crossing walker {k} arrives: {got:?}");
        assert!(gap <= 400_000, "done within 0.4 m: {gap} µm");
    }
    drop(served);
}

/// An entry's opposed lying grips do not replace its real standing edge contacts.
#[tokio::test(flavor = "multi_thread")]
async fn authored_side_pair_still_takes_and_carries_the_part_standing() {
    let d = scratch("standing-side-pair");
    let facts = world(&d);
    let mut entry = construction("rack_upright.json");
    let json::Value::Obj(fields) = &mut entry else {
        panic!("entry");
    };
    let (_, json::Value::Obj(points)) = fields.iter_mut().find(|(k, _)| k == "points").unwrap()
    else {
        panic!("points");
    };
    for (name, point) in points {
        let x = match name.as_str() {
            "grip_low" => -500,
            "grip_high" => 500,
            _ => continue,
        };
        let json::Value::Obj(fields) = point else {
            panic!("grip")
        };
        let (_, json::Value::Arr(at)) = fields.iter_mut().find(|(k, _)| k == "at_mm").unwrap()
        else {
            panic!("grip position");
        };
        at[0] = json::Value::Int(x);
    }
    let entry_grips = grips::grips_of(&entry).unwrap();
    assert!(
        Load::of(&entry)
            .unwrap()
            .has_side_pair(&entry_grips)
            .unwrap()
    );
    std::fs::write(d.join("entries/rack_upright.json"), entry.to_json()).unwrap();

    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (36, -18), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, stock) = (im.nodes["ground"], im.nodes["loose-upright"]);
    let at = upright_at();
    let (url, tokens) = gateway(&socket, &ids).await;
    let lineage = im.nodes["world"].scope();
    let mut souls = [
        Soul::connect(&url, ids[0], lineage, &tokens[0]).await,
        Soul::connect(&url, ids[1], lineage, &tokens[1]).await,
    ];
    for (k, soul) in souls.iter_mut().enumerate() {
        soul.act(
            "eden:walk",
            ground,
            point(Vec3::new((36 + 2 * k as i64) * M, 0, -18 * M)),
        )
        .await
        .unwrap();
    }
    let bodies = [body_of(&dir, ids[0]), body_of(&dir, ids[1])];
    let stations = [950_000, -950_000].map(|x| Vec3::new(at.x + x, 0, at.z));
    let carry = super::grips::crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &stations).await;
    still(&dir, &bodies).await;
    souls[0]
        .act("part:take", carry, BTreeMap::from([(1, stock.to_value())]))
        .await
        .expect("ordinary standing take");
    let grips = super::grips::word_that(&dir, carry, "standing edge contacts", |h| {
        h.phase == grips::LIFT
    })
    .await;
    assert_eq!(grips.load, stock);
    assert_eq!(grips.holds.len(), 2);
    for (body, sign) in bodies.into_iter().zip([1, -1]) {
        let hold = grips.of(body).unwrap();
        assert_eq!(hold.hands.map(|p| p.y), [900_000, 1_200_000]);
        assert!(
            hold.hands
                .iter()
                .all(|p| (p.x - sign * 609_500).abs() < 5_000)
        );
        assert_eq!(hold.hands[0].z, hold.hands[1].z);
        assert!(
            hold.hands
                .iter()
                .all(|p| p.z.abs() <= Load::of(&entry).unwrap().half.z),
            "{hold:?}"
        );
        assert!(!worldd::assembly::authored_hands(&entry_grips, hold));
    }
    said(&dir, &served, carry, "souls:lifted", 1, 15).await;
    let transfers = moves_of(&dir, stock);
    let &[rider] = transfers.as_slice() else {
        panic!("one pickup transfer");
    };
    assert_eq!(rider.frame.node, carry);
    let (node, turn) = *samples(&dir, carry).last().unwrap();
    assert_eq!(node.y, sim::activity::carry::STAND_LIFT);
    assert_eq!(
        turn.then(rider.orientation)
            .unwrap()
            .rotate(Vec3::new(0, M, 0))
            .unwrap(),
        Vec3::new(0, M, 0),
        "the load remains standing"
    );
    let feet = stood(&dir);
    let ahead = bodies.map(|body| feet[&body].plus(Vec3::new(1_500_000, 0, 0)).unwrap());
    souls[0]
        .act("eden:walk", ground, point(ahead[0]))
        .await
        .expect("front leads the standing load");
    together(&dir, &bodies, &ahead, 3).await;
    let (moved, _) = *samples(&dir, carry).last().unwrap();
    assert!(moved.x >= node.x + M, "actual carried load moved");
}
