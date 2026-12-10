//! #7309: an activity a creator defines in a running world gets its activity kind as a starting entry's does. On a
//! served world with three Souls, a god defines the toast (content's entry, in its own namespace) after the start; the
//! world serves its activity at once (`activities.json`). Soul 1 proposes it (a guest role takes five places, so it is
//! proposed, not offered), the three join it, it starts, each is given its role's move, and all three leave. A revised
//! definition's activity is served in place of the first and taken the same way; the world is started again, and the
//! revision's activity is taken again. A definition whose roles do not read is refused at its commit, by path.
#![allow(clippy::disallowed_methods, dead_code)]
use std::collections::BTreeSet;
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
    toast_as("party:raise_a_toast")
}

/// The toast as content writes it, as kind `kind`.
fn toast_as(kind: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds/celebration/raise_a_toast.json");
    let mut entry = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let json::Value::Obj(o) = &mut entry else {
        panic!("an entry")
    };
    for (k, v) in o.iter_mut() {
        if k == "kind" {
            *v = json::Value::s(kind);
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

/// The served activity of kind `plain` (`activities.json`), its full name, once it is the only one served for that
/// kind and not `not`; waited for, as the world writes it after the commit.
fn served(w: &Seeded, plain: &str, not: Option<&str>) -> String {
    let end = Instant::now() + Duration::from_secs(30);
    loop {
        let text = std::fs::read_to_string(w.dir.join("activities.json")).unwrap_or_default();
        let names: Vec<String> = json::parse(&text)
            .ok()
            .and_then(|v| {
                v.get("activities")
                    .and_then(json::Value::arr)
                    .map(<[_]>::to_vec)
            })
            .unwrap_or_default()
            .iter()
            .filter(|a| a.get("kind").and_then(json::Value::str) == Some(plain))
            .filter_map(|a| a.get("name")?.str().map(str::to_owned))
            .collect();
        if let [name] = names.as_slice()
            && Some(name.as_str()) != not
        {
            return name.clone();
        }
        assert!(
            Instant::now() < end,
            "the world serves {plain}'s activity once: {names:?}"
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
    let a = toast_begun(w, hands, activity, "party:raise_a_toast_activity@", round);
    toast_left(w, hands, a, round);
}

/// [`toast_round`] up to its start: the started activity, of the kind whose full names start `prefix`.
fn toast_begun(w: &Seeded, hands: &mut [Hand], activity: &str, prefix: &str, round: &str) -> Id {
    let before = activities_of(w, prefix);
    hands[0].send(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, Value::Text(Name::new(activity).unwrap()))]),
    );
    let got = socket_end(&mut hands[0].s);
    assert_eq!(got.kind, 1, "{round}: proposed: {got:?}");
    let mut made = Vec::new();
    wait("the proposed activity", || {
        made = activities_of(w, prefix);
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
    // Each member is given the role's move (`souls:form-move` on this activity, by the world's activity rule), each
    // effect caused by an intent: a join or the start.
    let given = || -> BTreeSet<Id> {
        all_parts(w)
            .into_iter()
            .flat_map(|p| p.effects)
            .filter(|e| matches!(e.envelope.cause, replica::effects::Cause::Intent(_)))
            .flat_map(|e| e.events.into_iter().flatten())
            .filter(|ev| {
                ev.name.as_str() == "souls:form-move"
                    && replica::effects::read_id(&ev.fields[&1]).ok() == Some(a)
            })
            .filter_map(|ev| replica::effects::read_id(&ev.fields[&2]).ok())
            .collect()
    };
    let bodies: BTreeSet<Id> = hands.iter().map(|h| body_of(w, h.soul)).collect();
    wait("each member's move given", || given() == bodies);
    println!("{round}: the defined toast started with three members, and its move was given");
    a
}

/// All three leave `a`.
fn toast_left(w: &Seeded, hands: &mut [Hand], a: Id, round: &str) {
    for h in hands.iter_mut() {
        h.send("activity:leave", a, BTreeMap::new());
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "{round}: left: {got:?}");
    }
    wait("all three left", || members(w, a).0 == 0);
}

#[tokio::test(flavor = "multi_thread")]
async fn a_toast_defined_after_start_is_proposed_joined_and_left_and_again_after_a_restart() {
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
    let first = served(&w, "party:raise_a_toast", None);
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
    toast_round(&w, &mut hands, &first, "after the definition");

    // A changed definition is a new revision: its activity is made and served in place of the first, whose
    // definition keeps its bytes.
    let (copy, _) = served_copy(&w);
    let revised = toast().replacen("\"within_mm\":3000", "\"within_mm\":2500", 1);
    assert_ne!(revised, toast(), "the revision is written");
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, actor, 3, copy.version(), vec![define(&w, &revised)]),
    )
    .await;
    assert_eq!(got.kind, 1, "the toast is revised: {got:?}");
    let activity = served(&w, "party:raise_a_toast", Some(&first));
    let fulls: Vec<String> = replica::kinds::defined::nodes(served_copy(&w).0.tree())
        .into_iter()
        .map(|(_, full, _)| full)
        .filter(|f| f.starts_with("party:raise_a_toast@"))
        .collect();
    assert_eq!(fulls.len(), 2, "both revisions are kept: {fulls:?}");
    toast_round(&w, &mut hands, &activity, "after the revision");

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
        served(&w, "party:raise_a_toast", None),
        activity,
        "the revision's activity, by the same pin"
    );
    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    for (h, n) in hands.iter_mut().zip(sequences) {
        h.sequence = n;
    }
    toast_round(&w, &mut hands, &activity, "after a restart");
}

/// #7427 review: a Soul joined to a live activity keeps its build: a look with a new height is refused
/// `body-change-in-use` while it is a member, standing still between moves; once it leaves (always accepted), it is put on.
#[tokio::test(flavor = "multi_thread")]
async fn a7427_a_member_keeps_its_height_until_it_leaves() {
    let d = scratch("dact-height");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    let kinds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    std::fs::copy(
        kinds.join("body/humanoid.json"),
        entries.join("humanoid.json"),
    )
    .unwrap();
    let facts = testworld::generate(1, 0).unwrap().text;
    let w = seed_entries(&d, &facts, 1, (5, 5), Some(&entries));
    let (id, actor) = creator(0xd8);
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
    let (copy, _) = served_copy(&w);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, actor, 1, copy.version(), vec![define(&w, &toast())]),
    )
    .await;
    assert_eq!(got.kind, 1, "the toast is defined: {got:?}");
    let toast = served(&w, "party:raise_a_toast", None);
    let mut h = Hand::new(&socket, &w, Id::new(Scope(scope), 1).unwrap());
    h.walk_to(w.ground, v3(5_000_000, 0, 6_000_000));
    let got = socket_end(&mut h.s);
    assert_eq!(got.kind, 1, "the Soul steps: {got:?}");
    let look = |h: &mut Hand, l: &str| {
        h.send_to(
            "life:look",
            None,
            BTreeMap::from([(1, Value::Bytes(l.as_bytes().to_vec()))]),
        );
        socket_end(&mut h.s)
    };
    let short = look(&mut h, r#"{"height":1.5}"#);
    assert_eq!(
        short.kind, 1,
        "a free body takes a look's height: {short:?}"
    );
    h.send(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, Value::Text(Name::new(&toast).unwrap()))]),
    );
    let got = socket_end(&mut h.s);
    assert_eq!(got.kind, 1, "proposed: {got:?}");
    let mut made = Vec::new();
    wait("the proposed activity", || {
        made = activities_of(&w, "party:raise_a_toast_activity@");
        !made.is_empty()
    });
    let a = made[0];
    h.send(
        "activity:join",
        a,
        BTreeMap::from([(1, Value::Text(Name::new("party:proposer").unwrap()))]),
    );
    let got = socket_end(&mut h.s);
    assert_eq!(got.kind, 1, "joined as the proposer: {got:?}");
    wait("one member, not started (a guest is needed)", || {
        members(&w, a) == (1, false)
    });
    // Standing at its place between moves: only its membership holds it.
    std::thread::sleep(Duration::from_secs(4));
    let taller = look(&mut h, r#"{"height":1.9}"#);
    assert_eq!(
        (taller.kind, taller.reason.as_str()),
        (2, "body-change-in-use"),
        "a member keeps its height: {taller:?}"
    );
    let same = look(&mut h, r#"{"hair":"bun","height":1.5}"#);
    assert_eq!(same.kind, 1, "the same height is put on: {same:?}");
    h.send("activity:leave", a, BTreeMap::new());
    let got = socket_end(&mut h.s);
    assert_eq!(got.kind, 1, "leave is accepted: {got:?}");
    wait("it has left", || members(&w, a).0 == 0);
    let mut tries = 0;
    let taller = loop {
        let got = look(&mut h, r#"{"height":1.9}"#);
        tries += 1;
        // Just left, it may still be stepping away (`body-change-in-use` from its move, not its membership).
        if got.reason != "body-change-in-use" || tries > 40 {
            break got;
        }
        std::thread::sleep(Duration::from_millis(200));
    };
    assert_eq!(
        taller.kind, 1,
        "once it has left, the new height is put on: {taller:?}"
    );
    drop(process);
}

/// The world's `souls:activity-ended` events for activity `a`, why `why`: the bodies told.
fn ended(w: &Seeded, a: Id, why: &str) -> BTreeSet<Id> {
    all_parts(w)
        .into_iter()
        .flat_map(|p| p.effects)
        .filter(|e| matches!(e.envelope.cause, replica::effects::Cause::World))
        .flat_map(|e| {
            let node = e.envelope.node;
            e.events.into_iter().flatten().map(move |ev| (node, ev))
        })
        .filter(|(_, ev)| {
            ev.name.as_str() == sim::activity::ENDED
                && replica::effects::read_id(&ev.fields[&1]).ok() == Some(a)
                && ev.fields.get(&2) == Some(&Value::Text(Name::new(why).unwrap()))
        })
        .map(|(node, _)| node)
        .collect()
}

/// Whether the world serves an activity of kind `plain` (`activities.json`).
fn serves(w: &Seeded, plain: &str) -> bool {
    let text = std::fs::read_to_string(w.dir.join("activities.json")).unwrap_or_default();
    json::parse(&text)
        .ok()
        .and_then(|v| {
            v.get("activities")
                .and_then(json::Value::arr)
                .map(<[_]>::to_vec)
        })
        .unwrap_or_default()
        .iter()
        .any(|a| a.get("kind").and_then(json::Value::str) == Some(plain))
}

/// Soul 1 proposes `activity`: refused `activity-kind-unknown`.
fn proposal_refused(w: &Seeded, h: &mut Hand, activity: &str, what: &str) {
    h.send(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, Value::Text(Name::new(activity).unwrap()))]),
    );
    refused_as(&socket_end(&mut h.s), "activity-kind-unknown", what);
}

/// #7320, and the read of #7309: an activity started under a definition's first revision runs on when the definition is
/// revised and after a restart (every revision's activity is known at the start). Then a god defines a second
/// activity, the three Souls leave the first and start the second, and the god undoes that definition: its activity
/// ends at once, each member told by name (`souls:kind-withdrawn`) and free (each steps again), a new proposal of it is
/// refused `activity-kind-unknown`, and it is no longer served. Started again, the world is the same.
#[tokio::test(flavor = "multi_thread")]
async fn an_undone_definition_withdraws_its_activity_at_the_commit_and_an_older_revision_runs_on_after_a_restart()
 {
    use replica::edit::wire::{Asked, parameters_of};
    let d = scratch("dundo");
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
    let (id, actor) = creator(0xd8);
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
    let undo = |w: &Seeded, sequence: u64, planned: u64| {
        let i = Intent {
            actor,
            verb: Name::new(VERB).unwrap(),
            target: None,
            parameters: parameters_of(&Asked::Undo),
            sequence,
            basis: basis(w.root.scope(), planned),
            expiry: i64::MAX,
            resources: Vec::new(),
            fallbacks: Vec::new(),
            replaces: None,
            body: None,
            reflex: false,
        };
        encode(&i.to_value()).unwrap()
    };

    // The toast, started under its first revision; then revised.
    let (copy, _) = served_copy(&w);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, actor, 1, copy.version(), vec![define(&w, &toast())]),
    )
    .await;
    assert_eq!(got.kind, 1, "the toast is defined: {got:?}");
    let first = served(&w, "party:raise_a_toast", None);
    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    for (n, h) in hands.iter_mut().enumerate() {
        h.walk_to(w.ground, v3((5 + n as i64) * 1_000_000, 0, 6_000_000));
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "Soul {n} steps: {got:?}");
    }
    let toast_a = toast_begun(
        &w,
        &mut hands,
        &first,
        "party:raise_a_toast_activity@",
        "the first revision",
    );
    let (copy, _) = served_copy(&w);
    let revised = toast().replacen("\"within_mm\":3000", "\"within_mm\":2500", 1);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(&w, actor, 2, copy.version(), vec![define(&w, &revised)]),
    )
    .await;
    assert_eq!(got.kind, 1, "the toast is revised: {got:?}");
    let second = served(&w, "party:raise_a_toast", Some(&first));
    assert_eq!(
        members(&w, toast_a),
        (3, true),
        "the first revision's toast runs on"
    );

    // Started again: the first revision's activity is known, so the toast under it is restored whole.
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop(hands);
    drop(ws);
    drop(process);
    let process = serve_with(&w, &socket, None);
    process.line("listening ", 120);
    assert_eq!(
        served(&w, "party:raise_a_toast", None),
        second,
        "the newest is served"
    );
    // An activity a restart could not restore ends alone at the first tick: a second on, this one still holds three.
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(
        members(&w, toast_a),
        (3, true),
        "the older revision's toast is restored"
    );
    let (url, tokens) = gateway(&socket, &[actor]).await;
    let mut ws = sign_in(&url, &tokens[0]).await;
    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    for (h, n) in hands.iter_mut().zip(sequences) {
        h.sequence = n;
    }
    toast_left(
        &w,
        &mut hands,
        toast_a,
        "the first revision, after a restart",
    );

    // A second activity is defined, started, and its definition undone.
    let (copy, _) = served_copy(&w);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(
            &w,
            actor,
            3,
            copy.version(),
            vec![define(&w, &toast_as("party:raise_a_glass"))],
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the glass is defined: {got:?}");
    let glass = served(&w, "party:raise_a_glass", None);
    let a = toast_begun(
        &w,
        &mut hands,
        &glass,
        "party:raise_a_glass_activity@",
        "the glass",
    );
    let bodies: BTreeSet<Id> = hands.iter().map(|h| body_of(&w, h.soul)).collect();
    // And one more glass proposed, with no member yet.
    hands[0].send(
        "activity:propose",
        w.ground,
        BTreeMap::from([(1, Value::Text(Name::new(&glass).unwrap()))]),
    );
    let proposed = socket_end(&mut hands[0].s);
    assert_eq!(proposed.kind, 1, "a bare glass is proposed: {proposed:?}");
    wait("two glasses", || {
        activities_of(&w, "party:raise_a_glass_activity@").len() == 2
    });
    let (got, _) = send(&mut ws, undo(&w, 4, got.version)).await;
    assert_eq!(got.kind, 1, "the glass's definition is undone: {got:?}");
    wait("the glass ends", || members(&w, a) == (0, false));
    wait("each member told why", || {
        ended(&w, a, sim::activity::KIND_WITHDRAWN) == bodies
    });
    wait("the bare glass ends too: nothing of it is left", || {
        activities_of(&w, "party:raise_a_glass_activity@").is_empty()
    });
    wait("no longer served", || !serves(&w, "party:raise_a_glass"));
    assert!(
        serves(&w, "party:raise_a_toast"),
        "the toast is still served"
    );
    proposal_refused(&w, &mut hands[0], &glass, "a new glass after the undo");
    for (n, h) in hands.iter_mut().enumerate() {
        h.walk_to(w.ground, v3((5 + n as i64) * 1_000_000, 0, 7_000_000));
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "Soul {n} is free and steps: {got:?}");
    }
    println!("the undone glass ended, its members told and free, and a new one is refused");

    // Started again, the world is the same: nothing of the glass, a new one refused, its members free.
    let sequences: Vec<u64> = hands.iter().map(|h| h.sequence).collect();
    drop(hands);
    drop(ws);
    drop(process);
    let process = serve_with(&w, &socket, None);
    process.line("listening ", 120);
    assert!(
        activities_of(&w, "party:raise_a_glass_activity@").is_empty(),
        "nothing of the glass after a restart"
    );
    wait("the glass not served", || {
        serves(&w, "party:raise_a_toast") && !serves(&w, "party:raise_a_glass")
    });
    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    for (h, n) in hands.iter_mut().zip(sequences) {
        h.sequence = n;
    }
    proposal_refused(&w, &mut hands[0], &glass, "a new glass after a restart");
    for (n, h) in hands.iter_mut().enumerate() {
        h.walk_to(w.ground, v3((5 + n as i64) * 1_000_000, 0, 6_000_000));
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "Soul {n} steps after a restart: {got:?}");
    }
    toast_round(
        &w,
        &mut hands,
        &second,
        "the toast after the glass's undo and a restart",
    );
    drop(process);
}

/// Content's entry at `file` (under `content/kinds`), as kind `kind`.
fn entry_as(file: &str, kind: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../content/kinds")
        .join(file);
    let mut entry = json::parse(&std::fs::read_to_string(path).unwrap()).unwrap();
    let json::Value::Obj(o) = &mut entry else {
        panic!("an entry")
    };
    for (k, v) in o.iter_mut() {
        if k == "kind" {
            *v = json::Value::s(kind);
        }
    }
    entry.to_json()
}

/// #7343: an open offer of a withdrawn kind ends with it. A god defines the handshake; Soul 1 offers it to Souls 2
/// and 3, and Soul 2 accepts (the offer's own node is their pair). The god undoes the definition: the pair ends, and
/// Soul 3's accept of the still-unlapsed offer is refused `kind-withdrawn`, making no new pair of a kind the world no
/// longer knows.
#[tokio::test(flavor = "multi_thread")]
async fn an_open_offer_of_a_withdrawn_kind_is_refused_on_accept() {
    use replica::edit::wire::{Asked, parameters_of};
    let d = scratch("doffer");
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
    let (id, actor) = creator(0xd9);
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

    let (copy, _) = served_copy(&w);
    let (got, _) = send(
        &mut ws,
        edit_batch_intent(
            &w,
            actor,
            1,
            copy.version(),
            vec![define(
                &w,
                &entry_as("together/handshake.json", "party:handshake"),
            )],
        ),
    )
    .await;
    assert_eq!(got.kind, 1, "the handshake is defined: {got:?}");
    let shake = served(&w, "party:handshake", None);
    let mut hands: Vec<Hand> = (1..=3)
        .map(|n| Hand::new(&socket, &w, Id::new(Scope(scope), n).unwrap()))
        .collect();
    // Souls 2 and 3 a hand's reach either side of Soul 1.
    for (h, x) in hands.iter_mut().zip([6_000_000, 6_700_000, 5_300_000]) {
        h.walk_to(w.ground, v3(x, 0, 6_000_000));
        let got = socket_end(&mut h.s);
        assert_eq!(got.kind, 1, "a Soul steps: {got:?}");
    }
    let asked: Vec<Value> = hands[1..]
        .iter()
        .map(|h| body_of(&w, h.soul).to_value())
        .collect();
    hands[0].send(
        "activity:offer",
        w.ground,
        BTreeMap::from([
            (1, Value::Text(Name::new(&shake).unwrap())),
            (2, Value::Text(Name::new("party:one").unwrap())),
            (3, Value::Array(asked)),
        ]),
    );
    let got = socket_end(&mut hands[0].s);
    assert_eq!(got.kind, 1, "offered to two: {got:?}");
    let mut made = Vec::new();
    wait("the offer", || {
        made = activities_of(&w, "party:handshake_activity@");
        !made.is_empty()
    });
    let offer = made[0];
    hands[1].send("activity:accept", offer, BTreeMap::new());
    let got = socket_end(&mut hands[1].s);
    assert_eq!(got.kind, 1, "Soul 2 accepts: {got:?}");
    wait("their pair", || members(&w, offer).0 == 2);

    let undo = Intent {
        actor,
        verb: Name::new(VERB).unwrap(),
        target: None,
        parameters: parameters_of(&Asked::Undo),
        sequence: 2,
        basis: basis(w.root.scope(), served_copy(&w).0.version()),
        expiry: i64::MAX,
        resources: Vec::new(),
        fallbacks: Vec::new(),
        replaces: None,
        body: None,
        reflex: false,
    };
    let (got, _) = send(&mut ws, encode(&undo.to_value()).unwrap()).await;
    assert_eq!(got.kind, 1, "the handshake's definition is undone: {got:?}");
    wait("the pair ends", || members(&w, offer) == (0, false));

    hands[2].send("activity:accept", offer, BTreeMap::new());
    refused_as(
        &socket_end(&mut hands[2].s),
        "kind-withdrawn",
        "Soul 3 accepts the offer after its kind was withdrawn",
    );
    std::thread::sleep(Duration::from_millis(500));
    assert!(
        activities_of(&w, "party:handshake_activity@").is_empty(),
        "no new pair of the withdrawn kind"
    );
    println!("the withdrawn handshake's open offer was refused on accept, and no pair was made");
    drop(process);
}
