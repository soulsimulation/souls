//! #7309: an activity a creator defines in a running world gets its activity kind as a starting entry's does. On a
//! served world with three Souls, a god defines the toast (content's entry, in its own namespace) after the start; the
//! world serves its activity at once (`activities.json`). Soul 1 offers it to the other two, both accept, the toast
//! starts, and all three leave. The world is started again, and the same activity is offered and taken again. A
//! definition whose roles the world cannot make an activity of is refused at its commit, by name.
#![allow(clippy::disallowed_methods, dead_code)]
include!("creator_restart/support.rs");
include!("creator_geometry/actor.rs");

fn all_parts(w: &Seeded) -> Vec<replica::effects::Part> {
    sim::log::recover(&std::fs::read(w.dir.join("log")).unwrap())
        .unwrap()
        .records
        .into_iter()
        .filter(|r| !sim::recorder::is_input(r))
        .map(|r| replica::effects::Part::read(&r).unwrap())
        .collect()
}

/// The toast as content writes it, in the creator's namespace `party`.
fn toast() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/celebration/raise_a_toast.json");
    let mut entry = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let json::Value::Obj(o) = &mut entry else {
        panic!("an entry")
    };
    for (k, v) in o.iter_mut() {
        if k == "kind" {
            *v = json::Value::s("party:raise_a_toast");
        }
    }
    entry.to_json()
}

fn define(w: &Seeded, record: &str) -> Op {
    use replica::kinds::defined;
    Op::Place {
        name: 1,
        kind: Name::new(&defined::kind().0).unwrap(),
        parent: Ref::Node(w.root),
        at: Spot {
            slot: None,
            position: Vec3::ZERO,
            orientation: Quat::IDENTITY,
            support: Support::None,
        },
        audience: Audience::Everyone,
        fields: BTreeMap::from([(defined::ENTRY, Value::Bytes(record.as_bytes().to_vec()))]),
    }
}

/// The served activity of kind `plain` (`activities.json`), its full name; waited for, as the world writes it after
/// the commit.
fn served(w: &Seeded, plain: &str) -> String {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let text = std::fs::read_to_string(w.dir.join("activities.json")).unwrap_or_default();
        if let Ok(v) = json::parse(&text)
            && let Some(name) = v
                .get("activities")
                .and_then(json::Value::arr)
                .unwrap_or(&[])
                .iter()
                .find(|a| a.get("kind").and_then(json::Value::str) == Some(plain))
                .and_then(|a| a.get("name")?.str().map(str::to_owned))
        {
            return name;
        }
        assert!(
            Instant::now() < end,
            "the world serves {plain}'s activity: {text}"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// The live activity nodes of a kind starting `prefix`, from the served log.
fn activities_of(w: &Seeded, prefix: &str) -> Vec<Id> {
    let (copy, _) = served_copy(w);
    let t = copy.tree();
    t.to_state()
        .nodes
        .iter()
        .filter(|(_, n)| n.kind.as_str().starts_with(prefix))
        .map(|(id, _)| *id)
        .collect()
}

/// The members of activity `a` now ([`replica::activity::F_MEMBERS`]), and whether it has started; none once it ended.
fn members(w: &Seeded, a: Id) -> (usize, bool) {
    let (copy, _) = served_copy(w);
    let state = copy.tree().to_state();
    let Some(n) = state.nodes.get(&a) else {
        return (0, false);
    };
    let count = match n.fields.get(&replica::activity::F_MEMBERS) {
        Some(Value::Array(m)) => m.len(),
        _ => 0,
    };
    (
        count,
        n.fields.get(&replica::activity::F_STATE) == Some(&Value::Uint(2)),
    )
}

fn wait(what: &str, mut f: impl FnMut() -> bool) {
    let end = Instant::now() + Duration::from_secs(30);
    while !f() {
        assert!(Instant::now() < end, "timed out: {what}");
        std::thread::sleep(Duration::from_millis(100));
    }
}

/// Soul 1 proposes the toast (a guest role takes five places, so it is proposed, not offered) and joins it as its
/// proposer, Souls 2 and 3 join as guests, Soul 1 starts it, it holds three members, and all three leave.
fn toast_round(w: &Seeded, hands: &mut [Hand], activity: &str, round: &str) {
    let before = activities_of(w, "party:raise_a_toast_activity@");
    hands[0].send(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, Value::Text(Name::new(activity).unwrap()))]),
    );
    let got = socket_end(&mut hands[0].s);
    assert_eq!(got.kind, 1, "{round}: proposed: {got:?}");
    let mut made = Vec::new();
    wait("the proposed activity", || {
        made = activities_of(w, "party:raise_a_toast_activity@");
        made.retain(|a| !before.contains(a));
        !made.is_empty()
    });
    let a = made[0];
    for (h, role) in hands
        .iter_mut()
        .zip(["party:proposer", "party:guest", "party:guest"])
    {
        h.send(
            "activity:join",
            a,
            BTreeMap::from([(1, Value::Text(Name::new(role).unwrap()))]),
        );
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "{round}: joined as {role}: {got:?}");
    }
    wait("three members", || members(w, a).0 == 3);
    if !members(w, a).1 {
        hands[0].send("activity:start", a, BTreeMap::new());
        let got = socket_end(&mut hands[0].s);
        assert_eq!(got.kind, 1, "{round}: started: {got:?}");
    }
    wait("started with three", || members(w, a) == (3, true));
    // Its members are given its move, the role's form: the world's log names it.
    let raised = || {
        let log = std::fs::read(w.dir.join("log")).unwrap();
        log.windows(b"raise_glass".len())
            .filter(|b| b == b"raise_glass")
            .count()
    };
    let before_moves = raised();
    wait("the toast's move given", || raised() > before_moves);
    println!("{round}: the defined toast started with three members, and its move was given");
    for h in hands.iter_mut() {
        h.send("activity:leave", a, BTreeMap::new());
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "{round}: left: {got:?}");
    }
    wait("all three left", || members(w, a).0 == 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_toast_defined_after_start_is_offered_taken_and_left_and_again_after_a_restart() {
    let d = scratch("dact");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::copy(
        kinds.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let facts = testworld::generate(1, 0).unwrap().text;
    let w = seed_entries(&d, &facts, 3, (5, 5), Some(&entries));
    let (id, actor) = creator(0xd7);
    static_creator(&w, id);
    let socket = d.join("s");
    let process = serve_with(&w, &socket, None);
    process.line("listening ", 120);
    let meta = json::parse(&std::fs::read_to_string(w.dir.join("world.json")).unwrap()).unwrap();
    let scope: [u8; 16] =
        replica::encode::from_hex(meta.get("souls_scope").and_then(json::Value::str).unwrap())
            .unwrap()
            .try_into()
            .unwrap();
    let (url, tokens) = gateway(&socket, &[actor]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;

    // Roles the world cannot make an activity of are refused at the commit, by name.
    let bad = toast().replacen("\"on_beat\":true", "\"on_beat\":true,\"least\":\"two\"", 1);
    assert_ne!(bad, toast(), "the fault is written");
    let (copy, _) = served_copy(&w);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, actor, 1, copy.version(), vec![define(&w, &bad)]),
    )
    .await;
    refused_as(&got, "kind.invalid", "a role's least that is not a number");

    let (copy, _) = served_copy(&w);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, actor, 2, copy.version(), vec![define(&w, &toast())]),
    )
    .await;
    assert_eq!(got.kind, 1, "the toast is defined: {got:?}");
    let activity = served(&w, "party:raise_a_toast");
    process.line(
        "activities defined in the world: party:raise_a_toast_activity",
        30,
    );

    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    // Each Soul's body is born at its first act: a step to within a metre of the next.
    for (n, h) in hands.iter_mut().enumerate() {
        h.walk_to(w.ground, v3((5 + n as i64) * 1_000_000, 0, 6_000_000));
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "Soul {n} steps: {got:?}");
    }
    toast_round(&w, &mut hands, &activity, "after the definition");

    // Started again: the definition's activity is made as the start's own are, by the same pin.
    // A Soul's intents go on numbering where they were: the world answers a sequence it has seen with its receipt.
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop(hands);
    drop(ws);
    drop(process);
    let process = serve_with(&w, &socket, None);
    process.line(
        "activities defined in the world: party:raise_a_toast_activity",
        120,
    );
    process.line("listening ", 120);
    assert_eq!(
        served(&w, "party:raise_a_toast"),
        activity,
        "the same activity, by the same pin"
    );
    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    for (h, n) in hands.iter_mut().zip(sequences) {
        h.sequence = n;
    }
    toast_round(&w, &mut hands, &activity, "after a restart");
}
