//! #5580 on a served world, by Souls' own intents through a real gateway: a crew place is within reach of its grip,
//! for every carryable kind in the library (`content/kinds`, each a load by `Load::of`), and whichever end goes to the
//! place a refused take gives it, the take is admitted from there.
//!
//! N2's test world with, on its square, one of each such kind as a creator places it (one whose length is its height
//! laid flat along +x, its foot at its spot), and two more rack beams for T7c's r14 case.

use super::grips::{crew_at, said};
use super::lying::walk_all;
use super::*;

/// Every carryable kind in the library: its entry's file, its kind, and its entry.
fn library() -> Vec<(PathBuf, String, json::Value)> {
    fn files(d: &Path, out: &mut Vec<PathBuf>) {
        for f in std::fs::read_dir(d).unwrap() {
            let p = f.unwrap().path();
            if p.is_dir() {
                files(&p, out);
            } else if p.extension().is_some_and(|x| x == "json") {
                out.push(p);
            }
        }
    }
    let mut all = Vec::new();
    files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds"),
        &mut all,
    );
    all.sort();
    all.into_iter()
        .filter_map(|p| {
            let e = json::parse(&std::fs::read_to_string(&p).ok()?).ok()?;
            Load::of(&e).ok()?;
            let kind = e.get("kind").and_then(json::Value::str)?.to_owned();
            Some((p, kind, e))
        })
        .collect()
}

/// The id the served world (its log) gave the thing of `kind` on `ground` nearest `at`: the import's own ids differ
/// once a kind brings nodes of its own (the 12 ft frame's ladder, #5284).
fn placed(dir: &Path, ground: Id, kind: &str, at: Vec3) -> Id {
    in_log(dir, |es| {
        es.iter()
            .filter_map(|e| match &e.body {
                Body::Changes(cs) => Some(cs),
                _ => None,
            })
            .flatten()
            .filter_map(|c| match &c.change {
                Change::Create {
                    node,
                    kind: k,
                    pose,
                    ..
                } if plain(k.as_str()) == kind && pose.frame.node == ground => {
                    let p = pose.position;
                    Some((
                        i128::from(p.x - at.x).pow(2) + i128::from(p.z - at.z).pow(2),
                        *node,
                    ))
                }
                _ => None,
            })
            .min()
            .map(|(_, n)| n)
    })
}

/// Waits until each of `bodies` stands within 20 mm of its place, at most 2 s each (a walk may end within 50 mm of it,
/// and is under way until then): how far each stood then, µm.
async fn settled(dir: &Path, bodies: &[Id], places: &[Vec3]) -> Vec<i64> {
    let mut off = Vec::new();
    for (b, p) in bodies.iter().zip(places) {
        off.push(close_to(dir, *b, *p, 20_000, 2).await);
    }
    off
}

/// Where the `k`-th kind lies on N2's square: its foot or its middle, four to a row, 14 m apart, rows 12 m apart.
fn spot_of(k: usize) -> Vec3 {
    let (col, row) = ((k % 4) as i64, (k / 4) as i64);
    Vec3::new((col * 14 - 24) * M, 0, (row * 12 - 26) * M)
}

/// The two rack beams for r14, along z.
fn r14_at() -> [Vec3; 2] {
    [-24, -10].map(|x| Vec3::new(x * M, 0, 24 * M))
}

/// [`world`] with every carryable kind's entry, one of each placed at [`spot_of`] (laid flat when its length is its
/// height) and a rack beam at each of [`r14_at`].
fn library_world(d: &Path) -> String {
    let mut f = json::parse(&world(d)).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let kinds = library();
    for (p, _, _) in &kinds {
        std::fs::copy(p, d.join("entries").join(p.file_name().unwrap())).unwrap();
    }
    let reference = |kind: &str| format!("p5580-{}@1", plain(kind).replace('_', "-"));
    let mut things = Vec::new();
    for (n, at) in r14_at().into_iter().enumerate() {
        let id = format!("r14-beam-{n}");
        things.push((id, reference("mars:rack_beam"), at, 0, false));
    }
    for (k, (_, kind, e)) in kinds.iter().enumerate() {
        let b = e
            .get("geometry")
            .and_then(|g| g.get("bounds_mm"))
            .and_then(json::Value::arr)
            .unwrap();
        let side = |i: usize| match b[i] {
            json::Value::Int(n) => n as i64,
            _ => 0,
        };
        let upright = side(1) > side(0) && side(1) > side(2);
        let y = if upright { side(2) / 2 } else { 0 };
        things.push((
            format!("p5580-{}", plain(kind)),
            reference(kind),
            spot_of(k),
            y,
            upright,
        ));
    }
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (_, kind, _) in &kinds {
                    let r = reference(kind);
                    let hash = replica::encode::to_hex(&replica::ids::sha256(
                        format!("souls/testworld/{r}").as_bytes(),
                    ));
                    a.push(json::Value::Obj(vec![
                        ("ref".into(), json::Value::s(&r)),
                        ("hash".into(), json::Value::s(&hash)),
                        ("name".into(), json::Value::s(kind)),
                        ("form".into(), json::Value::s("point")),
                    ]));
                }
            }
            ("things", json::Value::Arr(a)) => {
                for (id, r, at, y, lying) in &things {
                    let mut t = vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(r)),
                        ("ref".into(), json::Value::s(r)),
                        ("parent".into(), json::Value::Null),
                        (
                            "pose".into(),
                            json::Value::Arr([at.x / 1000, *y, at.z / 1000, 0].map(num).to_vec()),
                        ),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ];
                    if *lying {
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

/// The place `[along, across]` (the load's frame, from its middle) of a load whose middle is `mid`, lying along `axis`
/// on the plan (its + end that way).
fn at_place(mid: Vec3, axis: [i64; 2], place: [i64; 2]) -> Vec3 {
    let o = worldd::engine::on_plan(place, axis);
    Vec3::new(mid.x + o[0], 0, mid.z + o[1])
}

/// Every carryable kind in the library, lying on the open ground as a creator places it, is taken (a part, with
/// `part:take`) or lifted (`carry:lift`) by a crew of its own size, each carrier at the place the world gives it
/// (`Load::places`, `Load::side_places`): within reach of its grip, so admitted, and set down. Then
/// T7c's r14: a rack beam's front stands 0.25 m beyond its place and its back 0.2 m beyond its own, so the crew,
/// holding the beam between them, leaves the front out of its reach: the take is refused `part.grip-out-of-reach`,
/// naming the front at its own place, or the back at its own. The front walks there, its walk ending within 50 mm of
/// it, and the take is admitted; on a second beam the back walks instead, and it is.
#[tokio::test(flavor = "multi_thread")]
async fn every_carryable_kind_is_taken_from_its_places_and_either_end_takes_from_the_place_it_is_named()
{
    let d = scratch("p5580");
    let facts = library_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, 0), &socket, 4);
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
            point(Vec3::new((2 * j as i64) * M, 0, 0)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let mut taken = Vec::new();
    for (k, (_, kind, e)) in library().iter().enumerate() {
        let l = Load::of(e).unwrap();
        let thing = placed(&dir, ground, plain(kind), spot_of(k));
        // Its long axis on the plan and its middle: laid flat, along +x from its foot; else its own longest side.
        let b = l.half;
        let (axis, mid) = if b.y > b.x && b.y > b.z {
            (
                [1, 0],
                Vec3::new(spot_of(k).x + l.half_length, 0, spot_of(k).z),
            )
        } else if b.x >= b.z {
            ([1, 0], spot_of(k))
        } else {
            ([0, 1], spot_of(k))
        };
        let [back, front] = l.places();
        let crew = l.crew as usize;
        let mut places = vec![
            at_place(mid, axis, [front, 0]),
            at_place(mid, axis, [back, 0]),
        ];
        for side in l.side_places().into_iter().take(crew - 2) {
            places.push(at_place(mid, axis, side));
        }
        let who: Vec<usize> = (0..crew).collect();
        let carry = crew_at(&mut souls, &dir, ground, &bodies, &who, &places).await;
        let off = settled(&dir, &bodies[..crew], &places).await;
        // How far the front and the back ended beyond their places along the load, and aside of them.
        let at = stood(&dir);
        let ended: Vec<[i64; 2]> = [1, -1]
            .iter()
            .enumerate()
            .map(|(n, out)| {
                let (p, q) = (at[&bodies[n]], places[n]);
                let (x, z) = (p.x - q.x, p.z - q.z);
                [
                    out * (x * axis[0] + z * axis[1]),
                    z * axis[0] - x * axis[1],
                ]
            })
            .collect();
        let target = BTreeMap::from([(1, thing.to_value())]);
        let verb = match souls[0].act_why("part:take", carry, target.clone()).await {
            Ok(()) => "part:take",
            Err((name, _)) if name == "part.not-a-part" => {
                let got = souls[0].act_why("carry:lift", carry, target).await;
                said(&served);
                got.unwrap_or_else(|r| {
                    panic!("{kind} lifted from its places, {off:?} µm off: {r:?}")
                });
                "carry:lift"
            }
            Err(r) => {
                said(&served);
                panic!("{kind} taken from its places, {off:?} µm off: {r:?}")
            }
        };
        println!(
            "{kind}: {verb} from its places {back} µm and {front} µm, a crew of {crew}, {off:?} µm off; the front and \
             the back [beyond, aside] {ended:?} µm"
        );
        taken.push(kind.clone());
        souls[1]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .expect("set down");
        for s in souls.iter_mut().take(crew) {
            s.act("activity:leave", carry, BTreeMap::new())
                .await
                .expect("a leave is always accepted");
        }
    }
    assert!(
        taken.len() >= 16,
        "the library's carryable kinds: {taken:?}"
    );

    // r14: each beam along z, its front north; on the first the front walks, on the second the back.
    let l = Load::of(&construction("rack_beam.json")).unwrap();
    let [back, front] = l.places();
    for (walks, at) in r14_at().into_iter().enumerate() {
        let beam = placed(&dir, ground, "mars:rack_beam", at);
        let (f, k) = (
            at_place(at, [0, 1], [front + 250_000, -30_000]),
            at_place(at, [0, 1], [back - 200_000, 0]),
        );
        let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &[f, k]).await;
        let off = settled(&dir, &bodies[..2], &[f, k]).await;
        let target = BTreeMap::from([(1, beam.to_value())]);
        let got = souls[0].act_why("part:take", carry, target.clone()).await;
        said(&served);
        println!("r14, {off:?} µm off the offsets: {got:?}");
        let (name, detail) = got.expect_err("the front out of reach");
        assert_eq!(name, "part.grip-out-of-reach");
        assert!(detail.starts_with("the front stands "), "{detail}");
        // The front's own place first, then the back's, both 0.34 m beyond the beam's ends, in whole millimetres.
        let own = [front, back].map(|p| at_place(at, [0, 1], [p, 0]));
        let mm = |v: Vec3| format!("stand at ({}, {}) mm", v.x / 1000, v.z / 1000);
        let words = format!("next: {}; or the back {}", mm(own[0]), mm(own[1]));
        assert!(detail.ends_with(&words), "{detail}, not {words}");
        walk_all(&mut souls, &dir, ground, &bodies, &[walks], &[own[walks]]).await;
        let off = settled(&dir, &bodies[walks..=walks], &[own[walks]]).await[0];
        println!("r14: carrier {walks} ended its walk {off} µm from its place");
        assert!(off <= 50_000, "its walk ended {off} µm from its place");
        souls[0]
            .act_why("part:take", carry, target)
            .await
            .unwrap_or_else(|r| panic!("r14: taken once carrier {walks} walked there: {r:?}"));
        souls[1]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .expect("set down");
        for s in souls.iter_mut().take(2) {
            s.act("activity:leave", carry, BTreeMap::new())
                .await
                .expect("a leave is always accepted");
        }
    }
    drop(served);
}
