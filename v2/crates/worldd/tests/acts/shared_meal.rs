//! #8131: lunch at a table on a served world (lockstep, 50 ms a tick). Eden's shared meal
//! (`content/kinds/food/shared_meal.json`, read as written) on the open ground. A cook takes the pot and four diners
//! (and, apart, two) sit down to eat at the table's own places (#8301), each its own, nearest first; nothing is served,
//! so a pass is refused. The cook serves (its hand to the pot): within a second each diner's part, `dine`, runs; one
//! diner passes the bread; the world's timer finishes the meal two minutes after the serve, every part ends with it and
//! the bread is back.
//! `cargo test -p worldd --test acts shared_meal -- --nocapture`.
use super::*;

/// Every move the parts of `links` were given, in log order: the body, the node it aims at and the contact it names
/// (the `souls:form-move` record a viewer draws it from).
fn part_moves(store: &Mem, links: &[Id]) -> Vec<(Id, Id, String)> {
    let scopes: Vec<_> = links.iter().map(|l| worldd::parts::scope_of(*l)).collect();
    let mut out = Vec::new();
    for rec in recover(&store.0.lock().unwrap().bytes).unwrap().records {
        if sim::recorder::is_input(&rec) {
            continue;
        }
        for e in Part::read(&rec).unwrap().effects {
            let Cause::Intent(intent) = e.envelope.cause else {
                continue;
            };
            if !scopes.contains(&intent.scope()) {
                continue;
            }
            for ev in e.events.iter().flatten() {
                if ev.name.as_str() != "souls:form-move" {
                    continue;
                }
                let body = replica::effects::read_id(ev.fields.get(&2).unwrap()).unwrap();
                let Some(Value::Map(r)) = ev.fields.get(&3) else {
                    continue;
                };
                let target = replica::effects::read_id(r.get(&5).unwrap()).unwrap();
                let contact = match r.get(&6) {
                    Some(Value::Bytes(b)) => String::from_utf8_lossy(b).into_owned(),
                    Some(Value::Text(t)) => t.as_str().to_owned(),
                    _ => String::new(),
                };
                out.push((body, target, contact));
            }
        }
    }
    out
}

/// The table's own places, by slot number (the entry's order: the cook's place first), each as a served world registers
/// it: its point at the table at `at`, its facing, and its stand point in its own frame. Read from the entry.
fn table_places(meal: &Json, thing: Id, at: Vec3, ground: Id) -> Vec<sim::slots::PlaceAt> {
    let mm = |v: Option<&Json>, k: usize| match v.and_then(|a| a.arr()).and_then(|a| a.get(k)) {
        Some(Json::Int(n)) => i64::try_from(*n).unwrap() * 1_000,
        _ => 0,
    };
    let (slots, points) = (
        meal.get("slots").and_then(Json::obj).unwrap(),
        meal.get("points").unwrap(),
    );
    slots
        .iter()
        .enumerate()
        .map(|(k, (_, d))| {
            let yaw = match d.get("yaw_mdeg") {
                Some(Json::Int(y)) => i64::try_from(*y).unwrap(),
                _ => 0,
            };
            let facing = Quat::from_yaw_mdeg(yaw).unwrap();
            let point = Vec3::new(
                at.x + mm(d.get("at_mm"), 0),
                mm(d.get("at_mm"), 1),
                at.z + mm(d.get("at_mm"), 2),
            );
            let stand = points
                .get(d.get("stand").and_then(Json::str).unwrap())
                .unwrap()
                .get("at_mm");
            let off = Vec3::new(
                at.x + mm(stand, 0) - point.x,
                0,
                at.z + mm(stand, 2) - point.z,
            );
            let [w, x, y, z] = facing.parts();
            let back = Quat::new(w, -x, -y, -z)
                .or_else(|_| Quat::new(-w, x, y, z))
                .unwrap();
            let s = back.rotate(off).unwrap();
            sim::slots::PlaceAt {
                thing,
                place: replica::moves::Place {
                    slot: k as u64 + 1,
                    height: point.y,
                    stand: [s.x, s.z],
                },
                point,
                facing,
                floor: ground,
                more: Vec::new(),
                turns: Vec::new(),
            }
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
    // The cook (member 0) starts 2 m off the pot's end; the diners 3 m off the table, west and east in turn.
    let at = move |k: usize| {
        if k == 0 {
            Vec3::new(table_at.x + 1_000_000, 0, table_at.z - 2_000_000)
        } else {
            let side = if k % 2 == 1 { -3_000_000 } else { 3_000_000 };
            Vec3::new(table_at.x + side, 0, table_at.z + (k as i64 - 2) * 400_000)
        }
    };
    let n = diners + 1;
    let meal = parse(&MEAL.replace("\"eden:shared_meal\"", "\"test:circle\"")).unwrap();
    let places_of = meal.clone();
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
        // The cook's place at the pot and the diners' places, as a served world registers the entry's slots.
        for place in table_places(&places_of, circle(), table_at, ground) {
            b.add_place(place)?;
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
    // The cook takes the pot; the diners sit down to eat, one after another (each walks to its nearest free place).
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
    // #8301: each diner sits in a place of the table's own, never the cook's, and no two in one.
    let mut taken = BTreeSet::new();
    let mut seat = BTreeMap::new();
    for k in 1..n {
        let (on, slot) = parent(&r, member(k));
        assert_eq!(on, Some(circle()), "{label}: diner {k} sits at the table");
        let slot = slot.expect("a place");
        assert!(slot > 1, "{label}: diner {k} is not in the cook's place");
        assert!(
            taken.insert(slot),
            "{label}: diner {k} has a place of its own: {slot}"
        );
        seat.insert(member(k), slot);
    }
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
            // A move ends at its next phase boundary (its contact or its end), at most one of `dine`'s 400 ms
            // phases and a tick after the meal ends.
            let end = r.ended.as_ref().map(|e| e.0);
            assert!(
                end.is_some_and(|e| e <= finished + 450_000),
                "{label}: diner {k}'s eating ends with the meal: {end:?} (finished {finished})"
            );
        }
    }
    assert!(
        !runs.iter().any(|r| r.body == member(0)),
        "{label}: the cook has no part"
    );
    // #8301: each diner's eating hand goes to the bowl of its own place: every dine move it is given names the table
    // and the contact its slot's `hands_at` names, as the page draws it.
    let names: Vec<&str> = meal
        .get("slots")
        .and_then(Json::obj)
        .unwrap()
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    let moves = part_moves(&store, &links);
    for k in 1..n {
        let slot = seat[&member(k)];
        let own = meal
            .get("slots")
            .and_then(|s| s.get(names[usize::try_from(slot - 1).unwrap()]))
            .and_then(|s| s.get("hands_at"))
            .and_then(Json::str)
            .unwrap();
        let mine: Vec<_> = moves.iter().filter(|m| m.0 == member(k)).collect();
        assert!(!mine.is_empty(), "{label}: diner {k}'s hand moves");
        for (_, target, contact) in &mine {
            assert_eq!(*target, circle(), "{label}: diner {k} eats at the table");
            assert_eq!(contact, own, "{label}: diner {k}'s hand at its own bowl");
        }
    }
    assert_eq!(other, 0, "{label}: nothing but the acts' own records");
    println!(
        "#8131 {label}: served at {served}, bread passed at {passed}, finished at {finished}; {} part runs",
        runs.len()
    );
    world.stop();
}
