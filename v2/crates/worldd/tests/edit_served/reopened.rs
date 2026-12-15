//! #8311, served: a Soul's act still open when its world is killed, its effect already in the log, is sent again by the
//! gateway once the world is served again, and the world takes it as the act it was. The act puts a record on (the
//! shipped record player's `put_on_waltz`: a walk to its front, then a press at its tonearm, whose contact is the
//! effect's instant); the world is killed in the press, after its effect is logged and before the act is answered.
//! `worldd serve` on the test clock until the kill and on the machine's clock after it, with a gateway in this process
//! that stays up, as it does when only its world restarts.
//! Before #8311 the act sent again got a new intent id, so its effect was logged a second time.
use super::*;

/// The record player's place: the deck world's bay site, clear ground.
fn player_at() -> (i64, i64) {
    (testworld::SITE_X, testworld::YARD_Z)
}

/// N2's test world with a record player at [`player_at`], as facts; its entry and the body's copied, as shipped.
fn player_world(d: &Path) -> String {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../content/kinds");
    let entries = d.join("entries");
    std::fs::create_dir_all(&entries).unwrap();
    for (from, to) in [
        ("body/humanoid.json", "humanoid.json"),
        ("music/record_player.json", "record_player.json"),
    ] {
        std::fs::copy(root.join(from), entries.join(to)).expect("a shipped entry");
    }
    let mut f = json::parse(&testworld::generate(1, 0).unwrap().text).unwrap();
    let json::Value::Obj(top) = &mut f else {
        panic!("facts")
    };
    let r = "testworld-record-player@1";
    let (x, z) = player_at();
    let num = |v: i64| json::Value::Int(i128::from(v));
    for (k, v) in top.iter_mut() {
        match (k.as_str(), v) {
            ("kinds", json::Value::Arr(a)) => a.push(json::Value::Obj(vec![
                ("ref".into(), json::Value::s(r)),
                (
                    "hash".into(),
                    json::Value::s(&replica::encode::to_hex(&replica::ids::sha256(
                        format!("souls/testworld/{r}").as_bytes(),
                    ))),
                ),
                ("name".into(), json::Value::s("eden:record_player")),
                ("form".into(), json::Value::s("point")),
            ])),
            ("things", json::Value::Arr(a)) => a.push(json::Value::Obj(vec![
                ("id".into(), json::Value::s("player")),
                ("def".into(), json::Value::s(r)),
                ("ref".into(), json::Value::s(r)),
                ("parent".into(), json::Value::Null),
                (
                    "pose".into(),
                    json::Value::Arr([x, 0, z, 0].iter().map(|&v| num(v)).collect()),
                ),
                ("scale_ppm".into(), num(1_000_000)),
                ("name".into(), json::Value::s("player")),
            ])),
            _ => {}
        }
    }
    f.to_json()
}

/// Each effect entry of a Soul's in the log (an effect's entries carry its key, `souls:effect`): its intent.
fn soul_effects(w: &Seeded) -> Vec<Id> {
    logged(w)
        .iter()
        .flat_map(|p| &p.effects)
        .filter(|e| matches!(e.envelope.actor, Actor::Soul(_)))
        .filter(|e| {
            e.events
                .iter()
                .flatten()
                .any(|v| v.name.as_str() == "souls:effect")
        })
        .filter_map(|e| match e.envelope.cause {
            replica::effects::Cause::Intent(i) => Some(i),
            _ => None,
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread")]
async fn i8311_an_act_open_at_a_kill_is_sent_again_and_its_effect_is_logged_once() {
    let d = scratch("i8311");
    let facts = player_world(&d);
    let (x, z) = player_at();
    let w = seed_entries(
        &d,
        &facts,
        1,
        (x / 1000, (z - 4_000) / 1000),
        Some(&d.join("entries")),
    );
    let player = import_eden::load(&facts).unwrap().nodes["player"];
    let socket = d.join("s");
    let served = serve_clocked(&w, &socket);
    served.line("listening ", 120);
    let (url, tokens) = gateway(&socket, &[Actor::Soul(w.souls[0])]).await;
    let mut soul = GwSoul::new(&url, &tokens[0], &w, w.souls[0]).await;
    soul.send("eden:put_on_waltz", player, BTreeMap::new())
        .await;
    let key = (encode(&w.souls[0].to_value()).unwrap(), soul.sequence);
    let clock = clock_of(&w.dir).expect("a test clock");
    let mut ticks = 0;
    while soul_effects(&w).is_empty() {
        ticks += 1;
        assert!(ticks < ANSWER_MOST_TICKS, "the effect is logged");
        clock.lock().unwrap().run(1);
    }
    assert!(
        !clock.lock().unwrap().answered.contains(&key),
        "the act is still open when its world is killed"
    );
    let before = soul_effects(&w);
    println!(
        "#8311 served: killed at tick {}: {before:?}",
        clock.lock().unwrap().tick
    );
    let tick = clock.lock().unwrap().tick;
    drop(served);
    // Served again on the machine's clock as a prompt restart finds it (as `member_part`'s `restart_on_time`, #8268):
    // a world on the test clock runs its first tick only when asked, and listens only after it.
    let step = w.dir.with_file_name("clock-step");
    let real = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap();
    let real = i64::try_from(real.as_micros()).unwrap();
    std::fs::write(&step, ((tick + 1) * TICK_US - real).to_string()).unwrap();
    let served = serve_env(
        &w,
        &socket,
        None,
        &[("WORLDD_TEST_CLOCK_STEP", step.to_str().unwrap())],
    );
    served.line("listening ", 120);
    // The gateway, still up, sends the open act again once it links to the world again.
    soul.clock = None;
    let got = soul.end().await;
    let after = soul_effects(&w);
    println!("#8311 served: after the restart: {got:?} {after:?}");
    assert_eq!(got.kind, 1, "the receipt it would have had: {got:?}");
    assert_eq!(after, before, "its effect is logged once, never twice");
    drop(served);
}
