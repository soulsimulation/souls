//! #5734 A7: an entry lists a member's place and move; the join alone authorizes both.
use super::*;
use replica::effects::Cause;

/// A served world whose copy of `wave_together` gives its members their steps (`member_steps` is `moves`), with
/// `souls` Souls: the first two each propose once (their bodies born where they stand, neither walking), and the
/// first one's activity is returned for them to join. Its ring's places are `apart` mm apart round it. A third Soul,
/// when `stand` gives a point, walks there first.
fn wave(d: &Path, souls: u64, apart: i64, stand: Option<Vec3>) -> (Seeded, Served, Vec<Hand>, Id) {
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
    // The shape's places lie well off where the two members are born (1 m apart), so each walks to its place.
    let json::Value::Obj(roles) = &mut root.iter_mut().find(|(k, _)| k == "roles").unwrap().1
    else {
        panic!("roles")
    };
    let json::Value::Obj(role) = &mut roles.iter_mut().find(|(k, _)| k == "other").unwrap().1
    else {
        panic!("other role")
    };
    let json::Value::Obj(places) = &mut role.iter_mut().find(|(k, _)| k == "places").unwrap().1
    else {
        panic!("places")
    };
    places.iter_mut().find(|(k, _)| k == "apart_mm").unwrap().1 =
        json::Value::Int(i128::from(apart));

    std::fs::write(entries.join("wave_together.json"), entry.to_json()).unwrap();
    let w = seed_entries(
        d,
        &testworld::generate(1, 0).unwrap().text,
        souls,
        (-40, 25),
        Some(&entries),
    );
    let socket = d.join("s");
    let server = serve_with(&w, &socket, None);
    server.line("listening ", 120);
    let mut hands: Vec<Hand> = w.souls.iter().map(|s| Hand::new(&socket, &w, *s)).collect();
    if let Some(to) = stand {
        hands[2].walk_to(w.ground, to);
        assert_eq!(socket_end(&mut hands[2].s).kind, 1, "the bystander walks");
    }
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
    (w, server, hands, activity)
}

/// The points of `body`'s published steps (`souls:member-step`, field 5), in order: the facts an agent reads.
pub(super) fn step_points(w: &Seeded, body: Id) -> Vec<Vec3> {
    logged(w)
        .iter()
        .flat_map(|p| &p.effects)
        .flat_map(|e| e.events.iter().flatten())
        .filter(|v| {
            v.name.as_str() == "souls:member-step" && v.fields.get(&2) == Some(&body.to_value())
        })
        .filter_map(|v| match v.fields.get(&5)? {
            Value::Array(p) => {
                let n = |v: &Value| match v {
                    Value::Uint(n) => i64::try_from(*n).ok(),
                    Value::Nint(n) => i64::try_from(*n).ok().map(|n| -n - 1),
                    _ => None,
                };
                Some(v3(n(&p[0])?, n(&p[1])?, n(&p[2])?))
            }
            _ => None,
        })
        .collect()
}

/// The bodies each `souls:form-move` names, with the cause of the effect that says it.
fn form_moves(w: &Seeded) -> BTreeMap<Id, Cause> {
    logged(w)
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
        .collect()
}

/// Each Soul of `hands` joins `activity`; its body and its join's cause.
fn join_all(w: &Seeded, hands: &mut [Hand], activity: Id) -> BTreeMap<Id, Cause> {
    let mut joins = BTreeMap::new();
    for hand in hands {
        let got = hand.act("activity:join", activity, BTreeMap::new());
        assert_eq!(got.kind, 1, "join: {got:?}");
        let cause = logged(w)
            .iter()
            .flat_map(|p| &p.effects)
            .find_map(|e| {
                got.entries
                    .contains(&e.envelope.sequence)
                    .then_some(e.envelope.cause)
            })
            .unwrap();
        assert!(matches!(cause, Cause::Intent(_)), "a join's cause");
        joins.insert(body_of(w, hand.soul), cause);
    }
    joins
}

pub(super) fn flat(a: Vec3, b: Vec3) -> i64 {
    (i128::from(a.x - b.x).pow(2) + i128::from(a.z - b.z).pow(2)).isqrt() as i64
}

#[test]
fn a7_members_take_their_places_and_wave_after_join() {
    let (w, _server, mut hands, activity) = wave(&scratch("ms-wave"), 2, 2400, None);
    let bodies: Vec<_> = hands.iter().map(|h| body_of(&w, h.soul)).collect();
    let before: Vec<_> = bodies.iter().map(|b| body_at(&w, *b)).collect();
    let joins = join_all(&w, &mut hands, activity);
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
        let moved = form_moves(&w);
        if moved.len() == joins.len() {
            assert_eq!(moved, joins, "each move names that member's join");
            let wanted: Vec<Vec3> = bodies
                .iter()
                .map(|b| {
                    *step_points(&w, *b)
                        .last()
                        .expect("each member's step names its place")
                })
                .collect();
            assert!(
                before
                    .iter()
                    .zip(&wanted)
                    .all(|(a, b)| (a.x - b.x).abs() + (a.z - b.z).abs() > 300_000),
                "each member stood off its place: before {before:?}, places {wanted:?}"
            );
            // The places themselves, apart from the walks: a ring of two spaced 2.4 m round (`apart_mm`), so two
            // points 2 × 2400 / π mm apart, round where the members stood (the shape's frame is their middle).
            let apart = flat(wanted[0], wanted[1]);
            assert!(
                (1_478_000..=1_578_000).contains(&apart),
                "the places lie about apart_mm apart: {apart} µm, {wanted:?}"
            );
            let middle = v3(
                (before[0].x + before[1].x) / 2,
                0,
                (before[0].z + before[1].z) / 2,
            );
            assert!(
                wanted.iter().all(|p| flat(*p, middle) <= 3_000_000),
                "the places lie round where the members stood: {wanted:?}, middle {middle:?}"
            );
            for (body, want) in bodies.iter().zip(wanted.iter().copied()) {
                let at = body_at(&w, *body);
                assert!(
                    flat(at, want) <= worldd::bodies::ON_PLACE,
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
            "no further command: moves {moved:?}, joined {joins:?}; before {before:?}; events {:?}; positions {:?}; destinations {:?}",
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

/// Waits up to `seconds` for `read` to give a value.
fn within<T>(seconds: u64, what: &str, mut read: impl FnMut() -> Option<T>) -> T {
    let end = Instant::now() + Duration::from_secs(seconds);
    loop {
        if let Some(v) = read() {
            return v;
        }
        assert!(Instant::now() < end, "{what}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A member another body keeps off its place walks there a bounded number of times, each walk said as one step, as any
/// member's place walk ([`worldd::bodies::PLACES_AGAIN`]); then it is left off its place where it stands, and the
/// moves begin, each still naming its member's join.
#[test]
fn a_member_kept_off_its_place_is_left_off_after_bounded_steps() {
    // The places, as a first world lays them for these two members: 9 m round a ring of two, each place well off
    // where any of the three is born, so the third can stand on one before the two are born.
    // Three Souls are seeded in both, as where each is born follows how many there are; here the third never acts.
    let (w, mut server, mut hands, activity) = wave(&scratch("ms-off-a"), 3, 9000, None);
    let bodies: Vec<_> = hands[..2].iter().map(|h| body_of(&w, h.soul)).collect();
    let before: Vec<_> = bodies.iter().map(|b| body_at(&w, *b)).collect();
    join_all(&w, &mut hands[..2], activity);
    let places = within(10, "both members' steps", || {
        let p: Vec<_> = bodies
            .iter()
            .filter_map(|b| step_points(&w, *b).first().copied())
            .collect();
        (p.len() == 2).then_some(p)
    });
    drop(hands);
    server.child.kill().unwrap();
    server.child.wait().unwrap();
    // The same two members in a second world, and a third Soul standing on the second member's place.
    let (w, _server, mut hands, activity) = wave(&scratch("ms-off-b"), 3, 9000, Some(places[1]));
    let bodies: Vec<_> = hands.iter().map(|h| body_of(&w, h.soul)).collect();
    assert_eq!(
        bodies[..2]
            .iter()
            .map(|b| body_at(&w, *b))
            .collect::<Vec<_>>(),
        before,
        "the members are born where they were in the first world"
    );
    let stands = body_at(&w, bodies[2]);
    assert!(
        flat(stands, places[1]) <= worldd::bodies::ON_PLACE,
        "bystander on the place: {stands:?}"
    );
    let joins = join_all(&w, &mut hands[..2], activity);
    let moved = within(30, "the moves begin with one member off its place", || {
        let m = form_moves(&w);
        (m.len() == 2).then_some(m)
    });
    assert_eq!(moved, joins, "each move names that member's join");
    let kept_off = step_points(&w, bodies[1]);
    assert!(
        (2..=usize::from(worldd::bodies::PLACES_AGAIN) + 2).contains(&kept_off.len()),
        "a bounded number of steps, at least one walk again: {kept_off:?}"
    );
    assert!(
        kept_off.iter().all(|p| flat(*p, places[1]) <= 10_000),
        "every step names the same place"
    );
    assert!(
        flat(body_at(&w, bodies[1]), places[1]) > worldd::bodies::ON_PLACE,
        "left off its place"
    );
    assert_eq!(
        body_at(&w, bodies[2]),
        stands,
        "the bystander is never moved"
    );
    // No step after the moves began.
    std::thread::sleep(Duration::from_secs(2));
    assert_eq!(
        step_points(&w, bodies[1]).len(),
        kept_off.len(),
        "no step once it is left off"
    );
}

/// A member who leaves while it walks to its place: the leave is accepted, its walk ends where it is, no step or move
/// names it after, and the activity does not wait on it.
#[test]
fn a_member_leaving_while_it_walks_to_its_place_is_let_go() {
    let (w, _server, mut hands, activity) = wave(&scratch("ms-leave"), 2, 9000, None);
    let bodies: Vec<_> = hands.iter().map(|h| body_of(&w, h.soul)).collect();
    join_all(&w, &mut hands, activity);
    let (leaver, place) = within(10, "a member's step", || {
        (0..2).find_map(|i| Some((i, *step_points(&w, bodies[i]).first()?)))
    });
    let got = hands[leaver].act("activity:leave", activity, BTreeMap::new());
    assert_eq!(got.kind, 1, "leave is accepted: {got:?}");
    let steps = step_points(&w, bodies[leaver]).len();
    // Its walk ends: it stands still, short of the place it was walking to.
    let stood = within(10, "the leaver stands still", || {
        let a = body_at(&w, bodies[leaver]);
        std::thread::sleep(Duration::from_millis(500));
        (body_at(&w, bodies[leaver]) == a).then_some(a)
    });
    // A place walk ends on its place (`skills::route::ON_SPOT`); this one ended where the leave found it.
    assert!(
        flat(stood, place) > skills::route::ON_SPOT,
        "stopped short of the place: {stood:?} {place:?}"
    );
    // The other member is not left waiting: it is given its move, or its activity ends with it.
    let other = 1 - leaver;
    within(15, "the other member is not hung", || {
        let moved = form_moves(&w);
        let (copy, _) = served_copy(&w);
        (moved.contains_key(&bodies[other]) || copy.tree().handle(activity).is_none()).then_some(())
    });
    assert!(
        !form_moves(&w).contains_key(&bodies[leaver]),
        "no move for the leaver"
    );
    assert_eq!(
        step_points(&w, bodies[leaver]).len(),
        steps,
        "no step for the leaver after its leave"
    );
}
