//! #8131: lunch at a table on a served world (lockstep, 50 ms a tick). Eden's shared meal
//! (`content/kinds/food/shared_meal.json`, read as written) on the open ground, two sofas of two seats beside it. A cook
//! takes the pot and four diners (and, apart, two) sit down to eat; nothing is served, so a pass is refused. The cook
//! serves (its hand to the pot): within a second each diner's part, `dine`, runs; one diner passes the bread; the world's
//! timer finishes the meal two minutes after the serve, every part ends with it and the bread is back.
//! `cargo test -p worldd --test acts shared_meal -- --nocapture`.
use super::*;

/// A sofa of two seats at `at`: its node and its places as a served world registers them (`sofa_places`, any sofa).
fn sofa_seats(thing: Id, at: Vec3, ground: Id) -> Vec<sim::slots::PlaceAt> {
    [(1, -500_000), (2, 500_000)]
        .into_iter()
        .map(|(slot, dx)| sim::slots::PlaceAt {
            thing,
            place: replica::moves::Place {
                slot,
                height: 450_000,
                stand: [0, 640_000],
            },
            point: Vec3::new(at.x + dx, 450_000, at.z + 100_000),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })
        .collect()
}

/// The world time of the last entry that set the meal's field `n` to `to`.
fn meal_set_at(store: &Mem, n: u64, to: u64) -> Option<Micros> {
    let mut at = None;
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Body::Changes(cs) = &e.body else { continue };
            if cs.iter().any(|c| {
                matches!(&c.change, Change::Set { node, field, to: Value::Uint(v), .. }
                    if *node == circle() && *field == n && *v == to)
            }) {
                at = Some(e.envelope.at);
            }
        }
    }
    at
}

#[test]
fn a_cook_serves_four_and_two_diners_eat_one_passes_the_bread_and_the_meal_ends() {
    for diners in [4, 2] {
        lunch_with(diners);
    }
}

fn lunch_with(diners: usize) {
    const MEAL: &str = include_str!("../../../../../content/kinds/food/shared_meal.json");
    let label = format!("{diners} diners");
    let member = |k: usize| id(700 + k as u64);
    let table_at = Vec3::new(sofa_at().x, 0, sofa_at().z + 4_000_000);
    // Two sofas, one each side of the table, 2.5 m off its middle: seats 2 to 3 m from it, within the diner's 6 m.
    let sofas = [
        (sofa(), Vec3::new(table_at.x - 2_500_000, 0, table_at.z)),
        (id(71), Vec3::new(table_at.x + 2_500_000, 0, table_at.z)),
    ];
    // The cook (member 0) starts 2 m off the pot's end; each diner in front of a seat.
    let at = move |k: usize| {
        if k == 0 {
            Vec3::new(table_at.x + 1_000_000, 0, table_at.z - 2_000_000)
        } else {
            let (_, s) = sofas[(k - 1) / 2];
            let dx = if (k - 1).is_multiple_of(2) {
                -500_000
            } else {
                500_000
            };
            Vec3::new(s.x + dx, 0, s.z + 900_000)
        }
    };
    let n = diners + 1;
    let meal = parse(&MEAL.replace("\"eden:shared_meal\"", "\"test:circle\"")).unwrap();
    // The walker's `dine` is a long wait, as the body's `dine` runs until it is stopped.
    let walker = parse(
        r#"{ "format": "souls-entry/1", "kind": "test:walker", "owner": "thing",
      "forms": { "dine": { "who": "anyone", "starts": "act", "steps": [{ "step": "wait", "us": 600000000 }], "effects": [] } } }"#,
    )
    .unwrap();
    let Json::Obj(mut rules) = entries() else {
        unreachable!()
    };
    for (kind, entry) in &mut rules {
        if kind == CIRCLE {
            *entry = meal.clone();
        } else if kind == WALKER {
            *entry = walker.clone();
        }
    }
    let g = ground();
    let mut built = vec![
        create(g, OPEN_GROUND, zone_place(), Vec3::ZERO),
        create(circle(), CIRCLE, g, table_at),
    ];
    for (s, p) in sofas {
        built.push(create(s, SOFA, g, p));
    }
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
        // The cook's place at the pot, as a served world registers the entry's slot `at_the_pot`.
        b.add_place(sim::slots::PlaceAt {
            thing: circle(),
            place: replica::moves::Place {
                slot: 1,
                height: 0,
                stand: [0, 0],
            },
            point: Vec3::new(table_at.x, 0, table_at.z - 1_450_000),
            facing: Quat::IDENTITY,
            floor: ground,
            more: Vec::new(),
            turns: Vec::new(),
        })?;
        for (s, p) in sofas {
            for place in sofa_seats(s, p, ground) {
                b.add_place(place)?;
            }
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
    // Each intent arrives at `tick`; the world runs to `to`; the final answers, in arrival order of their Souls.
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
        assert_eq!(out.len(), k, "{label}: every intent answered: {out:?}");
        out
    };
    let ok = |out: Vec<Result<Vec<u64>, String>>, what: &str| {
        for a in out {
            assert!(a.is_ok(), "{label}: {what}: {a:?}");
        }
    };
    // The cook takes the pot; the diners sit down to eat, one after another (each walks to its nearest free seat).
    let cook = intent_bytes(
        member(0),
        1,
        "test:join_cook",
        Some(circle()),
        BTreeMap::new(),
    );
    ok(all(vec![cook], 1, 200), "the cook took the pot");
    let mut t = 200;
    for k in 1..n {
        let join = intent_bytes(
            member(k),
            1,
            "test:join_diner",
            Some(circle()),
            BTreeMap::new(),
        );
        ok(all(vec![join], t + 1, t + 200), "a diner sat down");
        t += 200;
    }
    let r = replay(&initial, &store);
    assert!(
        link_of(&r, circle(), "cook", member(0)).is_some(),
        "{label}: the cook's link"
    );
    let links: Vec<Id> = (1..n)
        .map(|k| link_of(&r, circle(), "diner", member(k)).expect("the diner's link"))
        .collect();
    // Nothing is served yet: a pass is refused (its need's `says`, `not_served_yet`, is the line a Soul reads).
    let early = intent_bytes(member(1), 2, "test:pass", Some(circle()), BTreeMap::new());
    let refused = all(vec![early], t + 1, t + 20);
    assert!(
        matches!(&refused[0], Err(why) if why == "field_differs"),
        "{label}: a pass before the serve is refused: {refused:?}"
    );
    t += 20;
    // The cook serves; then the first diner passes the bread.
    let serve = intent_bytes(member(0), 2, "test:serve", Some(circle()), BTreeMap::new());
    ok(all(vec![serve], t + 1, t + 3 * SECOND), "served");
    t += 3 * SECOND;
    let served = meal_set_at(&store, 28, 1).expect("served");
    let pass = intent_bytes(member(1), 3, "test:pass", Some(circle()), BTreeMap::new());
    ok(all(vec![pass], t + 1, t + 3 * SECOND), "the bread passed");
    t += 3 * SECOND;
    let passed = meal_set_at(&store, 29, 1).expect("the bread was passed");
    assert!(passed > served, "{label}: passed after the serve");
    // Run past the meal's two minutes.
    let _ = ran(&world, t + 125 * SECOND);
    let finished = meal_set_at(&store, 28, 0).expect("the meal finished");
    assert_eq!(
        finished - served,
        120_000_000,
        "{label}: the meal ends two minutes after the serve"
    );
    assert!(
        meal_set_at(&store, 29, 0).is_some_and(|b| b == finished),
        "{label}: the bread is back as it ends"
    );
    let (runs, other) = part_runs(&store, &links);
    for k in 1..n {
        let mine: Vec<_> = runs.iter().filter(|r| r.body == member(k)).collect();
        let first = mine.iter().map(|r| r.started).min();
        let first = first.unwrap_or_else(|| panic!("{label}: diner {k} eats"));
        assert!(
            first - served <= 1_000_000,
            "{label}: diner {k} eats within a second of the serve: {} µs",
            first - served
        );
        for r in &mine {
            assert!(
                r.started < finished,
                "{label}: diner {k} starts nothing after the meal"
            );
            let end = r.ended.as_ref().map(|e| e.0);
            assert!(
                end.is_some_and(|e| e <= finished + 100_000),
                "{label}: diner {k}'s eating ends with the meal: {end:?} (finished {finished})"
            );
        }
    }
    assert!(
        !runs.iter().any(|r| r.body == member(0)),
        "{label}: the cook has no part"
    );
    assert_eq!(other, 0, "{label}: nothing but the acts' own records");
    println!(
        "#8131 {label}: served at {served}, bread passed at {passed}, finished at {finished}; {} part runs",
        runs.len()
    );
    world.stop();
}
