//! Trial of the activity recipe (#8130): Eden's cheer bell (`content/kinds/celebration/cheer_bell.json`, read as
//! written) on the open ground with 2 and with 20 members standing round it. The ringer rings; within a second each
//! member's part (`celebrate`) runs, the timer hushes the bell after six seconds and every part ends with it.
//! `cargo test -p worldd --test acts cheer_bell -- --nocapture`.
use super::*;

#[test]
fn a_cheer_bell_celebrates_two_and_twenty_and_hushes_after_six_seconds() {
    for n in [2, 20] {
        rung_with(n);
    }
}

fn rung_with(n: usize) {
    const BELL: &str = include_str!("../../../../../content/kinds/celebration/cheer_bell.json");
    let member = |k: usize| id(700 + k as u64);
    let bell_at = Vec3::new(sofa_at().x, 0, sofa_at().z + 4_000_000);
    let at = move |k: usize| {
        // Within the roles' 3 m, so a join links without a walk: four rows of five, 0.7 m apart, two each side.
        let (row, col) = ((k / 5) as i64, (k % 5) as i64);
        let dz = [-1_600_000, -900_000, 900_000, 1_600_000][row as usize];
        Vec3::new(bell_at.x - 1_400_000 + col * 700_000, 0, bell_at.z + dz)
    };
    // The bell is the test circle; the walker's own `celebrate` is a three-second wait, as the move takes three.
    let bell = parse(&BELL.replace("\"eden:cheer_bell\"", "\"test:circle\"")).unwrap();
    let walker = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:walker", "owner": "thing",
      "forms": { "celebrate": { "who": "anyone", "starts": "act", "steps": [{ "step": "wait", "us": 3000000 }], "effects": [] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = bell.clone();
        } else if kind == WALKER {
            *entry = walker.clone();
        }
    }
    let g = ground();
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(circle(), CIRCLE, g, bell_at),
    ];
    for k in 0..n {
        built.push(create(member(k), WALKER, g, at(k)));
    }
    let initial = world_of(zone_place(), built);
    let store = Mem::with(Vec::new());
    let mut cfg = Config::new(LINEAGE, 1);
    cfg.lockstep = true;
    cfg.bodies = Some(Box::new(move |_: &worldd::bodies::Placed| {
        let (town, ground) = town();
        let frame = Frame {
            node: ground,
            slot: None,
        };
        let mut placed = Vec::new();
        for k in 0..n {
            placed.push(town.surfaces[&ground].place(member(k), frame, at(k), Quat::IDENTITY)?);
        }
        let mut b = Bodies::new(town, 50_000)?;
        for p in placed {
            b.add_body(humanoid(), p)?;
        }
        Ok(b)
    }));
    cfg.engine = Some((tree_rules(), Vec::new()));
    let world = answers::start(
        initial.frozen(),
        Rules {
            kinds: Json::Obj(rules).into(),
            moves: Json::Obj(Vec::new()),
        },
        store.clone(),
        cfg,
    )
    .expect("the world starts");
    let all = |sent: Vec<Vec<u8>>, tick: i64, to: i64| {
        let (tx, rx) = std::sync::mpsc::channel();
        let k = sent.len();
        for bytes in sent {
            world
                .events
                .send(answers::Event::ArrivalAt {
                    tick,
                    bytes,
                    reply: tx.clone(),
                })
                .unwrap();
        }
        let _ = ran(&world, to);
        let out: Vec<_> = rx
            .try_iter()
            .filter(|f| answers::progress_of(f).is_none())
            .map(|f| answer_in(&f).1)
            .collect();
        assert_eq!(out.len(), k, "{n}: every intent answered: {out:?}");
        for a in &out {
            assert!(a.is_ok(), "{n}: {a:?}");
        }
    };
    let joins = (0..n)
        .map(|k| {
            let form = if k == 0 { "test:join_ringer" } else { "test:join_crowd" };
            intent_bytes(member(k), 1, form, Some(circle()), BTreeMap::new())
        })
        .collect();
    all(joins, 1, 40);
    let r = replay(&initial, &store);
    let links: Vec<Id> = (0..n)
        .map(|k| {
            let role = if k == 0 { "ringer" } else { "crowd" };
            link_of(&r, circle(), role, member(k)).expect("the member's role link")
        })
        .collect();
    let ring = intent_bytes(member(0), 2, "test:ring", Some(circle()), BTreeMap::new());
    all(vec![ring], 41, 41 + 9 * SECOND);
    let rung = switched_on_at(&store);
    let (runs, other) = part_runs(&store, &links);
    let hushed_at = runs.iter().filter_map(|r| r.ended.as_ref().map(|e| e.0)).max().expect("parts ended");
    for k in 0..n {
        let first = runs.iter().filter(|r| r.body == member(k)).map(|r| r.started).min();
        let first = first.unwrap_or_else(|| panic!("{n}: member {k} celebrates"));
        assert!(first - rung <= 1_000_000, "{n}: member {k} celebrates within a second");
    }
    assert!(hushed_at - rung <= 6_100_000, "{n}: every part ends with the hush: {}", hushed_at - rung);
    assert_eq!(other, 0, "{n}: nothing but the acts' own records");
    println!("#8130 trial {n}: rung at {rung}; {} part runs, the last ended {} µs later", runs.len(), hushed_at - rung);
    world.stop();
}
