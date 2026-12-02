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
            break;
        }
        assert!(
            Instant::now() < until,
            "no further command: moves {moved:?}, joined {joins:?}"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}
