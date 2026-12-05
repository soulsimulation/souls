//! #5412 (T3b of #5269) on a served world, by Souls' own intents through a real gateway: a crew's load is its own
//! field on its node (`sim::activity::carry::F_LOAD`), named by its goal when the crew holds none, kept through a
//! restart and cleared once the crew takes it; a goal naming a slot that does not admit that load is refused by name;
//! and the crew says `souls:activity-ready` once, when every place its load needs is held and each holder stands where
//! the take admits it.
//!
//! N2's test world ([`world`]) with a rack bay at the build site, as `edit_served`'s yard world has it.

use super::*;
use sim::activity::carry::{F_GOAL, F_LOAD};

/// [`world`] with a rack bay at the build site (65 m, −24 m), its slots as its entry numbers them; the slots by name.
fn bay_world(d: &Path) -> (String, BTreeMap<String, u64>) {
    let facts = world(d);
    let text = std::fs::read_to_string(d.join("entries/rack_bay.json")).unwrap();
    let kind = replica::kinds::entry::entry_to_kind(&text).unwrap();
    let mut kinds = replica::kinds::Kinds::default();
    kinds.load(&[("rack_bay", kind.as_str())]);
    let def = kinds
        .admits()
        .into_keys()
        .find_map(|k| {
            kinds
                .get(&k)
                .filter(|d| d.name.as_str().starts_with("mars:rack_bay@"))
        })
        .expect("the bay's kind");
    let slots: Vec<(u64, String, [i64; 3])> = def
        .slots
        .iter()
        .map(|(n, s)| {
            let name = s.name.as_ref().unwrap().as_str().to_owned();
            (*n, name, s.at_mm.unwrap_or([0, 0, 0]))
        })
        .collect();
    let numbers = slots.iter().map(|s| (s.1.clone(), s.0)).collect();
    let mut f = json::parse(&facts).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let num = |v: i64| json::Value::Int(i128::from(v));
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(
                json::parse(&format!(
                    r#"{{"ref": "testworld-rack-bay@1", "hash": "{}", "name": "mars:rack_bay", "form": "point"}}"#,
                    replica::encode::to_hex(&replica::ids::sha256(
                        b"souls/testworld/testworld-rack-bay@1"
                    ))
                ))
                .unwrap(),
            ),
            ("things", json::Value::Arr(a)) => {
                let slots = slots
                    .iter()
                    .map(|(n, id, at)| {
                        json::Value::Obj(vec![
                            ("n".into(), num(*n as i64)),
                            ("id".into(), json::Value::s(id)),
                            ("kind".into(), json::Value::s("bay")),
                            ("at".into(), json::Value::Arr(at.iter().map(|&v| num(v)).collect())),
                            ("yaw".into(), num(0)),
                            ("capacity".into(), num(1)),
                        ])
                    })
                    .collect();
                a.push(json::Value::Obj(vec![
                    ("id".into(), json::Value::s("site-bay")),
                    ("def".into(), json::Value::s("testworld-rack-bay@1")),
                    ("ref".into(), json::Value::s("testworld-rack-bay@1")),
                    ("parent".into(), json::Value::Null),
                    (
                        "pose".into(),
                        json::Value::Arr([65_000, 0, -24_000, 0].map(num).to_vec()),
                    ),
                    ("scale_ppm".into(), num(1_000_000)),
                    ("name".into(), json::Value::s("the site's rack bay")),
                    ("slots".into(), json::Value::Arr(slots)),
                ]));
            }
            _ => {}
        }
    }
    (f.to_json(), numbers)
}

/// The last value the log set field `field` of `node` to, or none.
fn last_set(dir: &Path, node: Id, field: u64) -> Option<Value> {
    effects(dir)
        .iter()
        .filter_map(|e| match &e.body {
            Body::Changes(cs) => Some(cs),
            _ => None,
        })
        .flatten()
        .filter_map(|c| match &c.change {
            Change::Set {
                node: n,
                field: f,
                to,
                ..
            } if *n == node && *f == field => Some(to.clone()),
            _ => None,
        })
        .next_back()
}

/// Every `souls:activity-ready` the log holds for `crew`: its load (field 2) and its step (field 3).
fn readies(dir: &Path, crew: Id) -> Vec<(Value, String)> {
    effects(dir)
        .iter()
        .flat_map(|e| e.events.iter().flatten())
        .filter(|ev| {
            ev.name.as_str() == "souls:activity-ready"
                && ev.fields.get(&1) == Some(&crew.to_value())
        })
        .map(|ev| {
            let step = match ev.fields.get(&3) {
                Some(Value::Text(t)) => t.as_str().to_owned(),
                other => format!("{other:?}"),
            };
            (
                ev.fields
                    .get(&2)
                    .cloned()
                    .unwrap_or(Value::Array(Vec::new())),
                step,
            )
        })
        .collect()
}

/// Waits up to `secs` for `crew` to have said ready `n` times; the readies said.
async fn ready_n(dir: &Path, crew: Id, n: usize, secs: u64) -> Vec<(Value, String)> {
    let end = Instant::now() + Duration::from_secs(secs);
    loop {
        let r = readies(dir, crew);
        if r.len() >= n || Instant::now() > end {
            return r;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Two Souls make a crew on the open ground for the yard's easternmost beam (its front at its place, its back 2 m
/// south of its own). The crew's opener names its goal:
/// - a frame's slot with the beam as its load: refused `child-not-admitted`, nothing written (T3b.3);
/// - a beam's slot with a load not in the world: refused `goal.load-unknown`;
/// - a beam's slot with the beam: `F_GOAL` and `F_LOAD` set in one entry (T3b.1).
///
/// One member only: not ready. Two, the back out of its grip's reach: not ready. The back at its place: ready, once,
/// of the beam, for `part:take` (T3b.2). The crew takes the beam: its load field is cleared (it holds it now), and it
/// is not ready while it holds it. It sets the beam down: its goal and its load are both empty, and it is not ready.
/// Its goal named again with the beam: ready again. The world restarts: the load is still the crew's field, and the
/// crew is ready of it once more, and (#5496) its `part:take` under a fresh sequence takes the beam; under one it
/// already used, it is a repeat and takes nothing.
#[tokio::test(flavor = "multi_thread")]
async fn ready_a_crews_load_is_its_field_and_it_says_ready_once_its_places_are_held() {
    let d = scratch("cready");
    let (facts, slots) = bay_world(&d);
    let socket = d.join("s");
    let (dir, ids, served) = seed_and_serve(&d, &facts, (36, -20), &socket, 2);
    served.line("listening ", 180);
    let im = import_eden::load(&facts).unwrap();
    let (ground, bay, beam) = (
        im.nodes["ground"],
        im.nodes["site-bay"],
        im.nodes["yard-beam-4"],
    );
    let lineage = im.nodes["world"].scope();
    let (url, tokens) = gateway(&socket, &ids).await;
    let (mut a, mut b) = (
        Soul::connect(&url, ids[0], lineage, &tokens[0]).await,
        Soul::connect(&url, ids[1], lineage, &tokens[1]).await,
    );
    let l = Load::of(&construction("rack_beam.json")).unwrap();
    let [back, front] = l.places();
    let (pf, pb) = (spot(beam_at(), front, true), spot(beam_at(), back, true));
    let off = Vec3::new(pb.x, 0, pb.z - 2 * M);
    a.send("eden:walk", ground, point(pf)).await;
    b.send("eden:walk", ground, point(off)).await;
    let walked = a.answer().await.expect("Soul 1 walks to the beam's front");
    b.answer()
        .await
        .expect("Soul 2 walks to 2 m short of its back");
    let partner = body_of(&dir, b.id);
    let offered = a
        .act(
            "activity:offer",
            ground,
            BTreeMap::from([
                (1, carry_kind(&dir)),
                (2, Value::Text(Name::new(FRONT).unwrap())),
                (3, Value::Array(vec![partner.to_value()])),
            ]),
        )
        .await
        .expect("the crew offered");
    let crew = carry_made(&dir, &offered);
    let goal = |slot: &str, load: Option<Id>| {
        let mut p = BTreeMap::from([(1, bay.to_value()), (2, Value::Uint(slots[slot]))]);
        if let Some(l) = load {
            p.insert(3, l.to_value());
        }
        p
    };
    // T3b.3: a slot that does not admit the crew's load is refused by name, nothing written.
    let got = a
        .act("carry:goal", crew, goal("upright_a", Some(beam)))
        .await;
    println!("a frame's slot, the beam as the load: {got:?}");
    assert_eq!(got, Err("child-not-admitted".to_owned()));
    let gone = Id::new(beam.scope(), 9_999_999).unwrap();
    let got = a
        .act("carry:goal", crew, goal("beam_low_l", Some(gone)))
        .await;
    assert_eq!(
        got,
        Err("goal.load-unknown".to_owned()),
        "a load not in the world"
    );
    assert_eq!(
        last_set(&dir, crew, F_GOAL),
        None,
        "no goal written by a refusal"
    );
    assert_eq!(
        last_set(&dir, crew, F_LOAD),
        None,
        "no load written by a refusal"
    );
    // T3b.1: the beam's slot and the beam: the goal and the load, in one entry.
    let set = a
        .act("carry:goal", crew, goal("beam_low_l", Some(beam)))
        .await
        .expect("the crew's goal and load");
    let loaded = Value::Array(vec![beam.to_value()]);
    assert_eq!(
        last_set(&dir, crew, F_LOAD),
        Some(loaded.clone()),
        "F_LOAD on the crew's node"
    );
    assert_eq!(
        last_set(&dir, crew, F_GOAL),
        Some(Value::Array(vec![
            bay.to_value(),
            Value::Uint(slots["beam_low_l"])
        ])),
        "F_GOAL beside it"
    );
    println!("goal and load set by the entries {set:?}");
    // T3b.2: one member holds no place the beam needs; two, the back 2 m off its grip, hold them but not at them.
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(readies(&dir, crew).is_empty(), "one member: not ready");
    b.act("activity:accept", crew, BTreeMap::new())
        .await
        .expect("Soul 2 accepts");
    tokio::time::sleep(Duration::from_millis(1500)).await;
    assert!(
        readies(&dir, crew).is_empty(),
        "the back out of its grip's reach: not ready"
    );
    b.act("eden:walk", ground, point(pb))
        .await
        .expect("Soul 2 walks to its place at the beam's back");
    let said = ready_n(&dir, crew, 1, 20).await;
    tokio::time::sleep(Duration::from_millis(1500)).await;
    let said_after = readies(&dir, crew);
    println!("ready: {said:?}");
    assert_eq!(
        said_after,
        vec![(beam.to_value(), "part:take".to_owned())],
        "ready once, of the beam, for its take"
    );
    // The crew takes the beam: it holds its load, so the field is cleared; set down, its goal is too.
    a.act("part:take", crew, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("the crew takes the beam");
    let empty = Some(Value::Array(Vec::new()));
    let end = Instant::now() + Duration::from_secs(20);
    while last_set(&dir, crew, F_LOAD) != empty {
        assert!(
            Instant::now() < end,
            "the load field cleared once the crew holds the beam"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert!(
        matches!(last_set(&dir, crew, F_GOAL), Some(Value::Array(v)) if v.len() == 2),
        "the goal stays while the beam is carried"
    );
    // A goal naming another load than the one it holds is refused by name.
    let other = im.nodes["yard-beam-3"];
    let got = a
        .act("carry:goal", crew, goal("beam_low_l", Some(other)))
        .await;
    assert_eq!(
        got,
        Err("goal.load-not-the-crews".to_owned()),
        "another load than its own"
    );
    tokio::time::sleep(Duration::from_secs(2)).await;
    a.act("carry:set-down", crew, BTreeMap::new())
        .await
        .expect("set down");
    let end = Instant::now() + Duration::from_secs(20);
    while last_set(&dir, crew, F_GOAL) != empty {
        assert!(
            Instant::now() < end,
            "the goal cleared once the beam is set down"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    assert_eq!(
        last_set(&dir, crew, F_LOAD),
        empty,
        "no load beside no goal"
    );
    assert_eq!(
        readies(&dir, crew).len(),
        1,
        "never ready while it holds the beam, nor once it knows no load"
    );
    // The goal named again with the beam, lying where it was set down: ready again. Then a restart: the load is still
    // the crew's field, and the crew is ready of it once more.
    a.act("carry:goal", crew, goal("beam_low_l", Some(beam)))
        .await
        .expect("the goal and the load again");
    assert_eq!(last_set(&dir, crew, F_LOAD), Some(loaded.clone()));
    let said = ready_n(&dir, crew, 2, 20).await;
    assert_eq!(said.len(), 2, "ready again of the beam set down: {said:?}");
    let sent = a.sequence;
    drop((a, b));
    drop(served);
    let socket2 = d.join("s2");
    let served = super::grips::serve_again(&dir, &socket2);
    served.line("listening ", 180);
    assert_eq!(
        last_set(&dir, crew, F_LOAD),
        Some(loaded.clone()),
        "the load through the restart"
    );
    let (url, tokens) = gateway(&socket2, &ids).await;
    let mut a = Soul::connect(&url, ids[0], lineage, &tokens[0]).await;
    let _b = Soul::connect(&url, ids[1], lineage, &tokens[1]).await;
    let again = ready_n(&dir, crew, 3, 30).await;
    println!("after the restart: {again:?}");
    assert_eq!(
        again.get(2),
        Some(&(beam.to_value(), "part:take".to_owned())),
        "ready again after the restart, of the load its field names"
    );
    // #5496: the take after the restart. Sent again under a sequence this Soul already used (a new connection counts
    // from 1), it is a repeat: the world answers it with that sequence's kept answer, Soul 1's first walk's receipt,
    // and writes nothing, by design (`answers.rs`, "A repeat after a restart gets the answer it had").
    let repeat = a
        .act("part:take", crew, BTreeMap::from([(1, beam.to_value())]))
        .await;
    println!("the take under a used sequence: {repeat:?}");
    assert_eq!(repeat, Ok(walked), "the first walk's kept answer");
    tokio::time::sleep(Duration::from_secs(2)).await;
    assert_eq!(
        last_set(&dir, crew, F_LOAD),
        Some(loaded),
        "a repeated sequence takes nothing"
    );
    // Under a fresh sequence it is taken: the crew holds the beam, so its load field is cleared, as before the restart.
    a.sequence = sent;
    let took = a
        .act("part:take", crew, BTreeMap::from([(1, beam.to_value())]))
        .await
        .expect("the crew takes the beam after the restart");
    assert!(!took.is_empty(), "the take's receipt names its entries");
    let end = Instant::now() + Duration::from_secs(20);
    while last_set(&dir, crew, F_LOAD) != empty {
        assert!(
            Instant::now() < end,
            "the load field cleared once the crew holds the beam after the restart"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    drop(served);
}
