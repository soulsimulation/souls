//! #5734 A7: an entry lists a member's place and move; the join alone authorizes both.
use super::*;
use replica::effects::Cause;

#[test]
fn a7_members_take_their_places_and_wave_after_join() {
    let d = scratch("ms-wave");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::copy(
        root.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let mut entry =
        json::parse(&std::fs::read_to_string(root.join("greetings/wave_together.json")).unwrap())
            .unwrap();
    super::member_steps::work(&mut entry, "moves");
    // Two required places: the world waits for both joined members before placing either.
    let json::Value::Obj(root) = &mut entry else {
        panic!("entry")
    };
    let json::Value::Obj(links) = &mut root.iter_mut().find(|(k, _)| k == "links").unwrap().1
    else {
        panic!("links")
    };
    let json::Value::Obj(other) = &mut links.iter_mut().find(|(k, _)| k == "other").unwrap().1
    else {
        panic!("other")
    };
    other.iter_mut().find(|(k, _)| k == "most").unwrap().1 = json::Value::Int(1);

    std::fs::write(entries.join("wave_together.json"), entry.to_json()).unwrap();
    let w = seed_entries(
        &d,
        &testworld::generate(1, 0).unwrap().text,
        2,
        (-40, 25),
        Some(&entries),
    );
    let socket = d.join("s");
    let _server = serve_with(&w, &socket, None);
    _server.line("listening ", 120);
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    let got = hands[0].act(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, pinned_activity(&w, "eden:wave_together_activity"))]),
    );
    assert_eq!(got.kind, 1, "propose: {got:?}");
    let activity = created_by(&w, &got.entries, "eden:wave_together_activity@");
    // Birth the second setup actor without a walk, so neither starting pose is between samples.
    let born = hands[1].act(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, pinned_activity(&w, "eden:wave_together_activity"))]),
    );
    assert_eq!(born.kind, 1, "stationary birth: {born:?}");
    let bodies: Vec<_> = hands.iter().map(|h| body_of(&w, h.soul)).collect();
    let before: Vec<_> = bodies.iter().map(|b| body_at(&w, *b)).collect();
    let frame = sim::activity::places::Frame::of(&before, v3(0, 0, 1_000_000)).unwrap();
    let wanted = ["by_lead", "by_d1"].map(|name| {
        let point = entry.get("points").unwrap().get(name).unwrap();
        let mm = point.get("at_mm").unwrap().arr().unwrap();
        let value = |v: &json::Value| match v {
            json::Value::Int(n) => i64::try_from(*n).unwrap(),
            _ => panic!("entry point number"),
        };
        frame
            .place(
                v3(
                    value(&mm[0]) * 1000,
                    value(&mm[1]) * 1000,
                    value(&mm[2]) * 1000,
                ),
                value(point.get("yaw_mdeg").unwrap()),
            )
            .unwrap()
            .0
    });
    assert!(
        before
            .iter()
            .zip(wanted)
            .all(|(a, b)| (a.x - b.x).abs() + (a.z - b.z).abs() > 300_000)
    );
    let mut joins = BTreeMap::new();
    for hand in &mut hands {
        let got = hand.act("activity:join", activity, BTreeMap::new());
        assert_eq!(got.kind, 1, "join: {got:?}");
        let cause = logged(&w)
            .iter()
            .flat_map(|p| &p.effects)
            .find_map(|e| {
                if got.entries.contains(&e.envelope.sequence) {
                    Some(e.envelope.cause)
                } else {
                    None
                }
            })
            .unwrap();
        assert!(matches!(cause, Cause::Intent(_)), "a join's cause");
        joins.insert(body_of(&w, hand.soul), cause);
    }
    let join_endings = || {
        logged(&w)
            .iter()
            .flat_map(|p| &p.effects)
            .filter(|e| joins.values().any(|cause| *cause == e.envelope.cause))
            .flat_map(|e| {
                e.events
                    .iter()
                    .flatten()
                    .filter(|event| {
                        matches!(event.name.as_str(), "souls:act-ended" | "souls:move-ended")
                    })
                    .map(|event| (e.envelope.sequence, event.clone()))
            })
            .collect::<Vec<_>>()
    };
    let original_endings = join_endings();
    let until = Instant::now() + Duration::from_secs(8);
    loop {
        let moved: BTreeMap<Id, Cause> = logged(&w)
            .iter()
            .flat_map(|p| &p.effects)
            .flat_map(|e| {
                e.events
                    .iter()
                    .flatten()
                    .filter(|v| v.name.as_str() == "souls:form-move")
                    .filter_map(|v| {
                        Some((
                            replica::effects::read_id(v.fields.get(&2)?).ok()?,
                            e.envelope.cause,
                        ))
                    })
            })
            .collect();
        if moved.len() == joins.len() {
            assert_eq!(moved, joins, "each move names that member's join");
            for (body, want) in bodies.iter().zip(wanted) {
                let at = body_at(&w, *body);
                assert!(
                    (i128::from(at.x - want.x).pow(2) + i128::from(at.z - want.z).pow(2))
                        <= i128::from(skills::route::AT_SPOT).pow(2),
                    "member reaches its listed place: {at:?} vs {want:?}; before {before:?}; destinations {:?}",
                    logged(&w)
                        .iter()
                        .flat_map(|p| &p.effects)
                        .flat_map(|e| e.events.iter().flatten())
                        .filter(|v| v.name.as_str() == "souls:member-step")
                        .take(2)
                        .map(|v| v.fields.clone())
                        .collect::<Vec<_>>()
                );
                let walks: Vec<_> = logged(&w)
                    .iter()
                    .flat_map(|p| &p.effects)
                    .filter(|e| {
                        e.events.iter().flatten().any(|event| {
                            event.name.as_str() == "souls:member-step"
                                && event.fields.get(&2) == Some(&body.to_value())
                                && event.fields.get(&3)
                                    == Some(&Value::Text(Name::new("souls:walk").unwrap()))
                        })
                    })
                    .map(|e| e.envelope.cause)
                    .collect();
                assert!(!walks.is_empty(), "a real walk preceded the listed move");
                assert!(
                    walks.iter().all(|cause| *cause == joins[body]),
                    "each walking step names that member's join: {walks:?}"
                );
            }
            assert_eq!(
                join_endings(),
                original_endings,
                "member walks must not re-end the original join receipt"
            );
            break;
        }
        assert!(
            Instant::now() < until,
            "no further command: moves {moved:?}, joined {joins:?}; wanted {wanted:?}; before {before:?}; events {:?}; positions {:?}; destinations {:?}",
            logged(&w)
                .iter()
                .flat_map(|p| &p.effects)
                .flat_map(|e| e.events.iter().flatten())
                .map(|v| v.name.as_str().to_owned())
                .collect::<Vec<_>>(),
            bodies.iter().map(|b| body_at(&w, *b)).collect::<Vec<_>>(),
            logged(&w)
                .iter()
                .flat_map(|p| &p.effects)
                .flat_map(|e| e.events.iter().flatten())
                .filter(|v| v.name.as_str() == "souls:member-step")
                .take(2)
                .map(|v| v.fields.clone())
                .collect::<Vec<_>>()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
