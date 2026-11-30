//! #5067 items 1 and 3 on a served world, by Souls' own intents through a real gateway: who holds which grip is kept on
//! the carry's node and said to its audience (`souls:carry-grips`), by the carry's own rule; a side carrier who leaves
//! takes only its own hold away; a restart mid-carry finds the holds in the log and the crew still holding (#5581); and
//! a crew's part is never moved on a seating's track out of a carrier's reach of its grip (`part.grip-out-of-reach`).
//!
//! N2's test world with, on its square, a timber rail (the shade's) and a timber bundle (the loading spot's) lying along
//! z, and the yard's rack beams.

use super::*;
use sim::activity::carry::grips::{self, Holds};

/// The timber rail's and the bundle's middles: on N2's square, lying along z.
pub(super) fn rail_at() -> Vec3 {
    Vec3::new(0, 0, -10 * M)
}
fn bundle_at() -> Vec3 {
    Vec3::new(-12 * M, 0, -10 * M)
}

/// [`world`] with the shade's and the loading spot's kinds, a timber rail at [`rail_at`] and a timber bundle at
/// [`bundle_at`].
pub(super) fn grips_world(d: &Path) -> String {
    let facts = world(d);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
    for f in std::fs::read_dir(&root).unwrap() {
        let p = f.unwrap().path();
        if p.extension().is_some_and(|x| x == "json") {
            std::fs::copy(&p, d.join("entries").join(p.file_name().unwrap())).unwrap();
        }
    }
    let mut f = json::parse(&facts).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    let refs = [
        (
            "testworld-timber-rail@1",
            "mars:timber_rail",
            "timber-rail",
            rail_at(),
        ),
        (
            "testworld-timber-bundle@1",
            "mars:timber_bundle",
            "timber-bundle",
            bundle_at(),
        ),
    ];
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => {
                for (r, name, _, _) in refs {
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
                for (r, _, id, at) in refs {
                    a.push(json::Value::Obj(vec![
                        ("id".into(), json::Value::s(id)),
                        ("def".into(), json::Value::s(r)),
                        ("ref".into(), json::Value::s(r)),
                        ("parent".into(), json::Value::Null),
                        (
                            "pose".into(),
                            json::Value::Arr([at.x / 1000, 0, at.z / 1000, 0].map(num).to_vec()),
                        ),
                        ("scale_ppm".into(), num(1_000_000)),
                        ("name".into(), json::Value::s(id)),
                    ]));
                }
            }
            _ => {}
        }
    }
    f.to_json()
}

/// Every `souls:carry-grips` word the log holds for `activity`, in order.
fn words(dir: &Path, activity: Id) -> Vec<Holds> {
    effects(dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| ev.name.as_str() == grips::GRIPS)
        .filter(|ev| {
            ev.fields
                .get(&1)
                .and_then(|v| replica::effects::read_id(v).ok())
                == Some(activity)
        })
        .filter_map(|ev| Holds::read(&Value::Map(ev.fields.clone())))
        .collect()
}

/// `activity`'s holds as its node's field last had them in the log (the state a page reads), or none.
pub(super) fn field(dir: &Path, activity: Id) -> Option<Holds> {
    effects(dir)
        .iter()
        .filter_map(|e| match &e.body {
            Body::Changes(cs) => Some(cs),
            _ => None,
        })
        .flatten()
        .filter_map(|c| match &c.change {
            Change::Set {
                node, field, to, ..
            } if *node == activity && *field == grips::F_GRIPS => Some(to.clone()),
            _ => None,
        })
        .next_back()
        .and_then(|v| Holds::read(&v))
}

/// The grips `holds` name, by body.
pub(super) fn by_body(h: &Holds) -> BTreeMap<String, String> {
    h.holds
        .iter()
        .map(|h| (replica::world_model::show(h.body), h.grip.clone()))
        .collect()
}

/// Where a crew of `n` stands at a load whose middle is `at`, lying along z, its front north: the front and the back
/// at its ends, its sides at their places ([`Load::side_places`]), in join order.
pub(super) fn places_north(at: Vec3, load: &Load, n: usize) -> Vec<Vec3> {
    let [back, front] = load.places();
    let mut p = vec![spot(at, front, true), spot(at, back, true)];
    for side in load.side_places().iter().take(n - 2) {
        let o = worldd::engine::on_plan(*side, [0, M]);
        p.push(Vec3::new(at.x + o[0], 0, at.z + o[1]));
    }
    p
}

/// The crew of `crew` (indices into `souls`) walked to `places` and made a carry: the first offers in front, the rest
/// accept in turn (the back, then its sides in join order).
pub(super) async fn crew_at(
    souls: &mut [Soul],
    dir: &Path,
    ground: Id,
    bodies: &[Id],
    crew: &[usize],
    places: &[Vec3],
) -> Id {
    for (k, p) in crew.iter().zip(places) {
        souls[*k].send("eden:walk", ground, point(*p)).await;
    }
    for k in crew {
        souls[*k].answer().await.expect("walks to its place");
    }
    let members: Vec<Id> = crew.iter().map(|k| bodies[*k]).collect();
    together(dir, &members, places, 60).await;
    let asked = members[1..].iter().map(|b| b.to_value()).collect();
    let offered = souls[crew[0]]
        .act(
            "activity:offer",
            ground,
            BTreeMap::from([
                (1, carry_kind(dir)),
                (2, Value::Text(Name::new(FRONT).unwrap())),
                (3, Value::Array(asked)),
            ]),
        )
        .await
        .expect("offered");
    let carry = carry_made(dir, &offered);
    for k in &crew[1..] {
        souls[*k]
            .act("activity:accept", carry, BTreeMap::new())
            .await
            .expect("accepts");
    }
    carry
}

/// Prints what the served world has said on its own lines so far about grips, refusals and entries not written.
pub(super) fn said(served: &Served) {
    while let Ok(l) = served.lines.try_recv() {
        if l.contains("grip") || l.contains("not written") || l.contains("refus") {
            println!("served: {l}");
        }
    }
}

/// The last word for `carry` within 20 s that `ok` takes.
pub(super) async fn word_that(
    dir: &Path,
    carry: Id,
    what: &str,
    ok: impl Fn(&Holds) -> bool,
) -> Holds {
    let end = Instant::now() + Duration::from_secs(20);
    loop {
        if let Some(h) = words(dir, carry).into_iter().rev().find(|h| ok(h)) {
            return h;
        }
        if Instant::now() > end {
            let names: Vec<String> = effects(dir)
                .iter()
                .flat_map(|e| e.events.iter().flatten())
                .map(|ev| ev.name.as_str().to_owned())
                .filter(|n| n.contains("carry"))
                .collect();
            panic!("no grips word: {what}; the log's carry words {names:?}");
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Crews of two, four and six lift a rack beam, a timber rail and a timber bundle, carry each 6 m with a turn and set
/// it down. Each carrier holds one grip by the carry's rule (the front the grip at the load's front end, the back the
/// one at its back, the sides the grips between in join order, from the back), each grip held once, both hands within
/// the load's length; the holds stay the same through the walk and its turn, and when a side carrier leaves only its
/// own hold goes. The set-down lets go of the same holds. Then two lift the beam again and the world restarts mid-carry
/// (#5581): after the restart the crew still holds it at its places, walks it on and sets it down, the same holds.
#[tokio::test(flavor = "multi_thread")]
async fn grips_crews_of_two_four_and_six_keep_their_grips_through_a_leave_and_a_restart() {
    let d = scratch("cgrips");
    let facts = grips_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (0, -18), &socket, 6);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let ground = im.nodes["ground"];
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let mut souls = Vec::new();
    for (s, t) in ids.iter().zip(&tokens) {
        souls.push(Soul::connect(&url, *s, lineage, t).await);
    }
    // A body is born at its Soul's first act: each walks to its own spot.
    for (j, s) in souls.iter_mut().enumerate() {
        s.act(
            "eden:walk",
            ground,
            point(Vec3::new((j as i64 - 3) * 2 * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let carpentry = |f: &str| {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds/carpentry");
        json::parse(&std::fs::read_to_string(p.join(f)).unwrap()).unwrap()
    };
    let cases = [
        (
            "a rack beam",
            im.nodes["yard-beam-4"],
            beam_at(),
            Load::of(&construction("rack_beam.json")).unwrap(),
            vec![0, 1],
            None,
        ),
        (
            "a timber rail",
            im.nodes["timber-rail"],
            rail_at(),
            Load::of(&carpentry("timber_rail.json")).unwrap(),
            vec![0, 1, 2, 3],
            Some(3),
        ),
        (
            "a timber bundle",
            im.nodes["timber-bundle"],
            bundle_at(),
            Load::of(&construction("timber_bundle.json")).unwrap(),
            vec![0, 1, 2, 3, 4, 5],
            Some(4),
        ),
    ];
    for (what, load, at, l, crew, leaves) in cases {
        let n = crew.len();
        let places = places_north(at, &l, n);
        let carry = crew_at(&mut souls, &dir, ground, &bodies, &crew, &places).await;
        souls[0]
            .act("carry:lift", carry, BTreeMap::from([(1, load.to_value())]))
            .await
            .unwrap_or_else(|r| panic!("{n} lift {what}: {r}"));
        tokio::time::sleep(Duration::from_secs(1)).await;
        said(&served);
        let lifted = word_that(&dir, carry, what, |h| h.phase == grips::CARRY).await;
        println!("{n} lift {what}: {:?}", by_body(&lifted));
        assert_eq!(lifted.load, load, "{what}");
        assert_eq!(lifted.holds.len(), n, "{what}: a hold for each carrier");
        let mut held: Vec<&str> = lifted.holds.iter().map(|h| h.grip.as_str()).collect();
        held.sort_unstable();
        held.dedup();
        assert_eq!(held.len(), n, "{what}: each grip held once");
        // The front north holds the grip at the load's north (+z) end, the back the south one; the sides from the back.
        let z: Vec<i64> = lifted.holds.iter().map(|h| h.at.z).collect();
        assert_eq!(z[0], *z.iter().max().unwrap(), "{what}: the front's grip");
        assert_eq!(z[1], *z.iter().min().unwrap(), "{what}: the back's grip");
        assert!(
            z[2..].windows(2).all(|w| w[0] < w[1]),
            "{what}: the sides {z:?}"
        );
        for h in &lifted.holds {
            assert!(
                h.hands.iter().all(|p| p.z.abs() <= l.half_length),
                "{what}: {}'s hands within its length",
                h.grip
            );
        }
        // The front walks 6 m east and 2 m north: the crew turns with it.
        let to = Vec3::new(places[0].x + 6 * M, 0, places[0].z + 2 * M);
        souls[0].send("eden:walk", ground, point(to)).await;
        tokio::time::sleep(Duration::from_secs(2)).await;
        let mut kept = lifted.clone();
        if let Some(k) = leaves {
            souls[k]
                .act("activity:leave", carry, BTreeMap::new())
                .await
                .unwrap_or_else(|r| panic!("{what}: side {k} leaves: {r}"));
            let after = word_that(&dir, carry, what, |h| h.holds.len() == n - 1).await;
            kept.holds.retain(|h| h.body != bodies[k]);
            println!("{what}: side {k} let go: {:?}", by_body(&after));
            assert_eq!(
                after.holds, kept.holds,
                "{what}: every other carrier keeps its grip"
            );
            assert_eq!(after.phase, grips::CARRY, "{what}: carried on");
        }
        souls[0].answer().await.expect("the front walks on");
        tokio::time::sleep(Duration::from_secs(2)).await;
        assert_eq!(
            field(&dir, carry).map(|h| h.holds),
            Some(kept.holds.clone())
        );
        souls[0]
            .act("carry:set-down", carry, BTreeMap::new())
            .await
            .unwrap_or_else(|r| panic!("{what}: set down: {r}"));
        let down = word_that(&dir, carry, what, |h| h.phase == grips::RELEASED).await;
        assert_eq!(down.holds, kept.holds, "{what}: the same holds let go");
        assert_eq!(
            field(&dir, carry),
            Some(down),
            "{what}: the node keeps them"
        );
        for k in &crew {
            if Some(*k) != leaves {
                let _ = souls[*k]
                    .act("activity:leave", carry, BTreeMap::new())
                    .await;
            }
        }
        // Out of the next crew's way, north of the square's loads.
        for (j, k) in crew.iter().enumerate() {
            souls[*k]
                .send(
                    "eden:walk",
                    ground,
                    point(Vec3::new((j as i64 - 3) * 2 * M, 0, 6 * M)),
                )
                .await;
        }
        for k in &crew {
            let _ = souls[*k].answer().await;
        }
    }

    // A restart mid-carry: two lift the yard's third beam and walk; the world stops and starts again (#5581).
    let beam = im.nodes["yard-beam-3"];
    let at = Vec3::new(beam_at().x - testworld::BEAM_PITCH * 1000, 0, beam_at().z);
    let l = Load::of(&construction("rack_beam.json")).unwrap();
    let places = places_north(at, &l, 2);
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &places).await;
    souls[0]
        .act("carry:lift", carry, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("two lift the third beam");
    let lifted = word_that(&dir, carry, "lifted again", |h| h.phase == grips::CARRY).await;
    souls[0]
        .send(
            "eden:walk",
            ground,
            point(Vec3::new(places[0].x + 8 * M, 0, places[0].z)),
        )
        .await;
    tokio::time::sleep(Duration::from_secs(2)).await;
    drop(served);
    assert_eq!(
        field(&dir, carry),
        Some(lifted.clone()),
        "the log holds the holds as the world stopped"
    );
    let broken = broke(&dir).len();
    let (t0, last) = super::hoist::samples(&dir, carry)
        .last()
        .copied()
        .expect("the carry's last sample");
    let gone = last.position.x - at.x;
    assert!(
        gone > M && gone < 7 * M,
        "stopped part way on its walk: {gone} µm of 8 m"
    );
    let was = stood(&dir);
    let socket2 = d.join("s2");
    let served = serve_again(&dir, &socket2);
    served.line("listening ", 180);
    tokio::time::sleep(Duration::from_secs(3)).await;
    said(&served);
    // The crew still holds the beam at its places: nothing let go, nothing broke off, no body moved, and the node
    // goes on from where it was.
    assert!(
        !words(&dir, carry)
            .iter()
            .any(|h| h.phase == grips::RELEASED && h.since > lifted.since),
        "nothing let go at the restart: {:?}",
        broke(&dir)
    );
    assert_eq!(
        broke(&dir).len(),
        broken,
        "no carry broke off: {:?}",
        broke(&dir)
    );
    assert_eq!(field(&dir, carry), Some(lifted.clone()), "the same holds");
    let now = stood(&dir);
    for b in &bodies[..2] {
        let (p, q) = (was[b], now[b]);
        let off = (i128::from(p.x - q.x).pow(2) + i128::from(p.z - q.z).pow(2)).isqrt();
        assert!(off <= 1_000, "{b:?} stands where it stood: {off} µm");
    }
    let after: Vec<_> = super::hoist::samples(&dir, carry)
        .into_iter()
        .filter(|(t, _)| *t > t0)
        .collect();
    let first = after
        .first()
        .expect("the carry steps on after the restart")
        .1;
    let off = (i128::from(first.position.x - last.position.x).pow(2)
        + i128::from(first.position.y - last.position.y).pow(2)
        + i128::from(first.position.z - last.position.z).pow(2))
    .isqrt();
    println!(
        "after the restart: {} samples, the first {off} µm from the last before",
        after.len()
    );
    assert!(
        off <= 10_000,
        "the node goes on from where it was: {off} µm"
    );
    // Its next steps are the crew's: the front walks it 4 m on, and it is set down. New connections send past every
    // sequence their Souls sent before (#5496: an old sequence gets its old answer).
    let (url, tokens) = gateway(&socket2, &ids).await;
    let mut crew = Vec::new();
    for k in 0..2 {
        let mut s = Soul::connect(&url, ids[k], lineage, &tokens[k]).await;
        s.sequence = 1 << 40;
        s.crew = Some(carry);
        crew.push(s);
    }
    let from = stood(&dir)[&bodies[0]];
    crew[0]
        .act(
            "eden:walk",
            ground,
            point(Vec3::new(from.x + 4 * M, 0, from.z)),
        )
        .await
        .expect("the front walks the crew on after the restart");
    tokio::time::sleep(Duration::from_secs(1)).await;
    let on = super::hoist::samples(&dir, carry).last().unwrap().1;
    println!(
        "walked on: the node {} mm east of where the restart found it",
        (on.position.x - last.position.x) / 1000
    );
    assert!(on.position.x - last.position.x >= 3 * M, "carried on east");
    assert_eq!(
        broke(&dir).len(),
        broken,
        "still carried: {:?}",
        broke(&dir)
    );
    crew[0]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down after the restart");
    let down = word_that(&dir, carry, "set down after the restart", |h| {
        h.phase == grips::RELEASED && h.since > lifted.since
    })
    .await;
    assert_eq!(down.holds, lifted.holds, "the same holds let go");
    assert_eq!(
        broke(&dir).len(),
        broken,
        "set down by the crew, not broken off"
    );
    // #5496: the crew formed before the restart takes the beam again, at fresh sequences: written, not only answered.
    crew[0]
        .act("part:take", carry, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("the crew takes the beam after the restart");
    let taken = word_that(&dir, carry, "taken after the restart", |h| {
        h.phase == grips::CARRY && h.since > down.since
    })
    .await;
    assert_eq!(field(&dir, carry), Some(taken), "the take is written");
    crew[0]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down again");
    drop(served);
}

/// `worldd serve` again on the world in `dir`, on `socket`.
pub(super) fn serve_again(dir: &Path, socket: &Path) -> Served {
    serve_with(dir, socket, &[])
}

/// [`serve_again`] with `more` arguments.
pub(super) fn serve_with(dir: &Path, socket: &Path, more: &[&str]) -> Served {
    let mut child = Command::new(env!("CARGO_BIN_EXE_worldd"))
        .args(["serve", "--dir"])
        .arg(dir)
        .arg("--socket")
        .arg(socket)
        .args(["--machine", "test-machine"])
        .args(more)
        .env_remove("WORLDD_STORE")
        .env_remove("DIRECTORY_STORE_URL")
        .env_remove("SOULS_BACKUP_URL")
        .env_remove("SOULS_BACKUP_KEY_FILE")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("worldd serve starts again");
    let (tx, lines) = channel();
    let out = child.stdout.take().expect("stdout");
    let err = child.stderr.take().expect("stderr");
    for pipe in [Box::new(out) as Box<dyn Read + Send>, Box::new(err)] {
        let tx = tx.clone();
        std::thread::spawn(move || {
            for l in BufReader::new(pipe).lines().map_while(Result::ok) {
                let _ = tx.send(l);
            }
        });
    }
    Served { child, lines }
}

/// #5067 item 3: a crew of two takes a rack beam and lays it on the open ground. 0.9 m to the side, the front's and the
/// back's grips would end out of their reach if they stood: both walk beside it on the set-in track (the world carries
/// each body along the track's own line at its pace), and it is laid there. Taken again and put 0.3 m to the side,
/// its carriers reach standing and neither moves: it is laid there, its holds said on the set-in track and let go. Taken again and put 0.5 m to the side, the back
/// asks to walk off as the beam goes in: bound while loaded (#5373) it is refused `in-a-crew`, so the set-in is never
/// taken out of its reach and the beam is laid. (Before #5373 the walk was taken and the set-in stopped by name,
/// `part.grip-out-of-reach`; that stop still guards a carrier who drifts, `crate::assembly`.)
#[tokio::test(flavor = "multi_thread")]
async fn grips_a_seating_track_never_takes_the_part_out_of_a_carriers_reach() {
    let d = scratch("creach");
    let facts = grips_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, beam) = (im.nodes["ground"], im.nodes["yard-beam-4"]);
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
            point(Vec3::new((44 + 2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let l = Load::of(&construction("rack_beam.json")).unwrap();
    let here = |p: Vec3| {
        BTreeMap::from([
            (1, ground.to_value()),
            (3, Value::Array(vec![int(p.x), int(0), int(p.z)])),
        ])
    };
    let take = async |souls: &mut Vec<Soul>, served: &Served, at: Vec3| {
        let places = places_north(at, &l, 2);
        let carry = crew_at(souls, &dir, ground, &bodies, &[0, 1], &places).await;
        souls[0]
            .act("part:take", carry, BTreeMap::from([(1, beam.to_value())]))
            .await
            .expect("the crew takes the beam");
        tokio::time::sleep(Duration::from_secs(1)).await;
        said(served);
        word_that(&dir, carry, "taken", |h| h.phase == grips::CARRY).await;
        carry
    };
    let at = beam_at();
    let carry = take(&mut souls, &served, at).await;
    // 0.9 m to the side its front and its back could not stand within reach (0.96 m from their holds): both walk
    // beside it on the set-in track, and it is laid there.
    let before = stood(&dir);
    souls[0]
        .act("part:put", carry, here(Vec3::new(at.x + 900_000, 0, at.z)))
        .await
        .expect("laid 0.9 m to the side, its carriers walking beside it");
    let after = stood(&dir);
    for b in &bodies {
        let (dx, dz) = (after[b].x - before[b].x, after[b].z - before[b].z);
        println!(
            "a carrier went {} mm east, {} mm south with the beam",
            dx / 1000,
            dz / 1000
        );
        assert!(
            (dx - 900_000).abs() <= 60_000 && dz.abs() <= 60_000,
            "walked beside the beam: ({dx}, {dz}) µm"
        );
    }
    let phases: Vec<String> = words(&dir, carry).into_iter().map(|h| h.phase).collect();
    // #5067: taken on a track (`souls:lift`), carried, carried on the set-in's track too, let go once seated.
    assert_eq!(phases, [grips::LIFT, grips::CARRY, grips::RELEASED]);
    assert!(fit_said(&dir, carry), "the set-in said as a track");
    for s in souls.iter_mut() {
        let _ = s.act("activity:leave", carry, BTreeMap::new()).await;
    }
    // Taken again where it lies. 0.3 m to the side its carriers reach their holds standing: neither moves.
    let at = moves_of(&dir, beam).last().unwrap().position;
    let at = Vec3::new(at.x, 0, at.z);
    let carry = take(&mut souls, &served, at).await;
    let before = stood(&dir);
    let to = Vec3::new(at.x + 300_000, 0, at.z);
    souls[0]
        .act("part:put", carry, here(to))
        .await
        .expect("laid 0.3 m to the side");
    let after = stood(&dir);
    assert!(
        bodies.iter().all(|b| {
            (after[b].x - before[b].x).abs() <= 10_000 && (after[b].z - before[b].z).abs() <= 10_000
        }),
        "its carriers stood: {before:?} {after:?}"
    );
    let w = words(&dir, carry);
    let phases: Vec<&str> = w.iter().map(|h| h.phase.as_str()).collect();
    assert_eq!(phases, [grips::LIFT, grips::CARRY, grips::RELEASED]);
    assert!(fit_said(&dir, carry), "the set-in says when it ends");
    assert!(
        w.windows(2).all(|p| p[0].holds == p[1].holds),
        "the same holds throughout"
    );
    for s in souls.iter_mut() {
        let _ = s.act("activity:leave", carry, BTreeMap::new()).await;
    }

    // Taken again where it lies; as it goes in, the back asks to walk 4 m south. #5373: bound while loaded, the walk
    // is refused `in-a-crew` (its part is on its way in), so the set-in is never taken out of its reach: it is laid.
    let at = moves_of(&dir, beam).last().unwrap().position;
    let carry = take(&mut souls, &served, Vec3::new(at.x, 0, at.z)).await;
    souls[0]
        .send("part:put", carry, here(Vec3::new(at.x + 500_000, 0, at.z)))
        .await;
    // Only once the world says the set-in (`souls:fit`): a walk the engine takes before the put starts it is the
    // lifted crew's own walk, rightly taken.
    let end = Instant::now() + Duration::from_secs(20);
    while said_at(&dir, carry, "souls:fit").0.is_none() {
        assert!(Instant::now() < end, "the set-in is said");
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let back = stood(&dir)[&bodies[1]];
    let off = souls[1]
        .act(
            "eden:walk",
            ground,
            point(Vec3::new(back.x, 0, back.z - 4 * M)),
        )
        .await;
    println!("the back walks off as the beam goes in: {off:?}");
    assert_eq!(off, Err("in-a-crew".to_owned()), "bound while loaded");
    let put = souls[0].answer().await;
    println!("put: {put:?}");
    put.expect("laid 0.5 m to the side, nobody out of reach");
    let phases: Vec<String> = words(&dir, carry).into_iter().map(|h| h.phase).collect();
    println!("phases: {phases:?}");
    assert_eq!(phases, [grips::LIFT, grips::CARRY, grips::RELEASED]);
    drop(served);
}

/// #5067 (reachable carriers, acceptance 2 and 3b; the retained frame case): a crew of two takes the loose 2.4 m rack
/// frame standing, from beside its edges.
/// Its crew sets it down (#5373: bound while loaded; before, its back walked off). Each carrier then
/// walks to its end where the client's approach aims it (`v2/client/src/carry/carry.mjs` `gripSpot`: along the frame's
/// long axis if it lies, else its own z, at its places), and the same crew lifts it again: admitted, not refused
/// `carry-grip-out-of-reach` (the approach stood 2.2 m off, 1420 mm from its grip, before).
#[tokio::test(flavor = "multi_thread")]
async fn grips_a_frame_set_down_by_carriers_apart_is_lifted_again_from_its_approach() {
    let d = scratch("crelift");
    let facts = grips_world(&d);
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
    // The client's approach (`gripSpot`): along its long axis if it lies, else its own z, front at its + place.
    let approach = |p: &replica::pose::Pose| -> Vec<Vec3> {
        let m = p.orientation.rotate(l.middle).unwrap();
        let mid = Vec3::new(p.position.x + m.x, 0, p.position.z + m.z);
        let v = match l.lies_along(p.orientation).unwrap() {
            Some(v) => v,
            None => {
                let z = p.orientation.rotate(Vec3::new(0, 0, M)).unwrap();
                [z.x, z.z]
            }
        };
        let n = ((i128::from(v[0]).pow(2) + i128::from(v[1]).pow(2)).isqrt() as i64).max(1);
        let [back, front] = l.places();
        [front, back]
            .iter()
            .map(|d| Vec3::new(mid.x + v[0] * d / n, 0, mid.z + v[1] * d / n))
            .collect()
    };
    let at = upright_at();
    // Taken standing from beside its edges (its own x, REACH beyond its half width), where each reaches the edge it holds.
    let edge = l.half_width + sim::activity::carry::REACH;
    let places = vec![spot(at, edge, false), spot(at, -edge, false)];
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &places).await;
    souls[0]
        .act("part:take", carry, BTreeMap::from([(1, frame.to_value())]))
        .await
        .expect("the crew takes the frame standing");
    word_that(&dir, carry, "taken", |h| h.phase == grips::CARRY).await;
    // #5373: bound while loaded, its back can no longer walk off and break the carry; the crew sets it down.
    souls[1]
        .act("carry:set-down", carry, BTreeMap::new())
        .await
        .expect("set down");
    let released = word_that(&dir, carry, "set down", |h| h.phase == grips::RELEASED).await;
    said(&served);
    let laid = moves_of(&dir, frame).last().cloned().expect("set down");
    let to = approach(&laid);
    println!(
        "set down at ({}, {}) mm; the front's approach ({}, {}) mm, the back's ({}, {}) mm",
        laid.position.x / 1000,
        laid.position.z / 1000,
        to[0].x / 1000,
        to[0].z / 1000,
        to[1].x / 1000,
        to[1].z / 1000
    );
    for (k, p) in to.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls.iter_mut() {
        s.answer().await.expect("walks to its end");
    }
    together(&dir, &bodies, &to, 60).await;
    let lift = souls[0]
        .act("carry:lift", carry, BTreeMap::from([(1, frame.to_value())]))
        .await;
    said(&served);
    println!("lifted again by the same crew: {lift:?}");
    assert_eq!(lift.map(|_| ()), Ok(()), "admitted from its approach");
    // #5581: a set-down cut off by a restart is never taken up again as a carry, though the node is still where its
    // carriers have the frame: it goes down, by name, and its holds are let go.
    use super::hoist::{samples, wait_word};
    let up = wait_word(&dir, carry, "souls:lifted", released.since, 20);
    let top = samples(&dir, carry).last().expect("lifted").1.position.y;
    souls[0]
        .send("carry:set-down", carry, BTreeMap::new())
        .await;
    wait_word(&dir, carry, "souls:set-down", up.at, 20);
    drop(served);
    let (stopped, part) = samples(&dir, carry).last().copied().expect("a sample");
    assert!(
        !super::hoist::words_after(&dir, carry, "souls:released", up.at),
        "stopped on its way down"
    );
    let drop_by = top - part.position.y;
    println!("stopped {drop_by} µm into its set-down");
    assert!(
        (0..=150_000).contains(&drop_by),
        "its node still where its carriers have the frame: {drop_by} µm"
    );
    let again = serve_again(&dir, &d.join("s2"));
    again.line("listening ", 180);
    wait_word(&dir, carry, "souls:released", stopped + 1, 30);
    said(&again);
    assert_eq!(
        broke(&dir).last().map(String::as_str),
        Some("souls:world-restarted"),
        "set down by the restart"
    );
    assert_eq!(
        field(&dir, carry).map(|h| h.phase),
        Some(grips::RELEASED.to_owned()),
        "let go"
    );
    drop(again);
}

/// #5067 (no exemption at the put), with #5373's bound while loaded: a crew of two takes a rack beam; its back asks
/// to step 0.9 m back from its place on a walk of its own (one that does not name its crew), which would take both
/// carriers 0.8 m from their grips. Bound while loaded, that walk is refused `in-a-crew` and nobody moves, so a put
/// from there is laid, holding the same grips throughout. (Before #5373 the step was taken and the put refused
/// `part.grip-out-of-reach`; that refusal still guards a carrier who drifts, `crate::assembly::ways`.)
#[tokio::test(flavor = "multi_thread")]
async fn grips_a_loaded_carrier_never_steps_out_of_reach_of_its_grip() {
    let d = scratch("cstart");
    let facts = grips_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (44, -18), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, beam) = (im.nodes["ground"], im.nodes["yard-beam-4"]);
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
            point(Vec3::new((44 + 2 * j as i64) * M, 0, -18 * M)),
        )
        .await
        .expect("born");
    }
    let bodies: Vec<Id> = ids.iter().map(|s| body_of(&dir, *s)).collect();
    let l = Load::of(&construction("rack_beam.json")).unwrap();
    let here = |p: Vec3| {
        BTreeMap::from([
            (1, ground.to_value()),
            (3, Value::Array(vec![int(p.x), int(0), int(p.z)])),
        ])
    };
    let at = beam_at();
    let places = places_north(at, &l, 2);
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &places).await;
    souls[0]
        .act("part:take", carry, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("the crew takes the beam");
    word_that(&dir, carry, "taken", |h| h.phase == grips::CARRY).await;
    let back = places[1];
    // A walk of its own: it does not name the crew (the test Soul names its crew on every walk otherwise).
    let crew = souls[1].crew.take();
    let step = souls[1]
        .act(
            "eden:walk",
            ground,
            point(Vec3::new(
                back.x,
                0,
                back.z + (back.z - at.z).signum() * 900_000,
            )),
        )
        .await;
    souls[1].crew = crew;
    println!("the back steps back on its own: {step:?}");
    assert_eq!(step, Err("in-a-crew".to_owned()), "bound while loaded");
    tokio::time::sleep(Duration::from_secs(1)).await;
    said(&served);
    let to = Vec3::new(at.x + 300_000, 0, at.z);
    souls[0]
        .act("part:put", carry, here(to))
        .await
        .expect("laid once both reach their grips");
    let w = words(&dir, carry);
    let phases: Vec<&str> = w.iter().map(|h| h.phase.as_str()).collect();
    println!("phases: {phases:?}");
    assert_eq!(phases.last().copied(), Some(grips::RELEASED));
    assert!(fit_said(&dir, carry), "the set-in said as a track");
    assert!(
        w.windows(2).all(|p| p[0].holds == p[1].holds),
        "the same holds throughout"
    );
    drop(served);
}

/// #5067 (admission at the take, the initially unreachable frame): two Souls stand 2.2 m off the faces of the loose
/// 2.4 m rack frame (where the client's approach used to send them), 2.16 m from the edge each would hold, and ask to
/// take it: refused `part.grip-out-of-reach`, naming a carrier, before anything is written (the frame stands where it
/// stood, no holds are said). They walk to beside its edges (its own x, 0.35 m beyond each: an ordinary walk, the
/// authoritative way there) and the same crew takes it, each hold within reach.
#[tokio::test(flavor = "multi_thread")]
async fn grips_a_frame_taken_from_out_of_reach_is_refused_by_name_then_taken_from_beside_its_edges()
{
    let d = scratch("cfar");
    let facts = grips_world(&d);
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
    let before = moves_of(&dir, frame).len();
    // 2.2 m off its faces, along its own z.
    let far = vec![spot(at, 2_200_000, true), spot(at, -2_200_000, true)];
    let carry = crew_at(&mut souls, &dir, ground, &bodies, &[0, 1], &far).await;
    let got = souls[0]
        .act("part:take", carry, BTreeMap::from([(1, frame.to_value())]))
        .await;
    said(&served);
    println!("taken from 2.2 m off its faces: {got:?}");
    assert_eq!(got.map(|_| ()), Err("part.grip-out-of-reach".to_owned()));
    assert!(words(&dir, carry).is_empty(), "no holds said");
    assert_eq!(
        moves_of(&dir, frame).len(),
        before,
        "the frame did not move"
    );
    // Beside its edges: its own x, 0.35 m beyond its half width.
    let edge = l.half_width + 350_000;
    let near = [spot(at, edge, false), spot(at, -edge, false)];
    for (k, p) in near.iter().enumerate() {
        souls[k].send("eden:walk", ground, point(*p)).await;
    }
    for s in souls.iter_mut() {
        s.answer().await.expect("walks beside its edge");
    }
    together(&dir, &bodies, &near, 60).await;
    souls[0]
        .act("part:take", carry, BTreeMap::from([(1, frame.to_value())]))
        .await
        .expect("taken from beside its edges");
    let h = word_that(&dir, carry, "taken", |h| h.phase == grips::CARRY).await;
    assert_eq!(h.holds.len(), 2, "each carrier holds its edge");
    // #5067 item 2: held at a natural height. Each hand on its post's outer face, 0.9 m and 1.2 m up the frame from its
    // foot, which is lifted 0.15 m: 1.05 m and 1.35 m above the ground.
    for hold in &h.holds {
        assert!(
            (hold.hands[0].x.abs() - l.half.x).abs() <= 2_000,
            "at the post's outer edge: {hold:?}"
        );
        assert_eq!(
            [hold.hands[0].y, hold.hands[1].y],
            [900_000, 1_200_000],
            "{hold:?}"
        );
    }
    // The hold is said when it is true: `souls:lift` with the take's commit, `souls:carry` only once the take's track
    // has ended (`souls:lifted`).
    let phases: Vec<String> = words(&dir, carry).into_iter().map(|h| h.phase).collect();
    println!("the take's holds: {phases:?}");
    assert_eq!(phases[..2], [grips::LIFT, grips::CARRY]);
    let (lifted, carried) = said_at(&dir, carry, "souls:lifted");
    println!("souls:lifted is event {lifted:?}, the carried holds event {carried:?}");
    assert!(
        lifted.is_some() && carried > lifted,
        "carried after lifted: {lifted:?} {carried:?}"
    );
    // The take moved nothing in one step: the crew's node was first set where the frame stood (the frame in its slot
    // exactly there), then went into its carriers' hands, lifted 0.15 m (a standing load's own height, not the 1.05 m
    // of one carried by its middle), a sample a tick, none more than 0.1 m from the last.
    // Read once the track has ended (at most 1.2 s of world time; a loaded machine's log lags it), within 10 s.
    let samples = |dir: &Path| -> Vec<Vec3> {
        effects(dir)
            .into_iter()
            .filter_map(|e| match e.body {
                Body::Changes(cs) => cs.into_iter().find_map(|c| match c.change {
                    Change::Motion(h) if h.node == carry => Some(h.pose.position),
                    _ => None,
                }),
                _ => None,
            })
            .collect()
    };
    let until = Instant::now() + Duration::from_secs(10);
    let track = loop {
        let t = samples(&dir);
        let up = t
            .last()
            .is_some_and(|p| (p.y - sim::activity::carry::STAND_LIFT).abs() <= 5_000);
        if up || Instant::now() > until {
            break t;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    let first = track.first().copied().expect("the crew's node was placed");
    println!(
        "the take's track: {} samples from ({}, {}, {}) mm to {:?}",
        track.len(),
        first.x / 1000,
        first.y / 1000,
        first.z / 1000,
        track.last()
    );
    assert!(
        (first.x - at.x).abs() <= 1_000
            && (first.z - at.z).abs() <= 1_000
            && first.y.abs() <= 1_000,
        "the node starts where the frame stood: {first:?}"
    );
    assert!(
        track.len() >= 12,
        "a track, not a step: {} samples",
        track.len()
    );
    assert!(
        track.windows(2).all(|p| {
            let d = |a: i64, b: i64| i128::from(a - b).pow(2);
            (d(p[0].x, p[1].x) + d(p[0].y, p[1].y) + d(p[0].z, p[1].z)).isqrt() <= 100_000
        }),
        "no sample more than 0.1 m from the last: {track:?}"
    );
    let last = track.last().copied().unwrap();
    assert!(
        (last.y - sim::activity::carry::STAND_LIFT).abs() <= 5_000,
        "in its carriers' hands, its foot 0.15 m up: {last:?}"
    );
    // Each carrier turned to face its hold (the back walked past the frame and stood with its back to it): its
    // body's own turn, as a turn toward the frame's middle would have it, within 2 s.
    let end = Instant::now() + Duration::from_secs(5);
    loop {
        let facing = facings(&dir);
        let toward = |k: usize| {
            let want = sim::controller::facing_toward(near[k], at).expect("a facing");
            let (a, b) = (
                want.rotate(Vec3::new(M, 0, 0)).unwrap(),
                facing[&bodies[k]].rotate(Vec3::new(M, 0, 0)).unwrap(),
            );
            (i128::from(a.x) * i128::from(b.x) + i128::from(a.z) * i128::from(b.z)) * 100
                / (i128::from(M) * i128::from(M))
        };
        let (f, b) = (toward(0), toward(1));
        if f >= 95 && b >= 95 {
            println!("each carrier faces the frame: {f} and {b} hundredths");
            break;
        }
        assert!(
            Instant::now() < end,
            "each carrier faces its hold: {f} and {b} hundredths of straight at it"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    drop(served);
}

/// Whether the log holds the set-in's track for `carry` (#5067 item 3): `souls:carry-track` `souls:fit` from t0 to a
/// later t1, then `souls:fitted` with the same times.
fn fit_said(dir: &Path, carry: Id) -> bool {
    let times = |phase: &str| {
        effects(dir)
            .iter()
            .flat_map(|e| e.events.iter().flatten())
            .filter(|ev| ev.name.as_str() == "souls:carry-track")
            .filter(|ev| {
                ev.fields
                    .get(&1)
                    .and_then(|v| replica::effects::read_id(v).ok())
                    == Some(carry)
            })
            .filter(|ev| matches!(ev.fields.get(&3), Some(Value::Text(t)) if t.as_str() == phase))
            .find_map(|ev| match (ev.fields.get(&4), ev.fields.get(&5)) {
                (Some(Value::Uint(a)), Some(Value::Uint(b))) => Some((*a, *b)),
                _ => None,
            })
    };
    let (fit, fitted) = (times("souls:fit"), times("souls:fitted"));
    println!("the set-in's track: {fit:?}, fitted {fitted:?}");
    fit.is_some_and(|(a, b)| b >= a + 600_000) && fitted == fit
}

/// Where the log first holds a `souls:carry-track` word of `phase` for `carry`, and a `souls:carry-grips` word in the
/// carry phase: each its place among the log's events, in the order they were written.
fn said_at(dir: &Path, carry: Id, phase: &str) -> (Option<usize>, Option<usize>) {
    let mut at = (None, None);
    for (k, ev) in effects(dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .enumerate()
    {
        if ev
            .fields
            .get(&1)
            .and_then(|v| replica::effects::read_id(v).ok())
            != Some(carry)
        {
            continue;
        }
        let third = match ev.fields.get(&3) {
            Some(Value::Text(t)) => t.as_str().to_owned(),
            _ => String::new(),
        };
        if ev.name.as_str() == "souls:carry-track" && third == phase && at.0.is_none() {
            at.0 = Some(k);
        }
        if ev.name.as_str() == grips::GRIPS && third == grips::CARRY && at.1.is_none() {
            at.1 = Some(k);
        }
    }
    at
}

/// Each body's turn as the log's body rows last have it.
fn facings(dir: &Path) -> BTreeMap<Id, replica::pose::Quat> {
    let bytes = std::fs::read(dir.join("log")).unwrap_or_default();
    let mut at = BTreeMap::new();
    for r in sim::log::recover(&bytes).unwrap().records {
        let Ok(p) = Part::read(&r) else { continue };
        if let Some(Value::Array(rows)) = p.rest.get(&answers::BODIES) {
            for (b, pose, _) in rows.iter().filter_map(worldd::bodies::read_row) {
                at.insert(b, pose.orientation);
            }
        }
    }
    at
}
