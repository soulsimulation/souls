//! E202 (#5424) on a served world, by Souls' own intents through a real gateway: a lying long part is taken from off its
//! ends, and a side carrier holds the grip it stands beside.
//!
//! N2's test world with, on its square, a 2.4 m rack frame and a 12 ft rack frame lying along x (as a creator's place
//! leaves them, E103 D1) and a generator along z.

use super::grips::{by_body, crew_at, said, word_that};
use super::*;
use sim::activity::carry::grips::{self, Holds};

/// The 2.4 m frame's foot, the 12 ft frame's foot and the generator's middle, on N2's square.
fn frame_at() -> Vec3 {
    Vec3::new(-4 * M, 0, -24 * M)
}
fn tall_at() -> Vec3 {
    Vec3::new(-4 * M, 0, -29 * M)
}
fn generator_at() -> Vec3 {
    Vec3::new(10 * M, 0, -26 * M)
}

/// [`world`] with the two frames lying along +x, their faces up (each 38 mm above the ground at its origin, its foot,
/// so its lowest side is on it), and the generator.
fn lying_world(d: &Path) -> String {
    let mut f = json::parse(&world(d)).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let refs = [
        ("e202-rack-upright-12ft@1", "mars:rack_upright_12ft"),
        ("e202-generator@1", "mars:generator"),
    ];
    let things = [
        (
            "lying-frame",
            "testworld-rack-upright@1",
            frame_at(),
            38,
            true,
        ),
        (
            "lying-tall-frame",
            "e202-rack-upright-12ft@1",
            tall_at(),
            38,
            true,
        ),
        (
            "e202-generator",
            "e202-generator@1",
            generator_at(),
            0,
            false,
        ),
    ];
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name) in refs {
                    let hash = replica::encode::to_hex(&replica::ids::sha256(
                        format!("souls/testworld/{r}").as_bytes(),
                    ));
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(r)),
                        ("hash".into(), json::Value::s(&hash)),
                        ("name".into(), json::Value::s(name)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) => {
                for (id, r, at, y, lying) in things {
                    let mut t = vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(r)),
                        ("ref".into(), json::Value::s(r)),
                        ("parent".into(), json::Value::Null),
                        (
                            "pose".into(),
                            json::Value::Arr([at.x / 1000, y, at.z / 1000, 0].map(num).to_vec()),
                        ),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ];
                    if lying {
                        t.push(("lying".into(), json::Value::Bool(true)));
                    }
                    a.push(json::Value::Obj(t));
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

impl Soul {
    /// [`Soul::act`], a refusal's reason with its detail (the answer's field 8).
    async fn act_why(
        &mut self,
        verb: &str,
        target: Id,
        parameters: BTreeMap<u64, Value>,
    ) -> Result<(), (String, String)> {
        self.send(verb, target, parameters).await;
        loop {
            let Value::Map(f) = next(&mut self.ws).await else {
                continue;
            };
            let Some(Value::Map(a)) = f.get(&2) else {
                continue;
            };
            if a.get(&2) != Some(&Value::Uint(self.sequence)) {
                continue;
            }
            let text = |k| match a.get(&k) {
                Some(Value::Text(t)) => t.as_str().to_owned(),
                Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                _ => String::new(),
            };
            match a.get(&3) {
                Some(Value::Uint(1)) => return Ok(()),
                Some(Value::Uint(2)) => return Err((text(4), text(8))),
                _ => continue,
            }
        }
    }
}

/// The place a refusal ends with, `; next: stand at (x, z) mm`, on the ground's plan (µm).
fn next_place(detail: &str) -> Vec3 {
    let (_, rest) = detail
        .rsplit_once("next: stand at (")
        .unwrap_or_else(|| panic!("a place to stand: {detail}"));
    let (xz, _) = rest.split_once(')').expect("(x, z)");
    let (x, z) = xz.split_once(", ").expect("x, z");
    Vec3::new(
        x.parse::<i64>().unwrap() * 1000,
        0,
        z.parse::<i64>().unwrap() * 1000,
    )
}

/// Walks each of `souls` (by index) to its place, and waits until all stand there.
async fn walk_all(
    souls: &mut [Soul],
    dir: &Path,
    ground: Id,
    bodies: &[Id],
    who: &[usize],
    to: &[Vec3],
) {
    for (k, p) in who.iter().zip(to) {
        souls[*k].send("eden:walk", ground, point(*p)).await;
    }
    for k in who {
        souls[*k].answer().await.expect("walks to its place");
    }
    let b: Vec<Id> = who.iter().map(|k| bodies[*k]).collect();
    together(dir, &b, to, 60).await;
}

/// E202.1: two Souls take a lying 2.4 m frame and a lying 12 ft frame off the open ground with `part:take`, each
/// standing at the place its entry gives off its own end (`Load::places`: the 2.4 m frame's front 1.338 m from its
/// middle toward its top, its back 1.294 m toward its foot; the 12 ft frame's 1.904 m each way), never on the frame,
/// and carry each 4 m east and set it down there. First the 12 ft frame is asked of from 1 m beyond those places: the
/// take is refused `part.grip-out-of-reach`, naming the grip and where to stand, and nothing moves.
#[tokio::test(flavor = "multi_thread")]
async fn e202_two_take_a_lying_frame_and_a_lying_12_ft_frame_from_off_their_ends_and_carry_them() {
    let d = scratch("e202l");
    let facts = lying_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 2);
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
            point(Vec3::new((2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let cases = [
        (
            "the 2.4 m frame",
            im.nodes["lying-frame"],
            frame_at(),
            "rack_upright.json",
            [-1_294_000, 1_338_000],
        ),
        (
            "the 12 ft frame",
            im.nodes["lying-tall-frame"],
            tall_at(),
            "rack_upright_12ft.json",
            [-1_904_000, 1_904_000],
        ),
    ];
    for (what, frame, foot, file, places) in cases {
        let l = Load::of(&construction(file)).unwrap();
        assert_eq!(l.places(), places, "{what}: its places");
        // Lying along +x, its top east: its middle half its length east of its foot.
        let mid = Vec3::new(foot.x + l.half_length, 0, foot.z);
        let at = |along: i64| Vec3::new(mid.x + along, 0, mid.z);
        let [back, front] = places;
        let carry = if what == "the 12 ft frame" {
            let far = [at(front + M), at(back - M)];
            let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &far).await;
            let got = souls[0]
                .act_why("part:take", carry, BTreeMap::from([(1, frame.to_value())]))
                .await;
            said(&served);
            println!("{what}, taken from 1 m beyond its places: {got:?}");
            let (name, detail) = got.expect_err("out of reach");
            assert_eq!(name, "part.grip-out-of-reach");
            assert!(
                detail.contains("grip_high") || detail.contains("grip_low"),
                "names its grip: {detail}"
            );
            let to = next_place(&detail);
            assert!(
                (to.x - at(front).x).abs() <= 2_000 || (to.x - at(back).x).abs() <= 2_000,
                "the place to stand is one of its places: {detail}"
            );
            assert!(moves_of(&dir, frame).is_empty(), "{what} did not move");
            walk_all(
                &mut souls,
                &dir,
                ground,
                &bodies,
                &[0, 1],
                &[at(front), at(back)],
            )
            .await;
            carry
        } else {
            crew_at(
                &mut souls,
                &dir,
                ground,
                &bodies,
                &[0, 1],
                &[at(front), at(back)],
            )
            .await
        };
        for p in [at(front), at(back)] {
            assert!(
                (p.x - mid.x).abs() > l.half_length,
                "{what}: its carriers stand off its ends"
            );
        }
        souls[0]
            .act_why("part:take", carry, BTreeMap::from([(1, frame.to_value())]))
            .await
            .unwrap_or_else(|r| panic!("{what} taken from off its ends: {r:?}"));
        let h = word_that(&dir, carry, what, |h| h.phase == grips::CARRY).await;
        println!("{what} taken: {:?}", by_body(&h));
        assert_eq!(h.holds.len(), 2, "{what}: each carrier holds a grip");
        // Carried 4 m east, the front leading, and set down there.
        let east = |p: Vec3| Vec3::new(p.x + 4 * M, 0, p.z);
        souls[0]
            .send("eden:walk", ground, point(east(at(front))))
            .await;
        souls[1]
            .send("eden:walk", ground, point(east(at(back))))
            .await;
        souls[0].answer().await.expect("the front carries it 4 m");
        souls[1].answer().await.expect("the back carries it 4 m");
        souls[1]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .expect("set down");
        let down = *moves_of(&dir, frame).last().expect("set down");
        let m = down.orientation.rotate(l.middle).unwrap();
        let middle = Vec3::new(down.position.x + m.x, 0, down.position.z + m.z);
        println!("{what} set down, its middle at {middle:?}, from {mid:?}");
        assert!(
            (middle.x - mid.x - 4 * M).abs() < 600_000 && (middle.z - mid.z).abs() < 600_000,
            "{what}: carried 4 m east: {middle:?}"
        );
        for s in souls.iter_mut() {
            s.act("activity:leave", carry, BTreeMap::new())
                .await
                .expect("a leave is always accepted");
        }
    }
    drop(served);
}

/// E202.2: four Souls lift the generator (`carry_crew` 4), its front opening the lift from the load's own − end (so it
/// is lifted the other way round) and its sides joining in the other order: the first to join stands beside `grip_2`,
/// the second beside `grip_3`. The first side stands 1.3 m off the generator's edge at first: the lift is refused
/// `carry-grip-out-of-reach`, naming `grip_2` and where to stand; it walks there and the lift is admitted, each side
/// holding the grip it stands beside (by the old rule, the first to join held the grip nearest the carry's back,
/// `grip_3`, 1.03 m from it).
#[tokio::test(flavor = "multi_thread")]
async fn e202_a_side_holds_the_grip_it_stands_beside_whichever_end_the_lift_is_opened_from() {
    let d = scratch("e202g");
    let facts = lying_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 4);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    // The generator by its kind (its own key names the floor on its top, its walkable deck).
    let ground = im.nodes["ground"];
    let kind_of = |id: Id| {
        let t = &im.tree;
        t.handle(id).and_then(|h| t.node(h)).map(|n| (plain(n.kind().as_str()).to_owned(), n.parent()))
    };
    let generator = im
        .nodes
        .values()
        .copied()
        .find(|id| kind_of(*id).is_some_and(|(k, _)| k == "mars:generator"))
        .unwrap_or_else(|| panic!("no generator: its key names {:?}", kind_of(im.nodes["e202-generator"])));
    println!(
        "generator {} {:?}; its key {} {:?}",
        replica::world_model::show(generator),
        kind_of(generator),
        replica::world_model::show(im.nodes["e202-generator"]),
        kind_of(im.nodes["e202-generator"])
    );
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
            point(Vec3::new((2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let l = Load::of(&construction("generator.json")).unwrap();
    let g = generator_at();
    let at = |x: i64, z: i64| Vec3::new(g.x + x, 0, g.z + z);
    let [back, front] = l.places();
    let off = l.half_width + sim::activity::carry::SIDE_REACH;
    // The front at its own − end (−z), the back at its + end; the first side beside grip_2 (z −0.45 m) but 0.8 m too
    // far out, the second beside grip_3 (z +0.45 m) on the other side.
    let places = [
        at(0, back),
        at(0, front),
        at(off + 800_000, -450_000),
        at(-off, 450_000),
    ];
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1, 2, 3], &places).await;
    let lift = BTreeMap::from([(1, generator.to_value())]);
    let got = souls[0].act_why("carry:lift", carry, lift.clone()).await;
    said(&served);
    println!("lifted with the first side 1.3 m off its edge: {got:?}");
    let (name, detail) = got.expect_err("the first side out of reach");
    assert_eq!(name, "carry-grip-out-of-reach");
    assert!(detail.contains("grip_2"), "names its grip: {detail}");
    let to = next_place(&detail);
    let want = at(off, -450_000);
    assert!(
        (to.x - want.x).abs() <= 2_000 && (to.z - want.z).abs() <= 2_000,
        "the place beside grip_2: {to:?}, not {want:?}: {detail}"
    );
    assert!(moves_of(&dir, generator).is_empty(), "nothing moved");
    walk_all(&mut souls, &dir, ground, &bodies, &[2], &[to]).await;
    souls[0]
        .act_why("carry:lift", carry, lift)
        .await
        .unwrap_or_else(|r| panic!("lifted once the side stands beside its grip: {r:?}"));
    let h: Holds = word_that(&dir, carry, "lifted", |h| h.phase == grips::CARRY).await;
    let held = by_body(&h);
    println!("the generator lifted: {held:?}");
    let show = |k: usize| replica::world_model::show(bodies[k]);
    assert_eq!(held[&show(0)], "grip_1", "the front at its own − end");
    assert_eq!(held[&show(1)], "grip_4", "the back at its own + end");
    assert_eq!(
        held[&show(2)],
        "grip_2",
        "the first side holds the grip it stands beside"
    );
    assert_eq!(held[&show(3)], "grip_3", "the second side too");
    souls[1]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down");
    drop(served);
}
